use crate::forge::sweeper::Sweeper;

/// What Forge's heap (Sweeper) has done, for a host that wants to watch it.
pub struct ForgeStats;

impl ForgeStats {
    /// Every byte scripts have allocated since the process started.
    pub fn allocated_bytes() -> i64 {
        Sweeper::allocated()
    }

    /// The number of script heap allocations; a contiguous struct array counts as one.
    pub fn allocations() -> i64 {
        Sweeper::allocations()
    }

    /// The bytes held after the last collection.
    pub fn live_bytes() -> i64 {
        Sweeper::live()
    }

    /// The most bytes held after any collection.
    pub fn peak_live_bytes() -> i64 {
        Sweeper::peak_live()
    }

    /// How many collections have run.
    pub fn collections() -> i32 {
        Sweeper::collections()
    }
}
