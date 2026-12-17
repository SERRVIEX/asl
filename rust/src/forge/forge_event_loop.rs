// The statics live behind raw pointers, as the C#'s static fields; read and written in place
#![allow(dangerous_implicit_autorefs)]

use crate::forge::forge_calls::ForgeCalls;
use crate::forge::forge_instruction::ForgeInstruction;
use crate::forge::forge_limits::ForgeLimits;
use crate::forge::forge_runtime::{ForgeCallee, ForgeGlobal, ForgeStack};
use crate::scripting::asl_exception::{ASLException, ASLExceptionUnwinding};

/// The host's half of a script's event loop (`System.EventLoop` in the library).
///
/// The loop itself is ASL: its queue of microtasks, its timers, the promises they settle. What it cannot
/// do is run itself, because nothing runs script code but a call from the host. So the library calls
/// `EventLoop.wake()` when it has something queued, which marks the script here, and once the
/// host's outermost call into that script returns its microtasks are drained, before the host hears
/// back. Timers are the host's to run, once a frame: `ASLScript::run_event_loop`.
///
/// One thread: nothing here starts one, and a script never waits.
pub struct ForgeEventLoop;

const PAGE_SHIFT: u32 = 8;
const PAGE_SIZE: usize = 1 << PAGE_SHIFT;
const PAGE_MASK: i32 = PAGE_SIZE as i32 - 1;
const PAGE_COUNT: usize = (ForgeLimits::MOST_OWNERS as usize + 1) / PAGE_SIZE;

struct OwnerPage {
    woken: [bool; PAGE_SIZE],
    drains: [*mut ForgeCallee; PAGE_SIZE],
}

// Even a script without an event loop calls Forget when its owner is recycled. Only scripts
// registering a drain or waking their loop need storage beyond this small directory.
struct ForgeEventLoopStatics {
    pages: Vec<Option<Box<OwnerPage>>>,
}

static STATICS: ForgeGlobal<ForgeEventLoopStatics> = ForgeGlobal::new(|| ForgeEventLoopStatics {
    pages: (0..PAGE_COUNT).map(|_| None).collect(),
});

// The owner's page, made when it is not there yet
unsafe fn ensure_page(owner: i32) -> *mut OwnerPage {
    let at = &mut (*STATICS.get()).pages[(owner >> PAGE_SHIFT) as usize];
    let page = at.get_or_insert_with(|| {
        Box::new(OwnerPage {
            woken: [false; PAGE_SIZE],
            drains: [std::ptr::null_mut(); PAGE_SIZE],
        })
    });
    &mut **page as *mut OwnerPage
}

// The owner's page, or null when nothing of it was ever stored
unsafe fn page_of(owner: i32) -> *mut OwnerPage {
    match &mut (*STATICS.get()).pages[(owner >> PAGE_SHIFT) as usize] {
        Some(page) => &mut **page as *mut OwnerPage,
        None => std::ptr::null_mut(),
    }
}

impl ForgeEventLoop {
    /// How many owner pages are allocated.
    pub fn allocated_pages() -> i32 {
        unsafe { (*STATICS.get()).pages.iter().filter(|p| p.is_some()).count() as i32 }
    }

    /// The script's `EventLoop.drain`, for when its loop has work.
    pub fn register(owner: i32, drain: *mut ForgeCallee) {
        unsafe {
            let page = ensure_page(owner);
            let index = (owner & PAGE_MASK) as usize;
            (*page).drains[index] = drain;
            (*page).woken[index] = false;
        }
    }

    /// The script is gone: its owner number may be another's next.
    pub fn forget(owner: i32) {
        unsafe {
            let page = page_of(owner);
            if page.is_null() {
                return;
            }

            let index = (owner & PAGE_MASK) as usize;
            (*page).drains[index] = std::ptr::null_mut();
            (*page).woken[index] = false;
        }
    }

    // EventLoop.wake(): the script that called it has microtasks to drain
    #[inline(never)]
    pub unsafe fn wake(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let owner = (*(*f.add(ForgeStack::CALLEE_WORD) as *mut ForgeCallee)).owner;
        (*ensure_page(owner)).woken[(owner & PAGE_MASK) as usize] = true;
        ip.add(1)
    }

    /// Whether the script has woken its loop since it was last drained.
    pub fn waiting(owner: i32) -> bool {
        unsafe {
            let page = page_of(owner);
            let index = (owner & PAGE_MASK) as usize;
            !page.is_null() && (*page).woken[index] && !(*page).drains[index].is_null()
        }
    }

    /// Drains the script's microtasks, the ones they queue too; what a microtask throws the
    /// library reports, so only a limit comes out of here.
    ///
    /// What a drain throws unwinds as the C# exception does, a panic carrying the `ASLException` (see `ForgeCalls`).
    pub fn drain(owner: i32) {
        // A page is never freed, so it stays where it is through the drain
        let page = unsafe { page_of(owner) };
        if page.is_null() {
            return;
        }

        let index = (owner & PAGE_MASK) as usize;
        while unsafe { (*page).woken[index] && !(*page).drains[index].is_null() } {
            let drain = unsafe {
                (*page).woken[index] = false;
                (*page).drains[index]
            };
            let mut result = 0u64;
            let thrown = ForgeCalls::invoke(drain, &[], &mut result);
            if !thrown.is_null() {
                std::panic::resume_unwind(Box::new(ASLExceptionUnwinding(unsafe { ASLException::of(thrown, None, owner) })));
            }
        }
    }
}
