use std::collections::{HashMap, HashSet};

use super::bytecode_instruction::{BytecodeFunction, BytecodeOperand, OperandKind};
use super::bytecode_type::BytecodeType;
use super::common_expressions::{CommonExpressions, Dominance, Location};
use super::numeric_locals::NumericLocals;
use super::op::{Op, Ops};

struct Local {
    r#type: BytecodeType,
    writes: Vec<usize>,
}

/// Moves nontrapping scalar calculations out of natural loops with a plain preheader.
pub(crate) struct LoopInvariants;

impl LoopInvariants {
    /// Moves what can be; how many instructions moved.
    pub fn run(function: &mut BytecodeFunction) -> i32 {
        if function.blocks.len() < 2
            || function.blocks.iter().any(|block| {
                block.borrow().instructions.iter().any(|ip| {
                    ip.unwind.is_some() || matches!(ip.op, Op::Invoke | Op::LandingPad | Op::ThrowTo | Op::Resume)
                })
            })
        {
            return 0;
        }

        let flow = Dominance::new(function);
        let count = function.blocks.len();
        let mut predecessors: Vec<Vec<usize>> = vec![Vec::new(); count];
        {
            let mut note = |from: usize, target: Option<usize>| {
                if let Some(target) = target {
                    if !predecessors[target].contains(&from) {
                        predecessors[target].push(from);
                    }
                }
            };

            for (b, block) in function.blocks.iter().enumerate() {
                for ip in &block.borrow().instructions {
                    for operand in &ip.operands {
                        if let Some(target) = operand.block() {
                            note(b, flow.index_of(&target));
                        }
                    }

                    for target in &ip.case_targets {
                        note(b, flow.index_of(target));
                    }
                }
            }
        }

        // All backedges to a header belong to one loop: hoisting above just one latch is unsound.
        let mut loops: Vec<(usize, HashSet<usize>)> = Vec::new();
        for header in 0..count {
            for &tail in &predecessors[header] {
                if !flow.dominates(header, tail) {
                    continue;
                }

                let at = match loops.iter().position(|(h, _)| *h == header) {
                    Some(at) => at,
                    None => {
                        loops.push((header, HashSet::from([header])));
                        loops.len() - 1
                    }
                };

                let loop_ = &mut loops[at].1;
                let mut pending = vec![tail];
                while let Some(block) = pending.pop() {
                    if !loop_.insert(block) {
                        continue;
                    }

                    pending.extend(predecessors[block].iter().copied());
                }
            }
        }

        if loops.is_empty() {
            return 0;
        }

        let locals = Self::collect_writes(function);
        let mut stable_slots = HashMap::new();

        // Smallest first, and a stable sort: equal sizes keep the order their headers have
        loops.sort_by_key(|(_, blocks)| blocks.len());

        let mut changed = 0;
        for (header, blocks) in &loops {
            let entries: Vec<usize> = predecessors[*header].iter().copied().filter(|b| !blocks.contains(b)).collect();
            if entries.len() != 1 {
                continue;
            }

            let preheader = entries[0];
            {
                let block = function.blocks[preheader].borrow();
                let enters = block
                    .instructions
                    .last()
                    .is_some_and(|last| last.op == Op::Br && last.operands[0].block().is_some_and(|b| b == function.blocks[*header]));
                if !enters {
                    continue;
                }
            }

            let calls = blocks.iter().any(|&b| function.blocks[b].borrow().instructions.iter().any(|ip| Ops::may_call(ip.op)));
            if calls {
                continue;
            }

            // An outer counter can be constant for the inner loop. Its value must already exist
            // on every path to the preheader, even when the inner body never executes.
            stable_slots.clear();
            for (&slot, local) in &locals {
                if !local.writes.iter().any(|b| blocks.contains(b)) && local.writes.iter().any(|&b| flow.dominates(b, preheader)) {
                    stable_slots.insert(slot, &local.r#type);
                }
            }

            let mut definitions: HashMap<i32, Location> = HashMap::new();
            for (b, block) in function.blocks.iter().enumerate() {
                for (i, ip) in block.borrow().instructions.iter().enumerate() {
                    if ip.has_result() && !ip.result_is_slot {
                        definitions.insert(ip.result, Location { block: b, index: i, op: ip.op });
                    }
                }
            }

            let mut moved: HashSet<i32> = HashSet::new();
            let before_branch = {
                let block = function.blocks[preheader].borrow();
                let last = block.instructions.len() - 1;
                Location { block: preheader, index: last, op: block.instructions[last].op }
            };
            let stable = |operand: &BytecodeOperand, moved: &HashSet<i32>| match operand.kind() {
                OperandKind::Immediate | OperandKind::ImmediateReal | OperandKind::Parameter => true,
                OperandKind::Slot => stable_slots
                    .get(&operand.index())
                    .is_some_and(|ty| operand.width() == ty.width() && operand.is_float() == ty.is_float()),
                OperandKind::Register => {
                    moved.contains(&operand.index())
                        || definitions.get(&operand.index()).is_some_and(|definition| {
                            !blocks.contains(&definition.block)
                                && definition.op != Op::Alloca
                                && flow.before(*definition, before_branch)
                        })
                }
                _ => false,
            };

            let mut again = true;
            while again {
                again = false;
                for b in (0..count).filter(|b| blocks.contains(b)) {
                    let mut i = 0;
                    loop {
                        let hoisted = {
                            let mut block = function.blocks[b].borrow_mut();
                            if i >= block.instructions.len() {
                                break;
                            }

                            let ip = &block.instructions[i];
                            if !ip.has_result()
                                || ip.result_is_slot
                                || !CommonExpressions::pure(ip)
                                || !(1..=2).contains(&ip.operands.len())
                                || !ip.operands.iter().all(|o| stable(o, &moved))
                            {
                                i += 1;
                                continue;
                            }

                            block.instructions.remove(i)
                        };

                        moved.insert(hoisted.result);
                        let mut preheader = function.blocks[preheader].borrow_mut();
                        let at = preheader.instructions.len() - 1;
                        preheader.instructions.insert(at, hoisted);
                        changed += 1;
                        again = true;
                    }
                }
            }
        }

        changed
    }

    // Ignore locals with a promoted write. Only ordinary stores are considered when
    // proving a write dominates the preheader of a possibly empty inner loop.
    fn collect_writes(function: &BytecodeFunction) -> HashMap<i32, Local> {
        let slots = NumericLocals::find(function);
        let mut locals = HashMap::new();
        if slots.is_empty() {
            return locals;
        }
        for ip in &function.blocks[0].borrow().instructions {
            if ip.op != Op::Alloca {
                break;
            }
            if let Some(&slot) = slots.get(&ip.result) {
                locals.insert(slot, Local { r#type: ip.r#type.clone(), writes: Vec::new() });
            }
        }

        for (b, block) in function.blocks.iter().enumerate() {
            for ip in &block.borrow().instructions {
                if ip.has_result() && ip.result_is_slot {
                    locals.remove(&ip.result);
                }
                if ip.op == Op::Store && ip.operands.len() == 2 && ip.operands[1].kind() == OperandKind::Register {
                    if let Some(local) = slots.get(&ip.operands[1].index()).and_then(|slot| locals.get_mut(slot)) {
                        local.writes.push(b);
                    }
                }
            }
        }
        locals
    }
}
