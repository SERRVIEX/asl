//! Sorting what needs no script to compare: numbers and text in their own order (`System.Arrays.sortItems`), and the
//! order a list's keys give it (`System.Collections.Sorting.orderOf`). Anything else is sorted by the library (`List.sort`).

use std::cmp::Ordering;

use crate::forge::forge_arrays::ForgeArrays;
use crate::forge::forge_instruction::ForgeInstruction;
use crate::forge::forge_library::ForgeLibrary;
use crate::forge::forge_strings::ForgeStrings;
use crate::semantics::r#type::TypeKind;

pub struct ForgeSorting;

impl ForgeSorting {
    // SortItems: A whether the first C items of the array B were sorted, in their own order; false for items only a
    // script can order
    #[inline(never)]
    pub unsafe fn sort_items(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let array = *f.offset((*ip).b as isize) as *mut u64;
        let count = *f.offset((*ip).c as isize) as i32;
        *f.offset((*ip).a as isize) = Self::sorted(array, count) as u64;
        ip.add(1)
    }

    unsafe fn sorted(array: *mut u64, count: i32) -> bool {
        if array.is_null() || count < 0 || count as u64 > *array.add(1) {
            return false;
        }
        let (items, count) = (array.add(2), count as usize);
        match ForgeArrays::element(array).kind() {
            TypeKind::Int => std::slice::from_raw_parts_mut(items as *mut i32, count).sort_unstable(),
            TypeKind::Long => std::slice::from_raw_parts_mut(items as *mut i64, count).sort_unstable(),
            TypeKind::Byte => std::slice::from_raw_parts_mut(items as *mut u8, count).sort_unstable(),
            TypeKind::Float => std::slice::from_raw_parts_mut(items as *mut f32, count).sort_by(|a, b| Self::compare(*a as f64, *b as f64)),
            TypeKind::Double => std::slice::from_raw_parts_mut(items as *mut f64, count).sort_by(|a, b| Self::compare(*a, *b)),
            // Text by its characters, null first
            TypeKind::String => std::slice::from_raw_parts_mut(items as *mut *mut u64, count).sort_by(|a, b| match (a.is_null(), b.is_null()) {
                (false, false) => ForgeStrings::span(*a).cmp(ForgeStrings::span(*b)),
                (a, b) => b.cmp(&a),
            }),
            _ => return false,
        }
        true
    }

    // OrderOf: A where each item goes by its key (the double[] B), least first, or greatest first when C: the items'
    // indexes in order, in an int[]. Equal keys keep their order
    #[inline(never)]
    pub unsafe fn order_of(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let array = *f.offset((*ip).b as isize) as *mut u64;
        let descending = *f.offset((*ip).c as isize) & 1 != 0;
        if array.is_null() {
            return ForgeLibrary::no_array(ip, f);
        }
        let keys = std::slice::from_raw_parts(array.add(2) as *const f64, *array.add(1) as usize);
        let mut order: Vec<(f64, i32)> = keys.iter().enumerate().map(|(i, &key)| (key, i as i32)).collect();
        if descending {
            order.sort_by(|a, b| Self::compare(b.0, a.0));
        } else {
            order.sort_by(|a, b| Self::compare(a.0, b.0));
        }
        let indexes: Vec<i32> = order.iter().map(|o| o.1).collect();
        *f.offset((*ip).a as isize) = ForgeLibrary::new_ints(f, &indexes) as u64;
        ip.add(1)
    }

    // double.CompareTo: NaN first, and equal to itself
    #[inline(always)]
    fn compare(a: f64, b: f64) -> Ordering {
        a.partial_cmp(&b).unwrap_or_else(|| b.is_nan().cmp(&a.is_nan()))
    }
}
