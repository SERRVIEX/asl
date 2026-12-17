use std::collections::{BTreeMap, HashMap, HashSet};
use std::rc::Rc;

use super::bytecode_instruction::{BytecodeFunction, BytecodeInstruction, BytecodeModule, BytecodeOperand, FunctionRef, OperandKind};
use super::bytecode_type::{BytecodeType, BytecodeTypeKind};
use super::function_specialization::FunctionSpecialization;
use super::layout::Layout;
use super::op::Op;
use super::optimise::Optimise;
use crate::forge::forge_library::ForgeLibrary;
use crate::semantics::symbol::{AggregateKind, MethodSymbol, Symbol, TypeSymbol};

/// Copies small functions into the places that call them: a getter, a setter, an operator.
///
/// A call costs a frame — set up, filled, torn down — and a getter does nothing but read one field. So
/// a direct call to a function that is one block of a few plain instructions (fields, statics,
/// arithmetic, compares, conversions, calls — nothing that allocates, branches or catches) becomes
/// those instructions, in the caller, on fresh registers: its parameters are the call's arguments, and
/// what it returns lands where the call's result went. Making a struct is as plain as that: the local one is
/// kept in gets no allocation (Forge keeps it in the frame), so an operator on vectors is its arithmetic.
///
/// A by-value parameter is copied into a local of its own on entry; that local, written once and only
/// read after, is the argument itself. What the instructions do is what they did in the callee: the
/// same field read through a null raises the same fault with the same words, from the caller's try
/// when it has one.
///
/// A struct's local becomes a local of the caller. A struct parameter's copy is the argument itself only when
/// nothing in the body could change what either holds; else it is copied as a call copies it.
pub struct Inline;

const MOST_INSTRUCTIONS: usize = 20;

// One on structs: each field is read, worked out and written on its own
const MOST_STRUCT_INSTRUCTIONS: usize = 48;

// What a body may hold to be copied
fn plain(op: Op) -> bool {
    matches!(
        op,
        Op::ConstInt
            | Op::ConstFloat
            | Op::ConstBool
            | Op::ConstNull
            | Op::FieldLoad
            | Op::FieldStore
            | Op::StaticLoad
            | Op::StaticStore
            | Op::ArrayLen
            | Op::ArrayLoad
            | Op::ArrayStore
            | Op::Add
            | Op::Sub
            | Op::Mul
            | Op::Div
            | Op::Rem
            | Op::Neg
            | Op::And
            | Op::Or
            | Op::Xor
            | Op::Shl
            | Op::Shr
            | Op::Ushr
            | Op::Not
            | Op::CmpEq
            | Op::CmpNe
            | Op::CmpLt
            | Op::CmpLe
            | Op::CmpGt
            | Op::CmpGe
            | Op::Conv
            | Op::AddReal
            | Op::SubReal
            | Op::MulReal
            | Op::DivReal
            | Op::RemReal
            | Op::NegReal
            | Op::CmpEqReal
            | Op::CmpNeReal
            | Op::CmpLtReal
            | Op::CmpLeReal
            | Op::CmpGtReal
            | Op::CmpGeReal
            | Op::Load

            // Calls too: a helper that calls a callback (`Apply(f, x)`) is copied with its call, which then
            // sits where its delegate is known. What the call throws lands in the caller's try, as before.
            | Op::Call
            | Op::CallVirt
            | Op::CallIface
            | Op::CallDelegate
    )
}

fn is_generic(r#type: &TypeSymbol) -> bool {
    !r#type.type_parameters().is_empty() || r#type.instantiated_from().is_some()
}

// What a body may do with a struct beside what is plain of everything: make one, copy one, name a field one is in
fn on_structs(ip: &BytecodeInstruction) -> bool {
    match (ip.op, &ip.symbol) {
        (Op::New | Op::StructStore, Some(Symbol::Type(r#type))) => r#type.aggregate_kind() == AggregateKind::Struct && !is_generic(r#type),
        (Op::FieldAddr, _) => true,
        _ => false,
    }
}

// What a body does with its struct locals
struct StructLocals<'a> {
    slot_of_register: &'a HashMap<i32, i32>,
    structs: HashSet<i32>,

    // The locals that are a parameter's copy; the ones written after, or not filled whole before anything else
    copies: HashSet<i32>,
    written: HashSet<i32>,
    unfilled: HashSet<i32>,
    seen: HashSet<i32>,

    // The struct each register is in: a local's slot, or one made here
    roots: HashMap<i32, i32>,

    // Whether something in the body could change a struct that is not its own
    changes_others: bool,
}

impl<'a> StructLocals<'a> {
    const MADE: i32 = -1;

    fn of(code: &[BytecodeInstruction], slot_of_register: &'a HashMap<i32, i32>, structs: HashSet<i32>) -> StructLocals<'a> {
        let mut locals = StructLocals {
            slot_of_register,
            structs,
            copies: HashSet::new(),
            written: HashSet::new(),
            unfilled: HashSet::new(),
            seen: HashSet::new(),
            roots: HashMap::new(),
            changes_others: false,
        };
        for ip in code {
            locals.look(ip);
        }

        locals
    }

    fn look(&mut self, ip: &BytecodeInstruction) {
        let filled = if ip.op == Op::StructStore { self.slot_of(&ip.operands[0]) } else { None };
        for operand in ip.operands.iter().skip(filled.is_some() as usize) {
            if let Some(read) = self.slot_of(operand) {
                if self.seen.insert(read) {
                    self.unfilled.insert(read);
                }
            }
        }

        let root = ip.operands.first().and_then(|operand| self.root_of(operand));
        match ip.op {
            Op::StructStore if filled.is_some() => {
                let into = filled.unwrap_or_default();
                if self.seen.insert(into) && ip.operands[1].kind() == OperandKind::Parameter {
                    self.copies.insert(into);
                } else {
                    self.written.insert(into);
                }
            }
            Op::StructStore | Op::FieldStore | Op::FieldAddr => match root {
                Some(slot) => {
                    self.written.insert(slot);
                    if ip.op == Op::FieldAddr {
                        self.roots.insert(ip.result, slot);
                    }
                }
                None => self.changes_others = true,
            },
            Op::ArrayStore if ip.r#type.kind == BytecodeTypeKind::Struct => self.changes_others = true,
            Op::New => {
                self.roots.insert(ip.result, Self::MADE);
            }
            Op::Load | Op::FieldLoad if ip.r#type.kind == BytecodeTypeKind::Struct && !ip.result_is_slot => {
                if let Some(inside) = root {
                    self.roots.insert(ip.result, inside);
                }
            }
            Op::Ret => self.written.extend(root),
            Op::Call | Op::CallVirt | Op::CallIface | Op::CallDelegate if !Inline::is_native_math(ip) => self.changes_others = true,
            _ => {}
        }
    }

    // The struct local an operand names, by its slot
    fn slot_of(&self, operand: &BytecodeOperand) -> Option<i32> {
        let slot = match operand.kind() {
            OperandKind::Slot => operand.index(),
            OperandKind::Register => *self.slot_of_register.get(&operand.index())?,
            _ => return None,
        };
        self.structs.contains(&slot).then_some(slot)
    }

    fn root_of(&self, operand: &BytecodeOperand) -> Option<i32> {
        self.slot_of(operand).or_else(|| {
            if operand.kind() == OperandKind::Register { self.roots.get(&operand.index()).copied() } else { None }
        })
    }

    // Whether a local is a parameter's copy that the argument can stand for
    fn is_argument(&self, slot: i32) -> bool {
        !self.changes_others && self.copies.contains(&slot) && !self.written.contains(&slot) && !self.unfilled.contains(&slot)
    }

    // Whether a local is given a whole struct before anything reads it or writes a part of it
    fn is_filled_first(&self, slot: i32) -> bool {
        !self.unfilled.contains(&slot)
    }
}

impl Inline {
    /// Copies every small enough callee into its callers; how many calls were replaced.
    pub fn run(module: &BytecodeModule) -> i32 {
        let mut by_symbol: HashMap<MethodSymbol, FunctionRef> = HashMap::new();
        for function in &module.functions {
            if let Some(symbol) = function.borrow().symbol() {
                by_symbol.entry(symbol.clone()).or_insert_with(|| function.clone());
            }
        }

        let mut plans: HashMap<FunctionRef, Option<Rc<Plan>>> = HashMap::new();
        let mut specialized = FunctionSpecialization::new();
        let mut inlined = 0;
        for caller in &module.functions {
            let mut changed = false;
            let mut locals: Vec<BytecodeInstruction> = Vec::new();
            let blocks = caller.borrow().blocks.clone();
            for block in blocks {
                let mut i = 0;
                while i < block.borrow().instructions.len() {
                    let callee = {
                        let current = block.borrow();
                        let call = &current.instructions[i];
                        match (&call.op, &call.symbol) {
                            (Op::Call, Some(Symbol::Method(method))) => by_symbol.get(method).cloned(),
                            _ => None,
                        }
                    };

                    let Some(callee) = callee.filter(|callee| callee != caller) else {
                        i += 1;
                        continue;
                    };

                    let plan = plans
                        .entry(callee.clone())
                        .or_insert_with(|| Self::plan_for(&callee.borrow()).map(Rc::new))
                        .clone();

                    let call = block.borrow().instructions[i].clone();
                    if call.operands.len() != callee.borrow().parameter_types.len() {
                        i += 1;
                        continue;
                    }
                    let plan = plan.or_else(|| specialized.try_plan(&callee, &call));
                    let body = plan.and_then(|plan| Self::expand(&plan, &call, caller, &mut locals));

                    let Some(body) = body else {
                        i += 1;
                        continue;
                    };

                    let count = body.len();
                    block.borrow_mut().instructions.splice(i..i + 1, body);
                    i += count;
                    inlined += 1;
                    changed = true;
                }
            }

            if changed {
                {
                    let function = caller.borrow();
                    let entry = &mut function.blocks[0].borrow_mut().instructions;
                    let at = entry.iter().take_while(|ip| ip.op == Op::Alloca).count();
                    entry.splice(at..at, locals);
                    function.invalidate_slot_limit();
                }

                Optimise::run(&mut caller.borrow_mut());

                // Plans are made from the callee's instructions. Optimising this body may replace
                // producers and rewrite their users, so a plan made before those edits is stale.
                plans.remove(caller);
                specialized.invalidate(caller);
            }
        }

        inlined
    }

    pub(super) fn plan_for(callee: &BytecodeFunction) -> Option<Plan> {
        if callee.blocks.len() != 1 {
            return None;
        }

        let entry = callee.blocks[0].borrow();
        let code = &entry.instructions;
        if code.is_empty()
            || code.len() > MOST_STRUCT_INSTRUCTIONS
            || code[code.len() - 1].op != Op::Ret
            || (code.len() > MOST_INSTRUCTIONS && !code.iter().any(|ip| ip.r#type.kind == BytecodeTypeKind::Struct))
        {
            return None;
        }

        // Locals: each must be a by-value parameter's copy, stored once, never written again, or hold a struct
        let mut slot_of_register: HashMap<i32, i32> = HashMap::new();
        let mut structs: BTreeMap<i32, BytecodeInstruction> = BTreeMap::new();
        let mut slots = 0;
        let mut at = 0;
        while at < code.len() && code[at].op == Op::Alloca {
            let alloca = &code[at];
            if !alloca.has_result() {
                return None;
            }

            if alloca.r#type.kind == BytecodeTypeKind::Struct {
                if alloca.r#type.aggregate.as_ref().is_none_or(is_generic) {
                    return None;
                }

                structs.insert(slots, alloca.clone());
            } else if alloca.int_constant > 1 {
                return None;
            }

            slot_of_register.insert(alloca.result, slots);
            slots += alloca.int_constant.max(1) as i32;
            at += 1;
        }

        let locals = StructLocals::of(&code[at..], &slot_of_register, structs.keys().copied().collect());

        let mut parameter_slots: HashMap<i32, i32> = HashMap::new();
        let mut parameter_registers: HashMap<i32, i32> = HashMap::new();

        // A local of its own, written once before it is read (`const t = …;`): a register in the caller
        let mut once_slots: HashSet<i32> = HashSet::new();
        let mut body: Vec<BytecodeInstruction> = Vec::new();
        while at < code.len() - 1 {
            let ip = &code[at];
            at += 1;
            if ip.op == Op::Store
                && ip.operands.len() == 2
                && ip.operands[0].kind() == OperandKind::Parameter
                && ip.operands[1].kind() == OperandKind::Register
            {
                if let Some(&slot) = slot_of_register.get(&ip.operands[1].index()) {
                    if let std::collections::hash_map::Entry::Vacant(e) = parameter_slots.entry(slot) {
                        e.insert(ip.operands[0].index());
                        parameter_registers.insert(ip.operands[1].index(), ip.operands[0].index());
                        continue;
                    }
                }
            }

            // A struct parameter's copy that only stands for it
            if ip.op == Op::StructStore {
                if let Some(copied) = locals.slot_of(&ip.operands[0]).filter(|&slot| locals.is_argument(slot)) {
                    parameter_slots.insert(copied, ip.operands[1].index());
                    if let Some(local) = structs.remove(&copied) {
                        parameter_registers.insert(local.result, ip.operands[1].index());
                    }
                    continue;
                }
            }

            if !(plain(ip.op) || Self::is_native_math(ip) || on_structs(ip)) || ip.unwind.is_some() {
                return None;
            }

            // A load only of a parameter's local; nothing else may name a local by its register
            for operand in &ip.operands {
                if operand.kind() == OperandKind::Register
                    && slot_of_register.get(&operand.index()).is_some_and(|named| !structs.contains_key(named))
                    && !(ip.op == Op::Load && parameter_registers.contains_key(&operand.index()))
                {
                    return None;
                }

                if operand.kind() == OperandKind::Slot
                    && !structs.contains_key(&operand.index())
                    && !parameter_slots.contains_key(&operand.index())
                    && !once_slots.contains(&operand.index())
                {
                    return None;
                }
            }

            if ip.has_result() && ip.result_is_slot {
                // Only a local of its own, the first time it is written, by an instruction of its own
                // width: a register holds an int as an int and a float as a float, as the local would
                if parameter_slots.contains_key(&ip.result) || !once_slots.insert(ip.result) || !Self::same_width(ip) {
                    return None;
                }
            }

            if ip.op == Op::Load && (ip.operands.len() != 1 || ip.operands[0].kind() != OperandKind::Register) {
                return None;
            }

            body.push(ip.clone());
        }

        // Value forwarding can leave an alloca with no reads or writes. It reserves no value the
        // inline body needs, and must not stop an otherwise-small helper from being copied.
        let mut used_slots: HashSet<i32> = HashSet::new();
        for ip in code {
            if ip.has_result() && ip.result_is_slot {
                used_slots.insert(ip.result);
            }

            for operand in &ip.operands {
                if operand.kind() == OperandKind::Slot {
                    used_slots.insert(operand.index());
                } else if operand.kind() == OperandKind::Register {
                    if let Some(&slot) = slot_of_register.get(&operand.index()) {
                        used_slots.insert(slot);
                    }
                }
            }
        }

        // Every used local accounted for: a parameter's copy, one written once, or a struct
        if used_slots.iter().any(|used| !parameter_slots.contains_key(used) && !once_slots.contains(used) && !structs.contains_key(used)) {
            return None;
        }

        let ret = &code[code.len() - 1];
        let mut returned = if ret.operands.len() == 1 { Some(ret.operands[0].clone()) } else { None };
        if ret.operands.len() > 1 {
            return None;
        }

        // A final producer can write the call's destination directly. Otherwise copy numeric
        // values at the return itself: assigning earlier would expose a result if later work throws.
        let mut direct_return = false;
        if callee.return_type.kind == BytecodeTypeKind::Struct {
            // A struct made or read in the body: the register it is in is the call's result. One of the locals is read into it
            let given = returned.clone()?;
            if let Some(from) = locals.slot_of(&given).and_then(|from| structs.get(&from)) {
                // (A number no register of the body has: it is mapped, as theirs are)
                let mut read =
                    BytecodeInstruction { op: Op::Load, r#type: callee.return_type.clone(), result: i32::MAX, span: ret.span, ..Default::default() };
                read.operands.push(BytecodeOperand::register(from.result));
                body.push(read);
                returned = Some(BytecodeOperand::register(i32::MAX));
            } else if given.kind() != OperandKind::Register
                || !body.iter().any(|b| b.has_result() && !b.result_is_slot && b.result == given.index())
            {
                return None;
            }

            direct_return = true;
        } else if let Some(value) = &returned {
            direct_return = value.kind() == OperandKind::Register
                && body.last().is_some_and(|last| {
                    last.has_result() && !last.result_is_slot && last.result == value.index() && last.op != Op::Load
                });
            let known = matches!(value.kind(), OperandKind::Parameter | OperandKind::Immediate | OperandKind::ImmediateReal)
                || value.kind() == OperandKind::Slot
                    && (parameter_slots.contains_key(&value.index()) || once_slots.contains(&value.index()))
                || value.kind() == OperandKind::Register
                    && body.iter().any(|b| b.has_result() && !b.result_is_slot && b.result == value.index());
            if !known || !direct_return && !callee.return_type.is_numeric() {
                return None;
            }
        }

        Some(Plan {
            body,
            parameter_slots,
            parameter_registers,
            returned,
            direct_return,
            parameter_types: callee.parameter_types.clone(),
            structs: structs
                .into_iter()
                .filter(|(slot, _)| used_slots.contains(slot))
                .map(|(slot, local)| (slot, local, !locals.is_filled_first(slot)))
                .collect(),
        })
    }

    // The callee's instructions for this call, on the caller's registers; None when they will not fit
    fn expand(
        plan: &Plan,
        call: &BytecodeInstruction,
        caller: &FunctionRef,
        added: &mut Vec<BytecodeInstruction>,
    ) -> Option<Vec<BytecodeInstruction>> {
        // A value handed back with nowhere to land, or a result with no value: leave the call alone
        if call.has_result() && plan.returned.is_none() {
            return None;
        }

        // What a struct's register stands for is read by its number: a result kept in a local has none
        let struct_result = plan.direct_return && plan.returned.is_some() && call.r#type.kind == BytecodeTypeKind::Struct;
        if struct_result && call.result_is_slot {
            return None;
        }

        let mut registers: HashMap<i32, i32> = HashMap::new();
        let mut locals: HashMap<i32, i32> = HashMap::new();
        let mut structs: HashMap<i32, i32> = HashMap::new();
        let mut made: Vec<BytecodeInstruction> = Vec::new();
        let mut arguments: Vec<BytecodeOperand> = call.operands.clone();

        // Calls inside a helper may mutate caller locals through aliases or callbacks. A call
        // normally snapshots all its arguments before entering its body; keep that boundary.
        if plan.body.iter().any(|ip| matches!(ip.op, Op::Call | Op::CallVirt | Op::CallIface | Op::CallDelegate)) {
            for (i, argument) in arguments.iter_mut().enumerate() {
                if argument.kind() != OperandKind::Slot {
                    continue;
                }

                let r#type = plan.parameter_types[i].clone();
                if r#type.kind == BytecodeTypeKind::Struct {
                    continue;
                }
                if !r#type.is_numeric() {
                    return None;
                }

                let mut snapshot = BytecodeInstruction {
                    op: Op::Conv,
                    r#type: r#type.clone(),
                    second_type: r#type,
                    result: caller.borrow_mut().next_register(),
                    span: call.span,
                    ..Default::default()
                };
                snapshot.operands.push(argument.clone());
                *argument = BytecodeOperand::register(snapshot.result);
                made.push(snapshot);
            }
        }

        // A struct's local is one of the caller's, zero each time as a call's is (unless the body fills it first)
        for (slot, local, is_zeroed) in &plan.structs {
            let mut function = caller.borrow_mut();
            let alloca = BytecodeInstruction {
                op: Op::Alloca,
                r#type: local.r#type.clone(),
                second_type: local.second_type.clone(),
                declared_type: local.declared_type.clone(),
                symbol: local.symbol.clone(),
                int_constant: local.int_constant,
                result: function.next_register(),
                span: call.span,
                ..Default::default()
            };
            structs.insert(*slot, function.slot_limit() + added.iter().map(|one| one.int_constant.max(1) as i32).sum::<i32>());
            registers.insert(local.result, alloca.result);
            let into = alloca.result;
            added.push(alloca);
            if !is_zeroed {
                continue;
            }

            let Some(definition) = local.r#type.aggregate.clone() else { continue };
            let zero = BytecodeInstruction {
                op: Op::New,
                r#type: local.r#type.clone(),
                symbol: Some(Symbol::Type(definition.clone())),
                result: function.next_register(),
                span: call.span,
                unwind: call.unwind.clone(),
                ..Default::default()
            };
            let mut fill = BytecodeInstruction {
                op: Op::StructStore,
                r#type: local.r#type.clone(),
                int_constant: Layout::of(&definition).size as i64,
                symbol: Some(Symbol::Type(definition)),
                span: call.span,
                unwind: call.unwind.clone(),
                ..Default::default()
            };
            fill.operands.push(BytecodeOperand::register(into));
            fill.operands.push(BytecodeOperand::register(zero.result));
            made.push(zero);
            made.push(fill);
        }

        for ip in &plan.body {
            // A read of a parameter's local is the argument itself: nothing to copy
            if ip.op == Op::Load {
                if let Some(&parameter) = plan.parameter_registers.get(&ip.operands[0].index()) {
                    // Stands for the argument wherever its result is read
                    registers.insert(ip.result, -1 - parameter);
                    continue;
                }
            }

            let mut copy = BytecodeInstruction {
                op: ip.op,
                r#type: ip.r#type.clone(),
                second_type: ip.second_type.clone(),
                declared_type: ip.declared_type.clone(),
                symbol: ip.symbol.clone(),
                int_constant: ip.int_constant,
                float_constant: ip.float_constant,
                text_constant: ip.text_constant.clone(),
                span: call.span,
                unwind: call.unwind.clone(),
                dispatches: ip.dispatches,
                ..Default::default()
            };

            for operand in &ip.operands {
                let is_slot = operand.kind() == OperandKind::Slot;
                copy.operands.push(match (locals.get(&operand.index()), structs.get(&operand.index())) {
                    (Some(&local), _) if is_slot => BytecodeOperand::register(local),
                    (_, Some(&own)) if is_slot => BytecodeOperand::slot(own, operand.width(), operand.is_float()),
                    _ => Self::map(operand, plan, &arguments, &registers),
                });
            }

            if ip.has_result() && ip.result_is_slot {
                // The local of its own: a fresh register from here on
                let fresh = caller.borrow_mut().next_register();
                locals.insert(ip.result, fresh);
                copy.result = fresh;
            } else if ip.has_result() {
                let returns_here = plan.direct_return && plan.returned.as_ref().is_some_and(|value| value.index() == ip.result);
                if returns_here && call.has_result() {
                    // The returned value goes where the call's result went
                    copy.result = call.result;
                    copy.result_is_slot = call.result_is_slot;
                    copy.result_slot_width = call.result_slot_width;
                    copy.result_slot_is_float = call.result_slot_is_float;
                    if struct_result {
                        registers.insert(ip.result, call.result);
                    }
                } else {
                    let fresh = caller.borrow_mut().next_register();
                    registers.insert(ip.result, fresh);
                    copy.result = fresh;
                }
            }

            made.push(copy);
        }

        if call.has_result() && !plan.direct_return {
            if let Some(returned) = &plan.returned {
                let local = (returned.kind() == OperandKind::Slot).then(|| locals.get(&returned.index())).flatten();
                let mut copy = BytecodeInstruction {
                    op: Op::Conv,
                    r#type: call.r#type.clone(),
                    second_type: call.r#type.clone(),
                    declared_type: call.declared_type.clone(),
                    result: call.result,
                    result_is_slot: call.result_is_slot,
                    result_slot_width: call.result_slot_width,
                    result_slot_is_float: call.result_slot_is_float,
                    span: call.span,
                    ..Default::default()
                };
                copy.operands.push(match local {
                    Some(&local) => BytecodeOperand::register(local),
                    None => Self::map(returned, plan, &arguments, &registers),
                });
                made.push(copy);
            }
        }

        Some(made)
    }

    // Whether what an instruction makes is exactly what its local holds, width and kind
    fn same_width(ip: &BytecodeInstruction) -> bool {
        let width = if ip.result_slot_width == 0 { 8 } else { ip.result_slot_width };
        match ip.r#type.kind {
            BytecodeTypeKind::I32 => width == 4 && !ip.result_slot_is_float,
            BytecodeTypeKind::F32 => width == 4 && ip.result_slot_is_float,
            BytecodeTypeKind::I8 => width == 1 && !ip.result_slot_is_float,
            BytecodeTypeKind::F64 => width == 8 && ip.result_slot_is_float,
            BytecodeTypeKind::I64 | BytecodeTypeKind::Ptr => width == 8 && !ip.result_slot_is_float,
            _ => false,
        }
    }

    // The library's math that runs as one native instruction (Clamp, Lerp, Sin…): a call to one is as
    // plain as an addition
    fn is_native_math(ip: &BytecodeInstruction) -> bool {
        match (&ip.op, &ip.symbol) {
            (Op::Call, Some(Symbol::Method(method))) => ForgeLibrary::is_native_math(method),
            _ => false,
        }
    }

    fn map(
        operand: &BytecodeOperand,
        plan: &Plan,
        arguments: &[BytecodeOperand],
        registers: &HashMap<i32, i32>,
    ) -> BytecodeOperand {
        match operand.kind() {
            OperandKind::Parameter => arguments[operand.index() as usize].clone(),
            OperandKind::Slot if plan.parameter_slots.contains_key(&operand.index()) => {
                arguments[plan.parameter_slots[&operand.index()] as usize].clone()
            }
            OperandKind::Register if registers.contains_key(&operand.index()) => {
                let mapped = registers[&operand.index()];
                if mapped < 0 {
                    arguments[(-1 - mapped) as usize].clone()
                } else {
                    BytecodeOperand::register(mapped)
                }
            }
            _ => operand.clone(),
        }
    }
}

// What a callee is made of, when it can be copied: its instructions, the locals that only hold a
// parameter (by slot and by register, to which parameter), what it returns, whether its last instruction
// can write the call's result itself, its parameters' types and its struct locals
pub(super) struct Plan {
    body: Vec<BytecodeInstruction>,
    parameter_slots: HashMap<i32, i32>,
    parameter_registers: HashMap<i32, i32>,
    returned: Option<BytecodeOperand>,
    direct_return: bool,
    parameter_types: Vec<BytecodeType>,

    // Its struct locals: the slot, the alloca, and whether it has to start as zeros
    structs: Vec<(i32, BytecodeInstruction, bool)>,
}

impl Plan {
    pub(super) fn cost(&self) -> usize {
        self.body.len() + usize::from(!self.direct_return)
    }
}
