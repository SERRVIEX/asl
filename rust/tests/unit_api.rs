//! The C# `Tests/Unit` classes of the host's API: `ASLApiTests` (the one-call API, every case on Forge),
//! `HostingTests` (what the host passes a script and gets back, and every way it can ask wrong), `ProgramTests`
//! (several entries compiled as one program) and `GeneratorTests` (bytecode for the whole library). The sources and
//! expectations are read from the C# files.
//!
//! What the C# throws as an `ArgumentException`, `InvalidOperationException`, `NotSupportedException` or
//! `ObjectDisposedException` at the host is a panic in the Rust API: checked here by catching it.

mod support;

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::rc::Rc;
use std::sync::Arc;

use asl::runtime::foreign::{HostObject, HostType, HostTyped};
use asl::runtime::foreign_registry::ForeignRegistry;
use asl::runtime::host_functions::HostException;
use asl::runtime::value::Value;
use asl::scripting::asl_domains::{ASLDomains, Uri};
use asl::scripting::asl_instance::ASLInstance;
use asl::scripting::asl_options::ASLOptions;
use asl::scripting::asl_script::ASLScript;
use asl::scripting::asl_script_create::ASLScriptError;
use asl::semantics::compilation::Compilation;
use asl::source::SourceFile;
use support::cs::{CsFile, Val};
use support::*;

// ---- what crosses, as the C# `Assert.Equal(object, object)` compares it: the type and the value --------------------

fn tagged(value: &Option<HostObject>) -> String {
    let Some(value) = value else { return "null".into() };
    let any: &dyn Any = &**value;
    if let Some(s) = any.downcast_ref::<String>() {
        return format!("string {s}");
    }
    if let Some(n) = any.downcast_ref::<i32>() {
        return format!("int {n}");
    }
    if let Some(n) = any.downcast_ref::<i64>() {
        return format!("long {n}");
    }
    if let Some(n) = any.downcast_ref::<f64>() {
        return format!("double {}", real(*n, 17));
    }
    if let Some(n) = any.downcast_ref::<f32>() {
        return format!("float {n}");
    }
    if let Some(b) = any.downcast_ref::<bool>() {
        return format!("bool {}", if *b { "True" } else { "False" });
    }
    if let Some(c) = any.downcast_ref::<char>() {
        return format!("char {c}");
    }
    format!("other {}", show(value))
}

// A C# literal as `tagged` shows the value it makes
fn tag_of(value: &Val) -> String {
    match value {
        Val::Str(s) => format!("string {s}"),
        Val::Raw(r) if r == "null" => "null".into(),
        Val::Raw(r) if r == "true" || r == "false" => format!("bool {}", if r == "true" { "True" } else { "False" }),
        Val::Raw(r) => {
            let t = r.replace('_', "");
            if let Some(n) = t.strip_suffix('L') {
                format!("long {n}")
            } else if let Some(n) = t.strip_suffix('f') {
                format!("float {}", n.parse::<f32>().unwrap())
            } else if t.contains('.') {
                format!("double {}", real(t.trim_end_matches('d').parse::<f64>().unwrap(), 17))
            } else {
                format!("int {t}")
            }
        }
        other => panic!("not a literal: {other:?}"),
    }
}

fn same(expected: &str, got: &Option<HostObject>) -> Result<(), String> {
    let got = tagged(got);
    if got == expected {
        Ok(())
    } else {
        Err(format!("expected {expected:?}, got {got:?}"))
    }
}

fn arg<T: 'static>(value: T) -> Option<HostObject> {
    Some(Rc::new(value))
}

fn text(value: &str) -> Option<HostObject> {
    Some(Rc::new(value.to_string()))
}

// What a call the C# answers with an exception at the host panicked with
fn panics<R>(body: impl FnOnce() -> R) -> Result<String, String> {
    match catch_unwind(AssertUnwindSafe(body)) {
        Ok(_) => Err("it did not fail".into()),
        Err(panic) => Ok(panic.downcast_ref::<String>().cloned().or_else(|| panic.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default()),
    }
}

fn check(ok: bool, what: impl FnOnce() -> String) -> Result<(), String> {
    if ok {
        Ok(())
    } else {
        Err(what())
    }
}

fn made(source: &str, options: ASLOptions) -> Result<Rc<dyn ASLScript>, String> {
    forge(source, options)
}

fn plain(source: &str) -> Result<Rc<dyn ASLScript>, String> {
    forge(source, ASLOptions::new())
}

fn ran(script: &Rc<dyn ASLScript>) -> Result<Option<HostObject>, String> {
    script.run(&[]).map_err(|e| e.message().to_string())
}

fn called(script: &Rc<dyn ASLScript>, name: &str, arguments: &[Option<HostObject>]) -> Result<Option<HostObject>, String> {
    script.call(name, arguments).map_err(|e| format!("{name}: {}", e.message()))
}

// The compile fails, its message saying `says`
fn refused(source: &str, options: ASLOptions, says: &str) -> Result<(), String> {
    match <dyn ASLScript>::forge(source, Some(options)) {
        Err(ASLScriptError::Compile(failed)) if failed.message().contains(says) => Ok(()),
        Err(ASLScriptError::Compile(failed)) => Err(format!("expected an error saying {says:?}, got: {}", failed.message())),
        Err(other) => Err(format!("expected a compile error, got: {other}")),
        Ok(script) => {
            script.dispose();
            Err(format!("compiled, expected an error saying {says:?}"))
        }
    }
}

// A compilation of one file declared and bound: whether a diagnostic says `error`
fn diagnosed(source: &str, error: &str) -> Result<(), String> {
    let compilation = Compilation::new();
    compilation.add_source(Rc::new(SourceFile::new("m.asl", source)));
    compilation.declare();
    compilation.bind_bodies();
    let said: Vec<String> = compilation.diagnostics().items().iter().map(|d| d.format(None)).collect();
    check(said.iter().any(|d| d.contains(error)), || format!("no diagnostic says {error:?}: {said:?}"))
}

const API: &str = "ASL.Tests.Unit.ASLApiTests.";

fn api() -> CsFile {
    CsFile::load("Unit/ASLApiTests.cs")
}

// A theory's rows, each a case named by its number
fn rows(file: &CsFile, method: &str) -> Vec<(String, Vec<Val>)> {
    file.rows(method).into_iter().enumerate().map(|(i, r)| (format!("{method}#{i}"), r.clone())).collect()
}

// The `wrapper` the theory writes its row's `body` into (`"..." + body + "..."`)
fn wrapper(file: &CsFile, method: &str) -> String {
    file.strings_of(method).into_iter().find(|s| s.contains("body")).unwrap_or_else(|| panic!("{method} has no wrapper"))
}

// A [Fact] forging its first string and running it, `Run()` giving its second
fn runs_to(method: &str, settled: bool) {
    let strings = api().strings_of(method);
    fact(&format!("{API}{method}"), move || {
        let script = plain(&strings[0])?;
        let got = if settled { run_settled(&script) } else { run_plain(&script) };
        script.dispose();
        expect(Some(&strings[1]), got)
    });
}

// ---- ASLApiTests ---------------------------------------------------------------------------------------------

#[test]
fn camel_case_entries_give_their_answer() {
    let cases: Vec<(String, Vec<Val>)> = api().theory_data("EntryCases").into_iter().map(|r| (r[0].str().to_string(), r)).collect();
    run_table(&format!("{API}CamelCaseEntriesGiveTheirAnswer"), cases, |name, row| {
        let script = made(row[2].str(), options(&format!("{name}.asl"), &[]))?;
        let got = run_plain(&script);
        script.dispose();
        expect(Some(row[1].str()), got)
    });
}

#[test]
fn uppercase_main_has_no_special_entry_meaning() {
    let strings = api().strings_of("UppercaseMainHasNoSpecialEntryMeaning");
    fact(&format!("{API}UppercaseMainHasNoSpecialEntryMeaning"), move || {
        let script = plain(&strings[0])?;
        let said = panics(|| script.run(&[]));
        script.dispose();
        check(said.as_deref() == Ok(strings[1].as_str()), || format!("{said:?}"))
    });
}

#[test]
fn generated_entry_does_not_hide_a_modules_main() {
    let strings = api().strings_of("GeneratedEntryDoesNotHideAModulesMain");
    fact(&format!("{API}GeneratedEntryDoesNotHideAModulesMain"), move || {
        let script = made(&strings[0], options("script.asl", &[(&strings[1], &strings[2])]))?;
        let got = ran(&script);
        script.dispose();
        same("int 14", &got?)
    });
}

fn api_script() -> Result<Rc<dyn ASLScript>, String> {
    plain(api().konst("Source"))
}

#[test]
fn run_and_call_take_and_give_back_plain_host_values() {
    run_table(&format!("{API}RunAndCallTakeAndGiveBackPlainHostValues"), vec![("forge".to_string(), ())], |_, _| {
        let script = api_script()?;
        let result = (|| {
            same("string ran", &ran(&script)?)?;
            same("long 84", &called(&script, "Game.Rules.doubled", &[arg(42i32)])?)?;
            check(script.call_as::<f64>("Game.Rules.half", &[arg(2.5f64)]).ok().flatten() == Some(1.25), || "half".into())?;
            same("bool True", &called(&script, "Game.Rules.even", &[arg(4i32)])?)?;
            check(script.call_as::<String>("Game.Rules.greet", &[text("Ada")]).ok().flatten().as_deref() == Some("hi Ada"), || "greet".into())?;
            check(script.call_as::<i32>("Game.Rules.sum", &[arg(vec![1i32, 2, 3])]).ok().flatten() == Some(6), || "sum".into())?;
            let words = script.call_as::<Vec<Option<String>>>("Game.Rules.words", &[]).map_err(|e| e.message().to_string())?;
            check(words == Some(vec![Some("a".into()), Some("b".into())]), || format!("words {words:?}"))
        })();
        script.dispose();
        result
    });
}

#[test]
fn the_scripts_objects_are_reached_by_name() {
    run_table(&format!("{API}TheScriptsObjectsAreReachedByName"), vec![("forge".to_string(), ())], |_, _| {
        let script = api_script()?;
        let result = (|| {
            let player = script.create("Game.Player", &[text("Ada"), arg(30i32)]).map_err(|e| e.message().to_string())?;
            check(player.type_name().as_deref() == Some("Game.Player"), || "type name".into())?;
            check(player.get_as::<String>("name").ok().flatten().as_deref() == Some("Ada"), || "name".into())?;

            // The property's own setter runs: it clamps at zero
            player.set("health", arg(-70i32)).map_err(|e| e.message().to_string())?;
            check(player.get_as::<i32>("health").ok().flatten() == Some(0), || "clamped".into())?;
            player.set("health", arg(30i32)).map_err(|e| e.message().to_string())?;
            player.call("damage", &[arg(12i32)]).map_err(|e| e.message().to_string())?;
            check(player.call_as::<String>("describe", &[]).ok().flatten().as_deref() == Some("Ada 18"), || "describe".into())?;

            let made = script.call_as::<Rc<dyn ASLInstance>>("Game.Rules.make", &[text("Grace")]).map_err(|e| e.message().to_string())?.ok_or("no object")?;
            check(made.call_as::<String>("describe", &[]).ok().flatten().as_deref() == Some("Grace 10"), || "made".into())
        })();
        script.dispose();
        result
    });
}

#[test]
fn a_closure_the_script_hands_back_is_called_from_the_host() {
    run_table(&format!("{API}AClosureTheScriptHandsBackIsCalledFromTheHost"), vec![("forge".to_string(), ())], |_, _| {
        let script = api_script()?;
        let result = (|| {
            let add = script.call_as::<Rc<dyn ASLInstance>>("Game.Rules.adder", &[arg(7i32)]).map_err(|e| e.message().to_string())?.ok_or("no closure")?;
            same("int 17", &add.invoke(&[arg(10i32)]).map_err(|e| e.message().to_string())?)
        })();
        script.dispose();
        result
    });
}

#[test]
fn host_functions_are_bound_and_can_call_back_into_the_script() {
    run_table(&format!("{API}HostFunctionsAreBoundAndCanCallBackIntoTheScript"), vec![("forge".to_string(), ())], |_, _| {
        let script = api_script()?;
        script.bind("Game.Bridge.twice", Rc::new(|_, a| Ok(Value::int(a[0].bits() * 2))));
        script.bind("Game.Bridge.apply", Rc::new(|context, a| context.invoke(a[0].object(), &a[1..2]).map_err(HostException::from)));
        let result = (|| {
            check(script.call_as::<i32>("Game.Rules.twice", &[arg(21i32)]).map_err(|e| e.message().to_string())? == Some(42), || "twice".into())?;
            check(script.call_as::<i32>("Game.Rules.callback", &[arg(5i32)]).map_err(|e| e.message().to_string())? == Some(50), || "callback".into())
        })();
        script.dispose();
        result
    });
}

#[test]
fn what_the_script_throws_arrives_as_an_asl_exception() {
    run_table(&format!("{API}WhatTheScriptThrowsArrivesAsAnASLException"), vec![("forge".to_string(), ())], |_, _| {
        let script = api_script()?;
        let result = (|| {
            let thrown = script.call("Game.Rules.fail", &[]).err().ok_or("it did not throw")?;
            check(thrown.script_type() == "System.InvalidOperationException", || thrown.script_type().to_string())?;
            check(thrown.script_message() == "nope", || thrown.script_message().to_string())?;
            panics(|| script.call("Game.Rules.Missing", &[])).map(|_| ())
        })();
        script.dispose();
        result
    });
}

#[test]
fn a_script_that_does_not_compile_says_where() {
    let strings = api().strings_of("AScriptThatDoesNotCompileSaysWhere");
    fact(&format!("{API}AScriptThatDoesNotCompileSaysWhere"), move || match <dyn ASLScript>::forge(&strings[0], None) {
        Err(ASLScriptError::Compile(failed)) => {
            check(!failed.errors().is_empty(), || "no errors".into())?;
            check(failed.message().contains(&strings[1]), || failed.message().to_string())
        }
        Err(other) => Err(format!("another error: {other}")),
        Ok(_) => Err("it compiled".into()),
    });
}

#[test]
fn async_functions_stop_at_await_and_go_on_when_the_promise_settles() {
    let strings = api().strings_of("AsyncFunctionsStopAtAwaitAndGoOnWhenThePromiseSettles");
    fact(&format!("{API}AsyncFunctionsStopAtAwaitAndGoOnWhenThePromiseSettles"), move || {
        let script = plain(&strings[0])?;
        let result = (|| {
            expect(Some(&strings[1]), run_settled(&script))?;
            let order = script.call_as::<String>(&strings[3], &[]).map_err(|e| e.message().to_string())?.unwrap_or_default();
            check(order.starts_with(&strings[2]), || order.clone())
        })();
        script.dispose();
        result
    });
}

#[test]
fn a_rejected_promise_throws_where_the_host_waits_for_it() {
    let strings = api().strings_of("ARejectedPromiseThrowsWhereTheHostWaitsForIt");
    fact(&format!("{API}ARejectedPromiseThrowsWhereTheHostWaitsForIt"), move || {
        let script = plain(&strings[0])?;
        let got = run_settled(&script);
        script.dispose();
        match got {
            Err(e) => check(e.contains(&strings[1]), || e.clone()),
            Ok(v) => Err(format!("it settled with {v:?}")),
        }
    });
}

#[test]
fn timers_run_when_the_host_turns_the_loop() {
    let strings = api().strings_of("TimersRunWhenTheHostTurnsTheLoop");
    fact(&format!("{API}TimersRunWhenTheHostTurnsTheLoop"), move || {
        let script = plain(&strings[0])?;
        let result = (|| {
            same("int 0", &ran(&script)?)?;
            check(script.call_as::<i32>("count", &[]).map_err(|e| e.message().to_string())? == Some(1000), || "microtask".into())?;
            let clock = std::time::Instant::now();
            loop {
                let wait = script.run_event_loop().map_err(|e| e.message().to_string())?;
                if wait < 0 || clock.elapsed().as_millis() >= 5000 {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(wait.min(5) as u64));
            }
            let count = script.call_as::<i32>("count", &[]).map_err(|e| e.message().to_string())?;
            check(count == Some(1103), || format!("count {count:?}"))
        })();
        script.dispose();
        result
    });
}

#[test]
fn fetch_only_reaches_approved_domains() {
    let strings = api().strings_of("FetchOnlyReachesApprovedDomains");
    fact(&format!("{API}FetchOnlyReachesApprovedDomains"), move || {
        let mut options = ASLOptions::new();
        options.approved_domains = Some(Arc::new(ASLDomains::new(&[&strings[1], &strings[2]])));
        let script = made(&strings[0], options)?;
        let said = run_settled(&script);
        script.dispose();
        let said = said?.unwrap_or_default();
        for wanted in &strings[3..6] {
            check(said.contains(wanted.as_str()), || format!("{said:?} does not say {wanted:?}"))?;
        }
        Ok(())
    });
}

#[test]
fn a_domain_is_approved_by_name_or_pattern() {
    let file = api();
    let strings = file.strings_of("ADomainIsApprovedByNameOrPattern");
    run_table(&format!("{API}ADomainIsApprovedByNameOrPattern"), rows(&file, "ADomainIsApprovedByNameOrPattern"), move |_, row| {
        let domains = ASLDomains::new(&[&strings[0], &strings[1]]);
        let host = row[0].str();
        let approved = row[1].str() == "true";
        check(domains.allows_host(host) == approved, || format!("{host}: not {approved}"))?;
        check(ASLDomains::new(&[]).approve(&[&strings[2]]).allows_host(host), || "* refused it".into())?;
        check(!ASLDomains::none().allows_host(host), || "none allowed it".into())?;
        check(!domains.allows(&Uri::parse(&strings[3]).ok_or("no uri")?), || "ftp allowed".into())
    });
}

#[test]
fn headers_and_responses_work_without_a_network() {
    runs_to("HeadersAndResponsesWorkWithoutANetwork", true);
}

#[test]
fn await_is_only_allowed_in_an_async_function() {
    let strings = api().strings_of("AwaitIsOnlyAllowedInAnAsyncFunction");
    fact(&format!("{API}AwaitIsOnlyAllowedInAnAsyncFunction"), move || {
        refused(&strings[0], ASLOptions::new(), &strings[1])?;
        refused(&strings[2], ASLOptions::new(), &strings[3])
    });
}

#[test]
fn statements_outside_any_class_are_the_script() {
    let file = api();
    run_table(&format!("{API}StatementsOutsideAnyClassAreTheScript"), rows(&file, "StatementsOutsideAnyClassAreTheScript"), |_, row| {
        let script = plain(row[0].str())?;
        let got = ran(&script);
        script.dispose();
        same(&tag_of(&row[1]), &got?)
    });
}

#[test]
fn functions_outside_any_class_are_called_by_name() {
    let strings = api().strings_of("FunctionsOutsideAnyClassAreCalledByName");
    fact(&format!("{API}FunctionsOutsideAnyClassAreCalledByName"), move || {
        let script = plain(&strings[0])?;
        let first = (|| {
            same(&format!("string {}", strings[1]), &ran(&script)?)?;
            check(script.call_as::<i32>(&strings[2], &[arg(9i32)]).map_err(|e| e.message().to_string())? == Some(81), || "square".into())
        })();
        script.dispose();
        first?;
        let shop = plain(&strings[3])?;
        let second = (|| {
            same(&format!("string {}", strings[4]), &ran(&shop)?)?;
            check(shop.call_as::<i32>(&strings[5], &[arg(10i32)]).map_err(|e| e.message().to_string())? == Some(30), || "price".into())
        })();
        shop.dispose();
        second
    });
}

#[test]
fn a_scripts_functions_share_its_variables() {
    let strings = api().strings_of("AScriptsFunctionsShareItsVariables");
    fact(&format!("{API}AScriptsFunctionsShareItsVariables"), move || {
        let script = plain(&strings[0])?;
        let result = (|| {
            same(&format!("string {}", strings[1]), &ran(&script)?)?;
            // Run again from the top: each variable is set again where its line stands
            same(&format!("string {}", strings[2]), &ran(&script)?)
        })();
        script.dispose();
        result
    });
}

#[test]
fn a_function_outside_a_class_takes_only_who_sees_it() {
    let file = api();
    let says = file.strings_of("AFunctionOutsideAClassTakesOnlyWhoSeesIt").pop().unwrap();
    run_table(&format!("{API}AFunctionOutsideAClassTakesOnlyWhoSeesIt"), rows(&file, "AFunctionOutsideAClassTakesOnlyWhoSeesIt"), move |_, row| {
        refused(row[0].str(), ASLOptions::new(), &format!("{}{}", row[1].str(), says))
    });
}

#[test]
fn a_module_declares_functions_and_fields_of_its_own() {
    let strings = api().strings_of("AModuleDeclaresFunctionsAndFieldsOfItsOwn");
    fact(&format!("{API}AModuleDeclaresFunctionsAndFieldsOfItsOwn"), move || {
        let files = [(strings[2].as_str(), strings[0].as_str()), (strings[3].as_str(), strings[1].as_str())];
        // Imported by name, or named through the module; private ones reach every file of the module
        let script = made(&strings[4], options("script.asl", &files))?;
        let got = ran(&script);
        script.dispose();
        same(&format!("string {}", strings[5]), &got?)?;
        // And no further
        refused(&strings[6], options("script.asl", &files), &strings[7])
    });
}

#[test]
fn a_value_left_on_its_own_line_is_an_error() {
    let file = api();
    let says = file.strings_of("AValueLeftOnItsOwnLineIsAnError").pop().unwrap();
    run_table(&format!("{API}AValueLeftOnItsOwnLineIsAnError"), rows(&file, "AValueLeftOnItsOwnLineIsAnError"), move |_, row| {
        refused(row[0].str(), ASLOptions::new(), &says)
    });
}

#[test]
fn typed_functions_are_called_straight_through() {
    let strings = api().strings_of("TypedFunctionsAreCalledStraightThrough");
    fact(&format!("{API}TypedFunctionsAreCalledStraightThrough"), move || {
        let script = plain(&strings[0])?;
        let result = (|| {
            let e = |e: asl::scripting::asl_exception::ASLException| e.message().to_string();
            let smooth = script.function1::<f64, f64>("smooth");
            check(smooth(0.5).map_err(e)? == Some(0.5), || "smooth 0.5".into())?;
            check(smooth(7.0).map_err(e)? == Some(1.0), || "smooth 7".into())?;
            check(script.function2::<f64, f64, bool>("hot")(0.9, 50.0).map_err(e)? == Some(true), || "hot".into())?;
            check(script.function2::<f64, f64, bool>("hot")(0.9, 10.0).map_err(e)? == Some(false), || "not hot".into())?;
            check(script.function2::<i32, i32, i32>("add")(2, -5).map_err(e)? == Some(-3), || "add".into())?;
            check(script.function1::<i64, i64>("big")(3_000_000_000).map_err(e)? == Some(9_000_000_000), || "big".into())?;
            check(script.function1::<f32, f32>("half")(2.5).map_err(e)? == Some(1.25), || "half".into())?;
            check(script.function1::<i32, i32>("fail")(0).is_err(), || "fail did not throw".into())?;

            // Anything that is not a number or a bool goes the general way, with the same answer
            check(script.function1::<String, String>("greet")("Ada".into()).map_err(e)?.as_deref() == Some("hi Ada"), || "greet".into())
        })();
        script.dispose();
        result
    });
}

#[test]
fn native_math_gives_what_its_body_gives() {
    runs_to("NativeMathGivesWhatItsBodyGives", false);
}

#[test]
fn hex_and_bitwise_work() {
    let file = api();
    run_table(&format!("{API}HexAndBitwiseWork"), rows(&file, "HexAndBitwiseWork"), |_, row| {
        let script = plain(row[0].str())?;
        let got = ran(&script);
        script.dispose();
        same(&tag_of(&row[1]), &got?)
    });
}

#[test]
fn a_compound_assignment_narrows_only_what_fits() {
    let file = api();
    run_table(&format!("{API}ACompoundAssignmentNarrowsOnlyWhatFits"), rows(&file, "ACompoundAssignmentNarrowsOnlyWhatFits"), |_, row| {
        refused(row[0].str(), ASLOptions::new(), "")
    });
}

#[test]
fn functions_are_values_as_func_and_action() {
    let file = api();
    run_table(&format!("{API}FunctionsAreValuesAsFuncAndAction"), rows(&file, "FunctionsAreValuesAsFuncAndAction"), |_, row| {
        let script = plain(row[0].str())?;
        let got = ran(&script);
        script.dispose();
        same(&tag_of(&row[1]), &got?)
    });
}

#[test]
fn anonymous_functions_share_the_variables_they_use() {
    runs_to("AnonymousFunctionsShareTheVariablesTheyUse", false);
}

#[test]
fn a_member_not_there_is_null() {
    runs_to("AMemberNotThereIsNull", false);
}

#[test]
fn let_and_const_infer_their_types() {
    runs_to("LetAndConstInferTheirTypes", false);
}

#[test]
fn consts_are_never_written_and_let_needs_a_type() {
    let file = api();
    let wrapper = wrapper(&file, "ConstsAreNeverWrittenAndLetNeedsAType");
    run_table(&format!("{API}ConstsAreNeverWrittenAndLetNeedsAType"), rows(&file, "ConstsAreNeverWrittenAndLetNeedsAType"), move |_, row| {
        diagnosed(&wrapper.replacen("body", row[0].str(), 1), row[1].str())
    });
}

#[test]
fn object_literals_make_shapes() {
    runs_to("ObjectLiteralsMakeShapes", false);
}

#[test]
fn a_shape_is_checked_field_by_field() {
    let file = api();
    let wrapper = wrapper(&file, "AShapeIsCheckedFieldByField");
    run_table(&format!("{API}AShapeIsCheckedFieldByField"), rows(&file, "AShapeIsCheckedFieldByField"), move |_, row| {
        diagnosed(&wrapper.replacen("body", row[0].str(), 1), row[1].str())
    });
}

#[test]
fn unions_and_literal_types_work() {
    runs_to("UnionsAndLiteralTypesWork", false);
}

#[test]
fn object_literals_have_their_own_types() {
    runs_to("ObjectLiteralsHaveTheirOwnTypes", false);
}

#[test]
fn any_reads_and_writes_members_when_it_runs() {
    runs_to("AnyReadsAndWritesMembersWhenItRuns", false);
}

#[test]
fn json_parses_and_stringifies() {
    runs_to("JSONParsesAndStringifies", false);
}

#[test]
fn object_keys_and_string_indexes_work() {
    runs_to("ObjectKeysAndStringIndexesWork", false);
}

#[test]
fn an_any_number_reads_as_the_number_it_is() {
    runs_to("AnAnyNumberReadsAsTheNumberItIs", false);
}

#[test]
fn objects_spread_and_shorten() {
    runs_to("ObjectsSpreadAndShorten", false);
}

#[test]
fn any_is_truthy_and_keywords_are_member_names() {
    runs_to("AnyIsTruthyAndKeywordsAreMemberNames", false);
}

#[test]
fn functions_are_written_as_asl_writes_them() {
    runs_to("FunctionsAreWrittenAsASLWritesThem", false);
}

#[test]
fn a_parsed_object_missing_a_field_says_which() {
    runs_to("AParsedObjectMissingAFieldSaysWhich", false);
}

#[test]
fn a_union_takes_only_what_it_may_hold() {
    let file = api();
    let wrapper = wrapper(&file, "AUnionTakesOnlyWhatItMayHold");
    run_table(&format!("{API}AUnionTakesOnlyWhatItMayHold"), rows(&file, "AUnionTakesOnlyWhatItMayHold"), move |_, row| {
        diagnosed(&wrapper.replacen("body", row[0].str(), 1), row[1].str())
    });
}

// ---- HostingTests ----------------------------------------------------------------------------------------------

const HOSTING: &str = "ASL.Tests.Unit.HostingTests.";

struct Door {
    open: Cell<bool>,
    knocks: Cell<i32>,
}

impl HostTyped for Door {
    fn host_type() -> HostType {
        HostType::class::<Door>("Door", Some("Host"))
    }
}

fn door(of: &HostObject) -> Result<&Door, HostException> {
    of.downcast_ref::<Door>().ok_or_else(|| HostException::invalid_operation("not a door"))
}

fn hosting(output: Option<asl::runtime::script_context::TextWriter>) -> Result<Rc<dyn ASLScript>, String> {
    let file = CsFile::load("Unit/HostingTests.cs");
    let strings = file.strings_of("Make");
    // what follows the registration: the file's name, then the helper's name and text
    let at = strings.iter().position(|s| s.ends_with(".asl")).expect("the file's name");
    let strings = &strings[at..];
    let host = ForeignRegistry::new("Host");
    // held as the C# closure holds it (a cycle the test lets be)
    let from = host.clone();
    host.add::<Door>(Some("Door"), Some("Host"))
        .borrow_mut()
        .get("open", HostType::of::<bool>(), |d| Ok(Value::bool(door(d)?.open.get())))
        .set("open", HostType::of::<bool>(), |d, v| {
            door(d)?.open.set(v.bits() != 0);
            Ok(())
        })
        .method(
            "knock",
            HostType::of::<i32>(),
            vec![HostType::of::<i32>()],
            |d, a| {
                let d = door(d)?;
                d.knocks.set(d.knocks.get() + a[0].bits() as i32);
                Ok(Value::int(d.knocks.get() as i64))
            },
            &["times"],
        )
        .r#static(
            "make",
            HostType::of::<Door>(),
            Vec::new(),
            move |_| Ok(from.from(Some(&(Rc::new(Door { open: Cell::new(false), knocks: Cell::new(9) }) as HostObject)))),
            &[],
        );
    let mut options = options(&strings[0], &[(&strings[1], &strings[2])]);
    options.foreign = Some(host);
    options.output = output;
    let script = forge(file.konst("Source"), options)?;
    script.bind("Bridge.fail", Rc::new(|_, _| Err(HostException::invalid_operation("host broke"))));
    script.bind_arity("Bridge.pair", 2, Rc::new(|_, a| Ok(Value::int(a[0].bits() + a[1].bits()))));
    script.bind_arity("Bridge.pair", 1, Rc::new(|_, a| Ok(Value::int(a[0].bits()))));
    ran(&script)?;
    Ok(script)
}

// A [Fact] over the hosting script, disposed after
fn hosted(method: &str, body: impl FnOnce(&Rc<dyn ASLScript>) -> Result<(), String> + Send + 'static) {
    fact(&format!("{HOSTING}{method}"), move || {
        let script = hosting(None)?;
        let result = body(&script);
        script.dispose();
        result
    });
}

// `script.Call(name, args)` answers `expected` (tagged)
fn answers(script: &Rc<dyn ASLScript>, name: &str, arguments: &[Option<HostObject>], expected: &str) -> Result<(), String> {
    same(expected, &called(script, name, arguments)?).map_err(|e| format!("{name}: {e}"))
}

// `script.Call(name, args)` is refused at the host, its message saying `says`
fn wrong(script: &Rc<dyn ASLScript>, name: &str, arguments: &[Option<HostObject>]) -> Result<String, String> {
    panics(|| script.call(name, arguments)).map_err(|_| format!("{name}({}) was taken", arguments.len()))
}

#[test]
fn every_kind_of_result_comes_back_as_its_host_type() {
    hosted("EveryKindOfResultComesBackAsItsHostType", |script| {
        answers(script, "i", &[], "int 7")?;
        answers(script, "l", &[], "long 9000000000")?;
        answers(script, "d", &[], "double 2.5")?;
        answers(script, "f", &[], "float 1.5")?;
        answers(script, "b", &[], "bool True")?;
        answers(script, "s", &[], "string hi")?;
        answers(script, "n", &[], "null")?;
        answers(script, "c", &[], "char x")?;
        let arr = called(script, "arr", &[])?;
        check(arr.as_ref().and_then(|a| a.downcast_ref::<Vec<i32>>()) == Some(&vec![1, 2, 3]), || "arr".into())?;
        let words = called(script, "words", &[])?;
        check(
            words.as_ref().and_then(|a| a.downcast_ref::<Vec<Option<String>>>()) == Some(&vec![Some("a".into()), Some("b".into())]),
            || "words".into(),
        )?;
        let hero = script.call_as::<Rc<dyn ASLInstance>>("hero", &[]).map_err(|e| e.message().to_string())?.ok_or("no hero")?;
        same("string bo", &hero.get("name").map_err(|e| e.message().to_string())?)?;
        let list = script.call_as::<Rc<dyn ASLInstance>>("list", &[]).map_err(|e| e.message().to_string())?.ok_or("no list")?;
        check(list.call_as::<i32>("get", &[arg(0i32)]).map_err(|e| e.message().to_string())? == Some(4), || "list".into())
    });
}

#[test]
fn call_of_t_gives_the_default_when_the_result_is_not_one() {
    hosted("CallOfTGivesTheDefaultWhenTheResultIsNotOne", |script| {
        let e = |e: asl::scripting::asl_exception::ASLException| e.message().to_string();
        check(script.call_as::<i64>("i", &[]).map_err(e)? == Some(7), || "long".into())?;
        check(script.call_as::<f64>("i", &[]).map_err(e)? == Some(7.0), || "double".into())?;
        check(script.call_as::<String>("i", &[]).map_err(e)?.is_none(), || "string".into())?;
        // The C# default(int) is 0: here, no int
        check(script.call_as::<i32>("s", &[]).map_err(e)?.unwrap_or(0) == 0, || "int of text".into())?;
        check(script.call_as::<i32>("l", &[]).map_err(e)?.unwrap_or(0) == 0, || "int of a long too big".into())?;
        check(script.call_as::<Rc<dyn ASLInstance>>("i", &[]).map_err(e)?.is_none(), || "instance".into())
    });
}

#[test]
fn arguments_are_checked_against_what_the_script_declares() {
    hosted("ArgumentsAreCheckedAgainstWhatTheScriptDeclares", |script| {
        answers(script, "twice", &[arg(5i64)], "int 10")?;
        answers(script, "twice", &[arg(5i16)], "int 10")?;
        answers(script, "twice", &[arg(4.0f64)], "int 8")?;
        answers(script, "half", &[arg(2.5f32)], "double 1.25")?;
        answers(script, "half", &[arg(2i32)], "double 1")?;
        answers(script, "len", &[arg('x')], "int 1")?;

        let said = wrong(script, "twice", &[text("abc")])?;
        check(said.contains("'x' is int"), || said.clone())?;
        check(said.contains("(Parameter 'x')"), || said.clone())?;
        wrong(script, "twice", &[arg(2.7f64)])?;
        wrong(script, "twice", &[arg(true)])?;
        wrong(script, "twice", &[None])?;
        wrong(script, "twice", &[arg(5_000_000_000i64)])?;
        wrong(script, "small", &[arg(300i32)])?;
        wrong(script, "len", &[arg(5i32)])?;
        wrong(script, "half", &[text("2")])?;
        wrong(script, "named", &[arg(3i32)])?;
        wrong(script, "named", &[text("ann")])?;
        wrong(script, "useDoor", &[text("nope")])?;
        Ok(())
    });
}

#[test]
fn arrays_and_lists_are_made_the_array_a_parameter_takes() {
    hosted("ArraysAndListsAreMadeTheArrayAParameterTakes", |script| {
        answers(script, "sum", &[arg(vec![1i32, 2, 3])], "int 6")?;
        answers(script, "sum", &[arg(vec![1i64, 2, 3])], "int 6")?;
        // A C# List<int> is a Vec here too
        answers(script, "sum", &[arg(vec![1i32, 2])], "int 3")?;
        answers(script, "sum", &[arg(Vec::<i32>::new())], "int 0")?;
        answers(script, "reals", &[arg(vec![1i32, 3])], "double 4")?;
        answers(script, "reals", &[arg(vec![1.0f64, 1.5])], "double 2.5")?;
        answers(script, "joined", &[arg(vec!["a".to_string(), "b".to_string()])], "string 2:a")?;
        wrong(script, "sum", &[arg(5i32)])?;
        wrong(script, "sum", &[text("123")])?;
        wrong(script, "sum", &[arg(vec![arg(1i32), text("two")])])?;
        wrong(script, "sum", &[arg(vec![1.5f64])])?;
        Ok(())
    });
}

#[test]
fn any_unknown_and_nullable_take_numbers_boxed() {
    hosted("AnyUnknownAndNullableTakeNumbersBoxed", |script| {
        answers(script, "echo", &[arg(5i32)], "string 5")?;
        answers(script, "echo", &[text("x")], "string x")?;
        answers(script, "echo", &[arg(true)], "string true")?;
        answers(script, "echo", &[None], "string null")?;
        answers(script, "kind", &[arg(5i32)], "string int")?;
        answers(script, "kind", &[arg(2.5f64)], "string double")?;
        answers(script, "kind", &[arg(false)], "string bool")?;
        answers(script, "kind", &[text("s")], "string string")?;
        answers(script, "maybe", &[arg(3i32)], "string got 3")?;
        answers(script, "maybe", &[None], "string none")?;
        wrong(script, "maybe", &[text("3")])?;
        Ok(())
    });
}

#[test]
fn trailing_defaults_and_rest_may_be_left_out() {
    hosted("TrailingDefaultsAndRestMayBeLeftOut", |script| {
        answers(script, "maybe", &[], "string none")?;
        answers(script, "greet", &[text("ann")], "string hi ann;")?;
        answers(script, "greet", &[text("ann"), text("yo")], "string yo ann;")?;
        answers(script, "greet", &[text("ann"), text("yo"), arg(2i32)], "string yo ann;yo ann;")?;
        answers(script, "total", &[], "int 0")?;
        answers(script, "total", &[arg(vec![1i32, 2, 3])], "int 6")?;
        wrong(script, "greet", &[])?;

        let hero = script.create("Hero", &[]).map_err(|e| e.message().to_string())?;
        same("int 13", &hero.call("heal", &[arg(3i32)]).map_err(|e| e.message().to_string())?)?;
        same("int 19", &hero.call("heal", &[arg(3i32), arg(true)]).map_err(|e| e.message().to_string())?)
    });
}

// What stands for the C# `DayOfWeek`: a host enum crossing as its number (Friday is 5)
#[derive(Clone, Copy)]
#[allow(dead_code)]
enum DayOfWeek {
    Sunday,
    Monday,
    Tuesday,
    Wednesday,
    Thursday,
    Friday,
    Saturday,
}

#[test]
fn enums_take_their_members_or_their_numbers() {
    hosted("EnumsTakeTheirMembersOrTheirNumbers", |script| {
        answers(script, "mood", &[arg(5i32)], "int 1")?;
        answers(script, "mood", &[arg(0i32)], "int 0")?;
        // A Rust enum is not a number the host hands over: its number is (what `Enum` converts to in the C#)
        answers(script, "mood", &[arg(DayOfWeek::Friday as i32)], "int 1")?;
        wrong(script, "mood", &[text("Angry")])?;
        Ok(())
    });
}

#[test]
fn create_runs_the_field_initializers_then_the_constructor() {
    hosted("CreateRunsTheFieldInitializersThenTheConstructor", |script| {
        let e = |e: asl::scripting::asl_exception::ASLException| e.message().to_string();
        let hero = script.create("Hero", &[]).map_err(e)?;
        same("string ann", &hero.get("name").map_err(e)?)?;
        same("int 10", &hero.get("hp").map_err(e)?)?;
        same("string zed", &script.create("Hero", &[text("zed")]).map_err(e)?.get("name").map_err(e)?)?;

        // The base class's initialisers first, then the derived one's, then its constructor
        let champion = script.create("Champion", &[]).map_err(e)?;
        same("string ann", &champion.get("name").map_err(e)?)?;
        same("string the bold", &champion.get("title").map_err(e)?)?;
        same("int 15", &champion.get("hp").map_err(e)?)?;
        answers(script, "named", &[arg(champion)], "string ann")
    });
}

#[test]
fn fields_are_set_only_to_what_they_hold() {
    hosted("FieldsAreSetOnlyToWhatTheyHold", |script| {
        let e = |e: asl::scripting::asl_exception::ASLException| e.message().to_string();
        let hero = script.create("Hero", &[]).map_err(e)?;
        hero.set("hp", arg(3i32)).map_err(e)?;
        same("int 3", &hero.get("hp").map_err(e)?)?;
        hero.set("name", text("bea")).map_err(e)?;
        same("string bea", &hero.get("name").map_err(e)?)?;
        panics(|| hero.set("hp", text("x"))).map_err(|_| "hp = x")?;
        panics(|| hero.set("hp", arg(1.5f64))).map_err(|_| "hp = 1.5")?;
        panics(|| hero.set("name", arg(4i32))).map_err(|_| "name = 4")?;
        same("int 3", &hero.get("hp").map_err(e)?)?;
        panics(|| hero.get("nope")).map_err(|_| "get nope")?;
        panics(|| hero.set("nope", arg(1i32))).map_err(|_| "set nope")?;
        panics(|| hero.call("nope", &[])).map_err(|_| "call nope")?;
        panics(|| hero.call("heal", &[arg(1i32), arg(true), arg(3i32)])).map_err(|_| "heal of three")?;
        Ok(())
    });
}

#[test]
fn wrong_names_and_counts_are_argument_exceptions() {
    hosted("WrongNamesAndCountsAreArgumentExceptions", |script| {
        wrong(script, "nope", &[])?;
        wrong(script, "twice", &[])?;
        wrong(script, "twice", &[arg(1i32), arg(2i32)])?;
        panics(|| script.create("Nobody", &[])).map_err(|_| "Nobody")?;
        panics(|| script.create("Hero", &[arg(1i32), arg(2i32)])).map_err(|_| "Hero(1, 2)")?;
        panics(|| script.function0::<i32>("nope")()).map_err(|_| "function nope")?;
        panics(|| script.function2::<i32, i32, i32>("twice")(1, 2)).map_err(|_| "function twice(1, 2)")?;
        check(script.function1::<i32, i32>("twice")(21).map_err(|e| e.message().to_string())? == Some(42), || "twice".into())
    });
}

#[test]
fn a_generic_is_called_through_the_script_not_directly() {
    hosted("AGenericIsCalledThroughTheScriptNotDirectly", |script| {
        let said = wrong(script, "first", &[arg(vec![3i32, 4])])?;
        check(said.contains("generic"), || said.clone())
    });
}

#[test]
fn what_the_host_throws_is_caught_in_the_script() {
    hosted("WhatTheHostThrowsIsCaughtInTheScript", |script| {
        answers(script, "catches", &[], "string caught host broke")?;
        answers(script, "finallyRuns", &[], "string fc")?;
        answers(script, "pairs", &[], "int 37")?;
        let thrown = script.call("boom", &[]).err().ok_or("boom did not throw")?;
        check(thrown.script_type() == "System.InvalidOperationException", || thrown.script_type().to_string())?;
        check(thrown.script_message() == "script says no", || thrown.script_message().to_string())
    });
}

#[test]
fn the_hosts_own_types_are_used_through_their_registrations() {
    hosted("TheHostsOwnTypesAreUsedThroughTheirRegistrations", |script| {
        let given = Rc::new(Door { open: Cell::new(false), knocks: Cell::new(0) });
        answers(script, "useDoor", &[Some(given.clone() as HostObject)], "string true 5")?;
        check(given.open.get(), || "not opened".into())?;
        check(given.knocks.get() == 5, || format!("{} knocks", given.knocks.get()))?;
        let made = called(script, "madeDoor", &[])?;
        check(made.as_ref().and_then(|d| d.downcast_ref::<Door>()).map(|d| d.knocks.get()) == Some(9), || "made door".into())?;

        // Through a null, as on the script's own objects: an exception the script can catch
        answers(script, "nullDoor", &[], "string caught")?;
        let thrown = script.call("useDoor", &[None]).err().ok_or("a null door did not throw")?;
        check(thrown.script_type() == "System.NullReferenceException", || thrown.script_type().to_string())
    });
}

#[test]
fn output_sources_and_promises_reach_the_host() {
    fact(&format!("{HOSTING}OutputSourcesAndPromisesReachTheHost"), || {
        let printed: Rc<RefCell<Vec<u8>>> = Rc::new(RefCell::new(Vec::new()));
        struct Into(Rc<RefCell<Vec<u8>>>);
        impl std::io::Write for Into {
            fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
                self.0.borrow_mut().extend_from_slice(bytes);
                Ok(bytes.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let output: asl::runtime::script_context::TextWriter = Rc::new(RefCell::new(Into(printed.clone())));
        let script = hosting(Some(output))?;
        let result = (|| {
            called(&script, "say", &[])?;
            let said = String::from_utf8_lossy(&printed.borrow()).replace("\r\n", "\n");
            check(said == "[1] hello\n[2] there\n", || format!("printed {said:?}"))?;
            answers(&script, "fromOther", &[], "int 41")?;
            let later = called(&script, "later", &[arg(4i32)])?;
            same("int 5", &script.run_until_settled(later).map_err(|e| e.message().to_string())?)?;
            let forever = called(&script, "forever", &[])?;
            panics(|| script.run_until_settled(forever)).map(|_| ()).map_err(|_| "a promise that never settles settled".to_string())
        })();
        script.dispose();
        result
    });
}

#[test]
fn a_disposed_script_says_so() {
    fact(&format!("{HOSTING}ADisposedScriptSaysSo"), || {
        let script = hosting(None)?;
        let hero = script.create("Hero", &[]).map_err(|e| e.message().to_string())?;
        script.dispose();
        let said = panics(|| script.call("i", &[])).map_err(|_| "a disposed script ran i")?;
        check(said.contains("disposed"), || said.clone())?;
        let said = panics(|| script.create("Hero", &[])).map_err(|_| "a disposed script made a hero")?;
        check(said.contains("disposed"), || said.clone())?;
        drop(hero);
        Ok(())
    });
}

// ---- ProgramTests ----------------------------------------------------------------------------------------------

const PROGRAM: &str = "ASL.Tests.Unit.ProgramTests.";

fn program_file() -> CsFile {
    CsFile::load("Unit/ProgramTests.cs")
}

fn start() -> Result<Vec<Rc<dyn ASLScript>>, String> {
    let file = program_file();
    let names = file.strings_of("Start");
    let entries = [Rc::new(SourceFile::new(names[0].as_str(), file.konst("First"))), Rc::new(SourceFile::new(names[1].as_str(), file.konst("Second")))];
    let shared = [Rc::new(SourceFile::new(names[2].as_str(), file.konst("Shared")))];
    support::runtime_catalog_bootstrap();
    let program = asl::scripting::asl_program::ASLProgram::compile(&entries, &shared, None).map_err(|e| e.to_string())?;
    program.start().map_err(|e| e.message().to_string())
}

fn counted(script: &Rc<dyn ASLScript>, who: &str) -> Result<i32, String> {
    script.call_as::<i32>("Shared.Counter.add", &[text(who)]).map_err(|e| e.message().to_string())?.ok_or_else(|| "no count".to_string())
}

#[test]
fn each_entry_has_its_own_state() {
    fact(&format!("{PROGRAM}EachEntryHasItsOwnState"), || {
        let scripts = start()?;
        check(scripts.len() == 2, || format!("{} scripts", scripts.len()))?;
        let (first, second) = (&scripts[0], &scripts[1]);
        let result = (|| {
            // Each runs its own top, against its own statics
            ran(first)?;
            ran(second)?;
            // first's top added twice, second's once: each count goes on from its own
            check(counted(first, "host")? == 3, || "first 3".into())?;
            check(counted(second, "host")? == 2, || "second 2".into())?;
            check(counted(first, "host")? == 4, || "first 4".into())?;
            check(counted(second, "host")? == 3, || "second 3".into())
        })();
        first.dispose();
        second.dispose();
        result
    });
}

#[test]
fn each_entry_has_its_own_bindings() {
    fact(&format!("{PROGRAM}EachEntryHasItsOwnBindings"), || {
        let scripts = start()?;
        let (first, second) = (&scripts[0], &scripts[1]);
        first.bind("Shared.Host.name", Rc::new(|_, _| Ok(<dyn asl::runtime::script_context::ScriptContext>::text("one"))));
        second.bind("Shared.Host.name", Rc::new(|_, _| Ok(<dyn asl::runtime::script_context::ScriptContext>::text("two"))));
        let result = (|| {
            check(first.call_as::<String>("Shared.hello", &[]).map_err(|e| e.message().to_string())?.as_deref() == Some("hello one"), || "one".into())?;
            check(second.call_as::<String>("Shared.hello", &[]).map_err(|e| e.message().to_string())?.as_deref() == Some("hello two"), || "two".into())
        })();
        first.dispose();
        second.dispose();
        result
    });
}

#[test]
fn one_gone_the_other_goes_on() {
    fact(&format!("{PROGRAM}OneGoneTheOtherGoesOn"), || {
        let scripts = start()?;
        let (first, second) = (&scripts[0], &scripts[1]);
        let result = (|| {
            ran(first)?;
            ran(second)?;
            first.dispose();

            // The other still makes objects of the shared module's types, and collects
            for i in 0..2000 {
                counted(second, &format!("again {i}"))?;
            }
            check(counted(second, "last")? == 2002, || "2002".into())
        })();
        second.dispose();
        result
    });
}

#[test]
fn a_compile_error_names_its_file() {
    fact(&format!("{PROGRAM}ACompileErrorNamesItsFile"), || {
        let file = program_file();
        let strings = file.strings_of("ACompileErrorNamesItsFile");
        let entries = [Rc::new(SourceFile::new(strings[0].as_str(), file.konst("First"))), Rc::new(SourceFile::new(strings[1].as_str(), strings[2].as_str()))];
        let shared = [Rc::new(SourceFile::new(strings[3].as_str(), file.konst("Shared")))];
        support::runtime_catalog_bootstrap();
        match asl::scripting::asl_program::ASLProgram::compile(&entries, &shared, None) {
            Err(ASLScriptError::Compile(failed)) => check(failed.message().contains(&strings[4]), || failed.message().to_string()),
            Err(other) => Err(format!("another error: {other}")),
            Ok(_) => Err("it compiled".into()),
        }
    });
}

// ---- GeneratorTests --------------------------------------------------------------------------------------------

const GENERATOR: &str = "ASL.Tests.Unit.GeneratorTests.";

use asl::bytecode::bytecode_generator::BytecodeGenerator;
use asl::bytecode::bytecode_instruction::BytecodeModule;

// The library's sources compiled as one compilation of their own (the C# `corpus/lib`, the library's folder)
fn generate() -> (Compilation, BytecodeModule) {
    let folder = support::cs::tests_dir().parent().unwrap().join("Library");
    let mut paths = Vec::new();
    let mut pending = vec![folder];
    while let Some(at) = pending.pop() {
        for entry in std::fs::read_dir(&at).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                pending.push(path);
            } else if path.extension().is_some_and(|e| e == "asl") {
                paths.push(path);
            }
        }
    }
    paths.sort();
    let compilation = Compilation::new();
    for path in paths {
        compilation.add_source(Rc::new(SourceFile::new(path.file_name().unwrap().to_string_lossy().to_string(), std::fs::read_to_string(&path).unwrap())));
    }
    compilation.declare();
    compilation.bind_bodies();
    let mut module = BytecodeModule::new("System");
    BytecodeGenerator::new(compilation.clone(), &mut module).generate_all();
    (compilation, module)
}

#[test]
fn a_small_method_reads_as_expected() {
    let strings = CsFile::load("Unit/GeneratorTests.cs").strings_of("ASmallMethodReadsAsExpected");
    fact(&format!("{GENERATOR}ASmallMethodReadsAsExpected"), move || {
        let compilation = Compilation::new();
        compilation.add_source_text(&strings[0], &strings[1]);
        compilation.declare();
        compilation.bind_bodies();
        let mut module = BytecodeModule::new(&strings[2]);
        BytecodeGenerator::new(compilation.clone(), &mut module).generate_all();
        let text = asl::bytecode::bytecode_printer::BytecodePrinter::print(&module);
        check(!compilation.diagnostics().has_errors(), || text.clone())?;
        for wanted in [&strings[3], &strings[4], &strings[6], &strings[7], &strings[8]] {
            check(text.contains(wanted.as_str()), || format!("no {wanted:?} in:\n{text}"))?;
        }
        check(!text.contains(strings[5].as_str()), || format!("{:?} in:\n{text}", strings[5]))
    });
}

#[test]
fn the_standard_library_generates() {
    fact(&format!("{GENERATOR}TheStandardLibraryGenerates"), || {
        let (compilation, module) = generate();
        check(!compilation.diagnostics().has_errors(), || "the library did not bind".into())?;
        check(module.functions.len() > 300, || format!("only {} functions generated", module.functions.len()))
    });
}

#[test]
fn every_block_ends_in_exactly_one_terminator() {
    fact(&format!("{GENERATOR}EveryBlockEndsInExactlyOneTerminator"), || {
        let (_compilation, module) = generate();
        let mut broken = Vec::new();
        for function in module.functions.iter() {
            let function = function.borrow();
            for block in function.blocks.iter() {
                let block = block.borrow();
                let terminators = block.instructions.iter().filter(|i| asl::bytecode::op::Ops::is_terminator(i.op)).count();
                let ends_with_one = block.instructions.last().is_some_and(|i| asl::bytecode::op::Ops::is_terminator(i.op));
                if terminators != 1 || !ends_with_one {
                    broken.push(format!("{} {}: {} terminator(s), {} instruction(s)", function.name(), block.name(), terminators, block.instructions.len()));
                }
            }
        }
        check(broken.is_empty(), || format!("{} malformed block(s):\n{}", broken.len(), broken.iter().take(20).cloned().collect::<Vec<_>>().join("\n")))
    });
}

#[test]
fn no_instruction_reads_a_register_nothing_defined() {
    fact(&format!("{GENERATOR}NoInstructionReadsARegisterNothingDefined"), || {
        let (_compilation, module) = generate();
        let mut broken = Vec::new();
        for function in module.functions.iter() {
            let function = function.borrow();
            let mut defined = std::collections::HashSet::new();
            for block in function.blocks.iter() {
                for instruction in block.borrow().instructions.iter() {
                    if instruction.has_result() && !instruction.result_is_slot {
                        defined.insert(instruction.result);
                    }
                }
            }
            for block in function.blocks.iter() {
                let block = block.borrow();
                for instruction in block.instructions.iter() {
                    for operand in instruction.operands.iter() {
                        if operand.kind() == asl::bytecode::bytecode_instruction::OperandKind::Register && !defined.contains(&operand.index()) {
                            broken.push(format!("{} {}: {} reads %{}", function.name(), block.name(), asl::bytecode::op::Ops::name_of(instruction.op), operand.index()));
                        }
                    }
                }
            }
        }
        check(broken.is_empty(), || format!("{} undefined read(s):\n{}", broken.len(), broken.iter().take(20).cloned().collect::<Vec<_>>().join("\n")))
    });
}
