//! The C# generic struct type arguments (`IIntOp`, `IFitInt`...) are traits with associated functions here, and the
//! handlers generic functions: `ForgeOps::int::<AddI, Whole>` is one handler, specialised as the C# one is.

use crate::forge::forge_dynamic::ForgeDynamic;
use crate::forge::forge_exceptions::ForgeExceptions;
use crate::forge::forge_instruction::ForgeInstruction;
use crate::forge::forge_limits::ForgeLimits;
use crate::forge::forge_pairs::{Any, INext};
use crate::forge::forge_runtime::{ForgeCallSite, ForgeCallee, ForgeContext, ForgeStack};
use crate::forge::sweeper::Sweeper;
use crate::runtime::integer_conversion::IntegerConversion;

// What a value becomes when it lands where it is going: a register keeps all 64 bits, a local narrows
// to its declared width — exactly as the interpreter's slot writes narrow (Widths.Narrow).
pub trait IFitInt {
    fn fit(value: i64) -> u64;
}

pub trait IFitReal {
    fn fit(value: f64) -> u64;
}

pub struct Whole;
impl IFitInt for Whole {
    #[inline(always)]
    fn fit(value: i64) -> u64 {
        value as u64
    }
}

pub struct Int32Wide;
impl IFitInt for Int32Wide {
    #[inline(always)]
    fn fit(value: i64) -> u64 {
        value as i32 as i64 as u64
    }
}

pub struct ByteWide;
impl IFitInt for ByteWide {
    #[inline(always)]
    fn fit(value: i64) -> u64 {
        value as u8 as u64
    }
}

pub struct CharWide;
impl IFitInt for CharWide {
    #[inline(always)]
    fn fit(value: i64) -> u64 {
        value as u16 as u64
    }
}

pub struct Double64;
impl IFitReal for Double64 {
    #[inline(always)]
    fn fit(value: f64) -> u64 {
        value.to_bits()
    }
}

pub struct Single32;
impl IFitReal for Single32 {
    #[inline(always)]
    fn fit(value: f64) -> u64 {
        ((value as f32) as f64).to_bits()
    }
}

// The operations, each a struct, so a handler written once is compiled once per operation with the
// operation inlined into it: generic code over struct type arguments is specialised, never shared.
pub trait IIntOp {
    fn r#do(a: i64, b: i64) -> i64;
}

pub trait IRealOp {
    fn r#do(a: f64, b: f64) -> f64;
}

pub trait IIntTest {
    fn test(a: i64, b: i64) -> bool;
}

pub trait IRealTest {
    fn test(a: f64, b: f64) -> bool;
}

macro_rules! int_op {
    ($($(#[$m:meta])* $name:ident => |$a:ident, $b:ident| $body:expr;)*) => {
        $(
            $(#[$m])*
            pub struct $name;
            impl IIntOp for $name {
                #[inline(always)]
                fn r#do($a: i64, $b: i64) -> i64 {
                    $body
                }
            }
        )*
    };
}

macro_rules! real_op {
    ($($name:ident => |$a:ident, $b:ident| $body:expr;)*) => {
        $(
            pub struct $name;
            impl IRealOp for $name {
                #[inline(always)]
                fn r#do($a: f64, $b: f64) -> f64 {
                    $body
                }
            }
        )*
    };
}

macro_rules! int_test {
    ($($name:ident => $op:tt;)*) => {
        $(
            pub struct $name;
            impl IIntTest for $name {
                #[inline(always)]
                fn test(a: i64, b: i64) -> bool {
                    a $op b
                }
            }
        )*
    };
}

macro_rules! real_test {
    ($($name:ident => $op:tt;)*) => {
        $(
            pub struct $name;
            impl IRealTest for $name {
                #[inline(always)]
                fn test(a: f64, b: f64) -> bool {
                    a $op b
                }
            }
        )*
    };
}

int_op! {
    AddI => |a, b| a.wrapping_add(b);
    SubI => |a, b| a.wrapping_sub(b);
    MulI => |a, b| a.wrapping_mul(b);
    AndI => |a, b| a & b;
    OrI => |a, b| a | b;
    XorI => |a, b| a ^ b;
    ShlI => |a, b| a.wrapping_shl(b as i32 as u32);
    ShrI => |a, b| a.wrapping_shr(b as i32 as u32);
    /// An int's shifts, which count by the low 5 bits (a long's above count by the low 6).
    Shl32 => |a, b| (a as i32).wrapping_shl(b as i32 as u32) as i64;
    Shr32 => |a, b| (a as i32).wrapping_shr(b as i32 as u32) as i64;
    Ushr32 => |a, b| (a as i32 as u32).wrapping_shr(b as i32 as u32) as i32 as i64;
    UshrI => |a, b| (a as u64).wrapping_shr(b as i32 as u32) as i64;
    /// Division by a divisor already known not to be zero; the one quotient that overflows gives what the interpreter gives.
    DivI => |a, b| if a == i64::MIN && b == -1 { a } else { a / b };
    /// Remainder by a divisor already known not to be zero.
    RemI => |a, b| if a == i64::MIN && b == -1 { 0 } else { a % b };
}

real_op! {
    AddR => |a, b| a + b;
    SubR => |a, b| a - b;
    MulR => |a, b| a * b;
    DivR => |a, b| a / b;
    RemR => |a, b| a % b;
}

int_test! {
    LtI => <;
    LeI => <=;
    GtI => >;
    GeI => >=;
    EqI => ==;
    NeI => !=;
}

real_test! {
    LtR => <;
    LeR => <=;
    GtR => >;
    GeR => >=;
    EqR => ==;
    NeR => !=;
}

// How an array's elements are kept: at their own width, so a million ints are four megabytes. Load
// answers the value as the interpreter's array.Read does (a float as a double's bits); Store narrows
// as its array.Write does.
pub trait IElement {
    fn size() -> i32;
    unsafe fn load(data: *mut u8, index: i64) -> u64;
    unsafe fn store(data: *mut u8, index: i64, value: u64);
}

pub struct ByteElement;
impl IElement for ByteElement {
    #[inline(always)]
    fn size() -> i32 {
        1
    }

    #[inline(always)]
    unsafe fn load(data: *mut u8, index: i64) -> u64 {
        *data.offset(index as isize) as u64
    }

    #[inline(always)]
    unsafe fn store(data: *mut u8, index: i64, value: u64) {
        *data.offset(index as isize) = value as u8;
    }
}

pub struct IntElement;
impl IElement for IntElement {
    #[inline(always)]
    fn size() -> i32 {
        4
    }

    #[inline(always)]
    unsafe fn load(data: *mut u8, index: i64) -> u64 {
        *(data as *mut i32).offset(index as isize) as i64 as u64
    }

    #[inline(always)]
    unsafe fn store(data: *mut u8, index: i64, value: u64) {
        *(data as *mut i32).offset(index as isize) = value as i32;
    }
}

pub struct LongElement;
impl IElement for LongElement {
    #[inline(always)]
    fn size() -> i32 {
        8
    }

    #[inline(always)]
    unsafe fn load(data: *mut u8, index: i64) -> u64 {
        *(data as *mut u64).offset(index as isize)
    }

    #[inline(always)]
    unsafe fn store(data: *mut u8, index: i64, value: u64) {
        *(data as *mut u64).offset(index as isize) = value;
    }
}

pub struct SingleElement;
impl IElement for SingleElement {
    #[inline(always)]
    fn size() -> i32 {
        4
    }

    #[inline(always)]
    unsafe fn load(data: *mut u8, index: i64) -> u64 {
        (*(data as *mut f32).offset(index as isize) as f64).to_bits()
    }

    #[inline(always)]
    unsafe fn store(data: *mut u8, index: i64, value: u64) {
        *(data as *mut f32).offset(index as isize) = f64::from_bits(value) as f32;
    }
}

/// How a call's arguments reach the callee's parameters: up to three from the call instruction's
/// own B, C and D (no count, no list to walk), more from its call site's list.
pub trait IArguments {
    unsafe fn copy(ip: *mut ForgeInstruction, site: *mut ForgeCallSite, f: *mut u64, parameters: *mut u64);
}

pub struct NoArguments;
impl IArguments for NoArguments {
    #[inline(always)]
    unsafe fn copy(_ip: *mut ForgeInstruction, _site: *mut ForgeCallSite, _f: *mut u64, _parameters: *mut u64) {}
}

pub struct OneArgument;
impl IArguments for OneArgument {
    #[inline(always)]
    unsafe fn copy(ip: *mut ForgeInstruction, _site: *mut ForgeCallSite, f: *mut u64, parameters: *mut u64) {
        *parameters = *f.offset((*ip).b as isize);
    }
}

pub struct TwoArguments;
impl IArguments for TwoArguments {
    #[inline(always)]
    unsafe fn copy(ip: *mut ForgeInstruction, _site: *mut ForgeCallSite, f: *mut u64, parameters: *mut u64) {
        *parameters = *f.offset((*ip).b as isize);
        *parameters.add(1) = *f.offset((*ip).c as isize);
    }
}

pub struct ThreeArguments;
impl IArguments for ThreeArguments {
    #[inline(always)]
    unsafe fn copy(ip: *mut ForgeInstruction, _site: *mut ForgeCallSite, f: *mut u64, parameters: *mut u64) {
        *parameters = *f.offset((*ip).b as isize);
        *parameters.add(1) = *f.offset((*ip).c as isize);
        *parameters.add(2) = *f.offset((*ip).d as isize);
    }
}

pub struct SiteArguments;
impl IArguments for SiteArguments {
    #[inline(always)]
    unsafe fn copy(_ip: *mut ForgeInstruction, site: *mut ForgeCallSite, f: *mut u64, parameters: *mut u64) {
        let arguments = ForgeCallSite::arguments(site);
        let count = (*site).argument_count;
        for i in 0..count as usize {
            *parameters.add(i) = *f.offset(*arguments.add(i) as isize);
        }
    }
}

/// The handlers: one small function per kind of instruction, reached through a pointer.
///
/// Each reads its operands straight from frame words, writes its result straight to one, and hands
/// back the next instruction. No operand kinds, no bounds checks, no values with a reference in them —
/// so no garbage-collector write barrier on any of it: the frame is native memory the collector never
/// sees.
pub struct ForgeOps;

// A frame word (`f[i]`)
macro_rules! w {
    ($f:expr, $i:expr) => {
        *$f.offset(($i) as isize)
    };
}

impl ForgeOps {
    #[inline(never)]
    pub unsafe fn int<TOp: IIntOp, TFit: IFitInt>(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        w!(f, (*ip).a) = TFit::fit(TOp::r#do(w!(f, (*ip).b) as i64, w!(f, (*ip).c) as i64));
        ForgeInstruction::next(ip.add(1), f)
    }

    #[inline(never)]
    pub unsafe fn real<TOp: IRealOp, TFit: IFitReal>(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        w!(f, (*ip).a) = TFit::fit(TOp::r#do(Self::r(w!(f, (*ip).b)), Self::r(w!(f, (*ip).c))));
        ForgeInstruction::next(ip.add(1), f)
    }

    #[inline(never)]
    pub unsafe fn compare_int<TTest: IIntTest, TFit: IFitInt>(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        w!(f, (*ip).a) = TFit::fit(if TTest::test(w!(f, (*ip).b) as i64, w!(f, (*ip).c) as i64) { 1 } else { 0 });
        ForgeInstruction::next(ip.add(1), f)
    }

    #[inline(never)]
    pub unsafe fn compare_real<TTest: IRealTest, TFit: IFitInt>(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        w!(f, (*ip).a) = TFit::fit(if TTest::test(Self::r(w!(f, (*ip).b)), Self::r(w!(f, (*ip).c))) { 1 } else { 0 });
        ForgeInstruction::next(ip.add(1), f)
    }

    #[inline(never)]
    pub unsafe fn branch_int<TTest: IIntTest>(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        Self::branch_int_body::<TTest>(ip, f)
    }

    #[inline(always)]
    pub unsafe fn branch_int_body<TTest: IIntTest>(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        if TTest::test(w!(f, (*ip).b) as i64, w!(f, (*ip).c) as i64) { ForgeInstruction::next((*ip).taken, f) } else { ForgeInstruction::next((*ip).not_taken, f) }
    }

    #[inline(never)]
    pub unsafe fn branch_real<TTest: IRealTest>(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        if TTest::test(Self::r(w!(f, (*ip).b)), Self::r(w!(f, (*ip).c))) { ForgeInstruction::next((*ip).taken, f) } else { ForgeInstruction::next((*ip).not_taken, f) }
    }

    // The same with the second operand a constant the instruction carries (D, or Table's bits for a real
    // one): `n - 1`, `n <= 0`, `x * 0.5` read one word fewer, and their frames copy in no constant for it
    #[inline(never)]
    pub unsafe fn int_k<TOp: IIntOp, TFit: IFitInt>(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        Self::int_k_then::<TOp, TFit, Any>(ip, f)
    }

    #[inline(always)]
    pub unsafe fn int_k_then<TOp: IIntOp, TFit: IFitInt, N: INext>(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        w!(f, (*ip).a) = TFit::fit(TOp::r#do(w!(f, (*ip).b) as i64, (*ip).d as i64));
        N::go(ip.add(1), f)
    }

    #[inline(never)]
    pub unsafe fn real_k<TOp: IRealOp, TFit: IFitReal>(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        w!(f, (*ip).a) = TFit::fit(TOp::r#do(Self::r(w!(f, (*ip).b)), Self::r((*ip).real())));
        ForgeInstruction::next(ip.add(1), f)
    }

    #[inline(never)]
    pub unsafe fn compare_int_k<TTest: IIntTest, TFit: IFitInt>(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        w!(f, (*ip).a) = TFit::fit(if TTest::test(w!(f, (*ip).b) as i64, (*ip).d as i64) { 1 } else { 0 });
        ForgeInstruction::next(ip.add(1), f)
    }

    #[inline(never)]
    pub unsafe fn compare_real_k<TTest: IRealTest, TFit: IFitInt>(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        w!(f, (*ip).a) = TFit::fit(if TTest::test(Self::r(w!(f, (*ip).b)), Self::r((*ip).real())) { 1 } else { 0 });
        ForgeInstruction::next(ip.add(1), f)
    }

    #[inline(never)]
    pub unsafe fn branch_int_k<TTest: IIntTest>(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        Self::branch_int_k_body::<TTest>(ip, f)
    }

    #[inline(always)]
    pub unsafe fn branch_int_k_body<TTest: IIntTest>(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        if TTest::test(w!(f, (*ip).b) as i64, (*ip).d as i64) { ForgeInstruction::next((*ip).taken, f) } else { ForgeInstruction::next((*ip).not_taken, f) }
    }

    #[inline(never)]
    pub unsafe fn branch_real_k<TTest: IRealTest>(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        if TTest::test(Self::r(w!(f, (*ip).b)), Self::r((*ip).real())) { ForgeInstruction::next((*ip).taken, f) } else { ForgeInstruction::next((*ip).not_taken, f) }
    }

    #[inline(never)]
    pub unsafe fn branch_int_k_tick<TTest: IIntTest>(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        Self::branch_int_k_tick_body::<TTest>(ip, f)
    }

    #[inline(always)]
    pub unsafe fn branch_int_k_tick_body<TTest: IIntTest>(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        ForgeLimits::tick(f);
        if TTest::test(w!(f, (*ip).b) as i64, (*ip).d as i64) { (*ip).taken } else { (*ip).not_taken }
    }

    #[inline(never)]
    pub unsafe fn branch_real_k_tick<TTest: IRealTest>(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        ForgeLimits::tick(f);
        if TTest::test(Self::r(w!(f, (*ip).b)), Self::r((*ip).real())) { (*ip).taken } else { (*ip).not_taken }
    }

    #[inline(never)]
    pub unsafe fn branch_if(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        Self::branch_if_body(ip, f)
    }

    #[inline(always)]
    pub unsafe fn branch_if_body(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        if w!(f, (*ip).a) != 0 { ForgeInstruction::next((*ip).taken, f) } else { ForgeInstruction::next((*ip).not_taken, f) }
    }

    #[inline(never)]
    pub unsafe fn jump(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        ForgeInstruction::next((*ip).taken, f)
    }

    // Before a jump back to a loop's start: one tick of the script's time (ForgeLimits)
    #[inline(never)]
    pub unsafe fn tick(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        ForgeLimits::tick(f);
        ForgeInstruction::next(ip.add(1), f)
    }

    // The same branches with the tick in them: what a loop's back edge becomes, so counting its time
    // costs no instruction of its own (ForgeTicking)
    #[inline(never)]
    pub unsafe fn branch_int_tick<TTest: IIntTest>(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        Self::branch_int_tick_body::<TTest>(ip, f)
    }

    #[inline(always)]
    pub unsafe fn branch_int_tick_body<TTest: IIntTest>(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        ForgeLimits::tick(f);
        if TTest::test(w!(f, (*ip).b) as i64, w!(f, (*ip).c) as i64) { (*ip).taken } else { (*ip).not_taken }
    }

    #[inline(never)]
    pub unsafe fn branch_real_tick<TTest: IRealTest>(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        ForgeLimits::tick(f);
        if TTest::test(Self::r(w!(f, (*ip).b)), Self::r(w!(f, (*ip).c))) { (*ip).taken } else { (*ip).not_taken }
    }

    #[inline(never)]
    pub unsafe fn branch_if_tick(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        ForgeLimits::tick(f);
        if w!(f, (*ip).a) != 0 { (*ip).taken } else { (*ip).not_taken }
    }

    #[inline(never)]
    pub unsafe fn jump_tick(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        Self::jump_tick_body(ip, f)
    }

    #[inline(always)]
    pub unsafe fn jump_tick_body(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        ForgeLimits::tick(f);
        (*ip).taken
    }

    #[inline(never)]
    pub unsafe fn copy<TFit: IFitInt>(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        Self::copy_then::<TFit, Any>(ip, f)
    }

    #[inline(always)]
    pub unsafe fn copy_then<TFit: IFitInt, N: INext>(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        w!(f, (*ip).a) = TFit::fit(w!(f, (*ip).b) as i64);
        N::go(ip.add(1), f)
    }

    #[inline(never)]
    pub unsafe fn copy_real<TFit: IFitReal>(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        w!(f, (*ip).a) = TFit::fit(Self::r(w!(f, (*ip).b)));
        ForgeInstruction::next(ip.add(1), f)
    }

    #[inline(never)]
    pub unsafe fn negate<TFit: IFitInt>(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        w!(f, (*ip).a) = TFit::fit((w!(f, (*ip).b) as i64).wrapping_neg());
        ForgeInstruction::next(ip.add(1), f)
    }

    #[inline(never)]
    pub unsafe fn negate_real<TFit: IFitReal>(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        w!(f, (*ip).a) = TFit::fit(-Self::r(w!(f, (*ip).b)));
        ForgeInstruction::next(ip.add(1), f)
    }

    // Conversions, by Interpreter.Convert's rules
    #[inline(never)]
    pub unsafe fn int_to_real<TFit: IFitReal>(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        w!(f, (*ip).a) = TFit::fit(w!(f, (*ip).b) as i64 as f64);
        ForgeInstruction::next(ip.add(1), f)
    }

    #[inline(never)]
    pub unsafe fn int_to_single<TFit: IFitReal>(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        w!(f, (*ip).a) = TFit::fit((w!(f, (*ip).b) as i64 as f32) as f64);
        ForgeInstruction::next(ip.add(1), f)
    }

    #[inline(never)]
    pub unsafe fn real_to_int<TFit: IFitInt>(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        w!(f, (*ip).a) = TFit::fit(IntegerConversion::from_real(Self::r(w!(f, (*ip).b))));
        ForgeInstruction::next(ip.add(1), f)
    }

    #[inline(never)]
    pub unsafe fn to_bool<TFit: IFitInt>(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        w!(f, (*ip).a) = TFit::fit(if w!(f, (*ip).b) != 0 { 1 } else { 0 });
        ForgeInstruction::next(ip.add(1), f)
    }

    // Two operations as one: the first's result is used only by the second, so it is never stored.
    // Left: second(first(B, C), D). Right: second(D, first(B, C)). The same two roundings as apart: a
    // float's first result is rounded to float before the second uses it.
    #[inline(never)]
    pub unsafe fn real_left<TFirst: IRealOp, TSecond: IRealOp, TFit: IFitReal>(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let first = Self::r(TFit::fit(TFirst::r#do(Self::r(w!(f, (*ip).b)), Self::r(w!(f, (*ip).c)))));
        w!(f, (*ip).a) = TFit::fit(TSecond::r#do(first, Self::r(w!(f, (*ip).d))));
        ForgeInstruction::next(ip.add(1), f)
    }

    #[inline(never)]
    pub unsafe fn real_right<TFirst: IRealOp, TSecond: IRealOp, TFit: IFitReal>(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let first = Self::r(TFit::fit(TFirst::r#do(Self::r(w!(f, (*ip).b)), Self::r(w!(f, (*ip).c)))));
        w!(f, (*ip).a) = TFit::fit(TSecond::r#do(Self::r(w!(f, (*ip).d)), first));
        ForgeInstruction::next(ip.add(1), f)
    }

    #[inline(never)]
    pub unsafe fn int_left<TFirst: IIntOp, TSecond: IIntOp, TFit: IFitInt>(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        w!(f, (*ip).a) = TFit::fit(TSecond::r#do(TFirst::r#do(w!(f, (*ip).b) as i64, w!(f, (*ip).c) as i64), w!(f, (*ip).d) as i64));
        ForgeInstruction::next(ip.add(1), f)
    }

    #[inline(never)]
    pub unsafe fn int_right<TFirst: IIntOp, TSecond: IIntOp, TFit: IFitInt>(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        w!(f, (*ip).a) = TFit::fit(TSecond::r#do(w!(f, (*ip).d) as i64, TFirst::r#do(w!(f, (*ip).b) as i64, w!(f, (*ip).c) as i64)));
        ForgeInstruction::next(ip.add(1), f)
    }

    // Division and remainder: a zero divisor is a fault Forge does not raise itself — it marks
    // the frame (word 1) and stops, and the call is run again on the interpreter, which raises it. A
    // function lowered here touches nothing but its own frame, so running it again changes nothing.
    #[inline(never)]
    pub unsafe fn int_checked<TOp: IIntOp, TFit: IFitInt>(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let divisor = w!(f, (*ip).c) as i64;
        if divisor == 0 {
            return ForgeExceptions::raise(ip, f, "System.DivideByZeroException", "divided by zero");
        }

        w!(f, (*ip).a) = TFit::fit(TOp::r#do(w!(f, (*ip).b) as i64, divisor));
        ForgeInstruction::next(ip.add(1), f)
    }

    #[inline(never)]
    pub unsafe fn not_bool<TFit: IFitInt>(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        w!(f, (*ip).a) = TFit::fit(if w!(f, (*ip).b) == 0 { 1 } else { 0 });
        ForgeInstruction::next(ip.add(1), f)
    }

    #[inline(never)]
    pub unsafe fn complement<TFit: IFitInt>(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        w!(f, (*ip).a) = TFit::fit(!(w!(f, (*ip).b) as i64));
        ForgeInstruction::next(ip.add(1), f)
    }

    // Arrays: a heap block, its header (Sweeper: kind, element width, whether they are references),
    // its length, then the elements. A handle is the block's address; null is 0.
    #[inline(never)]
    pub unsafe fn new_array<TElement: IElement>(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let length = w!(f, (*ip).b) as i64;
        if length < 0 || length > i32::MAX as i64 {
            return ForgeExceptions::raise(ip, f, "System.OutOfRangeException", "an array cannot be shorter than nothing");
        }

        let words = 2 + (((length * TElement::size() as i64) + 7) / 8);
        let block = Sweeper::allocate(f, words, Sweeper::header(Sweeper::KIND_ARRAY, (*ip).d as u32 as u64));
        *block.add(1) = length as u64;
        w!(f, (*ip).a) = block as u64;
        ForgeInstruction::next(ip.add(1), f)
    }

    #[inline(never)]
    pub unsafe fn load_element<TElement: IElement, TFit: IFitInt>(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        Self::load_element_then::<TElement, TFit, Any>(ip, f)
    }

    #[inline(always)]
    pub unsafe fn load_element_then<TElement: IElement, TFit: IFitInt, N: INext>(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let array = w!(f, (*ip).b) as *mut u64;
        let index = w!(f, (*ip).c) as i64;
        if array.is_null() || index as u64 >= *array.add(1) {
            return if array.is_null() {
                ForgeExceptions::raise(ip, f, "System.NullReferenceException", "the array was null")
            } else {
                ForgeExceptions::raise(ip, f, "System.OutOfRangeException", &ForgeExceptions::outside(index, *array.add(1) as i64, "an array"))
            };
        }

        w!(f, (*ip).a) = TFit::fit(TElement::load(array.add(2) as *mut u8, index) as i64);
        N::go(ip.add(1), f)
    }

    #[inline(never)]
    pub unsafe fn store_element<TElement: IElement>(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        Self::store_element_then::<TElement, Any>(ip, f)
    }

    #[inline(always)]
    pub unsafe fn store_element_then<TElement: IElement, N: INext>(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let array = w!(f, (*ip).b) as *mut u64;
        let index = w!(f, (*ip).c) as i64;
        if array.is_null() || index as u64 >= *array.add(1) {
            return if array.is_null() {
                ForgeExceptions::raise(ip, f, "System.NullReferenceException", "the array was null")
            } else {
                ForgeExceptions::raise(ip, f, "System.OutOfRangeException", &ForgeExceptions::outside(index, *array.add(1) as i64, "an array"))
            };
        }

        TElement::store(array.add(2) as *mut u8, index, w!(f, (*ip).d));
        N::go(ip.add(1), f)
    }

    #[inline(never)]
    pub unsafe fn array_length<TFit: IFitInt>(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        Self::array_length_then::<TFit, Any>(ip, f)
    }

    #[inline(always)]
    pub unsafe fn array_length_then<TFit: IFitInt, N: INext>(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let array = w!(f, (*ip).b) as *mut u64;
        if array.is_null() {
            return ForgeExceptions::raise(ip, f, "System.NullReferenceException", "the array was null");
        }

        w!(f, (*ip).a) = TFit::fit(*array.add(1) as i64);
        N::go(ip.add(1), f)
    }

    // A switch over cases close together: [lowest case][how many][target per value from the lowest]
    #[inline(never)]
    pub unsafe fn switch_dense(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let table = (*ip).table;
        let at = (w!(f, (*ip).b) as i64).wrapping_sub(*table) as u64;
        if at < *table.add(1) as u64 { *table.add(2 + at as usize) as *mut ForgeInstruction } else { (*ip).not_taken }
    }

    // A switch over cases far apart: [how many][case, target]..., sorted by case, found by halving
    #[inline(never)]
    pub unsafe fn switch_sparse(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let table = (*ip).table;
        let value = w!(f, (*ip).b) as i64;
        let mut low = 0i64;
        let mut high = *table - 1;
        while low <= high {
            let middle = (low + high) >> 1;
            let found = *table.add(1 + (middle * 2) as usize);
            if found == value {
                return *table.add(2 + (middle * 2) as usize) as *mut ForgeInstruction;
            }

            if found < value {
                low = middle + 1;
            } else {
                high = middle - 1;
            }
        }

        (*ip).not_taken
    }

    #[inline(never)]
    pub unsafe fn call<TFit: IFitInt, TArguments: IArguments>(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let mut next = std::ptr::null_mut();
        let g = Self::called_with::<TArguments>(ip, f, &mut next);
        if !g.is_null() {
            w!(f, (*ip).a) = TFit::fit(*g as i64);
        }

        next
    }

    #[inline(never)]
    pub unsafe fn call_real<TFit: IFitReal, TArguments: IArguments>(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let mut next = std::ptr::null_mut();
        let g = Self::called_with::<TArguments>(ip, f, &mut next);
        if !g.is_null() {
            w!(f, (*ip).a) = TFit::fit(Self::r(*g));
        }

        next
    }

    // Delegates: a heap block of their own kind, [header: its delegate type's id][target, or null][the
    // callee's descriptor]. B is the target's word (C: whether there is one), D the type, Table the callee.
    #[inline(never)]
    pub unsafe fn new_delegate(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let made = Sweeper::allocate(f, 3, Sweeper::header(Sweeper::KIND_DELEGATE, (*ip).d as u32 as u64));
        *made.add(1) = if (*ip).c != 0 { w!(f, (*ip).b) } else { 0 };
        *made.add(2) = (*ip).table as u64;
        w!(f, (*ip).a) = made as u64;
        ForgeInstruction::next(ip.add(1), f)
    }

    // Two functions are equal as C#'s delegates are: the same block, or both made from the same method on the same
    // target (`hud.onHp` twice gives two blocks that are one function). Two nulls are equal, a null and a function not.
    unsafe fn same_delegate(a: *mut u64, b: *mut u64) -> bool {
        a == b
            || (!a.is_null()
                && !b.is_null()
                && Sweeper::kind_of(*a) == Sweeper::KIND_DELEGATE
                && Sweeper::kind_of(*b) == Sweeper::KIND_DELEGATE
                && *a.add(1) == *b.add(1)
                && *a.add(2) == *b.add(2))
    }

    #[inline(never)]
    pub unsafe fn delegate_equal(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        w!(f, (*ip).a) = if Self::same_delegate(w!(f, (*ip).b) as *mut u64, w!(f, (*ip).c) as *mut u64) { 1 } else { 0 };
        ForgeInstruction::next(ip.add(1), f)
    }

    #[inline(never)]
    pub unsafe fn delegate_not_equal(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        w!(f, (*ip).a) = if Self::same_delegate(w!(f, (*ip).b) as *mut u64, w!(f, (*ip).c) as *mut u64) { 0 } else { 1 };
        ForgeInstruction::next(ip.add(1), f)
    }

    #[inline(never)]
    pub unsafe fn adapt_delegate(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let value = w!(f, (*ip).b) as *mut u64;
        if value.is_null() {
            w!(f, (*ip).a) = 0;
            return ip.add(1);
        }

        if Sweeper::kind_of(*value) != Sweeper::KIND_DELEGATE {
            return ForgeExceptions::raise(ip, f, "System.InvalidCastException", &format!("{} is not a function", ForgeDynamic::describe(value)));
        }

        Self::new_delegate(ip, f)
    }

    #[inline(never)]
    pub unsafe fn call_delegate<TFit: IFitInt>(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let mut next = std::ptr::null_mut();
        let g = Self::called_through(ip, f, &mut next);
        if !g.is_null() {
            w!(f, (*ip).a) = TFit::fit(*g as i64);
        }

        next
    }

    #[inline(never)]
    pub unsafe fn call_delegate_real<TFit: IFitReal>(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let mut next = std::ptr::null_mut();
        let g = Self::called_through(ip, f, &mut next);
        if !g.is_null() {
            w!(f, (*ip).a) = TFit::fit(Self::r(*g));
        }

        next
    }

    // A value made text (`"" + value`): its class's own ToString, as CallOverride; a null is no call, its text "null"
    #[inline(never)]
    pub unsafe fn text_override(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let site = (*ip).table as *mut ForgeCallSite;
        if w!(f, *ForgeCallSite::arguments(site)) == 0 { ip.add(1) } else { Self::call_override::<Whole>(ip, f) }
    }

    // A virtual call to a method the runtime also implements (ToString, Equals, GetHashCode): an object
    // whose class overrides it runs the override and skips the next instruction; anything else (a
    // string, an array, a class that does not override it) falls through to the next, the runtime's own
    #[inline(never)]
    pub unsafe fn call_override<TFit: IFitInt>(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let site = (*ip).table as *mut ForgeCallSite;
        let receiver = w!(f, *ForgeCallSite::arguments(site)) as *mut u64;
        if receiver.is_null() {
            return ForgeExceptions::raise(
                ip,
                f,
                "System.NullReferenceException",
                &format!("'{}' was called on a null", ForgeExceptions::name_of((*site).name)),
            );
        }

        let r#type = (*receiver & 0xFFFFFFFF) as i64;
        if Sweeper::kind_of(*receiver) != Sweeper::KIND_OBJECT
            || r#type as u64 >= (*site).target_count as u64
            || (*(*site).targets.add(r#type as usize)).is_null()
        {
            return ip.add(1);
        }

        let mut next = std::ptr::null_mut();
        let g = Self::called(ip, f, &mut next);
        if g.is_null() {
            return next;
        }

        w!(f, (*ip).a) = TFit::fit(*g as i64);
        ip.add(2)
    }

    // Control at a point the compiler proved it never reaches: the interpreter's fault
    #[inline(never)]
    pub unsafe fn unreachable(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        ForgeExceptions::raise(ip, f, "System.InvalidOperationException", "control reached an unreachable point")
    }

    // Objects: a heap block, its header (Sweeper: kind and class id, ForgeTypes), then a word per
    // field in RuntimeLayout's order. C is the word count, D the class id.
    #[inline(never)]
    pub unsafe fn new_object(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let block = Sweeper::allocate(f, (*ip).c as i64, Sweeper::header(Sweeper::KIND_OBJECT, (*ip).d as u64));
        w!(f, (*ip).a) = block as u64;
        ForgeInstruction::next(ip.add(1), f)
    }

    // A field: C is its word in the object (1 + its index). A null object is a fault.
    #[inline(never)]
    pub unsafe fn load_field<TFit: IFitInt>(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        Self::load_field_then::<TFit, Any>(ip, f)
    }

    #[inline(always)]
    pub unsafe fn load_field_then<TFit: IFitInt, N: INext>(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let target = w!(f, (*ip).b) as *mut u64;
        if target.is_null() {
            return Self::read_through_null(ip, f);
        }

        w!(f, (*ip).a) = TFit::fit(w!(target, (*ip).c) as i64);
        N::go(ip.add(1), f)
    }

    // The same of a field that takes less than a word, in a plain struct: C the bytes to it
    #[inline(never)]
    pub unsafe fn load_cell<TElement: IElement, TFit: IFitInt>(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let target = w!(f, (*ip).b) as *mut u8;
        if target.is_null() {
            return Self::read_through_null(ip, f);
        }

        w!(f, (*ip).a) = TFit::fit(TElement::load(target.offset((*ip).c as isize), 0) as i64);
        ForgeInstruction::next(ip.add(1), f)
    }

    #[inline(never)]
    pub unsafe fn store_cell<TElement: IElement>(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let target = w!(f, (*ip).b) as *mut u8;
        if target.is_null() {
            return Self::read_through_null(ip, f);
        }

        TElement::store(target.offset((*ip).c as isize), 0, w!(f, (*ip).d));
        ForgeInstruction::next(ip.add(1), f)
    }

    #[inline(never)]
    pub unsafe fn load_field_real<TFit: IFitReal>(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let target = w!(f, (*ip).b) as *mut u64;
        if target.is_null() {
            return Self::read_through_null(ip, f);
        }

        w!(f, (*ip).a) = TFit::fit(Self::r(w!(target, (*ip).c)));
        ForgeInstruction::next(ip.add(1), f)
    }

    // Stores narrow to the field's type, as the interpreter's instance writes do; D is the value's word
    #[inline(never)]
    pub unsafe fn store_field<TFit: IFitInt>(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        Self::store_field_then::<TFit, Any>(ip, f)
    }

    #[inline(always)]
    pub unsafe fn store_field_then<TFit: IFitInt, N: INext>(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let target = w!(f, (*ip).b) as *mut u64;
        if target.is_null() {
            return Self::read_through_null(ip, f);
        }

        w!(target, (*ip).c) = TFit::fit(w!(f, (*ip).d) as i64);
        N::go(ip.add(1), f)
    }

    #[inline(never)]
    pub unsafe fn store_field_real<TFit: IFitReal>(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let target = w!(f, (*ip).b) as *mut u64;
        if target.is_null() {
            return Self::read_through_null(ip, f);
        }

        w!(target, (*ip).c) = TFit::fit(Self::r(w!(f, (*ip).d)));
        ForgeInstruction::next(ip.add(1), f)
    }

    // Exceptions: a landing pad reads what was caught; a throw inside a try goes to its catch (Taken);
    // a throw with no catch here, or a rethrow, leaves the frame. Throwing null throws the runtime's
    // "an exception with no value", as the interpreter does.
    #[inline(never)]
    pub unsafe fn landing(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        w!(f, (*ip).a) = *f.add(ForgeStack::EXCEPTION_WORD);
        ForgeInstruction::next(ip.add(1), f)
    }

    #[inline(never)]
    pub unsafe fn throw_out(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let mut thrown = w!(f, (*ip).b) as *mut u64;
        if thrown.is_null() {
            thrown = ForgeExceptions::make(f, "System.Exception", "an exception with no value");
        }

        *f.add(1) = thrown as u64;
        std::ptr::null_mut()
    }

    #[inline(never)]
    pub unsafe fn throw_to(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let mut thrown = w!(f, (*ip).b) as *mut u64;
        if thrown.is_null() {
            thrown = ForgeExceptions::make(f, "System.Exception", "an exception with no value");
        }

        *f.add(ForgeStack::EXCEPTION_WORD) = thrown as u64;
        (*ip).taken
    }

    #[inline(never)]
    pub unsafe fn rethrow(_ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let mut thrown = *f.add(ForgeStack::EXCEPTION_WORD) as *mut u64;
        if thrown.is_null() {
            thrown = ForgeExceptions::make(f, "System.Exception", "an exception with no value");
        }

        *f.add(1) = thrown as u64;
        std::ptr::null_mut()
    }

    // A static field: Table is its word in the module's block for its type
    #[inline(never)]
    pub unsafe fn load_static<TFit: IFitInt>(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        w!(f, (*ip).a) = TFit::fit(*((*ip).table as *mut i64));
        ForgeInstruction::next(ip.add(1), f)
    }

    #[inline(never)]
    pub unsafe fn load_static_real<TFit: IFitReal>(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        w!(f, (*ip).a) = TFit::fit(Self::r(*((*ip).table as *mut u64)));
        ForgeInstruction::next(ip.add(1), f)
    }

    #[inline(never)]
    pub unsafe fn store_static<TFit: IFitInt>(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        *((*ip).table as *mut u64) = TFit::fit(w!(f, (*ip).d) as i64);
        ForgeInstruction::next(ip.add(1), f)
    }

    #[inline(never)]
    pub unsafe fn store_static_real<TFit: IFitReal>(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        *((*ip).table as *mut u64) = TFit::fit(Self::r(w!(f, (*ip).d)));
        ForgeInstruction::next(ip.add(1), f)
    }

    #[inline(never)]
    pub unsafe fn r#return(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        Self::return_body(ip, f)
    }

    #[inline(always)]
    pub unsafe fn return_body(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        *f = w!(f, (*ip).a);
        std::ptr::null_mut()
    }

    #[inline(never)]
    pub unsafe fn return_nothing(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        Self::return_nothing_body(ip, f)
    }

    #[inline(always)]
    pub unsafe fn return_nothing_body(_ip: *mut ForgeInstruction, _f: *mut u64) -> *mut ForgeInstruction {
        std::ptr::null_mut()
    }

    #[inline(always)]
    fn r(bits: u64) -> f64 {
        f64::from_bits(bits)
    }

    // A field read or written through a null: the fault names the field (Table holds its name's number)
    #[inline(never)]
    unsafe fn read_through_null(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        ForgeExceptions::raise(
            ip,
            f,
            "System.NullReferenceException",
            &format!("'{}' was read through a null", ForgeExceptions::name_of((*ip).table as isize as i32)),
        )
    }

    // A call: the callee's frame starts where this one ends. What it throws is thrown on from here: to
    // this instruction's catch (an invoke's unwind edge), or out of this frame. An invoke goes on to its
    // continue block (Taken), a plain call to the next instruction.
    #[inline(always)]
    unsafe fn enter<TArguments: IArguments>(
        ip: *mut ForgeInstruction,
        f: *mut u64,
        site: *mut ForgeCallSite,
        callee: *mut ForgeCallee,
    ) -> *mut u64 {
        let g = f.offset((*site).caller_frame_words as isize);
        let context = *f.add(ForgeStack::CONTEXT_WORD) as *mut ForgeContext;
        if g.offset((*callee).frame_words as isize) > (*context).end {
            return std::ptr::null_mut();
        }

        (*context).depth += 1;
        let depth = (*context).depth;
        if depth > ForgeStack::MOST_DEPTH || (depth & 31) == 0 && !ForgeStack::sufficient_execution_stack() {
            (*context).depth -= 1;
            return std::ptr::null_mut();
        }

        ForgeStack::enter(callee, g);
        *g.add(ForgeStack::CONTEXT_WORD) = context as u64;
        TArguments::copy(ip, site, f, g.offset(ForgeStack::FIRST_PARAMETER as isize));
        ForgeStack::run(callee, g);
        (*context).depth -= 1;
        g
    }

    // Finds the callee (by the receiver's class for a virtual call), runs it; null and the next
    // instruction in `next` when the call itself raised or what it called threw
    #[inline(always)]
    unsafe fn called(ip: *mut ForgeInstruction, f: *mut u64, next: &mut *mut ForgeInstruction) -> *mut u64 {
        Self::called_with::<SiteArguments>(ip, f, next)
    }

    // `Called<TArguments>` (C# overloads by type argument)
    #[inline(always)]
    unsafe fn called_with<TArguments: IArguments>(ip: *mut ForgeInstruction, f: *mut u64, next: &mut *mut ForgeInstruction) -> *mut u64 {
        ForgeLimits::tick(f);
        let site = (*ip).table as *mut ForgeCallSite;
        let mut callee = (*site).callee;
        if callee.is_null() {
            let receiver = w!(f, *ForgeCallSite::arguments(site)) as *mut u64;
            if receiver.is_null() {
                *next = Self::missing_call(ip, f, site, true);
                return std::ptr::null_mut();
            }

            let r#type = (*receiver & 0xFFFFFFFF) as i64;
            callee = if (r#type as u64) < (*site).target_count as u64 { *(*site).targets.add(r#type as usize) } else { std::ptr::null_mut() };
        }

        if callee.is_null() || (*callee).code.is_null() {
            *next = Self::missing_call(ip, f, site, false);
            return std::ptr::null_mut();
        }

        let g = Self::enter::<TArguments>(ip, f, site, callee);
        if g.is_null() {
            *next = ForgeExceptions::raise(ip, f, "System.StackOverflowException", "calls nested too deep");
            return std::ptr::null_mut();
        }

        if *g.add(1) != 0 {
            *next = ForgeExceptions::throw(ip, f, *g.add(1) as *mut u64);
            return std::ptr::null_mut();
        }

        *next = if !(*ip).taken.is_null() { (*ip).taken } else { ip.add(1) };
        g
    }

    #[inline(never)]
    unsafe fn missing_call(ip: *mut ForgeInstruction, f: *mut u64, site: *mut ForgeCallSite, is_null: bool) -> *mut ForgeInstruction {
        if is_null {
            ForgeExceptions::raise(
                ip,
                f,
                "System.NullReferenceException",
                &format!("'{}' was called on a null", ForgeExceptions::name_of((*site).name)),
            )
        } else {
            ForgeExceptions::raise(
                ip,
                f,
                "System.NotImplementedException",
                &(ForgeExceptions::UNSUPPORTED.to_string() + &ForgeExceptions::name_of((*site).name)),
            )
        }
    }

    // A delegate called: its target (when it carries one) ahead of the call's own arguments, as the
    // interpreter puts it; the site's arguments are the delegate, then those
    #[inline(always)]
    unsafe fn called_through(ip: *mut ForgeInstruction, f: *mut u64, next: &mut *mut ForgeInstruction) -> *mut u64 {
        ForgeLimits::tick(f);
        let site = (*ip).table as *mut ForgeCallSite;
        let arguments = ForgeCallSite::arguments(site);
        let made = w!(f, *arguments) as *mut u64;
        if made.is_null() || Sweeper::kind_of(*made) != Sweeper::KIND_DELEGATE {
            *next = ForgeExceptions::raise(ip, f, "System.NullReferenceException", "the delegate was null");
            return std::ptr::null_mut();
        }

        let callee = *made.add(2) as *mut ForgeCallee;
        let g = f.offset((*site).caller_frame_words as isize);
        let context = *f.add(ForgeStack::CONTEXT_WORD) as *mut ForgeContext;
        if g.offset((*callee).frame_words as isize) > (*context).end {
            *next = ForgeExceptions::raise(ip, f, "System.StackOverflowException", "calls nested too deep");
            return std::ptr::null_mut();
        }

        (*context).depth += 1;
        let depth = (*context).depth;
        if depth > ForgeStack::MOST_DEPTH || (depth & 31) == 0 && !ForgeStack::sufficient_execution_stack() {
            (*context).depth -= 1;
            *next = ForgeExceptions::raise(ip, f, "System.StackOverflowException", "calls nested too deep");
            return std::ptr::null_mut();
        }

        ForgeStack::enter(callee, g);
        *g.add(ForgeStack::CONTEXT_WORD) = context as u64;
        let mut at = ForgeStack::FIRST_PARAMETER as usize;
        if *made.add(1) != 0 {
            *g.add(at) = *made.add(1);
            at += 1;
        }

        for i in 1..(*site).argument_count as usize {
            *g.add(at) = w!(f, *arguments.add(i));
            at += 1;
        }

        ForgeStack::run(callee, g);
        (*context).depth -= 1;
        if *g.add(1) != 0 {
            *next = ForgeExceptions::throw(ip, f, *g.add(1) as *mut u64);
            return std::ptr::null_mut();
        }

        *next = if !(*ip).taken.is_null() { (*ip).taken } else { ip.add(1) };
        g
    }
}
