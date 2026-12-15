use std::collections::HashMap;

use crate::forge::forge_instruction::ForgeHandler;
use crate::forge::forge_ops::*;
use crate::forge::forge_runtime::ForgeGlobal;

/// Each branch with the time limit's tick in it, by the branch: a loop's back edge counts its
/// time with no instruction of its own (ForgeCompiler merges a Tick into the branch after it).
pub struct ForgeTicking;

static TICKING: ForgeGlobal<HashMap<usize, ForgeHandler>> = ForgeGlobal::new(ForgeTicking::make);

impl ForgeTicking {
    /// The ticking form of a branch handler, or None when it has none.
    pub fn of(handler: ForgeHandler) -> Option<ForgeHandler> {
        unsafe { (*TICKING.get()).get(&(handler as usize)).copied() }
    }

    fn make() -> HashMap<usize, ForgeHandler> {
        let mut ticking: HashMap<usize, ForgeHandler> = HashMap::new();
        let mut add = |branch: ForgeHandler, tick: ForgeHandler| {
            ticking.insert(branch as usize, tick);
        };

        add(ForgeOps::jump, ForgeOps::jump_tick);
        add(ForgeOps::branch_if, ForgeOps::branch_if_tick);
        macro_rules! tests {
            ($branch:ident, $tick:ident, $($test:ident),*) => {
                $( add(ForgeOps::$branch::<$test>, ForgeOps::$tick::<$test>); )*
            };
        }

        tests!(branch_int, branch_int_tick, LtI, LeI, GtI, GeI, EqI, NeI);
        tests!(branch_real, branch_real_tick, LtR, LeR, GtR, GeR, EqR, NeR);
        tests!(branch_int_k, branch_int_k_tick, LtI, LeI, GtI, GeI, EqI, NeI);
        tests!(branch_real_k, branch_real_k_tick, LtR, LeR, GtR, GeR, EqR, NeR);
        ticking
    }
}
