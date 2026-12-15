use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};
use std::rc::Rc;

use crate::bytecode::bytecode_instruction::{BlockRef, BytecodeInstruction, FunctionRef, OperandKind};
use crate::bytecode::bytecode_type::BytecodeType;
use crate::bytecode::op::Op;

/// Shares frame words between numeric temporaries with disjoint lifetimes.
///
/// References and addresses retain their own words: an interior address can keep using an object
/// after the last explicit read of its reference, and the collector's root map is per function.
/// Values used outside their defining block also retain their words, including exception edges.
/// The remaining temporaries are dead at every block exit, so all blocks can share the same scratch
/// words without changing the portable bytecode's single-definition register numbers.
pub struct ForgeRegisters;

impl ForgeRegisters {
    /// Each register's word after the registers' start (-1 for one with no word), and how many words they take.
    pub fn allocate(function: &FunctionRef, types: &HashMap<i32, BytecodeType>, words: &mut i32) -> Vec<i32> {
        let (count, blocks) = {
            let read = function.borrow();
            (read.register_count() as usize, read.blocks.clone())
        };
        let codes: Vec<Rc<[BytecodeInstruction]>> = blocks.iter().map(Self::code_of).collect();
        Self::allocate_for(count, &codes, types, words)
    }

    /// Use the same instruction stream as lowering so a delayed read keeps its word until the new use.
    pub(crate) fn allocate_for(count: usize, codes: &[Rc<[BytecodeInstruction]>], types: &HashMap<i32, BytecodeType>, words: &mut i32) -> Vec<i32> {
        let mut definitions = vec![-1i32; count];
        let mut starts = vec![0usize; count];
        let mut ends = vec![0usize; count];
        let mut reusable = vec![false; count];
        let mut locals = vec![false; count];
        let mut read = vec![false; count];

        for (b, code) in codes.iter().enumerate() {
            for (at, ip) in code.iter().enumerate() {
                if !ip.has_result() || ip.result_is_slot {
                    continue;
                }

                let register = ip.result as usize;
                definitions[register] = b as i32;
                locals[register] = ip.op == Op::Alloca;
                starts[register] = at;
                ends[register] = at;
                reusable[register] = types.get(&ip.result).is_some_and(|t| t.is_numeric())
                    && !matches!(ip.op, Op::Alloca | Op::FieldAddr | Op::ArrayAddr | Op::StaticAddr);
            }
        }

        for (b, code) in codes.iter().enumerate() {
            for (at, ip) in code.iter().enumerate() {
                for operand in ip.args().iter() {
                    if operand.kind() != OperandKind::Register {
                        continue;
                    }

                    let register = operand.index() as usize;
                    read[register] = true;
                    if definitions[register] != b as i32 || at < starts[register] {
                        reusable[register] = false;
                    } else {
                        ends[register] = ends[register].max(at);
                    }
                }
            }
        }

        let mut result = vec![-1i32; count];
        let mut reserved = 0;
        for register in 0..count {
            // Optimization keeps stable register numbers while deleting definitions. Those holes
            // have no value to store; reserving them makes a heavily optimized frame needlessly big.
            if definitions[register] >= 0 && !reusable[register] && (!locals[register] || read[register]) {
                result[register] = reserved;
                reserved += 1;
            }
        }

        let mut scratch = 0;
        let mut active: BinaryHeap<Reverse<(usize, i32)>> = BinaryHeap::new();
        let mut free: Vec<i32> = Vec::new();
        for code in codes.iter() {
            active.clear();
            free.clear();
            let mut used = 0;
            for (at, ip) in code.iter().enumerate() {
                if !ip.has_result() || ip.result_is_slot || !reusable[ip.result as usize] {
                    continue;
                }

                // Keep inputs distinct from outputs at the same instruction: some lowered operations
                // emit more than one handler and still need an argument after writing their result.
                while let Some(&Reverse((last, word))) = active.peek() {
                    if last >= at {
                        break;
                    }

                    active.pop();
                    free.push(word);
                }

                let assigned = match free.pop() {
                    Some(word) => word,
                    None => {
                        used += 1;
                        used - 1
                    }
                };
                result[ip.result as usize] = reserved + assigned;
                active.push(Reverse((ends[ip.result as usize], assigned)));
            }

            scratch = scratch.max(used);
        }

        *words = reserved + scratch;
        result
    }

    fn code_of(block: &BlockRef) -> Rc<[BytecodeInstruction]> {
        let frozen = {
            let read = block.borrow();
            read.code().is_empty() && !read.instructions.is_empty()
        };
        if frozen {
            block.borrow_mut().freeze();
        }

        block.borrow().code().clone()
    }
}
