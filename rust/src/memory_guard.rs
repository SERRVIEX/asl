//! The C#'s `Timer` is a thread that samples every period until the guard is dropped (`Dispose`
//! is `Drop`, and `dispose` for an explicit stop). What the timer's callback reads is shared with
//! that thread: the peak as an `Arc<AtomicI64>`, the description as an `Arc<dyn Fn>`. The working
//! set is read from the system without a dependency: `K32GetProcessMemoryInfo` on Windows,
//! `/proc/self/statm` on Linux, nothing (0) elsewhere. A description that panics reports
//! "unavailable (panic)", as the C# reports an exception's type.

use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;

/// What a crossed ceiling calls to say what the run had reached.
pub type Describe = Arc<dyn Fn() -> String + Send + Sync>;

/// Watches a run's memory and kills it the moment it passes a ceiling.
///
/// An interpreter that leaks does not slow down — it climbs, steadily, until the machine starts
/// swapping and then stops responding. By the time that is obvious from the outside the only way
/// out is a hard reset, and whatever the benchmark was going to report is lost anyway.
///
/// So this treats crossing the ceiling as a defect rather than as a resource problem: it prints
/// what the run had reached, and exits. Not an exception — an exception unwinds, runs finalizers
/// and can itself allocate, all while the machine is already in trouble. The process ends.
///
/// The default ceiling is one gigabyte. No ASL program in the corpus comes near it; anything that
/// does is climbing rather than using.
pub struct MemoryGuard {
    timer: Option<Timer>,
    ceiling_bytes: i64,
    describe: Option<Describe>,
    peak_bytes: Arc<AtomicI64>,
}

// The sampling thread and what stops it
struct Timer {
    stop: Arc<AtomicBool>,
    thread: JoinHandle<()>,
}

impl MemoryGuard {
    /// The largest working set seen so far, in bytes.
    pub fn peak_bytes(&self) -> i64 {
        self.peak_bytes.load(Ordering::SeqCst)
    }

    /// The largest working set seen so far, in megabytes.
    pub fn peak_megabytes(&self) -> f64 {
        self.peak_bytes() as f64 / (1 << 20) as f64
    }

    /// The current working set, in bytes.
    ///
    /// The working set rather than the managed heap. A leak in an interpreter is as likely to be in
    /// a native buffer, a pinned handle or an unbounded cache as in a reachable object graph, and
    /// only the process-wide number sees all of them.
    pub fn current_bytes() -> i64 {
        working_set()
    }

    /// Starts watching.
    ///
    /// * `ceiling_bytes` - The limit, in bytes (the C#'s default is `1 << 30`, [`MemoryGuard::DEFAULT_CEILING`]).
    /// * `describe` - Called when the ceiling is crossed, to report what the run had got to — an
    ///   iteration count, the current source line. Whatever makes the failure attributable.
    /// * `sample_period` - How often to look, in milliseconds (the C#'s default is 50).
    pub fn new(ceiling_bytes: i64, describe: Option<Describe>, sample_period: i32) -> MemoryGuard {
        let peak_bytes = Arc::new(AtomicI64::new(0));
        let stop = Arc::new(AtomicBool::new(false));
        let thread = {
            let (stop, peak, describe) = (stop.clone(), peak_bytes.clone(), describe.clone());
            let period = Duration::from_millis(sample_period.max(1) as u64);
            std::thread::spawn(move || {
                while !stop.load(Ordering::SeqCst) {
                    MemoryGuard::sample(ceiling_bytes, describe.as_ref(), &peak);
                    std::thread::sleep(period);
                }
            })
        };

        MemoryGuard { timer: Some(Timer { stop, thread }), ceiling_bytes, describe, peak_bytes }
    }

    /// The C#'s default ceiling: one gigabyte.
    pub const DEFAULT_CEILING: i64 = 1 << 30;

    /// Starts watching with the C#'s defaults: a gigabyte, no description, every 50 ms.
    pub fn with_defaults() -> MemoryGuard {
        MemoryGuard::new(MemoryGuard::DEFAULT_CEILING, None, 50)
    }

    /// Stops watching.
    pub fn dispose(&mut self) {
        if let Some(timer) = self.timer.take() {
            timer.stop.store(true, Ordering::SeqCst);
            let _ = timer.thread.join();
        }
    }

    /// Takes one reading, and ends the process if it is over the ceiling.
    pub fn check(&self) {
        MemoryGuard::sample(self.ceiling_bytes, self.describe.as_ref(), &self.peak_bytes);
    }

    fn sample(ceiling_bytes: i64, describe: Option<&Describe>, peak_bytes: &AtomicI64) {
        let current = MemoryGuard::current_bytes();

        peak_bytes.fetch_max(current, Ordering::SeqCst);

        if current <= ceiling_bytes {
            return;
        }

        let megabytes = |bytes: i64| bytes as f64 / (1 << 20) as f64;
        eprintln!();
        eprintln!(
            "MEMORY CEILING CROSSED: {} MB exceeds {} MB",
            group_thousands(megabytes(current).round() as i64),
            group_thousands(megabytes(ceiling_bytes).round() as i64)
        );

        if let Some(describe) = describe {
            match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| describe())) {
                Ok(reached) => eprintln!("  reached: {}", reached),
                Err(_) => eprintln!("  reached: unavailable (panic)"),
            }
        }

        eprintln!("  treating this as a leak, not as a slow run, and stopping now.");

        // Exit rather than throw. An exception unwinds, runs finalizers and allocates on the way —
        // all while the machine is already short of memory.
        std::process::exit(2);
    }
}

impl Drop for MemoryGuard {
    fn drop(&mut self) {
        self.dispose();
    }
}

// `{0:N0}`: digits in groups of three
fn group_thousands(value: i64) -> String {
    let digits = value.unsigned_abs().to_string();
    let mut grouped = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            grouped.push(',');
        }

        grouped.push(c);
    }

    if value < 0 {
        format!("-{}", grouped)
    } else {
        grouped
    }
}

#[cfg(windows)]
fn working_set() -> i64 {
    #[repr(C)]
    struct ProcessMemoryCounters {
        cb: u32,
        page_fault_count: u32,
        peak_working_set_size: usize,
        working_set_size: usize,
        quota_peak_paged_pool_usage: usize,
        quota_paged_pool_usage: usize,
        quota_peak_non_paged_pool_usage: usize,
        quota_non_paged_pool_usage: usize,
        pagefile_usage: usize,
        peak_pagefile_usage: usize,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentProcess() -> *mut std::ffi::c_void;
        fn K32GetProcessMemoryInfo(process: *mut std::ffi::c_void, counters: *mut ProcessMemoryCounters, cb: u32) -> i32;
    }

    let size = std::mem::size_of::<ProcessMemoryCounters>() as u32;
    let mut counters = ProcessMemoryCounters {
        cb: size,
        page_fault_count: 0,
        peak_working_set_size: 0,
        working_set_size: 0,
        quota_peak_paged_pool_usage: 0,
        quota_paged_pool_usage: 0,
        quota_peak_non_paged_pool_usage: 0,
        quota_non_paged_pool_usage: 0,
        pagefile_usage: 0,
        peak_pagefile_usage: 0,
    };

    // SAFETY: the pseudo handle needs no closing, and the struct is the size it says it is
    let ok = unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, size) };
    if ok == 0 {
        0
    } else {
        counters.working_set_size as i64
    }
}

#[cfg(target_os = "linux")]
fn working_set() -> i64 {
    // statm: total and resident sizes, in pages
    std::fs::read_to_string("/proc/self/statm")
        .ok()
        .and_then(|text| text.split_whitespace().nth(1).and_then(|pages| pages.parse::<i64>().ok()))
        .map_or(0, |pages| pages * 4096)
}

#[cfg(not(any(windows, target_os = "linux")))]
fn working_set() -> i64 {
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_guard_under_its_ceiling_records_the_peak() {
        let mut guard = MemoryGuard::new(i64::MAX, None, 5);
        guard.check();
        if cfg!(any(windows, target_os = "linux")) {
            assert!(MemoryGuard::current_bytes() > 0);
            assert!(guard.peak_bytes() > 0);
        }

        guard.dispose();
        assert_eq!(group_thousands(1234567), "1,234,567");
        assert_eq!(group_thousands(12), "12");
    }
}
