use std::collections::HashMap;

use super::bytecode_instruction::{BytecodeFunction, OperandKind};
use super::bytecode_type::BytecodeType;
use super::op::{Op, Ops};

/// Maps a local's address register to its slot when all accesses are visible and scalar.
pub(crate) struct NumericLocals;

impl NumericLocals {
    pub fn find(function: &BytecodeFunction) -> HashMap<i32, i32> {
        Self::select(function, false)
    }

    // Reference analysis shares the escape checks. Keep its slots out of numeric DSE and LICM.
    pub fn find_references(function: &BytecodeFunction) -> HashMap<i32, i32> {
        Self::select(function, true)
    }

    fn select(function: &BytecodeFunction, references: bool) -> HashMap<i32, i32> {
        let mut slots = HashMap::new();
        let Some(entry) = function.blocks.first() else { return slots };

        let mut locals = HashMap::new();
        let mut slot = 0;
        for ip in &entry.borrow().instructions {
            if ip.op != Op::Alloca {
                break;
            }
            let tracked = if references { ip.r#type.is_managed_pointer() } else { ip.r#type.is_numeric() };
            if ip.has_result() && tracked && ip.int_constant <= 1 {
                slots.insert(ip.result, slot);
                locals.insert(slot, (ip.result, ip.r#type.clone()));
            }
            slot += ip.int_constant.max(1) as i32;
        }
        if slots.is_empty() {
            return slots;
        }

        // Revisited functions can have both address uses and promoted slot operands.
        for block in &function.blocks {
            for ip in &block.borrow().instructions {
                if ip.has_result() && ip.result_is_slot {
                    if let Some((address, ty)) = locals.get(&ip.result) {
                        let result = if Ops::is_comparison(ip.op) { &BytecodeType::Bool } else { &ip.r#type };
                        let width = if ip.result_slot_width == 0 { 8 } else { ip.result_slot_width };
                        if ty != result || ty.width() != width || ty.is_float() != ip.result_slot_is_float {
                            slots.remove(address);
                        }
                    }
                }

                for (i, input) in ip.operands.iter().enumerate() {
                    if input.kind() == OperandKind::Slot {
                        if let Some((address, ty)) = locals.get(&input.index()) {
                            if ty.width() != input.width() || ty.is_float() != input.is_float() {
                                slots.remove(address);
                            }
                        }
                    } else if input.kind() == OperandKind::Register {
                        let Some(index) = slots.get(&input.index()) else { continue };
                        // Ref arguments and escaped addresses can leave readers outside this function.
                        if ip.r#type == locals[index].1
                            && (ip.op == Op::Load && i == 0 && ip.operands.len() == 1
                                || ip.op == Op::Store && i == 1 && ip.operands.len() == 2)
                        {
                            continue;
                        }
                        slots.remove(&input.index());
                    }
                }
            }
        }
        slots
    }
}
