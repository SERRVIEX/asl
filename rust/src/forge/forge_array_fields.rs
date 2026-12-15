use crate::forge::forge_exceptions::ForgeExceptions;
use crate::forge::forge_instruction::ForgeInstruction;
use crate::forge::forge_ops::{IFitInt, IFitReal};

/// A checked array element followed by a numeric field read, without an intermediate frame word.
pub struct ForgeArrayFields;

// A frame word (`f[i]`)
macro_rules! w {
    ($f:expr, $i:expr) => {
        *$f.offset(($i) as isize)
    };
}

impl ForgeArrayFields {
    // B is the array, C its index, D the field word; Table keeps the original field's fault name.
    pub unsafe fn load<TFit: IFitInt>(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let target = Self::element(ip, f);
        if target.is_null() {
            return Self::fault(ip, f);
        }

        w!(f, (*ip).a) = TFit::fit(*target.offset((*ip).d as isize) as i64);
        ForgeInstruction::next(ip.add(1), f)
    }

    pub unsafe fn load_real<TFit: IFitReal>(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let target = Self::element(ip, f);
        if target.is_null() {
            return Self::fault(ip, f);
        }

        w!(f, (*ip).a) = TFit::fit(f64::from_bits(*target.offset((*ip).d as isize)));
        ForgeInstruction::next(ip.add(1), f)
    }

    // The element, or null when the array, the index or the element is not there (Fault says which)
    #[inline(always)]
    unsafe fn element(ip: *mut ForgeInstruction, f: *mut u64) -> *mut u64 {
        let array = w!(f, (*ip).b) as *mut u64;
        let index = w!(f, (*ip).c) as i64;
        if array.is_null() || index as u64 >= *array.add(1) {
            return std::ptr::null_mut();
        }

        *array.add(2 + index as usize) as *mut u64
    }

    // The fault of the first check that failed, in the original instructions' order
    #[inline(never)]
    unsafe fn fault(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let array = w!(f, (*ip).b) as *mut u64;
        let index = w!(f, (*ip).c) as i64;
        if array.is_null() {
            return ForgeExceptions::raise(ip, f, "System.NullReferenceException", "the array was null");
        }

        if index as u64 >= *array.add(1) {
            return ForgeExceptions::raise(ip, f, "System.OutOfRangeException", &ForgeExceptions::outside(index, *array.add(1) as i64, "an array"));
        }

        ForgeExceptions::raise(
            ip,
            f,
            "System.NullReferenceException",
            &format!("'{}' was read through a null", ForgeExceptions::name_of((*ip).table as isize as i32)),
        )
    }
}
