use crate::bytecode::bytecode_type::{BytecodeType, BytecodeTypeKind};
use crate::forge::forge_arrays::ForgeArrays;
use crate::forge::forge_casts::ForgeCasts;
use crate::forge::forge_dynamic::ForgeDynamic;
use crate::forge::forge_exceptions::ForgeExceptions;
use crate::forge::forge_instruction::ForgeInstruction;
use crate::forge::forge_limits::ForgeLimits;
use crate::forge::forge_ops::{IElement, SingleElement};
use crate::forge::forge_runtime::bridge;
use crate::forge::sweeper::Sweeper;
use crate::semantics::r#type::ASLType;

/// Bulk primitive operations implemented by precompiled interpreter handlers.
pub struct ForgeBulk;

// A frame word (`frame[i]`)
macro_rules! w {
    ($f:expr, $i:expr) => {
        *$f.offset(($i) as isize)
    };
}

/// An array element filled in bulk: its value is the low bytes of the frame word.
pub trait IBulkFill: Copy {
    fn of(bits: u64) -> Self;
}

impl IBulkFill for u8 {
    #[inline(always)]
    fn of(bits: u64) -> u8 {
        bits as u8
    }
}

impl IBulkFill for u32 {
    #[inline(always)]
    fn of(bits: u64) -> u32 {
        bits as u32
    }
}

impl IBulkFill for u64 {
    #[inline(always)]
    fn of(bits: u64) -> u64 {
        bits
    }
}

impl ForgeBulk {
    // CopyItems: A whether the first D items of the array B were copied into the array C. False for structs, each copied
    // as its own, and for arrays too short or of two kinds: the library's loop says what is wrong with them
    #[inline(never)]
    pub unsafe fn copy_items(ip: *mut ForgeInstruction, frame: *mut u64) -> *mut ForgeInstruction {
        let from = w!(frame, (*ip).b) as *mut u64;
        let into = w!(frame, (*ip).c) as *mut u64;
        let count = w!(frame, (*ip).d) as i32;
        let whole = !from.is_null() && !into.is_null() && *from as u32 == *into as u32 && count >= 0
            && count as u64 <= *from.add(1) && count as u64 <= *into.add(1)
            && !Self::holds_structs(&ForgeArrays::element(from));
        if whole {
            let width = (*from as u32 & 0xFF) as usize;
            let (data, to) = (from.add(2) as *const u8, into.add(2) as *mut u8);
            let mut at = 0;
            while at < count {
                let some = ForgeLimits::TICKS.min(count - at);
                ForgeLimits::charge(frame, some);
                std::ptr::copy(data.add(at as usize * width), to.add(at as usize * width), some as usize * width);
                at += some;
            }
        }

        w!(frame, (*ip).a) = whole as u64;
        ForgeInstruction::next(ip.add(1), frame)
    }

    // A struct, or one that may be null
    fn holds_structs(element: &ASLType) -> bool {
        let held = bridge::nullable(element).map(|nullable| nullable.element());
        BytecodeType::of(Some(held.as_ref().unwrap_or(element))).kind == BytecodeTypeKind::Struct
    }

    // The standard library's fill loop has no callbacks or allocations. The slice fill lets the
    // compiler use its vectorized memory operation without generating any ASL machine code.
    // Work is charged in bounded chunks, so large arrays cannot hide cancellation or a deadline.
    #[inline(never)]
    pub unsafe fn fill<T: IBulkFill>(ip: *mut ForgeInstruction, frame: *mut u64) -> *mut ForgeInstruction {
        let array = w!(frame, (*ip).b) as *mut u64;
        if array.is_null() {
            return ForgeExceptions::raise(ip, frame, "System.NullReferenceException", "the array was null");
        }

        let mut bits = w!(frame, (*ip).c);
        if (*ip).d != 0 {
            bits = (f64::from_bits(bits) as f32).to_bits() as u64;
        }

        let value = T::of(bits);
        let length = *array.add(1) as i32;
        let data = array.add(2) as *mut T;
        ForgeLimits::tick(frame); // the replaced direct call
        let mut at = 0;
        while at < length {
            let count = ForgeLimits::TICKS.min(length - at);
            ForgeLimits::charge(frame, count);
            std::slice::from_raw_parts_mut(data.add(at as usize), count as usize).fill(value);
            at += count;
        }

        w!(frame, (*ip).a) = array as u64;
        ForgeInstruction::next(ip.add(1), frame)
    }

    // Only the primitive specializations of the library methods reach these handlers. Their
    // reference and struct versions keep the ordinary loops and their element-copy semantics.
    // Table carries the array's declared element metadata as immediate bits, not a table address.
    #[inline(never)]
    pub unsafe fn slice<TCopy: IBulkCopy>(ip: *mut ForgeInstruction, frame: *mut u64) -> *mut ForgeInstruction {
        ForgeLimits::tick(frame);
        let array = w!(frame, (*ip).b) as *mut u64;
        if array.is_null() {
            return ForgeExceptions::raise(ip, frame, "System.NullReferenceException", "the array was null");
        }

        let length = *array.add(1) as i32;
        ForgeLimits::tick(frame); // the first call to place
        let from = Self::place(w!(frame, (*ip).c) as i32, length);
        // The library's `end = int.maxValue` parameter is any, unlike its literal-default int
        // start. Its body converts end to int only after reading the array and computing from.
        // Match that ordinary Unbox exactly, including null, enum boxes and invalid arguments.
        let boxed_end = w!(frame, (*ip).d) as *mut u64;
        let mut end = 0;
        if !boxed_end.is_null() {
            if Sweeper::kind_of(*boxed_end) != Sweeper::KIND_BOX {
                return ForgeExceptions::raise(ip, frame, "System.InvalidCastException", "the value was not boxed");
            }

            if (*boxed_end as u32 & ForgeCasts::BOX_TAG) == ForgeCasts::BOX_TAG {
                match ForgeDynamic::fit_number(boxed_end, BytecodeTypeKind::I32, false) {
                    Some(fitted) => end = fitted as i32,
                    None => {
                        return ForgeExceptions::raise(
                            ip,
                            frame,
                            "System.InvalidCastException",
                            &format!("{} is not an int", ForgeDynamic::describe(boxed_end)),
                        )
                    }
                }
            } else {
                end = *boxed_end.add(1) as i32;
            }
        }

        ForgeLimits::tick(frame); // the second call to place
        let to = Self::place(end, length);
        let count = (to - from).max(0);
        let made = Self::allocate::<TCopy>(ip, frame, count);
        Self::copy::<TCopy>(
            frame,
            (array.add(2) as *mut u8).offset(from as isize * TCopy::SIZE as isize),
            made.add(2) as *mut u8,
            count,
        );
        ForgeInstruction::next(ip.add(1), frame)
    }

    #[inline(never)]
    pub unsafe fn concat<TCopy: IBulkCopy>(ip: *mut ForgeInstruction, frame: *mut u64) -> *mut ForgeInstruction {
        ForgeLimits::tick(frame);
        let array = w!(frame, (*ip).b) as *mut u64;
        let more = w!(frame, (*ip).c) as *mut u64;
        if array.is_null() || more.is_null() {
            return ForgeExceptions::raise(ip, frame, "System.NullReferenceException", "the array was null");
        }

        let first = *array.add(1) as i32;
        let second = *more.add(1) as i32;
        // The library adds two int lengths before ArrayNew checks the result. Keep its wrapping
        // arithmetic and its exception, including when the total exceeds int.MaxValue.
        let length = first.wrapping_add(second);
        if length < 0 {
            return ForgeExceptions::raise(ip, frame, "System.OutOfRangeException", "an array cannot be shorter than nothing");
        }

        let made = Self::allocate::<TCopy>(ip, frame, length);
        let data = made.add(2) as *mut u8;
        Self::copy::<TCopy>(frame, array.add(2) as *mut u8, data, first);
        Self::copy::<TCopy>(frame, more.add(2) as *mut u8, data.offset(first as isize * TCopy::SIZE as isize), second);
        ForgeInstruction::next(ip.add(1), frame)
    }

    #[inline(always)]
    fn place(at: i32, length: i32) -> i32 {
        if at < 0 {
            0.max(length.wrapping_add(at))
        } else {
            at.min(length)
        }
    }

    unsafe fn allocate<TCopy: IBulkCopy>(ip: *mut ForgeInstruction, frame: *mut u64, length: i32) -> *mut u64 {
        let words = 2 + ((length as i64 * TCopy::SIZE as i64 + 7) / 8);
        // Source arguments remain in the caller's traced frame while allocation may collect.
        // Publish the result immediately; copying does not allocate or invoke script callbacks.
        let made = Sweeper::allocate(frame, words, Sweeper::header(Sweeper::KIND_ARRAY, (*ip).table as usize as u32 as u64));
        *made.add(1) = length as u64;
        w!(frame, (*ip).a) = made as u64;
        made
    }

    unsafe fn copy<TCopy: IBulkCopy>(frame: *mut u64, source: *mut u8, destination: *mut u8, length: i32) {
        let mut at = 0;
        while at < length {
            let count = ForgeLimits::TICKS.min(length - at);
            ForgeLimits::charge(frame, count);
            let offset = at as isize * TCopy::SIZE as isize;
            TCopy::copy(source.offset(offset), destination.offset(offset), count);
            at += count;
        }
    }
}

/// How a bulk copy moves a primitive array's elements.
pub trait IBulkCopy {
    const SIZE: i32;
    unsafe fn copy(source: *mut u8, destination: *mut u8, count: i32);
}

pub struct BulkByteCopy;
impl IBulkCopy for BulkByteCopy {
    const SIZE: i32 = 1;
    #[inline(always)]
    unsafe fn copy(source: *mut u8, destination: *mut u8, count: i32) {
        std::ptr::copy(source, destination, count as usize);
    }
}

pub struct BulkIntCopy;
impl IBulkCopy for BulkIntCopy {
    const SIZE: i32 = 4;
    #[inline(always)]
    unsafe fn copy(source: *mut u8, destination: *mut u8, count: i32) {
        std::ptr::copy(source, destination, count as usize * 4);
    }
}

pub struct BulkLongCopy;
impl IBulkCopy for BulkLongCopy {
    const SIZE: i32 = 8;
    #[inline(always)]
    unsafe fn copy(source: *mut u8, destination: *mut u8, count: i32) {
        std::ptr::copy(source, destination, count as usize * 8);
    }
}

pub struct BulkSingleCopy;
impl IBulkCopy for BulkSingleCopy {
    const SIZE: i32 = 4;
    unsafe fn copy(source: *mut u8, destination: *mut u8, count: i32) {
        // ASL loads a float into a double-valued frame slot, then narrows it on store. Use the
        // same conversions, including their treatment of NaN payloads and signed zero.
        for i in 0..count as i64 {
            SingleElement::store(destination, i, SingleElement::load(source, i));
        }
    }
}
