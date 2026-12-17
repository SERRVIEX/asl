use std::sync::{Arc, OnceLock};

use super::asl_domains::ASLDomains;
use crate::forge::forge_gate::ForgeGate;
use crate::forge::forge_limits::ForgeLimits;
use crate::forge::forge_runtime::ForgeStack;
use crate::forge::sweeper::Sweeper;

static APPROVED_DOMAINS: OnceLock<Arc<ASLDomains>> = OnceLock::new();

/// Settings for every script in the process together.
pub struct ASLRuntime;

impl ASLRuntime {
    /// What [`memory_limit`](ASLRuntime::memory_limit) is until the host sets it: 1 GB.
    pub const DEFAULT_MEMORY: i64 = 1 << 30;

    /// The ceiling [`memory_limit`](ASLRuntime::memory_limit) never goes above: 64 GB. A server host with the memory
    /// can raise the limit that far; a phone or a desktop app keeps the default.
    pub const MOST_MEMORY: i64 = 64 << 30;

    /// The most memory all scripts together may hold: 1 GB until the host sets it, 64 GB at most.
    ///
    /// A script past its own [`ASLOptions::memory_limit`](super::asl_options::ASLOptions::memory_limit) is stopped; this is the backstop for
    /// all of them at once, so a runaway script — or a host that set no limit — cannot take the machine
    /// with it.
    pub fn memory_limit() -> i64 {
        ForgeLimits::heap_limit()
    }

    /// Sets the most memory all scripts together may hold (kept between 1 MB and [`MOST_MEMORY`](ASLRuntime::MOST_MEMORY)).
    pub fn set_memory_limit(value: i64) {
        ForgeLimits::set_heap_limit(value.clamp(1 << 20, ASLRuntime::MOST_MEMORY));
    }

    /// The domains every script's `fetch` may reach, unless its [`ASLOptions::approved_domains`](super::asl_options::ASLOptions::approved_domains)
    /// says otherwise: empty until the host program approves some (`ASLRuntime::approved_domains().approve(&["api.example.com"])`).
    /// Read at each request, so a change applies to scripts already running.
    pub fn approved_domains() -> Arc<ASLDomains> {
        APPROVED_DOMAINS.get_or_init(|| Arc::new(ASLDomains::new(&[]))).clone()
    }

    /// The memory all scripts hold now, as of the last collection.
    pub fn live() -> i64 {
        Sweeper::live()
    }

    /// How many collections have run.
    pub fn collections() -> i32 {
        Sweeper::collections()
    }

    /// Every byte scripts have allocated since the process started.
    pub fn allocated() -> i64 {
        Sweeper::allocated()
    }

    /// Time a host function spent on the host's own work (a resource loaded the first time it is used): not
    /// counted against the time limit of the call running on this thread, whose deadline moves on by it. Nothing when
    /// no call is running here or its clock has not started yet (a call's clock starts at its first look, so what came
    /// before is not counted anyway).
    ///
    /// Only the host says what is its own: a script cannot excuse its own time. Kept for work done once (a first
    /// load), never for what a script can repeat at will, or a loop over it would never be stopped.
    pub fn excuse(spent: std::time::Duration) {
        ForgeLimits::excuse(spent);
    }

    /// Collects now, preserving suspended script frames when called from a host callback.
    pub fn collect() {
        let _gate = ForgeGate::enter();
        // SAFETY: the gate is held and the current host callback records its suspended caller.
        unsafe { Sweeper::collect_shapes(ForgeStack::calling()) };
    }
}
