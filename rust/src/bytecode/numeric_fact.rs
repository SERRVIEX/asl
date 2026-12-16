use std::rc::Rc;

use super::bytecode_instruction::{BytecodeInstruction, BytecodeOperand, OperandKind};
use super::bytecode_type::{BytecodeType, BytecodeTypeKind};
use super::op::Op;
use crate::semantics::r#type::TypeKind;

const MAX_PARTS: usize = 8;
const MAX_LABELS: usize = 64;
type Segment = (i64, i64);

/// A bounded union of closed integer intervals or the exact bits of a real.
/// Unreachable paths live outside this domain. Share only disjoint ranges.
#[derive(Clone, Default, PartialEq, Eq)]
pub(super) enum NumericFact {
    #[default]
    Unknown,
    Real(i64),
    Integer(i64, i64),
    Parts(Rc<[Segment]>),
}

impl NumericFact {
    pub fn of(value: &BytecodeOperand) -> Self {
        match value.kind() {
            OperandKind::Immediate => Self::integer(value.constant()),
            OperandKind::ImmediateReal => Self::Real(value.constant()),
            _ => Self::Unknown,
        }
    }

    pub fn integer(value: i64) -> Self { Self::Integer(value, value) }
    pub fn is_integer(&self) -> bool { matches!(self, Self::Integer(..) | Self::Parts(_)) }
    pub fn min(&self) -> i64 {
        match self {
            Self::Integer(lo, _) => *lo,
            Self::Parts(parts) => parts[0].0,
            _ => i64::MIN,
        }
    }
    pub fn max(&self) -> i64 {
        match self {
            Self::Integer(_, hi) => *hi,
            Self::Parts(parts) => parts[parts.len() - 1].1,
            _ => i64::MAX,
        }
    }
    pub fn exact(&self) -> bool { matches!(self, Self::Real(_)) || self.min() == self.max() }

    pub fn constant(&self) -> Option<BytecodeOperand> {
        match self {
            Self::Real(bits) => Some(BytecodeOperand::immediate_real(f64::from_bits(*bits as u64))),
            Self::Integer(lo, hi) if lo == hi => Some(BytecodeOperand::immediate(*lo)),
            _ => None,
        }
    }

    fn interval(lo: i64, hi: i64) -> Self {
        if lo > hi || lo == i64::MIN && hi == i64::MAX { return Self::Unknown; }
        Self::Integer(lo, hi)
    }

    fn count(&self) -> usize {
        if let Self::Parts(parts) = self { parts.len() } else { 1 }
    }

    fn part(&self, index: usize) -> Segment {
        if let Self::Parts(parts) = self { parts[index] } else { (self.min(), self.max()) }
    }

    // Merge adjacent intervals before enforcing the limit. If too many remain,
    // their outer bounds still cover every possible value.
    fn normalize(ranges: &mut [Segment]) -> Self {
        if ranges.is_empty() { return Self::Unknown; }
        if ranges.len() == 1 { return Self::interval(ranges[0].0, ranges[0].1); }
        ranges.sort_unstable();
        let mut last = 0;
        for i in 1..ranges.len() {
            let (lo, hi) = ranges[i];
            if lo > ranges[last].1 && lo != ranges[last].1 + 1 {
                last += 1;
                ranges[last] = (lo, hi);
            } else {
                ranges[last].1 = ranges[last].1.max(hi);
            }
        }
        if last == 0 || last >= MAX_PARTS { return Self::interval(ranges[0].0, ranges[last].1); }
        Self::Parts(Rc::from(&ranges[..=last]))
    }

    pub fn contains(&self, value: i64) -> bool {
        if value < self.min() || value > self.max() { return false; }
        let Self::Parts(parts) = self else { return true };
        parts.iter().any(|&(lo, hi)| lo <= value && value <= hi)
    }

    fn overlaps(&self, other: &Self) -> bool {
        if self.max() < other.min() || other.max() < self.min() { return false; }
        if self.count() == 1 && other.count() == 1 { return true; }
        let (mut i, mut j) = (0, 0);
        while i < self.count() && j < other.count() {
            let (al, ah) = self.part(i);
            let (bl, bh) = other.part(j);
            if ah < bl { i += 1; }
            else if bh < al { j += 1; }
            else { return true; }
        }
        false
    }

    pub fn join(&self, next: &Self, widen: bool) -> Self {
        if self == next { return self.clone(); }
        if !self.is_integer() || !next.is_integer() { return Self::Unknown; }
        if widen {
            let lo = if next.min() < self.min() { i64::MIN } else { self.min() };
            let hi = if next.max() > self.max() { i64::MAX } else { self.max() };
            return Self::interval(lo, hi);
        }
        if self.count() == 1 && next.min() >= self.min() && next.max() <= self.max() { return self.clone(); }
        if next.count() == 1 && self.min() >= next.min() && self.max() <= next.max() { return next.clone(); }
        let mut ranges = [(0, 0); 2 * MAX_PARTS];
        let mut n = 0;
        for fact in [self, next] {
            for i in 0..fact.count() {
                ranges[n] = fact.part(i);
                n += 1;
            }
        }
        Self::normalize(&mut ranges[..n])
    }

    fn intersect(&self, other: &Self) -> Self {
        if *self == Self::Unknown { return other.clone(); }
        if *other == Self::Unknown { return self.clone(); }
        if self.count() == 1 && other.count() == 1 {
            return Self::interval(self.min().max(other.min()), self.max().min(other.max()));
        }
        let mut ranges = [(0, 0); 2 * MAX_PARTS];
        let (mut i, mut j, mut n) = (0, 0, 0);
        while i < self.count() && j < other.count() {
            let (al, ah) = self.part(i);
            let (bl, bh) = other.part(j);
            let (lo, hi) = (al.max(bl), ah.min(bh));
            if lo <= hi {
                ranges[n] = (lo, hi);
                n += 1;
            }
            if ah < bh { i += 1; } else { j += 1; }
        }
        Self::normalize(&mut ranges[..n])
    }

    // None means every possible value has a label. Keep the original default
    // edge for very large tables or too many holes.
    pub fn without(&self, labels: &[i64]) -> Option<Self> {
        if labels.is_empty() || labels.len() > MAX_LABELS { return Some(self.clone()); }
        let mut keys = [0; MAX_LABELS];
        let sorted = &mut keys[..labels.len()];
        sorted.copy_from_slice(labels);
        sorted.sort_unstable();
        let mut ranges = [(0, 0); MAX_PARTS];
        let (mut n, mut pos) = (0, 0);
        for i in 0..self.count() {
            let (mut lo, hi) = self.part(i);
            let mut exhausted = false;
            while pos < sorted.len() && sorted[pos] <= hi {
                let value = sorted[pos];
                pos += 1;
                if value < lo { continue; }
                if value > lo {
                    if n == MAX_PARTS { return Some(self.clone()); }
                    ranges[n] = (lo, value - 1);
                    n += 1;
                }
                if value == hi { exhausted = true; break; }
                lo = value + 1;
            }
            if !exhausted {
                if n == MAX_PARTS { return Some(self.clone()); }
                ranges[n] = (lo, hi);
                n += 1;
            }
        }
        (n != 0).then(|| Self::normalize(&mut ranges[..n]))
    }

    pub fn restrict(&self, op: Op, other: &Self) -> Self {
        match op {
            Op::CmpEq => self.intersect(other),
            Op::CmpNe if other.exact() && self.contains(other.min()) => self.without(&[other.min()]).unwrap_or_default(),
            Op::CmpLt if other.max() != i64::MIN => self.intersect(&Self::interval(i64::MIN, other.max() - 1)),
            Op::CmpLe => self.intersect(&Self::interval(i64::MIN, other.max())),
            Op::CmpGt if other.min() != i64::MAX => self.intersect(&Self::interval(other.min() + 1, i64::MAX)),
            Op::CmpGe => self.intersect(&Self::interval(other.min(), i64::MAX)),
            _ => self.clone(),
        }
    }

    pub fn inverse(op: Op) -> Op {
        match op {
            Op::CmpEq => Op::CmpNe, Op::CmpNe => Op::CmpEq,
            Op::CmpLt => Op::CmpGe, Op::CmpLe => Op::CmpGt,
            Op::CmpGt => Op::CmpLe, Op::CmpGe => Op::CmpLt,
            _ => op,
        }
    }

    pub fn reverse(op: Op) -> Op {
        match op {
            Op::CmpLt => Op::CmpGt, Op::CmpLe => Op::CmpGe,
            Op::CmpGt => Op::CmpLt, Op::CmpGe => Op::CmpLe,
            _ => op,
        }
    }

    pub fn compare(op: Op, a: &Self, b: &Self) -> Self {
        if a.exact() && b.exact() && matches!(op, Op::CmpEq | Op::CmpNe) {
            return Self::integer(i64::from((a.min() == b.min()) == (op == Op::CmpEq)));
        }
        let apart = matches!(op, Op::CmpEq | Op::CmpNe) && !a.overlaps(b);
        let result = match op {
            Op::CmpEq if apart => false, Op::CmpNe if apart => true,
            Op::CmpLt if a.max() < b.min() => true, Op::CmpLt if a.min() >= b.max() => false,
            Op::CmpLe if a.max() <= b.min() => true, Op::CmpLe if a.min() > b.max() => false,
            Op::CmpGt if a.min() > b.max() => true, Op::CmpGt if a.max() <= b.min() => false,
            Op::CmpGe if a.min() >= b.max() => true, Op::CmpGe if a.max() < b.min() => false,
            _ => return Self::interval(0, 1),
        };
        Self::integer(i64::from(result))
    }

    pub fn fits(&self, ty: &BytecodeType) -> bool {
        self.is_integer() && match ty.kind {
            BytecodeTypeKind::I1 => self.min() >= 0 && self.max() <= 1,
            BytecodeTypeKind::I8 => self.min() >= 0 && self.max() <= u8::MAX as i64,
            BytecodeTypeKind::I32 => self.min() >= i32::MIN as i64 && self.max() <= i32::MAX as i64,
            BytecodeTypeKind::I64 => true,
            _ => false,
        }
    }

    pub fn calculate(ip: &BytecodeInstruction, a: Self, b: Self) -> Self {
        if !ip.r#type.is_integer() { return Self::Unknown; }
        match ip.op {
            Op::CmpEq | Op::CmpNe | Op::CmpLt | Op::CmpLe | Op::CmpGt | Op::CmpGe => return Self::compare(ip.op, &a, &b),
            Op::Conv if ip.second_type.is_integer() && a.fits(&ip.r#type)
                && !ip.declared_type.as_ref().is_some_and(|t| t.kind() == TypeKind::Char) => return a,
            _ => {}
        }
        if (a.count() > 1 || b.count() > 1) && matches!(ip.op, Op::Add | Op::Sub | Op::Mul | Op::Neg)
            && a.count() * b.count() <= 2 * MAX_PARTS {
            let mut ranges = [(0, 0); 2 * MAX_PARTS];
            let mut n = 0;
            for i in 0..a.count() {
                for j in 0..b.count() {
                    let (al, ah) = a.part(i);
                    let (bl, bh) = b.part(j);
                    let result = Self::arithmetic(ip, &Self::interval(al, ah), &Self::interval(bl, bh));
                    if result == Self::Unknown { return Self::Unknown; }
                    ranges[n] = (result.min(), result.max());
                    n += 1;
                }
            }
            return Self::normalize(&mut ranges[..n]);
        }
        Self::arithmetic(ip, &a, &b)
    }

    fn arithmetic(ip: &BytecodeInstruction, a: &Self, b: &Self) -> Self {
        // Compute in a wider domain and discard any proof that could wrap.
        let (al, ah, bl, bh) = (a.min() as i128, a.max() as i128, b.min() as i128, b.max() as i128);
        let (low, high) = match ip.op {
            Op::Add => (al + bl, ah + bh),
            Op::Sub => (al - bh, ah - bl),
            Op::Neg => (-ah, -al),
            Op::Mul => {
                let (ll, lh, hl, hh) = (al * bl, al * bh, ah * bl, ah * bh);
                (ll.min(lh).min(hl).min(hh), ll.max(lh).max(hl).max(hh))
            }
            Op::Rem if b.is_integer() && b.exact() && bl != 0 => {
                let limit = bl.abs() - 1;
                (if al >= 0 { 0 } else { -limit }, if ah <= 0 { 0 } else { limit })
            }
            Op::And if al >= 0 || bl >= 0 => {
                let max = i64::MAX as i128;
                (0, (if al >= 0 { ah } else { max }).min(if bl >= 0 { bh } else { max }))
            }
            _ => return Self::Unknown,
        };
        if low < i64::MIN as i128 || high > i64::MAX as i128 { return Self::Unknown; }
        let range = Self::interval(low as i64, high as i64);
        if range.fits(&ip.r#type) { range } else { Self::Unknown }
    }
}
