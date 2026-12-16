use std::collections::{HashMap, HashSet, VecDeque};
use std::rc::Rc;

use super::bytecode_instruction::{BlockRef, BytecodeFunction, BytecodeInstruction, BytecodeOperand, OperandKind};
use super::bytecode_type::BytecodeType;
use super::numeric_locals::NumericLocals;
use super::op::{Op, Ops};
use crate::semantics::r#type::TypeKind;

type Facts = HashMap<i32, Fact>;

// A merge can lose the characters, retain the length, or prove only that a value is present.
// Length -1 means that the length is unknown.
#[derive(Clone, Default, PartialEq)]
enum Fact {
    #[default]
    Unknown,
    Null,
    NonNull,
    Array(i32),
    Text(i32, Option<Rc<str>>),
}

impl Fact {
    fn join(&self, other: &Fact) -> Fact {
        if self == other { return self.clone(); }
        match (self, other) {
            (Self::Unknown | Self::Null, _) | (_, Self::Unknown | Self::Null) => Self::Unknown,
            (Self::Text(a, _), Self::Text(b, _)) => Self::Text(if a == b { *a } else { -1 }, None),
            (Self::Array(_), Self::Array(_)) => Self::Array(-1),
            _ => Self::NonNull,
        }
    }

    // ASL counts Unicode code points. Bound retained text to keep repeated concatenation cheap.
    const TEXT_LIMIT: i32 = 256;

    fn literal(text: &str) -> Fact {
        let length = text.chars().count() as i32;
        Self::Text(length, (length <= Self::TEXT_LIMIT).then(|| Rc::from(text)))
    }

    fn concat(left: Fact, right: Fact) -> Fact {
        let piece = |fact| match fact {
            Self::Null => (0, Some(Rc::from(""))),
            Self::Text(n, s) => (n, s),
            _ => (-1, None),
        };
        let (a, first) = piece(left);
        let (b, last) = piece(right);
        if a < 0 || b < 0 || a > i32::MAX - b { return Self::NonNull; }
        let text = if a + b <= Self::TEXT_LIMIT {
            first.zip(last).map(|(s, t)| Rc::from(format!("{s}{t}")))
        } else { None };
        Self::Text(a + b, text)
    }
}

/// Folds scalar observations of references without changing allocation or object identity.
pub(crate) struct ReferenceFacts {
    incoming: Vec<Option<Facts>>,
    pending: VecDeque<usize>,
    queued: Vec<bool>,
    budget: i64,
}

impl ReferenceFacts {
    pub fn run(function: &mut BytecodeFunction) -> i32 {
        let count = function.blocks.len();
        let mut needed = false;
        let mut budget = 0;
        for block in &function.blocks {
            let block = block.borrow();
            budget += 64 * block.instructions.len() as i64;
            needed = needed || block.instructions.iter().any(Self::observes_reference);
        }
        if !needed { return 0; }
        let locals = NumericLocals::find_references(function);
        let slots: HashSet<_> = locals.values().copied().collect();
        let local_registers = Self::local_registers(function);
        let mut flow = Self {
            incoming: vec![None; count],
            pending: VecDeque::new(),
            queued: vec![false; count],
            budget,
        };

        // Unwind edges may precede a write. Back edges may widen any optimistic entry fact.
        // A budget exit leaves the whole function unchanged.
        flow.reach(&function.blocks[0], None);
        while let Some(index) = flow.pending.pop_front() {
            flow.queued[index] = false;
            let block = function.blocks[index].borrow();
            let code = &block.instructions;
            let entry = flow.incoming[index].as_ref().unwrap();
            flow.budget -= (code.len() + entry.len()) as i64;
            if flow.budget < 0 { return 0; }
            let mut facts = entry.clone();
            let mut previous = None;
            for (i, ip) in code.iter().enumerate() {
                if let Some(handler) = &ip.unwind { flow.reach(handler, None); }
                let last = previous;
                previous = Self::step(ip, &mut facts, &locals, &slots);
                if !Ops::is_terminator(ip.op) { continue; }
                let adjacent = ip.op == Op::BrIf && i > 0 && ip.operands[0].kind() == OperandKind::Register
                    && !code[i - 1].result_is_slot && ip.operands[0].index() == code[i - 1].result;
                let refinement = if adjacent && last.is_none() {
                    Self::refinement(code, i - 1, &facts, &locals)
                } else { None };
                facts.retain(|&key, _| key < 0 || !local_registers.get(key as usize).is_some_and(|v| *v > 0));
                if facts.capacity() > 4 * facts.len() + 32 { facts.shrink_to_fit(); }
                if let Some(value) = last.filter(|_| adjacent) {
                    flow.reach(&ip.operands[if value == 0 { 2 } else { 1 }].block().unwrap(), Some(&facts));
                    continue;
                }
                if let Some((key, value, equal)) = refinement {
                    // A failed text match imposes no nullness constraint.
                    if value == Fact::Null { facts.insert(key, Fact::NonNull); }
                    flow.reach(&ip.operands[if equal { 2 } else { 1 }].block().unwrap(), Some(&facts));
                    facts.insert(key, value);
                    flow.reach(&ip.operands[if equal { 1 } else { 2 }].block().unwrap(), Some(&facts));
                    continue;
                }
                for input in &ip.operands {
                    if let Some(target) = input.block() { flow.reach(&target, Some(&facts)); }
                }
                for target in &ip.case_targets { flow.reach(target, Some(&facts)); }
            }
        }
        if flow.budget < 0 { return 0; }

        let mut folded = 0;
        for (index, block) in function.blocks.iter().enumerate() {
            let Some(mut facts) = flow.incoming[index].take() else { continue };
            for ip in &mut block.borrow_mut().instructions {
                let Some(result) = Self::step(ip, &mut facts, &locals, &slots) else { continue };
                let boolean = Ops::is_comparison(ip.op) || ip.op == Op::DynamicTruthy;
                ip.op = if boolean { Op::ConstBool } else { Op::ConstInt };
                if boolean { ip.r#type = BytecodeType::Bool; }
                ip.int_constant = i64::from(result);
                ip.second_type = BytecodeType::Void;
                ip.operands.clear();
                ip.symbol = None;
                ip.declared_type = None;
                ip.unwind = None;
                folded += 1;
            }
        }
        folded
    }

    fn reach(&mut self, target: &BlockRef, facts: Option<&Facts>) {
        let index = target.borrow().index as usize;
        self.budget -= 1 + self.incoming[index].as_ref().or(facts).map_or(0, |f| f.len() as i64);
        if self.budget < 0 { return; }
        if let Some(current) = &mut self.incoming[index] {
            let mut changed = false;
            current.retain(|key, before| {
                let after = facts.and_then(|f| f.get(key)).map_or(Fact::Unknown, |v| before.join(v));
                changed |= after != *before;
                *before = after;
                *before != Fact::Unknown
            });
            if !changed { return; }
        } else {
            self.incoming[index] = Some(facts.cloned().unwrap_or_default());
        }
        if !self.queued[index] { self.pending.push_back(index); }
        self.queued[index] = true;
    }

    fn observes_reference(ip: &BytecodeInstruction) -> bool {
        matches!(ip.op, Op::StringLen | Op::StringIndex | Op::ArrayLen | Op::StrEq | Op::StrNe
            | Op::IsInst | Op::DynamicTruthy | Op::DelegateEq | Op::DelegateNe)
            || matches!(ip.op, Op::CmpEq | Op::CmpNe) && ip.r#type.is_managed_pointer()
    }

    // A definition used only in its own block need never be copied along outgoing edges.
    // Mark a use before its definition as cross-block too, since blocks can be out of order.
    pub(super) fn local_registers(function: &BytecodeFunction) -> Vec<i32> {
        if function.blocks.len() == 1 { return Vec::new(); }
        let mut owner = vec![0; function.register_count() as usize];
        for block in &function.blocks {
            let block = block.borrow();
            for ip in &block.instructions {
                for arg in &ip.operands {
                    if arg.kind() != OperandKind::Register { continue; }
                    if let Some(id) = owner.get_mut(arg.index() as usize) {
                        if *id != block.index + 1 { *id = -1; }
                    }
                }
                if ip.has_result() && !ip.result_is_slot {
                    if let Some(id) = owner.get_mut(ip.result as usize) {
                        if *id == 0 { *id = block.index + 1; }
                    }
                }
            }
        }
        owner
    }

    // Registers are nonnegative. The complement of a slot index names the value held there.
    fn read(input: &BytecodeOperand, facts: &Facts) -> Fact {
        match input.kind() {
            OperandKind::Register => facts.get(&input.index()).cloned().unwrap_or_default(),
            OperandKind::Slot => facts.get(&!input.index()).cloned().unwrap_or_default(),
            _ => Fact::Unknown,
        }
    }

    fn refinement(code: &[BytecodeInstruction], mut i: usize, facts: &Facts, locals: &HashMap<i32, i32>) -> Option<(i32, Fact, bool)> {
        let cmp = &code[i];
        let pointer = matches!(cmp.op, Op::CmpEq | Op::CmpNe) && cmp.r#type.is_managed_pointer();
        if !pointer && !matches!(cmp.op, Op::StrEq | Op::StrNe) { return None; }
        let exact = |arg: &BytecodeOperand| {
            if pointer && Self::is_zero(arg) { return Fact::Null; }
            let value = Self::read(arg, facts);
            if value == Fact::Null || !pointer && matches!(value, Fact::Text(_, Some(_))) { value } else { Fact::Unknown }
        };
        let mut input = &cmp.operands[0];
        let mut known = exact(&cmp.operands[1]);
        if known == Fact::Unknown {
            known = exact(input);
            input = &cmp.operands[1];
        }
        if known == Fact::Unknown || input.kind() != OperandKind::Register { return None; }

        // A load followed only by literal operands still names the value in that slot.
        let mut key = input.index();
        if i > 0 && !code[i - 1].result_is_slot && matches!(code[i - 1].op, Op::ConstString | Op::ConstNull) { i -= 1; }
        if i > 0 {
            let load = &code[i - 1];
            if load.op == Op::Load && !load.result_is_slot && load.result == key && load.operands[0].kind() == OperandKind::Register {
                if let Some(slot) = locals.get(&load.operands[0].index()) { key = !*slot; }
            }
        }
        Some((key, known, matches!(cmp.op, Op::CmpEq | Op::StrEq)))
    }

    fn step(ip: &BytecodeInstruction, facts: &mut Facts, locals: &HashMap<i32, i32>, slots: &HashSet<i32>) -> Option<i32> {
        let (key, value) = if ip.op == Op::Store && ip.operands.len() == 2 && ip.operands[1].kind() == OperandKind::Register {
            (!*locals.get(&ip.operands[1].index())?, Self::read(&ip.operands[0], facts))
        } else if ip.has_result() {
            if !ip.r#type.is_managed_pointer() && !Self::observes_reference(ip) { return None; }
            let left = ip.operands.first().map(|v| Self::read(v, facts)).unwrap_or_default();
            let right = ip.operands.get(1).map(|v| Self::read(v, facts)).unwrap_or_default();
            if !ip.r#type.is_managed_pointer() || Ops::is_comparison(ip.op) { return Self::observe(ip, left, right); }
            if ip.result_is_slot && !slots.contains(&ip.result) { return None; }
            let key = if ip.result_is_slot { !ip.result } else { ip.result };
            let value = match ip.op {
                Op::Load if ip.operands[0].kind() == OperandKind::Register => locals.get(&ip.operands[0].index())
                    .and_then(|slot| facts.get(&!*slot)).cloned().unwrap_or_default(),
                Op::ConstNull => Fact::Null,
                Op::ConstString => Fact::literal(&ip.text_constant),
                Op::StringConcat => Fact::concat(left, right),
                Op::StringToChars => Fact::Array(match left { Fact::Null => 0, Fact::Text(n, _) => n, _ => -1 }),
                Op::ArrayNew => Fact::Array(if ip.operands[0].kind() == OperandKind::Immediate && ip.operands[0].constant() >= 0 {
                    i32::try_from(ip.operands[0].constant()).unwrap_or(-1)
                } else { -1 }),
                Op::New => Fact::NonNull,
                // A conversion from any shares this opcode and preserves null.
                Op::DelegateNew if ip.int_constant == 0 => Fact::NonNull,
                Op::DelegateNew if left == Fact::Null => Fact::Null,
                Op::Box if ip.second_type.is_numeric() => Fact::NonNull,
                Op::Cast if matches!(left, Fact::Null | Fact::Text(..) | Fact::Array(_)) => left,
                Op::AsInst if left == Fact::Null || matches!(left, Fact::Text(..)) && Self::tests_string(ip) => left,
                _ => Fact::Unknown,
            };
            (key, value)
        } else { return None };
        if value == Fact::Unknown { facts.remove(&key); } else { facts.insert(key, value); }
        None
    }

    fn tests_string(ip: &BytecodeInstruction) -> bool {
        ip.symbol.is_none() && ip.declared_type.as_ref().is_some_and(|ty| ty.kind() == TypeKind::String)
    }

    fn is_zero(operand: &BytecodeOperand) -> bool {
        operand.kind() == OperandKind::Immediate && operand.constant() == 0
    }

    fn observe(ip: &BytecodeInstruction, mut left: Fact, mut right: Fact) -> Option<i32> {
        match (ip.op, &left, &right) {
            (Op::ArrayLen, Fact::Array(n), _) | (Op::StringLen, Fact::Text(n, _), _) if *n >= 0 => return Some(*n),
            (Op::StringIndex, Fact::Text(_, Some(text)), _) if ip.operands[1].kind() == OperandKind::Immediate => {
                let index = usize::try_from(ip.operands[1].constant()).ok()?;
                return text.chars().nth(index).map(|c| c as i32);
            }
            (Op::IsInst | Op::DynamicTruthy, Fact::Null, _) => return Some(0),
            (Op::IsInst, Fact::Text(..) | Fact::Array(_), _) if Self::tests_string(ip) => return Some(matches!(left, Fact::Text(..)) as i32),
            (Op::DynamicTruthy, Fact::Array(_), _) => return Some(1),
            (Op::DynamicTruthy, Fact::Text(n, _), _) if *n >= 0 => return Some((*n > 0) as i32),
            (Op::CmpEq | Op::CmpNe, _, _) if ip.r#type.is_managed_pointer() => {
                // Null comparisons can already use an immediate zero after fold_immediates.
                if Self::is_zero(&ip.operands[0]) { left = Fact::Null; }
                if Self::is_zero(&ip.operands[1]) { right = Fact::Null; }
            }
            (Op::StrEq | Op::StrNe, Fact::Text(a, first), Fact::Text(b, last)) => {
                if first.is_some() && last.is_some() { return Some(((first == last) == (ip.op == Op::StrEq)) as i32); }
                if *a >= 0 && *b >= 0 && a != b { return Some((ip.op == Op::StrNe) as i32); }
                return None;
            }
            (Op::StrEq | Op::StrNe | Op::DelegateEq | Op::DelegateNe, _, _) => {}
            _ => return None,
        }
        if left == Fact::Unknown || right == Fact::Unknown || left != Fact::Null && right != Fact::Null { return None; }
        Some(((left == right) == matches!(ip.op, Op::CmpEq | Op::StrEq | Op::DelegateEq)) as i32)
    }
}
