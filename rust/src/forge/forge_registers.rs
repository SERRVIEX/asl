use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};
use std::rc::Rc;

use crate::bytecode::bytecode_instruction::{BlockRef, BytecodeInstruction, FunctionRef, OperandKind};
use crate::bytecode::bytecode_type::{BytecodeType, BytecodeTypeKind};
use crate::bytecode::op::Op;

/// Each register's word after the registers' start (-1 for one with no word), how many words they take, and
/// which of those only ever hold a float.
#[derive(Default)]
pub struct ForgeRegisterWords {
    pub words: Vec<i32>,
    pub count: i32,
    pub floats_at: i32,
    pub floats: i32,
}

/// Shares frame words between numeric temporaries with disjoint lifetimes.
///
/// References and addresses retain their own words: an interior address can keep using an object
/// after the last explicit read of its reference, and the collector's root map is per function.
/// Values used outside their defining block also retain their words, including exception edges.
/// The remaining temporaries are dead at every block exit, so all blocks can share the same scratch
/// words without changing the portable bytecode's single-definition register numbers.
/// Whole numbers, floats and doubles each have words of their own: code compiled ahead of time keeps a word
/// that only ever holds a float as one.
pub struct ForgeRegisters;

impl ForgeRegisters {
    pub fn allocate(function: &FunctionRef, types: &HashMap<i32, BytecodeType>) -> ForgeRegisterWords {
        let (count, blocks) = {
            let read = function.borrow();
            (read.register_count() as usize, read.blocks.clone())
        };
        let codes: Vec<Rc<[BytecodeInstruction]>> = blocks.iter().map(Self::code_of).collect();
        Self::allocate_for(count, &codes, types)
    }

    /// Use the same instruction stream as lowering so a delayed read keeps its word until the new use.
    pub(crate) fn allocate_for(count: usize, codes: &[Rc<[BytecodeInstruction]>], types: &HashMap<i32, BytecodeType>) -> ForgeRegisterWords {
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

        const FLOATS: usize = 1;
        let pool_of = |register: i32| match types[&register].kind {
            BytecodeTypeKind::F32 => FLOATS,
            BytecodeTypeKind::F64 => 2,
            _ => 0,
        };
        let mut pools: [Pool; 3] = Default::default();
        for code in codes.iter() {
            pools.iter_mut().for_each(Pool::clear);
            for (at, ip) in code.iter().enumerate() {
                if ip.has_result() && !ip.result_is_slot && reusable[ip.result as usize] {
                    result[ip.result as usize] = pools[pool_of(ip.result)].take(at, ends[ip.result as usize]);
                }
            }
        }

        // The pools one after another, behind the registers with words of their own
        let mut words = reserved;
        for pool in &mut pools {
            pool.start = words;
            words += pool.size;
        }

        for register in 0..count {
            if reusable[register] {
                result[register] += pools[pool_of(register as i32)].start;
            }
        }

        ForgeRegisterWords { words: result, count: words, floats_at: pools[FLOATS].start, floats: pools[FLOATS].size }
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

/// The words temporaries of one kind share, over every block.
#[derive(Default)]
struct Pool {
    active: BinaryHeap<Reverse<(usize, i32)>>,
    free: Vec<i32>,
    used: i32,
    start: i32,
    size: i32,
}

impl Pool {
    fn clear(&mut self) {
        self.active.clear();
        self.free.clear();
        self.used = 0;
    }

    /// A word for a value made at one instruction and last read at another.
    fn take(&mut self, at: usize, end: usize) -> i32 {
        // Keep inputs distinct from outputs at the same instruction: some lowered operations
        // emit more than one handler and still need an argument after writing their result.
        while let Some(&Reverse((last, word))) = self.active.peek() {
            if last >= at {
                break;
            }

            self.active.pop();
            self.free.push(word);
        }

        let taken = self.free.pop().unwrap_or_else(|| {
            self.used += 1;
            self.used - 1
        });
        self.size = self.size.max(self.used);
        self.active.push(Reverse((end, taken)));
        taken
    }
}
