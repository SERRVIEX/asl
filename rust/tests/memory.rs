//! The C# `ExpressionMemoryTests` and `ReloadTests`: making and dropping thousands of expressions and
//! hundreds of scripts leaves the heap where it was. The C# reads the managed heap after a collection
//! (`GC.GetTotalMemory(true)`); here every allocation goes through a counting allocator, so the heap is the bytes
//! allocated and not yet freed. The two run one after the other in one test, so no other test's allocations land in
//! a window.

mod support;

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicI64, Ordering};

use asl::forge::sweeper::Sweeper;
use asl::scripting::asl_expression::ASLExpression;

struct Counting;

static LIVE: AtomicI64 = AtomicI64::new(0);

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let p = System.alloc(layout);
        if !p.is_null() {
            LIVE.fetch_add(layout.size() as i64, Ordering::Relaxed);
        }
        p
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let p = System.alloc_zeroed(layout);
        if !p.is_null() {
            LIVE.fetch_add(layout.size() as i64, Ordering::Relaxed);
        }
        p
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        System.dealloc(ptr, layout);
        LIVE.fetch_sub(layout.size() as i64, Ordering::Relaxed);
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let p = System.realloc(ptr, layout, new_size);
        if !p.is_null() {
            LIVE.fetch_add(new_size as i64 - layout.size() as i64, Ordering::Relaxed);
        }
        p
    }
}

#[global_allocator]
static COUNTING: Counting = Counting;

/// The bytes allocated and not yet freed (the C#'s `GC.GetTotalMemory(true)`).
fn heap() -> i64 {
    LIVE.load(Ordering::SeqCst)
}

fn expressions_come_and_go() -> Result<(), String> {
    fn many(from: i32, count: i32) -> Result<(), String> {
        for i in from..from + count {
            let expression = ASLExpression::compile(&format!("x * {i} + y"), &["x", "y"]).map_err(|e| e.to_string())?;
            let got = expression.evaluate2(2.0, 1.0).map_err(|e| e.message().to_string())?;
            expression.dispose();
            if got != 2.0 * i as f64 + 1.0 {
                return Err(format!("x * {i} + y gave {got}"));
            }
        }
        Ok(())
    }

    // Two windows after warming up: a leak grows in both, the host's own warm-up in one at most
    many(0, 2000)?;
    let start = heap();
    many(2000, 2000)?;
    let middle = heap();
    many(4000, 2000)?;
    let grown = (middle - start).min(heap() - middle);
    if grown < 1 << 19 { Ok(()) } else { Err(format!("grew {grown} bytes over 2000 more expressions, in both windows")) }
}

fn reloads_keep_memory_flat() -> Result<(), String> {
    const ADDON: &str = r#"import { List, Map } from System.Collections;
class Item { public name: string; public count: int; public Item(n: string, c: int) { self.name = n; self.count = c; } }
function fill(count: int): int
{
    const items = new List<Item>();
    const byName = new Map<string, Item>();
    for (let i = 0; i < count; i++) { const it = new Item("item" + i, i); items.add(it); byName.set(it.name, it); }
    return items.count() + byName.get("item7").count;
}
return 0;
"#;
    fn once(round: i32) -> Result<(), String> {
        let script = support::forge(ADDON, support::options("addon.asl", &[]))?;
        let got = script.function1::<i32, i32>("fill")(50 + round % 3).map_err(|e| e.message().to_string())?;
        script.dispose();
        if got != Some(57 + round % 3) {
            return Err(format!("fill gave {got:?} in round {round}"));
        }
        Ok(())
    }

    // A trend between windows after warming up, as the C#. Forge's own heap grows until its first collection, which a
    // small threshold has come early in the warm-up
    Sweeper::set_forced_threshold(Some(1 << 20));
    for round in 0..900 {
        once(round)?;
    }
    let start = heap();
    for round in 0..300 {
        once(round)?;
    }
    let middle = heap();
    for round in 0..300 {
        once(round)?;
    }
    let late = heap();
    for round in 0..300 {
        once(round)?;
    }
    // The least of three windows: leftovers land in one, a leak is in all
    let grown = (middle - start).min(late - middle).min(heap() - late);
    if grown < 1 << 19 { Ok(()) } else { Err(format!("grew {grown} bytes over 300 reloads, in every window")) }
}

#[test]
fn memory_stays_flat() {
    support::fact("ASL.Tests.Unit.ExpressionMemoryTests.ThousandsOfExpressionsComeAndGoWithoutGrowing", expressions_come_and_go);
    support::fact("ASL.Tests.Unit.ReloadTests.ReloadingAScriptHundredsOfTimesKeepsMemoryFlat", reloads_keep_memory_flat);
}
