use std::cell::Cell;
use std::sync::atomic::{AtomicUsize, Ordering};

/// One thread at a time in Forge: the heap and the runtime's tables are one for every script.
///
/// Held for everything a host does that touches them — a call, making an object, reading a field,
/// setting a script up or letting it go — and taken again freely by the thread holding it (a host
/// function the script called, calling back in). Another thread waits its turn. Taking it when nobody
/// holds it is one compare-and-swap.
pub struct ForgeGate;

thread_local! {
    static DEPTH: Cell<i32> = const { Cell::new(0) };

    // This thread's number for the gate (the C# Environment.CurrentManagedThreadId)
    static ME: usize = NEXT_THREAD.fetch_add(1, Ordering::Relaxed);
}

static HOLDER: AtomicUsize = AtomicUsize::new(0);
static NEXT_THREAD: AtomicUsize = AtomicUsize::new(1);

impl ForgeGate {
    /// Takes the gate (or goes deeper in it, on the thread that holds it).
    pub fn enter() -> Hold {
        let depth = DEPTH.with(|d| {
            let depth = d.get();
            d.set(depth + 1);
            depth
        });
        if depth == 0 {
            let me = ME.with(|m| *m);
            while HOLDER.compare_exchange(0, me, Ordering::Acquire, Ordering::Relaxed).is_err() {
                std::hint::spin_loop();
                std::thread::yield_now();
            }
        }

        Hold { _private: () }
    }
}

/// The gate held, until dropped.
pub struct Hold {
    _private: (),
}

impl Drop for Hold {
    fn drop(&mut self) {
        let depth = DEPTH.with(|d| {
            let depth = d.get() - 1;
            d.set(depth);
            depth
        });
        if depth == 0 {
            HOLDER.store(0, Ordering::Release);
        }
    }
}
