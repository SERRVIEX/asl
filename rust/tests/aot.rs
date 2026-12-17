//! Scripts compiled ahead of time (`asl::aot::ForgeAOT`): the same results as interpreted, and what was not compiled,
//! or has changed since, interpreted beside it. The C# `Tests/Unit/AOTTests.cs`.
//!
//! The compiled code is `support/aot_compiled.rs`, which `ASL_UPDATE_AOT=1 cargo test --test aot` writes again when
//! what Forge lowers these programs to changes.

use std::rc::Rc;
use std::time::Duration;

use asl::aot::ForgeAOT;
use asl::forge::forge_compiled::ForgeCompiled;
use asl::forge::forge_handlers::ForgeHandlers;
use asl::forge::sweeper::Sweeper;
use asl::scripting::asl_exception::ASLLimit;
use asl::scripting::asl_options::ASLOptions;
use asl::scripting::asl_script::ASLScript;

mod support;

use support::cs::CsFile;
use support::{fact, run_settled};

include!("support/aot_compiled.rs");

const TESTS: &str = "ASL.Tests.Unit.AOTTests.";

// The C# file's programs: what is compiled here is what is compiled there
fn program(name: &str) -> String {
    let file = CsFile::load("Unit/AOTTests.cs");
    match name {
        "Endless" => file.local("ACompiledLoopStopsAtTheTimeLimit", name),
        "Deep" => file.local("CompiledRecursionStopsBeforeTheStackEnds", name),
        _ => file.konst(name).to_string(),
    }
}

fn make(source: &str, time_limit: Duration) -> Rc<dyn ASLScript> {
    let mut options = ASLOptions::new();
    options.file_name = "shipped.asl".to_string();
    options.time_limit = time_limit;
    <dyn ASLScript>::forge(source, Some(options)).unwrap_or_else(|why| panic!("{why}"))
}

// What a program gives back (or what it threw said), and how many of its functions ran compiled and interpreted
fn run(source: &str) -> (String, usize, usize) {
    let (compiled, interpreted) = (ForgeCompiled::attached(), ForgeCompiled::interpreted());
    let script = make(source, Duration::ZERO);
    let result = run_settled(&script).map_or_else(|why| why, Option::unwrap_or_default);
    script.dispose();
    (result, ForgeCompiled::attached() - compiled, ForgeCompiled::interpreted() - interpreted)
}

fn written() -> String {
    let aot = ForgeAOT::new();
    for name in ["Shipped", "Calls", "Endless", "Deep"] {
        let script = make(&program(name), Duration::ZERO);
        aot.add(&*script);
        script.dispose();
    }
    aot.write("compiled").text
}

fn check(ok: bool, what: impl FnOnce() -> String) -> Result<(), String> {
    if ok {
        Ok(())
    } else {
        Err(what())
    }
}

fn gives(expected: &str, got: &str) -> Result<(), String> {
    check(expected == got, || format!("expected {expected:?}, got {got:?}"))
}

#[test]
fn no_handler_is_described_in_two_ways() {
    let conflicts = ForgeHandlers::conflicts();
    assert!(conflicts.is_empty(), "{} conflicts:\n{conflicts:#?}", conflicts.len());
}

#[test]
fn the_same_program_is_written_the_same_every_time() {
    fact(&format!("{TESTS}TheSameProgramIsWrittenTheSameEveryTime"), || {
        let text = written();
        check(text == written(), || "written again, it is not the same".into())?;
        if std::env::var_os("ASL_UPDATE_AOT").is_some() {
            return std::fs::write(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/support/aot_compiled.rs"), &text).map_err(|e| e.to_string());
        }

        // (A Windows checkout has CRLF)
        let known = include_str!("support/aot_compiled.rs").replace("\r\n", "\n");
        check(text == known, || "what Forge lowers to has changed: ASL_UPDATE_AOT=1 cargo test --test aot, then again".into())
    });
}

#[test]
fn shipped_code_runs_compiled_and_an_addon_beside_it_interpreted() {
    fact(&format!("{TESTS}ShippedCodeRunsCompiledAndAnAddonBesideItInterpreted"), || {
        let shipped = program("Shipped");
        let interpreted = run(&shipped).0;
        compiled::register();
        let (result, ran, missing) = run(&shipped);
        gives("610 16.0 -3 -5 three divided by zero 10 5 n39 285 -1 2 42", &interpreted)?;
        gives(&interpreted, &result)?;
        check(ran > 20 && missing == 0, || format!("{ran} compiled, {missing} interpreted"))?;

        // An addon with the same functions but one: that one is interpreted, called from compiled code and calling it
        let (changed, ran, missing) = run(&shipped.replace("fib(n - 1) + fib(n - 2)", "fib(n - 2) + fib(n - 1) + 1"));
        gives(&interpreted.replacen("610", "1596", 1), &changed)?;
        check(ran > 20 && missing > 0, || format!("{ran} compiled, {missing} interpreted"))
    });
}

#[test]
fn compiled_functions_call_each_other() {
    fact(&format!("{TESTS}CompiledFunctionsCallEachOther"), || {
        let calls = program("Calls");
        let expected = program("CallsGive");
        gives(&expected, &run(&calls).0)?;
        compiled::register();

        // Collected often: what a function without a frame holds must not be missed
        Sweeper::set_forced_threshold(Some(4096));
        let (result, ran, missing) = run(&calls);
        Sweeper::set_forced_threshold(None);
        gives(&expected, &result)?;
        check(ran > 20 && missing == 0, || format!("{ran} compiled, {missing} interpreted"))
    });
}

#[test]
fn a_compiled_loop_stops_at_the_time_limit() {
    fact(&format!("{TESTS}ACompiledLoopStopsAtTheTimeLimit"), || {
        compiled::register();
        let script = make(&program("Endless"), Duration::from_millis(50));
        let stopped = script.run(&[]);
        script.dispose();
        let limit = stopped.err().and_then(|why| why.limit());
        check(limit == Some(ASLLimit::Time), || format!("stopped by {limit:?}"))
    });
}

#[test]
fn compiled_recursion_stops_before_the_stack_ends() {
    fact(&format!("{TESTS}CompiledRecursionStopsBeforeTheStackEnds"), || {
        compiled::register();
        let (message, ran, _) = run(&program("Deep"));
        check(ran > 0 && message.to_lowercase().contains("deep"), || format!("{ran} compiled: {message}"))
    });
}
