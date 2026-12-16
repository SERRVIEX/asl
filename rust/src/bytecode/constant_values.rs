use std::collections::{HashMap, HashSet, VecDeque};

use super::bytecode_instruction::{BlockRef, BytecodeFunction, BytecodeInstruction, BytecodeOperand, OperandKind};
use super::bytecode_type::{BytecodeType, BytecodeTypeKind};
use super::numeric_fact::NumericFact as Fact;
use super::numeric_locals::NumericLocals;
use super::op::{Op, Ops};
use super::optimise::Optimise;
use crate::runtime::integer_conversion::IntegerConversion;
use crate::semantics::r#type::TypeKind;

// The ordering of two parameters uses the same interval domain as scalar facts.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Key {
    Value(OperandKind, i32),
    Order(i32, i32),
}

impl Key {
    fn order(a: &BytecodeOperand, b: &BytecodeOperand, op: Op) -> (Self, Op) {
        if a.index() <= b.index() { (Self::Order(a.index(), b.index()), op) }
        else { (Self::Order(b.index(), a.index()), Fact::reverse(op)) }
    }
}
type Facts = HashMap<Key, Fact>;

/// Tracks exact constants and bounded integers along executable edges.
pub(crate) struct ConstantValues {
    // Registers describe definitions. Edge facts narrow registers and parameters
    // locally and hold the current contents of unaliased numeric slots.
    locals: HashMap<i32, i32>,
    slots: HashSet<i32>,
    registers: HashMap<i32, Fact>,
    incoming: Vec<Option<Facts>>,
    pending: VecDeque<usize>,
    queued: Vec<bool>,
    changes: Vec<usize>,
    source: usize,
    budget: i64,
}

impl ConstantValues {
    pub fn run(function: &mut BytecodeFunction) -> i32 {
        let count = function.blocks.len();
        if count == 0 { return 0; }
        let locals = NumericLocals::find(function);
        let mut analysis = Self {
            slots: locals.values().copied().collect(),
            locals,
            registers: HashMap::new(),
            incoming: vec![None; count],
            pending: VecDeque::new(),
            queued: vec![false; count],
            changes: vec![0; count],
            source: 0,
            budget: function.blocks.iter().map(|b| 96 * b.borrow().instructions.len() as i64).sum(),
        };
        analysis.solve(function);
        // No bytecode edits have been made if a dense graph exhausts the work limit.
        let changed = if analysis.budget < 0 { 0 } else { analysis.rewrite(function) };
        changed + Optimise::fold_immediates(function)
    }

    fn schedule(&mut self, index: usize) {
        if !self.queued[index] {
            self.queued[index] = true;
            self.pending.push_back(index);
        }
    }

    fn same(left: &BytecodeOperand, right: &BytecodeOperand) -> bool {
        left.kind() == right.kind() && left.constant() == right.constant()
    }

    fn reach(&mut self, target: &BlockRef, facts: Option<&Facts>) {
        let index = target.borrow().index as usize;
        self.budget -= 1 + self.incoming[index].as_ref().or(facts).map_or(0, |f| f.len() as i64);
        if self.budget < 0 { return; }
        if let Some(current) = &mut self.incoming[index] {
            // Widen only on possible back edges. Forward edges preserve fresh guard bounds.
            let widen = index <= self.source && self.changes[index] >= 4;
            let mut changed = false;
            current.retain(|key, old| {
                let other = facts.and_then(|f| f.get(key)).cloned().unwrap_or_default();
                let joined = old.join(&other, widen);
                changed |= joined != *old;
                *old = joined;
                *old != Fact::Unknown
            });
            if !changed { return; }
            self.changes[index] += 1;
        } else {
            self.incoming[index] = Some(facts.cloned().unwrap_or_default());
        }
        self.schedule(index);
    }

    fn solve(&mut self, function: &BytecodeFunction) {
        let mut users = None;
        self.reach(&function.blocks[0], None);
        while let Some(index) = self.pending.pop_front() {
            self.source = index;
            self.queued[index] = false;
            let code = &function.blocks[index].borrow().instructions;
            self.budget -= (code.len() + self.incoming[index].as_ref().unwrap().len()) as i64;
            if self.budget < 0 { return; }
            let mut facts = self.incoming[index].clone().unwrap();
            for (at, ip) in code.iter().enumerate() {
                if let Some(handler) = &ip.unwind {
                    // An exception can precede the interrupted instruction's write.
                    self.reach(handler, None);
                }
                if ip.has_result() && !ip.result_is_slot {
                    facts.remove(&Key::Value(OperandKind::Register, ip.result));
                    let mut value = self.result(ip, &facts);
                    if let Some(old) = self.registers.get(&ip.result) {
                        value = old.join(&value, false);
                        if *old != value {
                            // A widening definition may affect a distant consumer even
                            // when none of the intervening edge facts changed.
                            let readers = users.get_or_insert_with(|| Self::register_users(function));
                            if let Some(blocks) = readers.get(&ip.result) {
                                for &user in blocks {
                                    if user != index && self.incoming[user].is_some() { self.schedule(user); }
                                }
                            }
                        }
                    }
                    if value == Fact::Unknown { self.registers.remove(&ip.result); }
                    else { self.registers.insert(ip.result, value); }
                }
                self.write(ip, &mut facts);
                if Ops::is_terminator(ip.op) { self.successors(code, at, &facts); }
            }
        }
    }

    fn value(&self, input: &BytecodeOperand, facts: &Facts) -> Fact {
        if matches!(input.kind(), OperandKind::Immediate | OperandKind::ImmediateReal) { return Fact::of(input); }
        if let Some(fact) = facts.get(&Key::Value(input.kind(), input.index())) { return fact.clone(); }
        if input.kind() == OperandKind::Register { return self.registers.get(&input.index()).cloned().unwrap_or_default(); }
        Fact::Unknown
    }

    fn ordering(op: Op, ip: &BytecodeInstruction, facts: &Facts) -> Fact {
        if ip.operands[0].kind() != OperandKind::Parameter || ip.operands[1].kind() != OperandKind::Parameter {
            return Fact::Unknown;
        }
        let (key, op) = Key::order(&ip.operands[0], &ip.operands[1], op);
        facts.get(&key).map_or(Fact::Unknown, |order| Fact::compare(op, order, &Fact::integer(0)))
    }

    fn result(&self, ip: &BytecodeInstruction, facts: &Facts) -> Fact {
        match ip.op {
            Op::ConstInt | Op::ConstBool => return Fact::integer(ip.int_constant),
            Op::ConstFloat => return Fact::of(&Self::real(ip.float_constant, &ip.r#type)),
            Op::Load if ip.operands.len() == 1 && ip.operands[0].kind() == OperandKind::Register => {
                let Some(&slot) = self.locals.get(&ip.operands[0].index()) else { return Fact::Unknown };
                return facts.get(&Key::Value(OperandKind::Slot, slot)).cloned().unwrap_or_default();
            }
            _ => {}
        }
        if !ip.r#type.is_numeric() || !(1..=2).contains(&ip.operands.len()) { return Fact::Unknown; }
        let left = self.value(&ip.operands[0], facts);
        let right = ip.operands.get(1).map(|arg| self.value(arg, facts)).unwrap_or_default();
        if let Some(a) = left.constant() {
            if let Some(answer) = Self::evaluate(ip, &a, &right.constant().unwrap_or_default()) {
                return Fact::of(&answer);
            }
        }
        if ip.r#type.is_integer() && Ops::is_comparison(ip.op) && ip.operands.len() == 2 {
            let proof = Self::ordering(ip.op, ip, facts);
            if proof.exact() { return proof; }
        }
        Fact::calculate(ip, left, right)
    }

    fn write(&self, ip: &BytecodeInstruction, facts: &mut Facts) {
        let (slot, value) = if ip.has_result() && ip.result_is_slot && self.slots.contains(&ip.result) {
            (ip.result, self.result(ip, facts))
        } else if ip.op == Op::Store && ip.operands.len() == 2 && ip.operands[1].kind() == OperandKind::Register {
            let Some(&slot) = self.locals.get(&ip.operands[1].index()) else { return };
            let value = self.value(&ip.operands[0], facts);
            let fits = if value.is_integer() { value.fits(&ip.r#type) }
                else { value.constant().is_some_and(|v| Self::fits(&v, &ip.r#type)) };
            (slot, if fits { value } else { Fact::Unknown })
        } else {
            return;
        };
        let key = Key::Value(OperandKind::Slot, slot);
        if value == Fact::Unknown { facts.remove(&key); } else { facts.insert(key, value); }
    }

    pub(super) fn comparison(branch: Op) -> Option<Op> {
        Some(match branch {
            Op::BrEq | Op::BrEqReal => Op::CmpEq,
            Op::BrNe | Op::BrNeReal => Op::CmpNe,
            Op::BrLt | Op::BrLtReal => Op::CmpLt,
            Op::BrLe | Op::BrLeReal => Op::CmpLe,
            Op::BrGt | Op::BrGtReal => Op::CmpGt,
            Op::BrGe | Op::BrGeReal => Op::CmpGe,
            _ => return None,
        })
    }

    fn destination(&self, branch: &BytecodeInstruction, facts: &Facts) -> Option<BlockRef> {
        if branch.operands.len() < 2 { return None; }
        let left = self.value(&branch.operands[0], facts);
        if branch.op == Op::BrIf && left.is_integer() && !left.contains(0) { return branch.operands[1].block(); }
        if matches!(branch.op, Op::BrIf | Op::Switch) { return Self::select(branch, &left.constant()?); }
        if branch.operands.len() != 4 { return None; }
        let compare = Self::comparison(branch.op)?;
        let right = self.value(&branch.operands[1], facts);
        if let (Some(a), Some(b)) = (left.constant(), right.constant()) {
            let test = BytecodeInstruction { op: compare, r#type: branch.r#type.clone(), ..Default::default() };
            if let Some(result) = Self::evaluate(&test, &a, &b) {
                return branch.operands[if result.constant() != 0 { 2 } else { 3 }].block();
            }
        }
        if !branch.r#type.is_integer() { return None; }
        let mut proof = Self::ordering(compare, branch, facts);
        if !proof.exact() { proof = Fact::compare(compare, &left, &right); }
        if !proof.exact() { return None; }
        branch.operands[if proof.min() != 0 { 2 } else { 3 }].block()
    }

    // A load is a snapshot. Only update its source if there cannot have been a
    // write between the load and the comparison.
    fn refine(&self, facts: &mut Facts, input: &BytecodeOperand, value: Fact, code: &[BytecodeInstruction], at: usize) {
        if value == Fact::Unknown || !matches!(input.kind(), OperandKind::Register | OperandKind::Parameter | OperandKind::Slot) { return; }
        if input.kind() == OperandKind::Slot && !self.slots.contains(&input.index()) { return; }
        facts.insert(Key::Value(input.kind(), input.index()), value.clone());
        if input.kind() != OperandKind::Register { return; }
        for load in code[..at].iter().rev().take(2) {
            if load.op != Op::Load || load.result_is_slot { break; }
            if load.result == input.index() && load.operands.len() == 1 && load.operands[0].kind() == OperandKind::Register {
                if let Some(&slot) = self.locals.get(&load.operands[0].index()) {
                    facts.insert(Key::Value(OperandKind::Slot, slot), value);
                    break;
                }
            }
        }
    }

    fn successors(&mut self, code: &[BytecodeInstruction], at: usize, facts: &Facts) {
        let ip = &code[at];
        if let Some(taken) = self.destination(ip, facts) {
            self.reach(&taken, Some(facts));
            return;
        }
        if ip.op == Op::Switch && ip.r#type.is_integer() {
            let input = &ip.operands[0];
            let range = self.value(input, facts);
            if let Some(remaining) = range.without(&ip.case_values) {
                let mut fallback = facts.clone();
                self.refine(&mut fallback, input, remaining, code, at);
                self.reach(&ip.operands[1].block().unwrap(), Some(&fallback));
            }
            for (&value, target) in ip.case_values.iter().zip(&ip.case_targets) {
                if !range.contains(value) { continue; }
                self.budget -= 1 + facts.len() as i64;
                if self.budget < 0 { return; }
                let mut edge = facts.clone();
                self.refine(&mut edge, input, Fact::integer(value), code, at);
                self.reach(target, Some(&edge));
            }
            return;
        }

        let split = ip.op == Op::BrIf;
        let mut test = ip;
        let mut test_at = at;
        let mut saved = None;
        if split && at > 0 && ip.operands[0].kind() == OperandKind::Register {
            // The temporary used for a short-circuit condition holds the tested value.
            let store = &code[at - 1];
            if store.op == Op::Store && store.r#type.kind == BytecodeTypeKind::I1 && store.operands.len() == 2
                && store.operands[0].kind() == OperandKind::Register && store.operands[1].kind() == OperandKind::Register
                && store.operands[0].index() == ip.operands[0].index() {
                saved = self.locals.get(&store.operands[1].index()).copied();
                if saved.is_some() { test_at -= 1; }
            }
            if test_at > 0 {
                let prior = &code[test_at - 1];
                if prior.has_result() && !prior.result_is_slot && prior.result == ip.operands[0].index()
                    && Ops::is_comparison(prior.op) && (saved.is_none() || !prior.operands.iter().any(|o| o.kind() == OperandKind::Slot)) {
                    test = prior;
                    test_at -= 1;
                }
            }
        }
        let comparison = if split { test.op } else { Self::comparison(ip.op).unwrap_or(Op::Unreachable) };
        let integer = test.r#type.is_integer() && matches!(comparison, Op::CmpEq | Op::CmpNe | Op::CmpLt | Op::CmpLe | Op::CmpGt | Op::CmpGe);
        if split || integer {
            let (left, right) = if integer { (self.value(&test.operands[0], facts), self.value(&test.operands[1], facts)) }
                else { (Fact::Unknown, Fact::Unknown) };
            for yes in [true, false] {
                self.budget -= 1 + facts.len() as i64;
                if self.budget < 0 { return; }
                let mut edge = facts.clone();
                if split {
                    let condition = self.value(&ip.operands[0], facts);
                    let assumption = if yes { condition.restrict(Op::CmpNe, &Fact::integer(0)) } else { Fact::integer(0) };
                    self.refine(&mut edge, &ip.operands[0], assumption, code, at);
                }
                if integer {
                    let op = if yes { comparison } else { Fact::inverse(comparison) };
                    self.refine(&mut edge, &test.operands[0], left.restrict(op, &right), code, test_at);
                    self.refine(&mut edge, &test.operands[1], right.restrict(Fact::reverse(op), &left), code, test_at);
                    if test.operands[0].kind() == OperandKind::Parameter && test.operands[1].kind() == OperandKind::Parameter {
                        let (key, op) = Key::order(&test.operands[0], &test.operands[1], op);
                        let order = facts.get(&key).cloned().unwrap_or_default().restrict(op, &Fact::integer(0));
                        edge.insert(key, order);
                    }
                }
                if let Some(slot) = saved {
                    let truth = edge.get(&Key::Value(OperandKind::Register, ip.operands[0].index())).cloned().unwrap_or_default();
                    let key = Key::Value(OperandKind::Slot, slot);
                    if truth.exact() { edge.insert(key, truth); } else { edge.remove(&key); }
                }
                let target = ip.operands[ip.operands.len() - if yes { 2 } else { 1 }].block().unwrap();
                self.reach(&target, Some(&edge));
            }
            return;
        }
        for operand in &ip.operands {
            if let Some(target) = operand.block() { self.reach(&target, Some(facts)); }
        }
        for target in &ip.case_targets { self.reach(target, Some(facts)); }
    }

    fn register_users(function: &BytecodeFunction) -> HashMap<i32, Vec<usize>> {
        let mut users: HashMap<i32, Vec<usize>> = HashMap::new();
        for (index, block) in function.blocks.iter().enumerate() {
            for ip in &block.borrow().instructions {
                for operand in &ip.operands {
                    if operand.kind() == OperandKind::Register {
                        let list = users.entry(operand.index()).or_default();
                        if list.last() != Some(&index) { list.push(index); }
                    }
                }
            }
        }
        users
    }

    pub(super) fn fits(value: &BytecodeOperand, ty: &BytecodeType) -> bool {
        match value.kind() {
            OperandKind::Immediate => ty.is_integer() && (ty.kind != BytecodeTypeKind::I1 || matches!(value.constant(), 0 | 1))
                && Self::same(&Self::integer(value.constant(), ty), value),
            OperandKind::ImmediateReal => ty.is_float() && Self::same(&Self::real(value.real_value(), ty), value),
            _ => false,
        }
    }

    pub(super) fn select(branch: &BytecodeInstruction, value: &BytecodeOperand) -> Option<BlockRef> {
        if value.kind() != OperandKind::Immediate { return None; }
        if branch.op == Op::BrIf { return branch.operands[if value.constant() != 0 { 1 } else { 2 }].block(); }
        if branch.op != Op::Switch { return None; }
        match branch.case_values.iter().position(|&v| v == value.constant()) {
            Some(index) => Some(branch.case_targets[index].clone()),
            None => branch.operands[1].block(),
        }
    }

    pub(super) fn jump(branch: &mut BytecodeInstruction, target: &BlockRef) {
        branch.op = Op::Br;
        branch.r#type = BytecodeType::Void;
        branch.operands.clear();
        branch.operands.push(BytecodeOperand::for_block(target));
        branch.case_values.clear();
        branch.case_targets.clear();
    }

    // Only rewrite after all incoming paths agree. ASLX requires wide integers in registers.
    fn rewrite(&mut self, function: &BytecodeFunction) -> i32 {
        let mut changed = 0;
        for (index, block) in function.blocks.iter().enumerate() {
            let Some(mut facts) = self.incoming[index].take() else { continue };
            for ip in &mut block.borrow_mut().instructions {
                if ip.has_result() && !ip.result_is_slot { facts.remove(&Key::Value(OperandKind::Register, ip.result)); }
                if Ops::is_terminator(ip.op) {
                    if let Some(target) = self.destination(ip, &facts) {
                        Self::jump(ip, &target);
                        changed += 1;
                        continue;
                    }
                }
                if ip.op == Op::Switch && ip.r#type.is_integer() {
                    let range = self.value(&ip.operands[0], &facts);
                    let exhaustive = range.without(&ip.case_values).is_none();
                    let mut kept = 0;
                    for i in 0..ip.case_values.len() {
                        if !range.contains(ip.case_values[i]) { continue; }
                        ip.case_values[kept] = ip.case_values[i];
                        ip.case_targets[kept] = ip.case_targets[i].clone();
                        kept += 1;
                    }
                    // ASLX requires a default. When every possible key has a label,
                    // let the last surviving arm serve as the fallback.
                    if exhaustive && kept != 0 {
                        kept -= 1;
                        ip.operands[1] = BytecodeOperand::for_block(&ip.case_targets[kept]);
                    }
                    let removed = ip.case_values.len() - kept;
                    if removed != 0 {
                        ip.case_values.truncate(kept);
                        ip.case_targets.truncate(kept);
                        if kept == 0 {
                            let target = ip.operands[1].block().unwrap();
                            Self::jump(ip, &target);
                        }
                        changed += removed as i32;
                    }
                }
                if ip.has_result() && !ip.result_is_slot && !matches!(ip.op, Op::ConstInt | Op::ConstBool | Op::ConstFloat) {
                    if let Some(value) = self.registers.get(&ip.result).and_then(|v| v.constant()) {
                        if Ops::is_comparison(ip.op) { ip.r#type = BytecodeType::Bool; }
                        let real = value.kind() == OperandKind::ImmediateReal;
                        ip.op = if real { Op::ConstFloat } else { Op::ConstInt };
                        ip.int_constant = value.constant();
                        ip.float_constant = if real { value.real_value() } else { 0.0 };
                        ip.second_type = BytecodeType::Void;
                        ip.operands.clear();
                        ip.unwind = None;
                        changed += 1;
                        continue;
                    }
                }
                if !facts.is_empty() {
                    for operand in &mut ip.operands {
                        if let Some(value) = facts.get(&Key::Value(operand.kind(), operand.index())).and_then(|v| v.constant()) {
                            if value.kind() == OperandKind::ImmediateReal || i32::try_from(value.constant()).is_ok() {
                                *operand = value;
                                changed += 1;
                            }
                        }
                    }
                }
                self.write(ip, &mut facts);
            }
        }
        changed
    }

    pub(super) fn evaluate(ip: &BytecodeInstruction, left: &BytecodeOperand, right: &BytecodeOperand) -> Option<BytecodeOperand> {
        if !ip.r#type.is_numeric() {
            return None;
        }

        let real = left.kind() == OperandKind::ImmediateReal;
        if ip.op == Op::Conv {
            if !ip.second_type.is_numeric() || real != ip.second_type.is_float() {
                return None;
            }

            // Boolean casts from real values are not an arithmetic conversion emitted by the
            // language. Leave that backend-specific combination untouched.
            if real && ip.r#type.kind == BytecodeTypeKind::I1 {
                return None;
            }

            if ip.r#type.is_float() {
                // int -> float is one conversion; int -> double -> float can double-round.
                let converted = if real {
                    left.real_value()
                } else if ip.r#type.kind == BytecodeTypeKind::F32 {
                    left.constant() as f32 as f64
                } else {
                    left.constant() as f64
                };
                return Some(Self::real(converted, &ip.r#type));
            }

            let mut converted = if real { IntegerConversion::from_real(left.real_value()) } else { left.constant() };
            if real && ip.declared_type.as_ref().is_some_and(|t| t.kind() == TypeKind::Char) {
                converted = converted as u16 as i64;
            } else if !real && ip.r#type.kind == BytecodeTypeKind::I1 {
                converted = if converted != 0 { 1 } else { 0 };
            }

            return Some(Self::integer(converted, &ip.r#type));
        }

        let unary = matches!(ip.op, Op::Neg | Op::NegReal | Op::Not);
        if real != ip.r#type.is_float() || !unary && right.kind() != left.kind() {
            return None;
        }

        if real {
            let (a, b) = (left.real_value(), right.real_value());
            let answer = match ip.op {
                Op::Add | Op::AddReal => a + b,
                Op::Sub | Op::SubReal => a - b,
                Op::Mul | Op::MulReal => a * b,
                Op::Div | Op::DivReal => a / b,
                Op::Rem | Op::RemReal => a % b,
                Op::Neg | Op::NegReal => -a,
                Op::CmpEq | Op::CmpEqReal => return Some(Self::boolean(a == b)),
                Op::CmpNe | Op::CmpNeReal => return Some(Self::boolean(a != b)),
                Op::CmpLt | Op::CmpLtReal => return Some(Self::boolean(a < b)),
                Op::CmpLe | Op::CmpLeReal => return Some(Self::boolean(a <= b)),
                Op::CmpGt | Op::CmpGtReal => return Some(Self::boolean(a > b)),
                Op::CmpGe | Op::CmpGeReal => return Some(Self::boolean(a >= b)),
                _ => return None,
            };
            return Some(Self::real(answer, &ip.r#type));
        }

        let (x, y) = (left.constant(), right.constant());
        let int32 = ip.r#type.kind != BytecodeTypeKind::I64;
        let result = match ip.op {
            Op::Add => x.wrapping_add(y),
            Op::Sub => x.wrapping_sub(y),
            Op::Mul => x.wrapping_mul(y),
            Op::Div if y != 0 => {
                if x == i64::MIN && y == -1 {
                    i64::MIN
                } else {
                    x / y
                }
            }
            Op::Rem if y != 0 => {
                if x == i64::MIN && y == -1 {
                    0
                } else {
                    x % y
                }
            }
            Op::Neg => x.wrapping_neg(),
            Op::Not => {
                if ip.r#type.kind == BytecodeTypeKind::I1 {
                    if x == 0 {
                        1
                    } else {
                        0
                    }
                } else {
                    !x
                }
            }
            Op::And => x & y,
            Op::Or => x | y,
            Op::Xor => x ^ y,
            Op::Shl => {
                if int32 {
                    (x as i32).wrapping_shl(y as i32 as u32) as i64
                } else {
                    x.wrapping_shl(y as i32 as u32)
                }
            }
            Op::Shr => {
                if int32 {
                    (x as i32).wrapping_shr(y as i32 as u32) as i64
                } else {
                    x.wrapping_shr(y as i32 as u32)
                }
            }
            Op::Ushr => {
                if int32 {
                    ((x as i32 as u32).wrapping_shr(y as i32 as u32)) as i32 as i64
                } else {
                    (x as u64).wrapping_shr(y as i32 as u32) as i64
                }
            }
            Op::CmpEq => return Some(Self::boolean(x == y)),
            Op::CmpNe => return Some(Self::boolean(x != y)),
            Op::CmpLt => return Some(Self::boolean(x < y)),
            Op::CmpLe => return Some(Self::boolean(x <= y)),
            Op::CmpGt => return Some(Self::boolean(x > y)),
            Op::CmpGe => return Some(Self::boolean(x >= y)),
            _ => return None,
        };
        Some(Self::integer(result, &ip.r#type))
    }

    fn integer(value: i64, r#type: &BytecodeType) -> BytecodeOperand {
        BytecodeOperand::immediate(match r#type.kind {
            BytecodeTypeKind::I8 => value as u8 as i64,
            BytecodeTypeKind::I32 => value as i32 as i64,
            _ => value,
        })
    }

    fn real(value: f64, r#type: &BytecodeType) -> BytecodeOperand {
        BytecodeOperand::immediate_real(if r#type.kind == BytecodeTypeKind::F32 { value as f32 as f64 } else { value })
    }

    fn boolean(value: bool) -> BytecodeOperand {
        BytecodeOperand::immediate(if value { 1 } else { 0 })
    }
}
