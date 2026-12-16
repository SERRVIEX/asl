use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use super::bytecode_instruction::{BytecodeFunction, BytecodeInstruction, BytecodeModule, BytecodeOperand, FunctionRef, OperandKind};
use super::bytecode_type::{BytecodeType, BytecodeTypeKind};
use super::function_specialization::FunctionSpecialization;
use super::op::Op;
use super::optimise::Optimise;
use crate::forge::forge_library::ForgeLibrary;
use crate::semantics::symbol::{MethodSymbol, Symbol};

/// Copies small functions into the places that call them: a getter, a setter, an operator.
///
/// A call costs a frame — set up, filled, torn down — and a getter does nothing but read one field. So
/// a direct call to a function that is one block of a few plain instructions (fields, statics,
/// arithmetic, compares, conversions, calls — nothing that allocates, branches or catches) becomes
/// those instructions, in the caller, on fresh registers: its parameters are the call's arguments, and
/// what it returns lands where the call's result went.
///
/// A by-value parameter is copied into a local of its own on entry; that local, written once and only
/// read after, is the argument itself. What the instructions do is what they did in the callee: the
/// same field read through a null raises the same fault with the same words, from the caller's try
/// when it has one.
pub struct Inline;

const MOST_INSTRUCTIONS: usize = 20;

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
                    let body = plan.and_then(|plan| Self::expand(&plan, &call, caller));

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
        if code.is_empty() || code.len() > MOST_INSTRUCTIONS || code[code.len() - 1].op != Op::Ret {
            return None;
        }

        // Locals: each must be a by-value parameter's copy, stored once, never written again
        let mut slot_of_register: HashMap<i32, i32> = HashMap::new();
        let mut slots = 0;
        let mut at = 0;
        while at < code.len() && code[at].op == Op::Alloca {
            let alloca = &code[at];
            if alloca.r#type.kind == BytecodeTypeKind::Struct || alloca.int_constant > 1 || !alloca.has_result() {
                return None;
            }

            slot_of_register.insert(alloca.result, slots);
            slots += 1;
            at += 1;
        }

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

            if !(plain(ip.op) || Self::is_native_math(ip)) || ip.unwind.is_some() || ip.r#type.kind == BytecodeTypeKind::Struct {
                return None;
            }

            // A load only of a parameter's local; nothing else may name a local by its register
            for operand in &ip.operands {
                if operand.kind() == OperandKind::Register
                    && slot_of_register.contains_key(&operand.index())
                    && !(ip.op == Op::Load && parameter_registers.contains_key(&operand.index()))
                {
                    return None;
                }

                if operand.kind() == OperandKind::Slot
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

        // Every used local accounted for: a parameter's copy, or one written once
        if parameter_slots.len() + once_slots.len() != used_slots.len() {
            return None;
        }

        let ret = &code[code.len() - 1];
        let returned = if ret.operands.len() == 1 { Some(ret.operands[0].clone()) } else { None };
        if ret.operands.len() > 1 {
            return None;
        }

        // A final producer can write the call's destination directly. Otherwise copy numeric
        // values at the return itself: assigning earlier would expose a result if later work throws.
        let mut direct_return = false;
        if let Some(value) = &returned {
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
        })
    }

    // The callee's instructions for this call, on the caller's registers; None when they will not fit
    fn expand(plan: &Plan, call: &BytecodeInstruction, caller: &FunctionRef) -> Option<Vec<BytecodeInstruction>> {
        // A value handed back with nowhere to land, or a result with no value: leave the call alone
        if call.has_result() && plan.returned.is_none() {
            return None;
        }

        let mut registers: HashMap<i32, i32> = HashMap::new();
        let mut locals: HashMap<i32, i32> = HashMap::new();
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
                let local = (operand.kind() == OperandKind::Slot).then(|| locals.get(&operand.index())).flatten();
                copy.operands.push(match local {
                    Some(&local) => BytecodeOperand::register(local),
                    None => Self::map(operand, plan, &arguments, &registers),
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
// can write the call's result itself, and its parameters' types
pub(super) struct Plan {
    body: Vec<BytecodeInstruction>,
    parameter_slots: HashMap<i32, i32>,
    parameter_registers: HashMap<i32, i32>,
    returned: Option<BytecodeOperand>,
    direct_return: bool,
    parameter_types: Vec<BytecodeType>,
}

impl Plan {
    pub(super) fn cost(&self) -> usize {
        self.body.len() + usize::from(!self.direct_return)
    }
}
