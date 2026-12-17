// The statics live behind raw pointers, as the C#'s static fields; read and written in place
#![allow(dangerous_implicit_autorefs)]

use std::sync::atomic::{AtomicI32, AtomicPtr, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::forge::forge_runtime::{ForgeCallee, ForgeContext, ForgeGlobal, ForgeStack};
use crate::forge::sweeper::Sweeper;
use crate::scripting::asl_exception::{ASLLimit, ASLLimitException};
use crate::scripting::asl_runtime::ASLRuntime;

/// What each script may spend, and what it has: memory and time.
///
/// Every script (every module) is an owner, numbered from 1: its number rides in the top bits of every
/// heap block it makes ([`Sweeper::OWNER_SHIFT`]), so a collection knows what each one holds,
/// and allocation knows what each one made since. Past its limit a collection runs first, and if that
/// does not bring it under, the script is stopped.
///
/// Time is counted down on calls and on every jump back to a loop's start; every few thousand ticks the
/// clock and the host's cancel are looked at. A stop is an [`ASLLimitException`] thrown straight out to
/// the host (a panic carrying it): the script cannot catch it (a runaway would catch its own stop), and
/// the call that let it in puts Forge's state back as it was.
pub struct ForgeLimits;

struct ForgeLimitsStatics {
    next_owner: i32,
    heap_limit: i64,
}

static STATICS: ForgeGlobal<ForgeLimitsStatics> =
    ForgeGlobal::new(|| ForgeLimitsStatics { next_owner: 1, heap_limit: ASLRuntime::DEFAULT_MEMORY });

// Owner IDs remain 16-bit, but a process with a few scripts should not allocate and clear
// accounting for all 65,536 possible owners. Pages never move: a concurrent Cancel keeps
// writing the same storage even when another thread creates more scripts.
const PAGE_SHIFT: u32 = 8;
const PAGE_SIZE: usize = 1 << PAGE_SHIFT;
const PAGE_MASK: i32 = PAGE_SIZE as i32 - 1;
const PAGE_COUNT: usize = (ForgeLimits::MOST_OWNERS as usize + 1) / PAGE_SIZE;

struct OwnerPage {
    limit: [i64; PAGE_SIZE],
    time_limit: [i64; PAGE_SIZE],
    live: [i64; PAGE_SIZE],
    since: [i64; PAGE_SIZE],

    // What the host's cancel writes from any thread
    cancelled: [AtomicI32; PAGE_SIZE],
}

#[allow(clippy::declare_interior_mutable_const)]
const NO_PAGE: AtomicPtr<OwnerPage> = AtomicPtr::new(std::ptr::null_mut());
static PAGES: [AtomicPtr<OwnerPage>; PAGE_COUNT] = [NO_PAGE; PAGE_COUNT];

// The owner numbers given back
static FREE_OWNERS: Mutex<Vec<i32>> = Mutex::new(Vec::new());

// Stopwatch timestamps: nanoseconds since Forge first read the clock
static EPOCH: OnceLock<Instant> = OnceLock::new();
const FREQUENCY: i64 = 1_000_000_000;

fn timestamp() -> i64 {
    EPOCH.get_or_init(Instant::now).elapsed().as_nanos() as i64
}

// An owner's page and its place in it. Owner zero is used by host allocations even before the first script exists,
// so a page is made the first time it is asked for (the C# makes page zero up front and the others in Take); a page,
// once made, is never freed or moved
#[inline(always)]
fn page(owner: i32) -> (*mut OwnerPage, usize) {
    let page = PAGES[(owner >> PAGE_SHIFT) as usize].load(Ordering::Acquire);
    let page = if page.is_null() { make_page(owner) } else { page };
    (page, (owner & PAGE_MASK) as usize)
}

#[cold]
#[inline(never)]
fn make_page(owner: i32) -> *mut OwnerPage {
    let made = Box::into_raw(Box::new(OwnerPage {
        limit: [0; PAGE_SIZE],
        time_limit: [0; PAGE_SIZE],
        live: [0; PAGE_SIZE],
        since: [0; PAGE_SIZE],
        cancelled: [const { AtomicI32::new(0) }; PAGE_SIZE],
    }));
    match PAGES[(owner >> PAGE_SHIFT) as usize].compare_exchange(std::ptr::null_mut(), made, Ordering::AcqRel, Ordering::Acquire) {
        Ok(_) => made,
        Err(existing) => {
            // Another thread made it first: its page is the one
            drop(unsafe { Box::from_raw(made) });
            existing
        }
    }
}

fn ticks_of(time: Duration) -> i64 {
    if time.is_zero() {
        0
    } else {
        (time.as_secs_f64() * FREQUENCY as f64) as i64
    }
}

impl ForgeLimits {
    /// Ticks between looks at the clock: a few microseconds of script at most.
    pub const TICKS: i32 = 4096;

    /// The most owners alive at once (16 bits of the header).
    pub const MOST_OWNERS: i32 = 65535;

    /// The most all scripts together may hold (see `ASLRuntime.MemoryLimit`).
    pub fn heap_limit() -> i64 {
        unsafe { (*STATICS.get()).heap_limit }
    }

    /// Sets [`heap_limit`](ForgeLimits::heap_limit).
    pub fn set_heap_limit(value: i64) {
        Sweeper::rebudget();
        unsafe { (*STATICS.get()).heap_limit = value };
    }

    /// A new owner, with its limits: its number.
    ///
    /// `memory`: bytes it may hold, 0 for no limit of its own. `time`: how long one call into it may run,
    /// or zero for no limit.
    pub fn take(memory: i64, time: Duration) -> i32 {
        let owner = {
            let mut free = FREE_OWNERS.lock().unwrap_or_else(|e| e.into_inner());
            match free.pop() {
                Some(owner) => owner,
                None => unsafe {
                    let s = STATICS.get();
                    if (*s).next_owner > ForgeLimits::MOST_OWNERS {
                        drop(free);
                        panic!("more than {} scripts alive at once", ForgeLimits::MOST_OWNERS);
                    }

                    let owner = (*s).next_owner;
                    (*s).next_owner += 1;
                    page(owner);
                    owner
                },
            }
        };

        Sweeper::rebudget();
        let (state, index) = page(owner);
        unsafe {
            (*state).limit[index] = memory;
            (*state).time_limit[index] = ticks_of(time);
            (*state).live[index] = 0;
            (*state).since[index] = 0;
            (*state).cancelled[index].store(0, Ordering::SeqCst);
        }

        owner
    }

    /// An owner that is gone: its number is free again (what it left is collected as
    /// garbage, and counted against nobody).
    pub fn give(owner: i32) {
        if owner <= 0 {
            return;
        }

        Sweeper::rebudget();
        let (state, index) = page(owner);
        unsafe {
            (*state).limit[index] = 0;
            (*state).time_limit[index] = 0;
            (*state).cancelled[index].store(0, Ordering::SeqCst);
        }

        FREE_OWNERS.lock().unwrap_or_else(|e| e.into_inner()).push(owner);
    }

    /// Asks an owner's running code to stop at its next tick.
    pub fn cancel(owner: i32) {
        let (state, index) = page(owner);
        unsafe { (*state).cancelled[index].store(1, Ordering::SeqCst) };
    }

    /// How long the owner's calls may run from now on (zero: no limit). A call already running
    /// keeps the deadline it started with.
    pub fn set_time(owner: i32, time: Duration) {
        if owner <= 0 {
            return;
        }

        let (state, index) = page(owner);
        unsafe { (*state).time_limit[index] = ticks_of(time) };
    }

    /// What an owner held at the last collection.
    pub fn live_of(owner: i32) -> i64 {
        let (state, index) = page(owner);
        unsafe { (*state).live[index] }
    }

    /// What an owner holds: kept at its last collection, plus what it made since.
    pub fn held_by(owner: i32) -> i64 {
        let (state, index) = page(owner);
        unsafe { (*state).live[index] + (*state).since[index] }
    }

    // ---- memory -------------------------------------------------------------------------------

    /// A block an owner is about to make: its bytes counted, and whether that goes past a
    /// limit (the owner's own, or every script's together).
    #[inline(always)]
    pub fn over(owner: i32, bytes: i64, heap_live: i64, heap_since: i64) -> bool {
        let (state, at) = page(owner);
        unsafe {
            (*state).since[at] += bytes;
            ((*state).limit[at] > 0 && (*state).live[at] + (*state).since[at] > (*state).limit[at])
                || heap_live + heap_since + bytes > (*STATICS.get()).heap_limit
        }
    }

    /// Bytes an owner took through Sweeper's budget, counted now.
    pub fn spent(owner: i32, bytes: i64) {
        let (state, index) = page(owner);
        unsafe { (*state).since[index] += bytes };
    }

    /// What an owner may still take before its own limit (its last count and what it made
    /// since); no end when it has no limit.
    pub fn room_of(owner: i32) -> i64 {
        let (state, at) = page(owner);
        unsafe {
            if (*state).limit[at] > 0 {
                (*state).limit[at] - (*state).live[at] - (*state).since[at]
            } else {
                i64::MAX
            }
        }
    }

    /// Still past a limit after a collection: the owner is stopped.
    pub fn still_over(owner: i32, bytes: i64, heap_live: i64) {
        let (s, at) = page(owner);
        unsafe {
            // A little room past the limit before the stop, so a script stopped right at it can still make
            // the small object that lets go of what it holds (a new empty list in place of a full one)
            if (*s).limit[at] > 0 && (*s).live[at] + bytes > (*s).limit[at] + ForgeLimits::slack((*s).limit[at]) {
                (*s).since[at] = 0;
                std::panic::resume_unwind(Box::new(ASLLimitException::new(
                    ASLLimit::Memory,
                    format!(
                        "the script holds {} and asked for {} more, past its limit of {}",
                        ForgeLimits::mb((*s).live[at]),
                        ForgeLimits::mb(bytes),
                        ForgeLimits::mb((*s).limit[at])
                    ),
                )));
            }

            if heap_live + bytes > ForgeLimits::heap_limit() {
                (*s).since[at] = 0;
                std::panic::resume_unwind(Box::new(ASLLimitException::new(
                    ASLLimit::Memory,
                    format!(
                        "all scripts together hold {} and one asked for {} more, past the runtime's limit of {}",
                        ForgeLimits::mb(heap_live),
                        ForgeLimits::mb(bytes),
                        ForgeLimits::mb(ForgeLimits::heap_limit())
                    ),
                )));
            }
        }
    }

    /// A collection starts: what each owner holds is counted again, from nothing.
    pub fn recount() {
        for at in PAGES.iter() {
            let state = at.load(Ordering::Acquire);
            if state.is_null() {
                continue;
            }

            unsafe {
                (*state).live = [0; PAGE_SIZE];
                (*state).since = [0; PAGE_SIZE];
            }
        }
    }

    /// A block a collection kept: counted against its owner.
    #[inline(always)]
    pub fn kept(owner: i32, bytes: i64) {
        let (state, index) = page(owner);
        unsafe { (*state).live[index] += bytes };
    }

    // ---- time -----------------------------------------------------------------------------------

    /// A call from the host into an owner's code, with no script running: its clock starts.
    pub unsafe fn start(context: *mut ForgeContext, owner: i32) {
        // The clock is read at the first look, not here: a call that ends within its first few thousand
        // ticks (an expression, most callbacks) never pays for reading it. A negative deadline is the
        // limit still to be added to that first reading.
        // (The countdown carries on from the last call: it only says when to look next, never more than
        // TICKS away.)
        if (*context).countdown <= 0 || (*context).countdown > ForgeLimits::TICKS {
            (*context).countdown = ForgeLimits::TICKS;
        }

        let (state, index) = page(owner);
        (*context).deadline = -(*state).time_limit[index];
        (*context).owner = owner;
    }

    /// One tick: every [`TICKS`](ForgeLimits::TICKS) of them, the clock and the cancel are looked at.
    #[inline(always)]
    pub unsafe fn tick(f: *mut u64) {
        let context = *f.add(ForgeStack::CONTEXT_WORD) as *mut ForgeContext;
        ForgeLimits::tick_in(context, *f.add(ForgeStack::CALLEE_WORD) as *mut ForgeCallee);
    }

    /// [`tick`](ForgeLimits::tick) of a function that may have no frame.
    #[inline(always)]
    pub unsafe fn tick_in(context: *mut ForgeContext, callee: *mut ForgeCallee) {
        ForgeLimits::charge_in(context, callee, 1);
    }

    /// [`charge`](ForgeLimits::charge) of a function that may have no frame.
    #[inline(always)]
    pub unsafe fn charge_in(context: *mut ForgeContext, callee: *mut ForgeCallee, ticks: i32) {
        (*context).countdown -= ticks;
        if (*context).countdown <= 0 {
            ForgeLimits::look(context, callee);
        }
    }

    /// Charges a bounded bulk operation for the loop iterations it replaces.
    #[inline(always)]
    pub unsafe fn charge(f: *mut u64, ticks: i32) {
        let context = *f.add(ForgeStack::CONTEXT_WORD) as *mut ForgeContext;
        ForgeLimits::charge_in(context, *f.add(ForgeStack::CALLEE_WORD) as *mut ForgeCallee, ticks);
    }

    /// A host function came back to a script: the clock is looked at on the next tick (a slow host
    /// function called in a loop would otherwise run TICKS times between looks).
    #[inline(always)]
    pub unsafe fn returned(f: *mut u64) {
        let context = *f.add(ForgeStack::CONTEXT_WORD) as *mut ForgeContext;
        (*context).countdown = 1;
    }

    /// Time the host spent on its own work inside a host function: the running call's deadline moves on by it
    /// (when its clock has started).
    pub fn excuse(spent: Duration) {
        let context = ForgeStack::context();
        let ticks = (spent.as_secs_f64() * FREQUENCY as f64) as i64;
        // SAFETY: the context is this thread's own, and only this thread runs its calls
        unsafe {
            if !context.is_null() && !ForgeStack::calling().is_null() && (*context).deadline > 0 && ticks > 0 {
                (*context).deadline += ticks;
            }
        }
    }

    // A sixty-fourth of the limit, at least 64 KB
    fn slack(limit: i64) -> i64 {
        (64i64 << 10).max(limit / 64)
    }

    #[inline(never)]
    unsafe fn look(context: *mut ForgeContext, callee: *mut ForgeCallee) {
        (*context).countdown = ForgeLimits::TICKS;
        let owner = (*callee).owner;
        let (state, index) = page(owner);
        let (caller, caller_index) = page((*context).owner);
        if (*state).cancelled[index].load(Ordering::SeqCst) != 0 || (*caller).cancelled[caller_index].load(Ordering::SeqCst) != 0 {
            (*state).cancelled[index].store(0, Ordering::SeqCst);
            (*caller).cancelled[caller_index].store(0, Ordering::SeqCst);
            std::panic::resume_unwind(Box::new(ASLLimitException::new(ASLLimit::Cancelled, "the host stopped the script".to_string())));
        }

        if (*context).deadline < 0 {
            (*context).deadline = timestamp() - (*context).deadline;
        } else if (*context).deadline != 0 && timestamp() > (*context).deadline {
            let seconds = (*caller).time_limit[caller_index] as f64 / FREQUENCY as f64;
            let text = format!("{:.3}", seconds);
            let text = text.trim_end_matches('0').trim_end_matches('.');
            std::panic::resume_unwind(Box::new(ASLLimitException::new(
                ASLLimit::Time,
                format!("the script ran longer than its limit of {} s", text),
            )));
        }
    }

    fn mb(bytes: i64) -> String {
        let text = format!("{:.1}", bytes as f64 / 1048576.0);
        format!("{} MB", text.strip_suffix(".0").unwrap_or(&text))
    }
}
