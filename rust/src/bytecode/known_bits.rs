use std::collections::HashMap;

use super::bytecode_instruction::{BytecodeFunction, BytecodeInstruction, BytecodeOperand, OperandKind};
use super::bytecode_type::{BytecodeType, BytecodeTypeKind};
use super::common_expressions::CommonExpressions;
use super::op::{Op, Ops};

/// Bit positions that must be zero or one, even when the whole integer varies.
#[derive(Clone, Copy, Default)]
pub(crate) struct KnownBits {
    zero: i64,
    one: i64,
}

impl KnownBits {
    pub fn run(function: &mut BytecodeFunction) -> i32 {
        // A register has a single definition. Only carry facts already proved in this
        // scan. Mutable slots and definitions we have yet to see supply no facts.
        let mut values = HashMap::new();
        let mut changed = 0;
        for block in &function.blocks {
            for ip in &mut block.borrow_mut().instructions {
                if !ip.has_result() || ip.result_is_slot || !ip.r#type.is_integer() { continue; }
                if matches!(ip.op, Op::ConstInt | Op::ConstBool) {
                    values.insert(ip.result, Self::exact(ip.int_constant));
                    continue;
                }
                if !CommonExpressions::pure(ip) || !(1..=2).contains(&ip.operands.len()) { continue; }
                let bits = Self::evaluate(ip, &values);
                if bits.known() == 0 { continue; }
                values.insert(ip.result, bits);
                if bits.known() != -1 { continue; }

                // Only replace the pure use. Calls and possibly faulting instructions
                // that supplied either operand still execute in their original order.
                if Ops::is_comparison(ip.op) { ip.r#type = BytecodeType::Bool; }
                ip.op = Op::ConstInt;
                ip.int_constant = bits.one;
                ip.second_type = BytecodeType::Void;
                ip.operands.clear();
                ip.unwind = None;
                changed += 1;
            }
        }
        changed
    }

    fn known(self) -> i64 { self.zero | self.one }
    fn minimum(self) -> i64 { self.one | (i64::MIN & !self.zero) }
    fn maximum(self) -> i64 { self.one | (i64::MAX & !self.zero) }
    fn exact(value: i64) -> Self { Self { zero: !value, one: value } }

    fn read(input: &BytecodeOperand, values: &HashMap<i32, Self>) -> Self {
        match input.kind() {
            OperandKind::Immediate => Self::exact(input.constant()),
            OperandKind::Register => values.get(&input.index()).copied().unwrap_or_default(),
            _ => Self::default(),
        }
    }

    fn evaluate(ip: &BytecodeInstruction, values: &HashMap<i32, Self>) -> Self {
        let first = &ip.operands[0];
        let second = ip.operands.get(1);
        let mut a = Self::read(first, values);
        let mut b = second.map(|s| Self::read(s, values)).unwrap_or_default();
        let same = matches!(first.kind(), OperandKind::Register | OperandKind::Parameter)
            && second.is_some_and(|s| first.kind() == s.kind() && first.index() == s.index());
        let kind = ip.r#type.kind;
        if Ops::is_comparison(ip.op) {
            if same {
                a = Self::exact(0);
                b = a;
            }
            return match ip.op {
                Op::CmpEq | Op::CmpNe if ((a.one & b.zero) | (a.zero & b.one)) != 0 => Self::exact((ip.op == Op::CmpNe) as i64),
                Op::CmpEq | Op::CmpNe if (a.known() & b.known()) == -1 => Self::exact((ip.op == Op::CmpEq) as i64),
                Op::CmpLt => Self::less(a, b, false),
                Op::CmpLe => Self::less(a, b, true),
                Op::CmpGt => Self::less(b, a, false),
                Op::CmpGe => Self::less(b, a, true),
                _ => Self::default(),
            };
        }

        let result = match ip.op {
            Op::Sub | Op::Xor if same => Self::exact(0),
            Op::And => Self { zero: a.zero | b.zero, one: a.one & b.one },
            Op::Or => Self { zero: a.zero & b.zero, one: a.one | b.one },
            Op::Xor => Self { zero: (a.zero & b.zero) | (a.one & b.one), one: (a.one & b.zero) | (a.zero & b.one) },
            Op::Not if kind == BytecodeTypeKind::I1 => a.truth(true),
            Op::Not => Self { zero: a.one, one: a.zero },
            Op::Shl | Op::Shr | Op::Ushr => a.shift(ip.op, b, kind == BytecodeTypeKind::I64),
            Op::Add | Op::Sub => Self::add(a, b, ip.op == Op::Sub),
            Op::Neg => Self::add(Self::exact(0), a, true),
            Op::Mul => Self::product(a, b),
            Op::Conv if ip.second_type.is_integer() => if kind == BytecodeTypeKind::I1 { a.truth(false) } else { a },
            _ => Self::default(),
        };
        result.fit(kind)
    }

    // Forge sign-extends int results to a word, and zero-extends bytes.
    fn fit(self, kind: BytecodeTypeKind) -> Self {
        match kind {
            BytecodeTypeKind::I32 => Self { zero: self.zero as i32 as i64, one: self.one as i32 as i64 },
            BytecodeTypeKind::I8 => Self { zero: self.zero | !255, one: self.one & 255 },
            _ => self,
        }
    }

    fn truth(self, invert: bool) -> Self {
        if self.one != 0 { Self::exact(!invert as i64) }
        else if self.zero == -1 { Self::exact(invert as i64) }
        else { Self::default() }
    }

    fn less(a: Self, b: Self, equal: bool) -> Self {
        if a.maximum() < b.minimum() || equal && a.maximum() == b.minimum() { return Self::exact(1); }
        if a.minimum() > b.maximum() || !equal && a.minimum() == b.maximum() { return Self::exact(0); }
        Self::default()
    }

    fn shift(self, op: Op, count: Self, wide: bool) -> Self {
        // Only the low five or six bits of the count affect a shift.
        let mask = if wide { 63 } else { 31 };
        if (count.known() & mask) != mask {
            return if self.zero == -1 { Self::exact(0) } else { Self::default() };
        }
        let n = (count.one & mask) as u32;
        if op == Op::Shl { return Self { zero: !(!self.zero << n), one: self.one << n }; }
        if op == Op::Shr {
            let signed = if wide { self } else { self.fit(BytecodeTypeKind::I32) };
            return Self { zero: signed.zero >> n, one: signed.one >> n };
        }
        let word = if wide { u64::MAX } else { u32::MAX as u64 };
        Self { zero: !((!self.zero as u64 & word) >> n) as i64, one: ((self.one as u64 & word) >> n) as i64 }
    }

    fn add(a: Self, b: Self, subtract: bool) -> Self {
        // At each bit with two known inputs, the carry is bounded by setting every
        // unknown lower bit to zero or one. For a borrow, reverse the subtrahend.
        let low = if subtract { a.one.wrapping_sub(!b.zero) } else { a.one.wrapping_add(b.one) };
        let high = if subtract { (!a.zero).wrapping_sub(b.one) } else { (!a.zero).wrapping_add(!b.zero) };
        let known = a.known() & b.known() & !(low ^ high);
        Self { zero: !low & known, one: low & known }
    }

    fn product(a: Self, b: Self) -> Self {
        if (a.known() & b.known()) == -1 { return Self::exact(a.one.wrapping_mul(b.one)); }
        let zeros = a.zero.trailing_ones() + b.zero.trailing_ones();
        if zeros >= 64 { Self::exact(0) } else { Self { zero: !(-1i64 << zeros), one: 0 } }
    }
}
