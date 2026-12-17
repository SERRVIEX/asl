use crate::forge::forge_exceptions::ForgeExceptions;
use crate::forge::forge_instruction::ForgeInstruction;
use crate::forge::forge_ops::{IElement, IFitInt, IFitReal};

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
    #[inline(never)]
    pub unsafe fn load<TFit: IFitInt>(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let target = Self::element(ip, f);
        if target.is_null() {
            return Self::fault(ip, f);
        }

        w!(f, (*ip).a) = TFit::fit(*target.offset((*ip).d as isize) as i64);
        ForgeInstruction::next(ip.add(1), f)
    }

    #[inline(never)]
    pub unsafe fn load_real<TFit: IFitReal>(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let target = Self::element(ip, f);
        if target.is_null() {
            return Self::fault(ip, f);
        }

        w!(f, (*ip).a) = TFit::fit(f64::from_bits(*target.offset((*ip).d as isize)));
        ForgeInstruction::next(ip.add(1), f)
    }

    // The same of a field that takes less than a word, in a plain struct the object holds: D the bytes to it
    #[inline(never)]
    pub unsafe fn load_cell<TElement: IElement, TFit: IFitInt>(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let target = Self::element(ip, f) as *mut u8;
        if target.is_null() {
            return Self::fault(ip, f);
        }

        w!(f, (*ip).a) = TFit::fit(TElement::load(target.offset((*ip).d as isize), 0) as i64);
        ForgeInstruction::next(ip.add(1), f)
    }

    // The same of an array of plain structs: D how many bytes on the field is from the word before the element, Table the
    // bytes of each. An element is never null
    #[inline(never)]
    pub unsafe fn load_inside<TElement: IElement, TFit: IFitInt>(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let at = Self::inside(ip, f);
        if at.is_null() {
            return Self::fault(ip, f);
        }

        w!(f, (*ip).a) = TFit::fit(TElement::load(at, 0) as i64);
        ForgeInstruction::next(ip.add(1), f)
    }

    #[inline(never)]
    pub unsafe fn load_inside_real<TFit: IFitReal>(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let at = Self::inside(ip, f);
        if at.is_null() {
            return Self::fault(ip, f);
        }

        w!(f, (*ip).a) = TFit::fit(*(at as *const f64));
        ForgeInstruction::next(ip.add(1), f)
    }

    // Where the field is in the element, or null when the array or the index is not there
    #[inline(always)]
    unsafe fn inside(ip: *mut ForgeInstruction, f: *mut u64) -> *mut u8 {
        let array = w!(f, (*ip).b) as *mut u64;
        let index = w!(f, (*ip).c) as i64;
        if array.is_null() || index as u64 >= *array.add(1) {
            return std::ptr::null_mut();
        }

        (array.add(1) as *mut u8).offset(index as isize * (*ip).table as isize + (*ip).d as isize)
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
