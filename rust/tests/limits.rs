//! The C# `Tests/Unit/LimitTests.cs`: a script that runs too long, holds too much, or is cancelled is stopped — and
//! only it. Its sources are read from the C# file.
//!
//! One at a time, as the C# collection runs alone: every case is a `fact`/`run_table`, which the process runs one
//! after another (a test waiting for another's call would count that call's time as its own).

mod support;

use std::rc::Rc;
use std::time::{Duration, Instant};

use asl::forge::forge_runtime::ForgeStack;
use asl::image::ASLX;
use asl::runtime::foreign::HostObject;
use asl::runtime::host_functions::HostException;
use asl::runtime::value::Value;
use asl::scripting::asl_exception::{ASLException, ASLLimit};
use asl::scripting::asl_runtime::ASLRuntime;
use asl::scripting::asl_script::ASLScript;
use support::cs::CsFile;
use support::*;

const LIMITS: &str = "ASL.Tests.Unit.LimitTests.";

fn file() -> CsFile {
    CsFile::load("Unit/LimitTests.cs")
}

fn check(ok: bool, what: impl FnOnce() -> String) -> Result<(), String> {
    if ok {
        Ok(())
    } else {
        Err(what())
    }
}

// Stopped by the limit it names
fn stopped<T>(got: Result<T, ASLException>, limit: ASLLimit) -> Result<ASLException, String> {
    match got {
        Ok(_) => Err(format!("it was not stopped ({limit:?})")),
        Err(e) if e.limit() == Some(limit) => Ok(e),
        Err(e) => Err(format!("expected the {limit:?} limit, got {:?}: {}", e.limit(), e.message())),
    }
}

fn within(took: Duration, low: u64, high: u64) -> Result<(), String> {
    check(took >= Duration::from_millis(low) && took <= Duration::from_millis(high), || format!("it took {took:?}, not {low}..{high} ms"))
}

fn arg<T: 'static>(value: T) -> Option<HostObject> {
    Some(Rc::new(value))
}

fn count(script: &Rc<dyn ASLScript>, name: &str, arguments: &[Option<HostObject>]) -> Result<i32, String> {
    script.call_as::<i32>(name, arguments).map_err(|e| format!("{name}: {}", e.message()))?.ok_or_else(|| format!("{name} gave no int"))
}

// The C# `Make`: the programs, run once, under these limits
fn make(time: Duration, memory: i64) -> Result<Rc<dyn ASLScript>, String> {
    let file = file();
    let mut options = options("limits.asl", &[]);
    options.time_limit = time;
    options.memory_limit = memory;
    let script = forge(file.konst("Programs"), options)?;
    script.run(&[]).map_err(|e| e.message().to_string())?;
    Ok(script)
}

// A fact over the programs, disposed after
fn limited(method: &str, time: Duration, memory: i64, body: impl FnOnce(&Rc<dyn ASLScript>) -> Result<(), String> + Send + 'static) {
    fact(&format!("{LIMITS}{method}"), move || {
        let script = make(time, memory)?;
        let result = body(&script);
        script.dispose();
        result
    });
}

const MB: i64 = 1 << 20;

// The C# runs the script it made on a thread of 1 MB; a Rust script is its thread's own, so the source is compiled
// here (a compile nests deeper than a run) and the file loaded and run on that thread
#[test]
fn recursion_on_a_small_host_stack_gives_its_answer() {
    let cases: Vec<(String, (String, String))> =
        file().dict("RecursionCases").iter().map(|(name, items)| (name.clone(), (items[0].str().to_string(), items[1].str().to_string()))).collect();
    run_table(&format!("{LIMITS}RecursionOnASmallHostStackGivesItsAnswer"), cases, |name, (expected, source)| {
        let bytes = ASLX::compile(source, Some(&options(&format!("{name}.asl"), &[]))).map_err(|e| e.to_string())?.bytes;
        let (send, receive) = std::sync::mpsc::channel();
        std::thread::Builder::new()
            .stack_size(1 << 20)
            .spawn(move || {
                let answer = (|| {
                    let script = <dyn ASLScript>::load(&bytes, Some(options("small.asl", &[]))).map_err(|e| e.to_string())?;
                    let got = run_plain(&script);
                    script.dispose();
                    got
                })();
                let _ = send.send(answer);
            })
            .unwrap();
        let answer = receive.recv_timeout(Duration::from_secs(15)).map_err(|_| "script did not stop (or its thread died)".to_string())?;
        expect(Some(expected), answer)
    });
}

#[test]
fn a_loop_that_never_ends_is_stopped_by_the_time_limit() {
    limited("ALoopThatNeverEndsIsStoppedByTheTimeLimit", Duration::from_millis(200), 512 * MB, |script| {
        let clock = Instant::now();
        let stop = stopped(script.call("forever", &[]), ASLLimit::Time)?;
        let took = clock.elapsed();
        check(stop.script_type() == "System.TimeoutException", || stop.script_type().to_string())?;
        within(took, 150, 3000)?;

        // Still usable: the next call runs, and what the stopped one did to the statics is there
        check(script.function1::<i32, i32>("twice")(21).map_err(|e| e.message().to_string())? == Some(42), || "twice".into())?;
        check(count(script, "count", &[])? > 0, || "count".into())
    });
}

#[test]
fn the_stop_is_on_time_whatever_the_countdown_held_before() {
    // A thread's context is memory of its own: what it held before (a countdown of billions of ticks) must not put the
    // first look at the clock seconds away
    limited("TheStopIsOnTimeWhateverTheCountdownHeldBefore", Duration::from_millis(50), 512 * MB, |script| {
        ForgeStack::base();
        unsafe { (*ForgeStack::context()).countdown = i32::MAX };
        let clock = Instant::now();
        stopped(script.call("forever", &[]), ASLLimit::Time)?;
        within(clock.elapsed(), 40, 150)
    });
}

fn slow_script(method: &str, file_name: &str) -> Result<Rc<dyn ASLScript>, String> {
    let source = file().strings_of(method).into_iter().next().unwrap();
    let mut options = options(file_name, &[]);
    options.time_limit = Duration::from_millis(50);
    forge(&source, options)
}

fn busy(ms: u64) {
    let spent = Instant::now();
    while spent.elapsed() < Duration::from_millis(ms) {}
}

#[test]
fn a_loop_over_a_slow_host_function_is_stopped_on_time() {
    // Each host call may take long: the clock is looked at after every one, not every few thousand ticks
    fact(&format!("{LIMITS}ALoopOverASlowHostFunctionIsStoppedOnTime"), || {
        let script = slow_script("ALoopOverASlowHostFunctionIsStoppedOnTime", "slow.asl")?;
        script.host().bind(
            "S.Native.slow",
            Rc::new(|_, _| {
                busy(2);
                Ok(Value::int(1))
            }),
        );
        let clock = Instant::now();
        let got = stopped(script.call("S.Program.spin", &[]), ASLLimit::Time);
        let took = clock.elapsed();
        script.dispose();
        got?;
        within(took, 40, 150)
    });
}

#[test]
fn time_the_host_excuses_is_not_counted_but_the_scripts_own_loop_still_is() {
    // A host function that loads something the first time it is used (30 ms each) and says that time was its own: four
    // loads in one call pass a 50 ms limit and the call goes on; the same loads not excused stop it; a loop over a
    // function whose load is done is stopped on time
    fact(&format!("{LIMITS}TimeTheHostExcusesIsNotCountedButTheScriptsOwnLoopStillIs"), || {
        let script = slow_script("TimeTheHostExcusesIsNotCountedButTheScriptsOwnLoopStillIs", "load.asl")?;
        script.host().bind(
            "S.Native.load",
            Rc::new(|_, a| {
                let spent = Instant::now();
                busy(30);
                if a[0].bits() != 0 {
                    ASLRuntime::excuse(spent.elapsed());
                }
                Ok(Value::int(1))
            }),
        );
        let loaded = std::cell::Cell::new(false);
        script.host().bind(
            "S.Native.cached",
            Rc::new(move |_, _| {
                if !loaded.get() {
                    let spent = Instant::now();
                    busy(30);
                    loaded.set(true);
                    ASLRuntime::excuse(spent.elapsed());
                }
                Ok(Value::int(1))
            }),
        );
        let result = (|| {
            check(count(&script, "S.Program.four", &[arg(true)])? == 4, || "four".into())?;
            stopped(script.call("S.Program.four", &[arg(false)]), ASLLimit::Time)?;
            let clock = Instant::now();
            stopped(script.call("S.Program.spin", &[]), ASLLimit::Time)?;
            within(clock.elapsed(), 40, 180)
        })();
        script.dispose();
        result
    });
}

#[test]
fn a_new_time_limit_counts_from_the_next_call_on() {
    // A host gives its scripts a long limit while loading and a short one during play: forty 2 ms steps (80 ms) are
    // stopped under 50 ms, pass under 500 ms, and a loop is stopped on time again once the limit is 50 ms again
    fact(&format!("{LIMITS}ANewTimeLimitCountsFromTheNextCallOn"), || {
        let script = slow_script("ANewTimeLimitCountsFromTheNextCallOn", "setlimit.asl")?;
        script.host().bind(
            "S.Native.slow",
            Rc::new(|_, _| {
                busy(2);
                Ok(Value::int(1))
            }),
        );
        let result = (|| {
            stopped(script.call("S.Program.forty", &[]), ASLLimit::Time)?;
            script.set_time_limit(Duration::from_millis(500));
            check(count(&script, "S.Program.forty", &[])? == 40, || "forty".into())?;
            script.set_time_limit(Duration::from_millis(50));
            let clock = Instant::now();
            stopped(script.call("S.Program.spin", &[]), ASLLimit::Time)?;
            within(clock.elapsed(), 40, 150)
        })();
        script.dispose();
        result
    });
}

#[test]
fn a_stop_of_a_call_the_host_gave_objects_to_is_the_stop() {
    // The host holds the objects it made for a call's arguments while the call runs; the stop lets go of what the
    // script held, never of those, so the host's own release after it is the stop and not an underflow
    fact(&format!("{LIMITS}AStopOfACallTheHostGaveObjectsToIsTheStop"), || {
        let script = slow_script("AStopOfACallTheHostGaveObjectsToIsTheStop", "spin.asl")?;
        script.host().bind("S.Native.fails", Rc::new(|_, _| Err(HostException::invalid_operation("no luck"))));
        let text = |s: &str| -> Option<HostObject> { Some(Rc::new(s.to_string())) };
        let result = (|| {
            for _ in 0..3 {
                stopped(script.call("S.Program.spin", &[text("ann"), text("bob")]), ASLLimit::Time)?;
                check(count(&script, "S.Program.size", &[text("cide")])? == 4, || "size".into())?;
            }
            Ok(())
        })();
        script.dispose();
        result
    });
}

#[test]
fn recursion_that_takes_forever_is_stopped_too() {
    limited("RecursionThatTakesForeverIsStoppedToo", Duration::from_millis(200), 512 * MB, |script| {
        stopped(script.function1::<i32, i32>("recurse")(60), ASLLimit::Time).map(|_| ())
    });
}

#[test]
fn a_script_cannot_catch_its_own_stop() {
    limited("AScriptCannotCatchItsOwnStop", Duration::from_millis(150), 512 * MB, |script| {
        match script.call("swallow", &[]) {
            Err(e) if e.limit().is_some() => {}
            other => return Err(format!("not stopped: {:?}", other.map(|v| v.map(|v| show(&v))).map_err(|e| e.message().to_string()))),
        }

        // Neither the catch nor the finally ran: the stop is not the script's to handle
        check(count(script, "count", &[])? > 0, || "count".into())
    });
}

#[test]
fn the_host_can_cancel_from_another_thread() {
    limited("TheHostCanCancelFromAnotherThread", Duration::from_secs(5), 512 * MB, |script| {
        // The script stays on its thread: what crosses to the canceller's is its canceller
        let cancel = script.canceller();
        let canceller = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            cancel();
        });
        let clock = Instant::now();
        let got = stopped(script.call("forever", &[]), ASLLimit::Cancelled);
        let took = clock.elapsed();
        canceller.join().unwrap();
        got?;
        within(took, 50, 3000)?;
        check(script.function1::<i32, i32>("twice")(5).map_err(|e| e.message().to_string())? == Some(10), || "twice".into())
    });
}

#[test]
fn with_no_time_limit_a_long_call_runs_to_its_end() {
    limited("WithNoTimeLimitALongCallRunsToItsEnd", Duration::ZERO, 512 * MB, |script| {
        check(script.function1::<i32, i32>("recurse")(30).map_err(|e| e.message().to_string())? == Some(832040), || "fib 30".into())
    });
}

#[test]
fn a_script_holding_too_much_is_stopped_and_its_memory_comes_back() {
    fact(&format!("{LIMITS}AScriptHoldingTooMuchIsStoppedAndItsMemoryComesBack"), || {
        let script = make(Duration::from_secs(5), 32 * MB)?;
        let first = (|| {
            let stop = stopped(script.function1::<i32, i32>("hoard")(10_000), ASLLimit::Memory)?;
            check(stop.script_message().contains("past its limit"), || stop.script_message().to_string())?;

            // It held at most about its limit, and dropping what it kept lets it carry on
            script.call("drop", &[]).map_err(|e| e.message().to_string())?;
            check(script.function1::<i32, i32>("hoard")(100).map_err(|e| e.message().to_string())? == Some(100), || "hoard 100".into())
        })();
        script.dispose();
        first?;

        // Gone: what it held is collected with the next allocation that asks for a collection
        let other = make(Duration::from_secs(5), 512 * MB)?;
        let churned = other.function1::<i32, i32>("churn")(200).map_err(|e| e.message().to_string());
        other.dispose();
        churned?;
        check(ASLRuntime::live() < 96 * MB, || format!("{} bytes still held", ASLRuntime::live()))
    });
}

#[test]
fn garbage_does_not_count_only_what_is_held() {
    // 128 MB made and dropped under a 32 MB limit: only what is kept counts
    limited("GarbageDoesNotCountOnlyWhatIsHeld", Duration::from_secs(5), 32 * MB, |script| {
        check(script.function1::<i32, i32>("churn")(2048).map_err(|e| e.message().to_string())? == Some(2048 * 65536), || "churn".into())
    });
}

#[test]
fn all_scripts_together_stay_under_the_runtime_limit() {
    fact(&format!("{LIMITS}AllScriptsTogetherStayUnderTheRuntimeLimit"), || {
        let before = ASLRuntime::memory_limit();
        ASLRuntime::set_memory_limit(ASLRuntime::live() + 48 * MB);
        let result = (|| {
            let first = make(Duration::from_secs(5), 0)?;
            let second = make(Duration::from_secs(5), 0)?;
            let got = (|| {
                first.function1::<i32, i32>("hoard")(400).map_err(|e| e.message().to_string())?;
                let stop = stopped(second.function1::<i32, i32>("hoard")(1_000), ASLLimit::Memory)?;
                check(stop.script_message().contains("all scripts together"), || stop.script_message().to_string())
            })();
            first.dispose();
            second.dispose();
            got
        })();
        ASLRuntime::set_memory_limit(before);
        result
    });
}

#[test]
fn the_runtime_limit_is_one_gigabyte_until_set_and_never_above_sixty_four() {
    fact(&format!("{LIMITS}TheRuntimeLimitIsOneGigabyteUntilSetAndNeverAboveSixtyFour"), || {
        let before = ASLRuntime::memory_limit();
        let limit = |asked: i64| {
            ASLRuntime::set_memory_limit(asked);
            ASLRuntime::memory_limit()
        };
        let (raised, most) = (limit(4 << 30), limit(i64::MAX));
        ASLRuntime::set_memory_limit(before);
        check(ASLRuntime::DEFAULT_MEMORY == 1 << 30 && before == ASLRuntime::DEFAULT_MEMORY, || format!("{before} at first"))?;
        check(raised == 4 << 30, || format!("{raised}, not 4 GB"))?;
        check(most == 64 << 30, || format!("{most}, not 64 GB"))
    });
}

#[test]
fn a_script_says_the_memory_it_holds() {
    limited("AScriptSaysTheMemoryItHolds", Duration::from_secs(10), 512 * MB, |script| {
        let before = script.memory_held();
        count(script, "hoard", &[arg(64)])?; // 4 MB kept
        ASLRuntime::collect();
        let held = script.memory_held();
        check(before >= 0 && held - before >= 4 * MB, || format!("held {before} then {held}"))
    });
}
