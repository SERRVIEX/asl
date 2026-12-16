use std::collections::{HashMap, HashSet};

use super::bytecode_instruction::{BlockRef, BytecodeFunction, BytecodeInstruction, BytecodeOperand, OperandKind};
use super::common_expressions::CommonExpressions;
use super::numeric_locals::NumericLocals;
use super::op::Op;

/// Eliminates dead scalar computations and stores to unaliased numeric locals.
pub(crate) struct DeadCode;

impl DeadCode {
    pub fn run(function: &mut BytecodeFunction) -> i32 {
        let count = function.blocks.len();
        if count == 0 {
            return 0;
        }

        // After checking for aliases the alloca register can identify the value of its slot.
        let slots = NumericLocals::find(function);
        let addresses: HashMap<_, _> = slots.iter().map(|(&address, &slot)| (slot, address)).collect();

        let mut before = vec![HashSet::new(); count];
        let mut predecessors = vec![Vec::new(); count];
        let mut pending: Vec<_> = (0..count).collect();
        let mut queued = vec![true; count];
        let mut dead = Vec::with_capacity(count);
        let mut budget = 0i64;
        for (b, block) in function.blocks.iter().enumerate() {
            let block = block.borrow();
            dead.push(vec![false; block.instructions.len()]);
            budget += 64 * block.instructions.len() as i64;
            for ip in &block.instructions {
                for input in &ip.operands {
                    if let Some(target) = input.block() {
                        predecessors[target.borrow().index as usize].push(b);
                    }
                }
                for target in ip.case_targets.iter().chain(&ip.unwind) {
                    predecessors[target.borrow().index as usize].push(b);
                }
            }
        }

        // Propagate only the inputs of surviving instructions, including across back edges.
        let mut live = HashSet::new();
        while let Some(b) = pending.pop() {
            queued[b] = false;
            live.clear();
            let include = |target: &BlockRef, live: &mut HashSet<i32>, budget: &mut i64| {
                let needed = &before[target.borrow().index as usize];
                *budget -= needed.len() as i64;
                live.extend(needed);
            };
            for (i, ip) in function.blocks[b].borrow().instructions.iter().enumerate().rev() {
                // Bound analysis of dense control flow. No edits have been made yet.
                budget -= 1;
                if budget < 0 {
                    return 0;
                }
                dead[b][i] = Self::discard(ip, &mut live, &slots, &addresses);
                if dead[b][i] {
                    continue;
                }

                for input in &ip.operands {
                    match input.kind() {
                        OperandKind::Register => {
                            // A store defines its destination without reading it.
                            if ip.op != Op::Store || !slots.contains_key(&input.index()) {
                                live.insert(input.index());
                            }
                        }
                        OperandKind::Slot => {
                            if let Some(&address) = addresses.get(&input.index()) {
                                live.insert(address);
                            }
                        }
                        OperandKind::Block => include(&input.block().unwrap(), &mut live, &mut budget),
                        _ => {}
                    }
                }
                // On a fault the handler still sees the value from before this write.
                for target in ip.case_targets.iter().chain(&ip.unwind) {
                    include(target, &mut live, &mut budget);
                }
            }

            // Live-in sets grow monotonically. A changed one can only affect its predecessors.
            if before[b].len() == live.len() {
                continue;
            }
            std::mem::swap(&mut before[b], &mut live);
            for &source in &predecessors[b] {
                if !queued[source] {
                    pending.push(source);
                    queued[source] = true;
                }
            }
        }

        let mut changed = 0;
        for (block, mask) in function.blocks.iter().zip(dead) {
            let mut block = block.borrow_mut();
            let mut removed = mask.into_iter();
            let old = block.instructions.len();
            block.instructions.retain(|_| !removed.next().unwrap());
            changed += (old - block.instructions.len()) as i32;
        }
        changed + Self::remove_empty_slots(function, &slots)
    }

    // Drop empty declarations after removing stores. Remap direct slots but retain
    // all register numbers. Leave multiword layouts intact.
    fn remove_empty_slots(function: &BytecodeFunction, slots: &HashMap<i32, i32>) -> i32 {
        if slots.is_empty() { return 0; }
        let mut count = 0;
        for ip in &function.blocks[0].borrow().instructions {
            if ip.op != Op::Alloca { break; }
            if ip.int_constant > 1 { return 0; }
            count += 1;
        }
        let mut map = vec![0i32; count];
        for &slot in slots.values() { map[slot as usize] = -1; }
        for block in &function.blocks {
            for ip in &block.borrow().instructions {
                if ip.has_result() && ip.result_is_slot { map[ip.result as usize] = 0; }
                for input in &ip.operands {
                    if input.kind() == OperandKind::Slot {
                        map[input.index() as usize] = 0;
                    } else if input.kind() == OperandKind::Register {
                        if let Some(&slot) = slots.get(&input.index()) { map[slot as usize] = 0; }
                    }
                }
            }
        }
        let mut kept = 0;
        for slot in &mut map {
            if *slot >= 0 { *slot = kept; kept += 1; }
        }
        if kept as usize == count { return 0; }
        let mut at = 0;
        function.blocks[0].borrow_mut().instructions.retain(|_| {
            let keep = at >= count || map[at] >= 0;
            at += 1;
            keep
        });
        for block in &function.blocks {
            for ip in &mut block.borrow_mut().instructions {
                if ip.has_result() && ip.result_is_slot { ip.result = map[ip.result as usize]; }
                for input in &mut ip.operands {
                    if input.kind() == OperandKind::Slot {
                        *input = BytecodeOperand::slot(map[input.index() as usize], input.width(), input.is_float());
                    }
                }
            }
        }
        function.invalidate_slot_limit();
        count as i32 - kept
    }

    // Kill the definition even when the instruction must run. Unused calls, checked
    // loads and divisions can still fault, so restrict removal to known-safe operations.
    fn discard(ip: &BytecodeInstruction, live: &mut HashSet<i32>, slots: &HashMap<i32, i32>, addresses: &HashMap<i32, i32>) -> bool {
        if ip.op == Op::Store && ip.operands.len() == 2 {
            let to = &ip.operands[1];
            if to.kind() == OperandKind::Register && slots.contains_key(&to.index()) {
                return !live.remove(&to.index()) && ip.unwind.is_none();
            }
        }
        if !ip.has_result() {
            return false;
        }
        let result = if ip.result_is_slot {
            let Some(&address) = addresses.get(&ip.result) else { return false };
            address
        } else {
            ip.result
        };
        if live.remove(&result) || ip.unwind.is_some() {
            return false;
        }
        matches!(ip.op, Op::ConstInt | Op::ConstFloat | Op::ConstBool | Op::ConstNull)
            || CommonExpressions::pure(ip)
            || matches!(ip.op, Op::Div | Op::Rem) && ip.r#type.is_integer() && ip.operands.len() == 2
                && ip.operands[1].kind() == OperandKind::Immediate && ip.operands[1].constant() != 0
            || ip.op == Op::Load
                && ip.operands.len() == 1
                && ip.operands[0].kind() == OperandKind::Register
                && slots.contains_key(&ip.operands[0].index())
    }
}
