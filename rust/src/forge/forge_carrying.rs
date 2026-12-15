use std::collections::{HashMap, HashSet};

use crate::forge::forge_instruction::ForgeHandler;
use crate::forge::forge_ops::*;
use crate::forge::forge_runtime::ForgeGlobal;

/// Each arithmetic, compare and branch handler's form with its second operand a constant the
/// instruction carries (ForgeOps' `int_k`, `real_k`...): what ForgeCompiler lowers `n - 1` and `n <= 0` to.
pub struct ForgeCarrying;

struct ForgeCarryingStatics {
    carrying: Option<HashMap<usize, (ForgeHandler, bool)>>,
    real: Option<HashSet<usize>>,
}

static STATICS: ForgeGlobal<ForgeCarryingStatics> = ForgeGlobal::new(|| ForgeCarryingStatics { carrying: None, real: None });

impl ForgeCarrying {
    /// The carrying form of a handler and whether its constant is a real, or None when it has none.
    pub fn of(handler: ForgeHandler) -> (Option<ForgeHandler>, bool) {
        Self::make();
        unsafe {
            match (*STATICS.get()).carrying.as_ref().unwrap().get(&(handler as usize)) {
                Some(&(carrying, real)) => (Some(carrying), real),
                None => (None, false),
            }
        }
    }

    /// Whether a carrying handler's constant is a real (its bits in Table) rather than an integer (in D).
    pub fn is_real(carrying: ForgeHandler) -> bool {
        Self::make();
        unsafe { (*STATICS.get()).real.as_ref().unwrap().contains(&(carrying as usize)) }
    }

    fn make() {
        unsafe {
            let s = STATICS.get();
            if (*s).carrying.is_some() {
                return;
            }

            (*s).carrying = Some(HashMap::new());
            (*s).real = Some(HashSet::new());
        }

        macro_rules! ints {
            ($($op:ident),*) => {
                $(
                    Self::add(ForgeOps::int::<$op, Int32Wide>, ForgeOps::int_k::<$op, Int32Wide>, false);
                    Self::add(ForgeOps::int::<$op, ByteWide>, ForgeOps::int_k::<$op, ByteWide>, false);
                    Self::add(ForgeOps::int::<$op, Whole>, ForgeOps::int_k::<$op, Whole>, false);
                )*
            };
        }

        macro_rules! reals {
            ($($op:ident),*) => {
                $(
                    Self::add(ForgeOps::real::<$op, Single32>, ForgeOps::real_k::<$op, Single32>, true);
                    Self::add(ForgeOps::real::<$op, Double64>, ForgeOps::real_k::<$op, Double64>, true);
                )*
            };
        }

        macro_rules! int_tests {
            ($($test:ident),*) => {
                $(
                    Self::add(ForgeOps::compare_int::<$test, Int32Wide>, ForgeOps::compare_int_k::<$test, Int32Wide>, false);
                    Self::add(ForgeOps::compare_int::<$test, ByteWide>, ForgeOps::compare_int_k::<$test, ByteWide>, false);
                    Self::add(ForgeOps::compare_int::<$test, Whole>, ForgeOps::compare_int_k::<$test, Whole>, false);
                    Self::add(ForgeOps::branch_int::<$test>, ForgeOps::branch_int_k::<$test>, false);
                )*
            };
        }

        macro_rules! real_tests {
            ($($test:ident),*) => {
                $(
                    Self::add(ForgeOps::compare_real::<$test, Int32Wide>, ForgeOps::compare_real_k::<$test, Int32Wide>, true);
                    Self::add(ForgeOps::compare_real::<$test, ByteWide>, ForgeOps::compare_real_k::<$test, ByteWide>, true);
                    Self::add(ForgeOps::compare_real::<$test, Whole>, ForgeOps::compare_real_k::<$test, Whole>, true);
                    Self::add(ForgeOps::branch_real::<$test>, ForgeOps::branch_real_k::<$test>, true);
                )*
            };
        }

        ints!(AddI, SubI, MulI, AndI, OrI, XorI, ShlI, Shl32, ShrI, Shr32, UshrI, Ushr32);
        reals!(AddR, SubR, MulR, DivR, RemR);
        int_tests!(LtI, LeI, GtI, GeI, EqI, NeI);
        real_tests!(LtR, LeR, GtR, GeR, EqR, NeR);
    }

    fn add(handler: ForgeHandler, carrying: ForgeHandler, real: bool) {
        unsafe {
            let s = STATICS.get();
            (*s).carrying.as_mut().unwrap().insert(handler as usize, (carrying, real));
            if real {
                (*s).real.as_mut().unwrap().insert(carrying as usize);
            }
        }
    }
}
