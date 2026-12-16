use std::collections::HashMap;

use super::bytecode_instruction::{BlockRef, BytecodeFunction, BytecodeInstruction, BytecodeOperand, OperandKind};
use super::bytecode_type::BytecodeType;
use super::constant_values::ConstantValues;
use super::numeric_locals::NumericLocals;
use super::op::{Op, Ops};
use super::optimise::Optimise;
use super::reference_facts::ReferenceFacts;

const EXCLUDED: i32 = -1;
const SHARED: i32 = -2;

/// Redirects individual incoming edges around a test whose answer is known on that edge.
pub(crate) struct JumpThreading<'a> {
    parameters: &'a [BytecodeType],
    locals: HashMap<i32, i32>,
    owners: Vec<i32>,
    values: HashMap<(OperandKind, i32), BytecodeOperand>,
    budget: i64,
}

impl JumpThreading<'_> {
    pub fn run(function: &mut BytecodeFunction) -> i32 {
        if function.blocks.len() < 4 { return 0; }

        // Only consider forward joins. A back edge may carry both a changing
        // induction variable and the runtime's cancellation check.
        let mut incoming = vec![0i32; function.blocks.len()];
        let mut budget = 0;
        for block in &function.blocks {
            let block = block.borrow();
            for ip in &block.instructions {
                budget += 4 + ip.operands.len() as i64 + ip.case_targets.len() as i64;
                if let Some(handler) = &ip.unwind { incoming[handler.borrow().index as usize] = EXCLUDED; }
                for arg in &ip.operands {
                    if let Some(target) = arg.block() { Self::note(&mut incoming, block.index, &target); }
                }
                for target in &ip.case_targets { Self::note(&mut incoming, block.index, target); }
            }
        }

        let mut needed = false;
        for (block, count) in function.blocks.iter().zip(&mut incoming) {
            if *count != SHARED { continue; }
            let block = block.borrow();
            if block.instructions.last().is_some_and(|ip| Self::forward_test(ip, block.index)) {
                needed = true;
            } else {
                *count = 0;
            }
        }
        if !needed { return 0; }

        // Record decisions against the original graph. No code is copied, and
        // an unproved edge continues to use the original join.
        let mut analysis = JumpThreading {
            parameters: &function.parameter_types,
            locals: NumericLocals::find(function),
            owners: ReferenceFacts::local_registers(function),
            values: HashMap::new(),
            budget,
        };
        let mut changes = Vec::new();
        for source in &function.blocks {
            let code = &source.borrow().instructions;
            if analysis.budget <= 0 { break; }
            let Some(branch) = code.last() else { continue };
            if branch.unwind.is_some() || !Self::branch(branch.op) { continue; }
            let parent = incoming[source.borrow().index as usize] - 1;
            let prior = (parent >= 0).then(|| function.blocks[parent as usize].borrow());
            for i in 0..branch.operands.len() + branch.case_targets.len() {
                let join = if i < branch.operands.len() {
                    let Some(target) = branch.operands[i].block() else { continue };
                    target
                } else {
                    branch.case_targets[i - branch.operands.len()].clone()
                };
                if incoming[join.borrow().index as usize] != SHARED { continue; }
                if let Some(to) = analysis.destination(prior.as_ref().map(|p| p.instructions.as_slice()), source, i, &join) { changes.push((source.clone(), i, to)); }
                if analysis.budget <= 0 { break; }
            }
        }
        if changes.is_empty() { return 0; }
        let count = changes.len() as i32;
        for (source, index, to) in changes {
            let mut block = source.borrow_mut();
            let branch = block.instructions.last_mut().unwrap();
            if index < branch.operands.len() { branch.operands[index] = BytecodeOperand::for_block(&to); }
            else { branch.case_targets[index - branch.operands.len()] = to; }
        }
        count + Optimise::merge_blocks(function)
    }

    fn note(incoming: &mut [i32], from: i32, to: &BlockRef) {
        let index = to.borrow().index;
        // Positive entries name a unique predecessor, offset by one so zero means unseen.
        let entry = &mut incoming[index as usize];
        if index <= from { *entry = EXCLUDED; }
        else if *entry != EXCLUDED { *entry = if *entry == 0 { from + 1 } else { SHARED }; }
    }

    fn branch(op: Op) -> bool {
        (Op::Br..=Op::Switch).contains(&op) || (Op::BrEqReal..=Op::BrGeReal).contains(&op)
    }

    fn forward_test(branch: &BytecodeInstruction, index: i32) -> bool {
        if !Self::branch(branch.op) || branch.op == Op::Br || branch.unwind.is_some() { return false; }
        for arg in &branch.operands {
            if arg.block().is_some_and(|target| target.borrow().index <= index) { return false; }
        }
        branch.case_targets.iter().all(|target| target.borrow().index > index)
    }

    fn destination(&mut self, prior: Option<&[BytecodeInstruction]>, source: &BlockRef, edge: usize, join: &BlockRef) -> Option<BlockRef> {
        let code = &source.borrow().instructions;
        let block = join.borrow();
        let (test, prefix) = block.instructions.split_last()?;
        // Cap repeated work when many switch labels enter the same large block.
        self.budget -= prior.map_or(0, |p| p.len() as i64) + code.len() as i64
            + block.instructions.len() as i64 + test.case_values.len() as i64;
        if self.budget < 0 { return None; }
        self.values.clear();
        // A nested if can reach the join through either the outer or the inner
        // condition. Retain the outer predicate only on a single-entry path.
        if let Some(prior) = prior {
            if let Some(branch) = prior.last().filter(|ip| matches!(ip.op, Op::BrIf | Op::BrEq | Op::BrNe) && ip.unwind.is_none()) {
                let n = branch.operands.len();
                let edge = if branch.operands[n - 2].block().as_ref() == Some(source) { n - 2 } else { n - 1 };
                self.seed(prior, edge, false);
            }
        }
        self.seed(code, edge, true);

        // Skipping the join must skip only private, fully evaluable definitions.
        // In particular a store, an escaping register or a possible fault stays.
        for ip in prefix {
            if !ip.has_result() || ip.result_is_slot || ip.unwind.is_some()
                || self.owners.get(ip.result as usize) != Some(&(block.index + 1)) { return None; }
            let result = self.evaluate(ip)?;
            self.values.insert((OperandKind::Register, ip.result), result);
        }
        let first = self.read(&test.operands[0])?;
        if matches!(test.op, Op::BrIf | Op::Switch) { return ConstantValues::select(test, first); }
        let compare = BytecodeInstruction {
            op: ConstantValues::comparison(test.op)?, r#type: test.r#type.clone(), ..Default::default()
        };
        let answer = ConstantValues::evaluate(&compare, first, self.read(&test.operands[1])?)?;
        test.operands[if answer.constant() != 0 { 2 } else { 3 }].block()
    }

    // The predecessor still runs. Record its last store to each unaliased
    // numeric slot, including a comparison saved by && or || before branching.
    fn seed(&mut self, source: &[BytecodeInstruction], edge: usize, stores: bool) {
        let (branch, prefix) = source.split_last().unwrap();
        if branch.op == Op::BrIf && branch.operands[0].kind() == OperandKind::Parameter
            && self.parameters.get(branch.operands[0].index() as usize) == Some(&BytecodeType::Bool) {
            let key = &branch.operands[0];
            self.values.insert((key.kind(), key.index()), BytecodeOperand::immediate(i64::from(edge == 1)));
        } else if matches!(branch.op, Op::BrEq | Op::BrNe) {
            self.equality(branch, edge == 2);
        } else if branch.op == Op::Switch && branch.r#type.is_integer() && edge >= branch.operands.len() {
            let key = &branch.operands[0];
            if matches!(key.kind(), OperandKind::Parameter | OperandKind::Register) {
                let value = branch.case_values[edge - branch.operands.len()];
                self.values.insert((key.kind(), key.index()), BytecodeOperand::immediate(value));
            }
        }

        for ip in prefix {
            if ip.has_result() && ip.result_is_slot {
                self.values.remove(&(OperandKind::Slot, ip.result));
            } else if stores && ip.op == Op::Store && ip.operands.len() == 2 && ip.operands[1].kind() == OperandKind::Register {
                let Some(&slot) = self.locals.get(&ip.operands[1].index()) else { continue };
                let key = (OperandKind::Slot, slot);
                if let Some(stored) = self.read(&ip.operands[0]).filter(|v| ConstantValues::fits(v, &ip.r#type)) {
                    self.values.insert(key, stored.clone());
                } else {
                    self.values.remove(&key);
                }
            } else if ip.has_result() && ip.op == Op::ConstInt {
                self.values.insert((OperandKind::Register, ip.result), BytecodeOperand::immediate(ip.int_constant));
            } else if ip.has_result() && branch.op == Op::BrIf && branch.operands[0].kind() == OperandKind::Register
                && branch.operands[0].index() == ip.result && Ops::is_comparison(ip.op) {
                self.values.insert((OperandKind::Register, ip.result), BytecodeOperand::immediate(i64::from(edge == 1)));
                self.equality(ip, edge == 1);
            }
        }
    }

    // Only immutable values survive the intervening instructions. Real equality
    // cannot substitute an exact value because the signs of zero compare equal.
    fn equality(&mut self, test: &BytecodeInstruction, yes: bool) {
        if !test.r#type.is_integer() || !matches!((test.op, yes), (Op::CmpEq | Op::BrEq, true) | (Op::CmpNe | Op::BrNe, false)) {
            return;
        }
        let index = usize::from(test.operands[0].kind() == OperandKind::Immediate);
        let left = &test.operands[index];
        let right = &test.operands[1 - index];
        if matches!(left.kind(), OperandKind::Parameter | OperandKind::Register) && right.kind() == OperandKind::Immediate {
            self.values.insert((left.kind(), left.index()), right.clone());
        }
    }

    fn read<'a>(&'a self, input: &'a BytecodeOperand) -> Option<&'a BytecodeOperand> {
        if matches!(input.kind(), OperandKind::Immediate | OperandKind::ImmediateReal) { Some(input) }
        else { self.values.get(&(input.kind(), input.index())) }
    }

    fn evaluate(&self, ip: &BytecodeInstruction) -> Option<BytecodeOperand> {
        if matches!(ip.op, Op::ConstInt | Op::ConstBool) {
            return Some(BytecodeOperand::immediate(ip.int_constant));
        }
        if ip.op == Op::Load && ip.operands.len() == 1 && ip.operands[0].kind() == OperandKind::Register {
            let &slot = self.locals.get(&ip.operands[0].index())?;
            return self.values.get(&(OperandKind::Slot, slot)).cloned();
        }
        if !(1..=2).contains(&ip.operands.len()) || !ip.r#type.is_numeric() { return None; }
        let first = self.read(&ip.operands[0])?;
        let missing = BytecodeOperand::default();
        let second = if ip.operands.len() == 2 { self.read(&ip.operands[1])? } else { &missing };
        ConstantValues::evaluate(ip, first, second)
    }
}
