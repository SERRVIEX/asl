use std::collections::{HashMap, HashSet};

use super::bytecode_instruction::{BlockRef, BytecodeFunction, BytecodeInstruction, BytecodeOperand, OperandKind};
use super::bytecode_type::{BytecodeType, BytecodeTypeKind};
use super::op::{Op, Ops};
use super::optimise::Optimise;
use crate::runtime::integer_conversion::IntegerConversion;
use crate::semantics::r#type::TypeKind;

/// Evaluates numeric register expressions exposed by forwarding and inlining.
pub(crate) struct ConstantValues;

impl ConstantValues {
    /// Evaluates what can be; how many instructions or operands changed.
    pub fn run(function: &mut BytecodeFunction) -> i32 {
        let mut registers: Vec<i32> = Vec::new();
        let mut definitions: HashMap<i32, (usize, usize)> = HashMap::new();
        for (b, block) in function.blocks.iter().enumerate() {
            for (i, ip) in block.borrow().instructions.iter().enumerate() {
                if ip.has_result() && !ip.result_is_slot && definitions.insert(ip.result, (b, i)).is_none() {
                    registers.push(ip.result);
                }
            }
        }

        let mut values = Values {
            blocks: &function.blocks,
            definitions: &definitions,
            known: HashMap::new(),
            pending: HashSet::new(),
            unknown: HashSet::new(),
        };

        // Compute before editing: each conversion and float32 operation has its own rounding point.
        for &register in &registers {
            values.value(&BytecodeOperand::register(register));
        }

        let known = std::mem::take(&mut values.known);
        let mut changed = 0;
        for &register in &registers {
            let Some(value) = known.get(&register) else {
                continue;
            };

            let (b, i) = definitions[&register];
            let mut block = function.blocks[b].borrow_mut();
            let ip = &mut block.instructions[i];
            if matches!(ip.op, Op::ConstInt | Op::ConstBool | Op::ConstFloat) {
                continue;
            }

            if Ops::is_comparison(ip.op) {
                ip.r#type = BytecodeType::Bool;
            }

            let real = value.kind() == OperandKind::ImmediateReal;
            ip.op = if real { Op::ConstFloat } else { Op::ConstInt };
            ip.int_constant = value.constant();
            ip.float_constant = if real { value.real_value() } else { 0.0 };
            ip.second_type = BytecodeType::Void;
            ip.operands.clear();
            ip.unwind = None;
            changed += 1;
        }

        // A caller may already have compare-and-branch instructions when a callee is inlined.
        let mut values = Values { blocks: &function.blocks, definitions: &definitions, known, pending: HashSet::new(), unknown: values.unknown };
        let mut branches: Vec<(usize, BytecodeOperand)> = Vec::new();
        for (b, block) in function.blocks.iter().enumerate() {
            let (compare, r#type, left, right, yes, no) = {
                let block = block.borrow();
                let Some(branch) = block.instructions.last() else {
                    continue;
                };

                let compare = match branch.op {
                    Op::BrEq | Op::BrEqReal => Op::CmpEq,
                    Op::BrNe | Op::BrNeReal => Op::CmpNe,
                    Op::BrLt | Op::BrLtReal => Op::CmpLt,
                    Op::BrLe | Op::BrLeReal => Op::CmpLe,
                    Op::BrGt | Op::BrGtReal => Op::CmpGt,
                    Op::BrGe | Op::BrGeReal => Op::CmpGe,
                    _ => continue,
                };

                if branch.operands.len() != 4 {
                    continue;
                }

                (
                    compare,
                    branch.r#type.clone(),
                    branch.operands[0].clone(),
                    branch.operands[1].clone(),
                    branch.operands[2].clone(),
                    branch.operands[3].clone(),
                )
            };

            let Some(left) = values.value(&left) else {
                continue;
            };

            let Some(right) = values.value(&right) else {
                continue;
            };

            let comparison = BytecodeInstruction { op: compare, r#type, ..Default::default() };
            let Some(result) = Self::evaluate(&comparison, &left, &right) else {
                continue;
            };

            branches.push((b, if result.constant() != 0 { yes } else { no }));
        }

        for (b, target) in branches {
            let mut block = function.blocks[b].borrow_mut();
            let branch = block.instructions.last_mut().expect("a branch ends the block");
            branch.op = Op::Br;
            branch.operands.clear();
            branch.operands.push(target);
            changed += 1;
        }

        // FoldImmediates keeps wide integer constants in registers, as required by the image format.
        changed + Optimise::fold_immediates(function)
    }

    fn evaluate(ip: &BytecodeInstruction, left: &BytecodeOperand, right: &BytecodeOperand) -> Option<BytecodeOperand> {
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

// The values worked out so far, each register's at most once
struct Values<'f> {
    blocks: &'f [BlockRef],
    definitions: &'f HashMap<i32, (usize, usize)>,
    known: HashMap<i32, BytecodeOperand>,
    pending: HashSet<i32>,
    unknown: HashSet<i32>,
}

impl Values<'_> {
    fn value(&mut self, operand: &BytecodeOperand) -> Option<BytecodeOperand> {
        if matches!(operand.kind(), OperandKind::Immediate | OperandKind::ImmediateReal) {
            return Some(operand.clone());
        }

        if operand.kind() != OperandKind::Register || self.unknown.contains(&operand.index()) {
            return None;
        }

        if let Some(value) = self.known.get(&operand.index()) {
            return Some(value.clone());
        }

        let &(b, i) = self.definitions.get(&operand.index())?;
        if self.pending.len() >= 128 || !self.pending.insert(operand.index()) {
            return None;
        }

        let ip = self.blocks[b].borrow().instructions[i].clone();
        let found = if matches!(ip.op, Op::ConstInt | Op::ConstBool) {
            Some(BytecodeOperand::immediate(ip.int_constant))
        } else if ip.op == Op::ConstFloat {
            Some(ConstantValues::real(ip.float_constant, &ip.r#type))
        } else if matches!(ip.operands.len(), 1 | 2) {
            match self.value(&ip.operands[0]) {
                Some(left) => {
                    let right = if ip.operands.len() == 1 { Some(BytecodeOperand::default()) } else { self.value(&ip.operands[1]) };
                    right.and_then(|right| ConstantValues::evaluate(&ip, &left, &right))
                }
                None => None,
            }
        } else {
            None
        };

        self.pending.remove(&operand.index());
        match &found {
            Some(value) => {
                self.known.insert(operand.index(), value.clone());
            }
            None => {
                self.unknown.insert(operand.index());
            }
        }

        found
    }
}
