//! The C# `Tests/Library` `[Fact]`s (and the theory that calls into a script), each rewritten by hand: the script's
//! source read from the C# file (its consts, its locals, the literals it writes), what the C# asserts checked here the
//! same way, each counted for its C# test method.

mod support;

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::rc::Rc;

use asl::runtime::foreign::{Foreign, HostObject};
use asl::runtime::script_context::{ScriptContext, TextWriter};
use asl::runtime::value::Value;
use asl::scripting::asl_script::ASLScript;
use asl::scripting::asl_script_create::ASLScriptError;
use asl::scripting::react_app::ReactApp;
use serde_json::Value as Json;
use support::cs::CsFile;
use support::*;

type Script = Rc<dyn ASLScript>;
type Checked = Result<(), String>;

fn method(class: &str, name: &str) -> String {
    format!("ASL.Tests.Library.{class}.{name}")
}

fn file(class: &str) -> CsFile {
    CsFile::load(&format!("Library/{class}.cs"))
}

/// `ASLScript.Forge(source, new ASLOptions { FileName = name })`.
fn made(source: &str, file_name: &str) -> Result<Script, String> {
    forge(source, options(file_name, &[]))
}

/// `ASLScript.Forge(source)`: no options.
fn made_plainly(source: &str) -> Result<Script, ASLScriptError> {
    runtime_catalog_bootstrap();
    <dyn ASLScript>::forge(source, None)
}

/// The script used, then disposed (`using`).
fn using<R>(script: Script, body: impl FnOnce(&Script) -> Result<R, String>) -> Result<R, String> {
    let got = body(&script);
    script.dispose();
    got
}

fn s(text: &str) -> Option<HostObject> {
    Some(Rc::new(text.to_string()))
}

fn d(n: f64) -> Option<HostObject> {
    Some(Rc::new(n))
}

fn i(n: i32) -> Option<HostObject> {
    Some(Rc::new(n))
}

fn b(v: bool) -> Option<HostObject> {
    Some(Rc::new(v))
}

/// `script.Call(name, args)`, its answer as C#'s `ToString()` shows it (empty for null).
fn call(script: &Script, name: &str, args: &[Option<HostObject>]) -> Result<String, String> {
    script.call(name, args).map(|v| v.map(|v| show(&v)).unwrap_or_default()).map_err(|e| format!("{name} threw: {}", e.message()))
}

/// `script.Call<string>(name, args).ReplaceLineEndings("\n")`.
fn text(script: &Script, name: &str, args: &[Option<HostObject>]) -> Result<String, String> {
    Ok(lines(&call(script, name, args)?))
}

fn event_loop(script: &Script) -> Checked {
    script.run_event_loop().map(|_| ()).map_err(|e| format!("the event loop threw: {}", e.message()))
}

fn lines(t: &str) -> String {
    t.replace("\r\n", "\n")
}

/// `.ReplaceLineEndings("\n").TrimEnd()`.
fn trimmed(t: &str) -> String {
    lines(t).trim_end().to_string()
}

fn has(hay: &str, needle: &str) -> Checked {
    if hay.contains(needle) {
        Ok(())
    } else {
        Err(format!("{needle:?} is not in:\n{hay}"))
    }
}

fn lacks(hay: &str, needle: &str) -> Checked {
    if hay.contains(needle) {
        Err(format!("{needle:?} should not be in:\n{hay}"))
    } else {
        Ok(())
    }
}

fn same<T: PartialEq + std::fmt::Debug>(expected: T, got: T) -> Checked {
    if expected == got {
        Ok(())
    } else {
        Err(format!("expected {expected:?}\n     got {got:?}"))
    }
}

fn holds(ok: bool, why: impl FnOnce() -> String) -> Checked {
    if ok {
        Ok(())
    } else {
        Err(why())
    }
}

/// The compile fails, its message saying each of `says`.
fn refused(made: Result<Script, ASLScriptError>, says: &[&str]) -> Result<ASLScriptError, String> {
    match made {
        Ok(script) => {
            script.dispose();
            Err(format!("compiled, expected an error saying {says:?}"))
        }
        Err(e) => {
            let message = e.to_string();
            for said in says {
                has(&message, said)?;
            }
            Ok(e)
        }
    }
}

/// A fact that forges a source and compares what `Run()` gave (as a string), line endings made one and the end trimmed.
fn runs_to(class: &'static str, name: &'static str, source: &'static str, expected: &'static str, file_name: &'static str) {
    fact(&method(class, name), move || {
        let f = file(class);
        let (source, expected) = (f.local(name, source), f.local(name, expected));
        using(made(&source, file_name)?, |script| same(trimmed(&expected), trimmed(&run_plain(script)?.unwrap_or_default())))
    });
}

// ---- ArrayMethodTests ----------------------------------------------------------------------------------------------

#[test]
fn array_a_method_no_array_has_is_an_error() {
    fact(&method("ArrayMethodTests", "AMethodNoArrayHasIsAnError"), || {
        let source = file("ArrayMethodTests").strings_in("AMethodNoArrayHasIsAnError").remove(0);
        refused(made_plainly(&source), &["'int[]' has no method 'shuffle'"]).map(|_| ())
    });
}

// ---- LibraryTests ----------------------------------------------------------------------------------------------------

/// The C# `Run(source, options)`: the prelude before it, run until settled, null as "".
fn library_run(source: &str, file_name: &str, output: Option<TextWriter>) -> Result<String, String> {
    let prelude = file("LibraryTests").konst("Prelude").to_string();
    let mut options = options(file_name, &[]);
    options.output = output;
    using(forge(&format!("{prelude}{source}"), options)?, |script| Ok(run_settled(script)?.unwrap_or_default()))
}

fn library_source(name: &str) -> String {
    file("LibraryTests").strings_in(name).remove(0)
}

#[test]
fn library_a_runaway_pattern_stops() {
    fact(&method("LibraryTests", "ARunawayPatternStopsAfterTwoSecondsAsAnException"), || {
        let answer = library_run(&library_source("ARunawayPatternStopsAfterTwoSecondsAsAnException"), "case.asl", None)?;
        same("TimeoutException: the pattern took too long to match", &answer)
    });
}

#[test]
fn library_a_bad_pattern() {
    fact(&method("LibraryTests", "ABadPatternIsAnArgumentException"), || {
        let answer = library_run(&library_source("ABadPatternIsAnArgumentException"), "case.asl", None)?;
        holds(answer.starts_with("'(' is not a pattern"), || format!("it said {answer:?}"))
    });
}

#[test]
fn library_debug_writes_each_level() {
    fact(&method("LibraryTests", "DebugWritesEachLevelThroughTheHostAndAnAssertStops"), || {
        let output = Rc::new(RefCell::new(Vec::<u8>::new()));
        let writer: TextWriter = output.clone();
        let answer = library_run(&library_source("DebugWritesEachLevelThroughTheHostAndAnAssertStops"), "debug.asl", Some(writer))?;
        same("true true it does not hold", &answer)?;
        let written = lines(&String::from_utf8_lossy(&output.borrow()));
        let lines: Vec<&str> = written.trim_end_matches('\n').split('\n').collect();
        same("[1] one", lines[0])?;
        same("[2] two", lines[1])?;
        same("[3] three", lines[2])?;
        same("[3] errors are never silenced", lines[3])?;
        holds(lines[4].starts_with("[3] "), || format!("line 5: {}", lines[4]))?;
        has(lines[4], "bad digits")?;
        same(5, lines.len())
    });
}

#[test]
fn library_the_disk_is_not_there() {
    fact(&method("LibraryTests", "TheDiskIsNotThereUntilTheHostBindsIt"), || {
        let answer = library_run(&library_source("TheDiskIsNotThereUntilTheHostBindsIt"), "case.asl", None)?;
        same("'System.IO.File.readAllText' has no body", &answer)
    });
}

#[test]
fn library_files_and_directories() {
    fact(&method("LibraryTests", "FilesAndDirectoriesGoThroughWhatTheHostBinds"), || {
        let f = file("LibraryTests");
        // `Prelude + """..."""`, after the set's "/data"
        let source = f.strings_in("FilesAndDirectoriesGoThroughWhatTheHostBinds").into_iter().find(|t| t.starts_with(f.konst("Prelude"))).expect("the source");
        let files: Rc<RefCell<BTreeMap<String, String>>> = Rc::default();
        let directories: Rc<RefCell<BTreeSet<String>>> = Rc::new(RefCell::new(BTreeSet::from(["/data".to_string()])));
        let calls: Rc<RefCell<Vec<String>>> = Rc::default();
        let script = made(&source, "disk.asl")?;
        let text = |v: &Value| Foreign::text(v);
        let bind = |name: &str, body: Box<dyn Fn(&[Value]) -> Value>| {
            script.bind(name, Rc::new(move |_, a| Ok(body(a))));
        };
        {
            let files = files.clone();
            bind("System.IO.File.exists", Box::new(move |a| Value::bool(files.borrow().contains_key(&text(&a[0])))));
        }
        {
            let files = files.clone();
            bind(
                "System.IO.File.readAllText",
                Box::new(move |a| files.borrow().get(&text(&a[0])).map(|t| Foreign::of_text(Some(t))).unwrap_or_else(Value::null)),
            );
        }
        {
            let (files, directories) = (files.clone(), directories.clone());
            bind(
                "System.IO.File.writeAllText",
                Box::new(move |a| {
                    let path = text(&a[0]);
                    files.borrow_mut().insert(path.clone(), text(&a[1]));
                    directories.borrow_mut().insert(path[..path.rfind('/').unwrap()].to_string());
                    Value::bool(true)
                }),
            );
        }
        {
            let files = files.clone();
            bind(
                "System.IO.File.appendAllText",
                Box::new(move |a| {
                    let path = text(&a[0]);
                    let was = files.borrow().get(&path).cloned().unwrap_or_default();
                    files.borrow_mut().insert(path, was + &text(&a[1]));
                    Value::bool(true)
                }),
            );
        }
        {
            let files = files.clone();
            bind("System.IO.File.delete", Box::new(move |a| Value::bool(files.borrow_mut().remove(&text(&a[0])).is_some())));
        }
        {
            let (files, calls) = (files.clone(), calls.clone());
            bind(
                "System.IO.File.copyFile",
                Box::new(move |a| {
                    let (from, to, overwrite) = (text(&a[0]), text(&a[1]), a[2].bits() != 0);
                    calls.borrow_mut().push(format!("copy {from} {to} {}", if overwrite { "True" } else { "False" }));
                    let mut files = files.borrow_mut();
                    let Some(content) = files.get(&from).cloned() else { return Value::bool(false) };
                    if files.contains_key(&to) && !overwrite {
                        return Value::bool(false);
                    }
                    files.insert(to, content);
                    Value::bool(true)
                }),
            );
        }
        {
            let files = files.clone();
            bind(
                "System.IO.File.move",
                Box::new(move |a| {
                    let mut files = files.borrow_mut();
                    let Some(moved) = files.remove(&text(&a[0])) else { return Value::bool(false) };
                    files.insert(text(&a[1]), moved);
                    Value::bool(true)
                }),
            );
        }
        {
            let files = files.clone();
            bind("System.IO.File.size", Box::new(move |a| Value::int(files.borrow().get(&text(&a[0])).map(|t| t.len() as i64).unwrap_or(-1))));
        }
        {
            let files = files.clone();
            bind(
                "System.IO.File.modifiedAt",
                Box::new(move |a| Value::int(if files.borrow().contains_key(&text(&a[0])) { 1700000000000 } else { -1 })),
            );
        }
        {
            let directories = directories.clone();
            bind("System.IO.Directory.exists", Box::new(move |a| Value::bool(directories.borrow().contains(&text(&a[0])))));
        }
        {
            let directories = directories.clone();
            bind(
                "System.IO.Directory.create",
                Box::new(move |a| {
                    directories.borrow_mut().insert(text(&a[0]));
                    Value::bool(true)
                }),
            );
        }
        {
            let (files, directories, calls) = (files.clone(), directories.clone(), calls.clone());
            bind(
                "System.IO.Directory.remove",
                Box::new(move |a| {
                    let path = text(&a[0]);
                    let recursive = a[1].bits() != 0;
                    calls.borrow_mut().push(format!("remove {path} {}", if recursive { "True" } else { "False" }));
                    let under = format!("{path}/");
                    let empty = !files.borrow().keys().any(|k| k.starts_with(&under));
                    if !directories.borrow().contains(&path) || (!empty && !recursive) {
                        return Value::bool(false);
                    }
                    files.borrow_mut().retain(|k, _| !k.starts_with(&under));
                    directories.borrow_mut().remove(&path);
                    Value::bool(true)
                }),
            );
        }
        {
            let (files, directories, calls) = (files.clone(), directories.clone(), calls.clone());
            bind(
                "System.IO.Directory.list",
                Box::new(move |a| {
                    let path = text(&a[0]);
                    let want = a[1].bits();
                    let recursive = a[2].bits() != 0;
                    calls.borrow_mut().push(format!("list {path} {want} {}", if recursive { "True" } else { "False" }));
                    let under = |entry: &String| entry.starts_with(&format!("{path}/")) && (recursive || !entry[path.len() + 1..].contains('/'));
                    let mut found: Vec<String> = Vec::new();
                    if want != 2 {
                        found.extend(files.borrow().keys().filter(|k| under(k)).cloned());
                    }
                    if want != 1 {
                        found.extend(directories.borrow().iter().filter(|k| under(k)).cloned());
                    }
                    found.sort();
                    let items: Vec<Value> = found.iter().map(|t| Foreign::of_text(Some(t))).collect();
                    <dyn ScriptContext>::array(&items)
                }),
            );
        }
        bind("System.IO.Directory.current", Box::new(|_| Foreign::of_text(Some("/data"))));
        bind("System.IO.Directory.temporary", Box::new(|_| Foreign::of_text(Some("/tmp"))));

        let answer = using(script, run_settled)?;
        let calls = calls.borrow().clone();
        same(
            Some("true true 9 true false 2:one,two 0 false true true 1:/data/c.png 2 x|y|z true 5 1 9,-1,-1 false true true /data /tmp false"),
            answer.as_deref(),
        )?;
        same(Some("x\ny\nz"), files.borrow().get("/data/b.txt").map(|s| s.as_str()))?;
        same(Some(""), files.borrow().get("/data/gone.txt").map(|s| s.as_str()))?;
        same(
            [
                "copy /data/a.txt /data/b.txt False",
                "copy /data/a.txt /data/c.png True",
                "list /data 1 False",
                "list /data 1 True",
                "list /data 1 False",
                "list /data 2 True",
                "remove /data/sub False",
                "remove /data/sub True",
            ]
            .map(String::from)
            .to_vec(),
            calls,
        )
    });
}

// ---- PropsTests ------------------------------------------------------------------------------------------------------

#[test]
fn props_are_given_by_name() {
    fact(&method("PropsTests", "PropsAreGivenByNameAndTheOptionalOnesMayBeLeftOut"), || {
        let source = file("PropsTests").strings_in("PropsAreGivenByNameAndTheOptionalOnesMayBeLeftOut").remove(0);
        using(made_plainly(&source).map_err(|e| e.to_string())?, |script| same(Some("a:3 b:5".to_string()), run_plain(script)?))
    });
}

#[test]
fn props_a_needed_prop_cannot_be_left_out() {
    fact(&method("PropsTests", "APropTheTypeNeedsCannotBeLeftOut"), || {
        let source = file("PropsTests").strings_in("APropTheTypeNeedsCannotBeLeftOut").remove(0);
        refused(made_plainly(&source), &["'label' is needed and not given", "card({ label: string, width?: int })"]).map(|_| ())
    });
}

#[test]
fn props_children_go_into_any() {
    fact(&method("PropsTests", "ChildrenGoIntoAPropOfAnyType"), || {
        let source = file("PropsTests").strings_in("ChildrenGoIntoAPropOfAnyType").remove(0);
        using(made_plainly(&source).map_err(|e| e.to_string())?, |script| {
            let ran = script.run(&[]).map_err(|e| e.message().to_string())?;
            same(Some(1), ran.and_then(|v| v.downcast_ref::<i32>().copied()))
        })
    });
}

#[test]
fn props_a_mistake_is_reported_once() {
    fact(&method("PropsTests", "AMistakeInAScriptsOwnVariableIsReportedOnce"), || {
        let source = file("PropsTests").strings_in("AMistakeInAScriptsOwnVariableIsReportedOnce").remove(0);
        match refused(made_plainly(&source), &["no named parameter 'labl'"])? {
            ASLScriptError::Compile(e) => same(1, e.errors().len()),
            other => Err(format!("not a compile error: {other}")),
        }
    });
}

// ---- ReactAppTests ---------------------------------------------------------------------------------------------------

#[test]
fn react_app_is_mounted_after_its_top() {
    fact(&method("ReactAppTests", "AppIsMountedAfterItsTop"), || {
        let strings = file("ReactAppTests").strings_in("AppIsMountedAfterItsTop");
        let script = made(&ReactApp::with_mount(&strings[0], &strings[1]), "App.asl")?;
        using(script, |script| run_plain(script).map(|_| ()))
    });
}

#[test]
fn react_app_only_an_app_asl_is_a_start() {
    fact(&method("ReactAppTests", "OnlyAnAppAslIsAStart"), || {
        holds(ReactApp::is_app("app/ui/App.asl"), || "App.asl is an app".into())?;
        holds(!ReactApp::is_app("app/ui/Screen.asl"), || "Screen.asl is no app".into())?;
        holds(!ReactApp::is_app("Main.asl"), || "Main.asl is no app".into())
    });
}

#[test]
fn react_app_without_app_says_so() {
    fact(&method("ReactAppTests", "AnAppWithoutAppSaysSo"), || {
        let strings = file("ReactAppTests").strings_in("AnAppWithoutAppSaysSo");
        let source = ReactApp::with_mount(&strings[0], &strings[1]);
        runtime_catalog_bootstrap();
        refused(<dyn ASLScript>::forge(&source, Some(options("App.asl", &[]))), &["App"]).map(|_| ())
    });
}

// ---- ReactElementTests, ReactHookTests, ViewHookTests: a log compared whole ------------------------------------------

#[test]
fn an_element_is_told_only_what_changed_in_its_style() {
    runs_to("ReactElementTests", "AnElementIsToldOnlyWhatChangedInItsStyle", "StyleSource", "StyleExpected", "style-changes.asl");
}

#[test]
fn react_memo_skips_a_component() {
    runs_to("ReactElementTests", "MemoSkipsAComponentWhosePropsAreTheSame", "MemoSource", "MemoExpected", "memo.asl");
}

#[test]
fn react_element_api() {
    runs_to("ReactElementTests", "ReactsElementApiWorksAsReactsDoes", "Source", "Expected", "react-elements.asl");
}

#[test]
fn react_suspense_shows_its_fallback() {
    runs_to("ReactHookTests", "SuspenseShowsItsFallbackUntilThePromiseSettles", "SuspenseSource", "SuspenseExpected", "suspense.asl");
}

#[test]
fn react_hooks_run_as_react_runs_them() {
    runs_to("ReactHookTests", "ReactsHooksRunAsReactRunsThem", "Source", "Expected", "react.asl");
}

#[test]
fn view_every_hook_keeps_its_value() {
    runs_to("ViewHookTests", "EveryHookKeepsItsValueAcrossRendersAndLetsGoOnUnmount", "Source", "Expected", "hooks.asl");
}

#[test]
fn view_equals_on_a_generic_number() {
    fact(&method("ViewHookTests", "EqualsOnAGenericNumberComparesTheNumber"), || {
        let source = file("ViewHookTests").local("EqualsOnAGenericNumberComparesTheNumber", "Body");
        using(made_plainly(&source).map_err(|e| e.to_string())?, |script| same(Some("true false true true false".to_string()), run_plain(script)?))
    });
}

// ---- InputKeyTests ---------------------------------------------------------------------------------------------------

#[test]
fn input_keys_match_the_host_catalog() {
    const NAME: &str = "EveryInputHasItsCatalogIndexNameAndDeviceRange";
    fact(&method("InputKeyTests", NAME), || {
        let rows: Vec<_> = include_str!("../../tools/input-keys.txt").lines().map(|line| line.split('\t').collect::<Vec<_>>()).collect();
        same("None", rows[0][0])?;
        let keys = rows.iter().map(|row| format!("Key.{}", row[0])).collect::<Vec<_>>().join(", ");
        let source = file("InputKeyTests").local(NAME, "Body").replace("__KEYS__", &keys);
        using(made(&source, "keys.asl")?, |script| {
            same(Some(rows.len().to_string()), run_plain(script)?)?;
            for (index, row) in rows.iter().enumerate() {
                let id = [i(index as i32)];
                same(index.to_string(), call(script, "Example.id", &id)?)?;
                same(if index == 0 { "" } else { row[0] }, call(script, "Example.name", &id)?.as_str())?;
                same(if row[1] == "gamepad" { "True" } else { "False" }, call(script, "Example.gamepad", &id)?.as_str())?;
            }
            Ok(())
        })
    });
}

#[test]
fn input_keys_handle_unknown_ids() {
    const NAME: &str = "UnknownInputIdsHaveNoDisplayName";
    fact(&method("InputKeyTests", NAME), || {
        let source = file("InputKeyTests").local(NAME, "Body");
        using(made(&source, "unknown-keys.asl")?, |script| same(Some("True".into()), run_plain(script)?))
    });
}

// ---- ReactInputTests -------------------------------------------------------------------------------------------------

fn react_input(name: &'static str) {
    fact(&method("ReactInputTests", name), move || {
        let source = file("ReactInputTests").local(name, "Body");
        using(made(&source, "react-input.asl")?, |script| same(Some("True".into()), run_plain(script)?))
    });
}

#[test]
fn react_input_every_key_dispatches_and_releases_by_its_own_index() {
    react_input("EveryKeyDispatchesAndReleasesByItsOwnIndex");
}

#[test]
fn react_input_players_share_holds_across_repeats_consumed_presses_and_disconnects() {
    react_input("PlayersShareHoldsAcrossRepeatsConsumedPressesAndDisconnects");
}

#[test]
fn react_input_handlers_can_be_removed_in_any_order_and_during_dispatch() {
    react_input("HandlersCanBeRemovedInAnyOrderAndDuringDispatch");
}

#[test]
fn react_input_hook_follows_player_and_latest_render_and_unmounts() {
    react_input("HookFollowsPlayerAndLatestRenderAndUnmounts");
}

#[test]
fn react_input_rejects_string_shortcuts_at_compile_time() {
    const NAME: &str = "StringShortcutsAreRejectedAtCompileTime";
    fact(&method("ReactInputTests", NAME), || {
        let source = file("ReactInputTests").local(NAME, "Body");
        refused(made_plainly(&source), &["useKey", "isKeyHeld"])?;
        Ok(())
    });
}

// ---- ReactNativeTests ------------------------------------------------------------------------------------------------

/// A fact whose `Body` local runs to exactly `expected`.
fn body_runs_to(name: &'static str, file_name: &'static str, expected: &'static str) {
    fact(&method("ReactNativeTests", name), move || {
        let source = file("ReactNativeTests").local(name, "Body");
        using(made(&source, file_name)?, |script| same(Some(lines(expected)), run_plain(script)?.map(|t| lines(&t))))
    });
}

#[test]
fn native_easing() {
    body_runs_to(
        "EasingGivesReactNativesNumbers",
        "easing.asl",
        "0.09346465071882487 0.31535681257253934 0.5133151609733585 0.875 0.875 1.4283813728906052 -0.08769750000000004 \
         0.9881249999999999 0.0625 0.2928932188134524 0.1339745962155614 0.03125 0.0 1.0",
    );
}

#[test]
fn native_animated_moves() {
    runs_to("ReactNativeTests", "AnimatedMovesAsReactNativesDoes", "AnimationSource", "AnimationExpected", "animated.asl");
}

#[test]
fn native_animated_composes() {
    runs_to("ReactNativeTests", "AnimatedComposesAndRendersAsReactNativesDoes", "CompositionSource", "CompositionExpected", "animated-composition.asl");
}

#[test]
fn native_other_components() {
    runs_to("ReactNativeTests", "TheOtherComponentsAndApisWorkAsReactNativesDo", "ComponentsSource", "ComponentsExpected", "react-native-more.asl");
}

#[test]
fn native_flat_list() {
    body_runs_to(
        "FlatListTakesReactNativesProps",
        "flatlist.asl",
        "count 12 type listview | row0 text key ka | row1 view kids 2 key kb | ends after 5: 0 | ends after 11: 1 | framed view kids 3 middle listview | empty text",
    );
}

#[test]
fn native_animated_color() {
    body_runs_to(
        "AnimatedColorMovesItsFourChannelsTogether",
        "color.asl",
        "rgba(255, 0, 0, 1) | rgba(127.5, 0, 127.5, 0.75) | rgba(0, 0, 255, 0.5)",
    );
}

#[test]
fn native_device_facts() {
    body_runs_to(
        "DeviceFactsFromTheHostReachPlatformDimensionsAndAccessibility",
        "device-facts.asl",
        "screen before 874.0\niPad14,1 ios 18.2 pad\nwindow 874.0 screen 1366.0x1024.0 font 1.25\nkept 1366.0 phone\ntv tv=true\n\
         desktop\nmotion true reader true | true false true\nlocale en ro",
    );
}

#[test]
fn native_apis() {
    runs_to("ReactNativeTests", "ReactNativesApisAnswerAsReactNativesDo", "Source", "Expected", "react-native.asl");
}

// ---- ReanimatedTests -------------------------------------------------------------------------------------------------

#[test]
fn reanimated_values_move_natively() {
    fact(&method("ReanimatedTests", "ValuesMoveNatively"), || {
        let source = file("ReanimatedTests").konst("Engine").to_string();
        using(made(&source, "engine.asl")?, |script| {
            let log = text(script, "Engine.Program.run", &[])?;
            for line in [
                "half 50.0\n",
                "timing true\nend 100.0 moving false\n",
                "spring true\nrest 0.0\n",
                "decay 50.0\n",
                "sequence 10.0\nsequence 20.0\n",
                "there 10.0\nback 0.0\n",
                "repeat true\nrepeated 10.0\n",
                "clamped 5.0\n",
                "cancelled false\nheld true\n",
                "interrupted false\nset 7.0\n",
                "reduced 40.0\nnever true\n",
                "interpolate 15.0 20.0 -1.0\n",
                "colour rgba(255, 0, 0, 1.0) rgba(255, 0, 0, 1.0)\n",
            ] {
                has(&log, line)?;
            }
            Ok(())
        })
    });
}

#[test]
fn reanimated_animated_styles_reach_the_host() {
    fact(&method("ReanimatedTests", "AnimatedStylesReachTheHostAsNumbersWithNoRender"), || {
        let source = file("ReanimatedTests").konst("Styles").to_string();
        using(made(&source, "styles.asl")?, |script| {
            call(script, "Styles.Program.show", &[])?;
            let first = text(script, "Styles.Program.take", &[])?;
            for part in [" 0 1.0\n", " 1 0.0\n", " 6 0.0\n", "5 ", "width=100", "backgroundColor=rgba(0, 0, 0, 1.0)", "value=at 0.0"] {
                has(&first, part)?;
            }
            // `bound (\d+) (\d+) (\d+)\n`
            let bound: Vec<Vec<String>> = first
                .split('\n')
                .filter_map(|line| line.strip_prefix("bound "))
                .map(|rest| rest.split(' ').map(str::to_string).collect::<Vec<_>>())
                .filter(|parts| parts.len() == 3 && parts.iter().all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit())))
                .collect();
            same(2, bound.len())?;
            same("0", bound[0][1].as_str())?;
            same("3", bound[1][1].as_str())?;
            let shared: i32 = bound[0][2].parse().unwrap();
            has(
                &first.replace(&format!("5 {} transform=", bound[0][0]), "style={\"transform\":").replace("}]\n", "}]}\n"),
                "style={\"transform\":[{\"translateY\":3}]}",
            )?;
            has(&first, "enter={\"tracks\":[{\"c\":\"opacity\",\"from\":0,\"move\":{\"k\":\"timing\",\"to\":1,\"duration\":250,")?;
            has(&first, "{\"c\":\"translateY\",\"from\":-25,")?;
            has(&first, "layout={\"tracks\":[{\"c\":\"translateX\",\"move\":{\"k\":\"timing\",\"to\":0")?;
            let renders = call(script, "Styles.Program.renders", &[])?;

            call(script, "Styles.Program.move", &[])?;
            call(script, "Styles.Program.frame", &[d(0.05)])?;
            let half = text(script, "Styles.Program.take", &[])?;
            for part in [" 1 50.0\n", " 0 0.75\n", " 6 50.0\n", "width=200", "value=at 50.0"] {
                has(&half, part)?;
            }
            let value = script.shared_value(shared);
            holds(((value - 50.0) * 1e6).round() == 0.0, || format!("the shared value is {value}"))?;
            lacks(&half, "bound")?;

            call(script, "Styles.Program.frame", &[d(0.05)])?;
            let end = text(script, "Styles.Program.take", &[])?;
            for part in [" 1 100.0\n", "width=300", "backgroundColor=rgba(255, 255, 255, 1.0)"] {
                has(&end, part)?;
            }

            call(script, "Styles.Program.frame", &[d(0.05)])?;
            same(String::new(), call(script, "Styles.Program.take", &[])?)?;
            same(renders, call(script, "Styles.Program.renders", &[])?)?;
            same("false<null>;true<false>;".to_string(), call(script, "Styles.Program.reacted", &[])?)
        })
    });
}

#[test]
fn reanimated_refs_measure_and_scroll() {
    fact(&method("ReanimatedTests", "RefsMeasureScrollAndFollowScrolling"), || {
        let source = file("ReanimatedTests").konst("Refs").to_string();
        using(made(&source, "refs.asl")?, |script| {
            call(script, "Refs.Program.show", &[])?;
            let listeners: HashMap<String, i32> = call(script, "Refs.Program.listeners", &[])?
                .split(';')
                .filter(|p| !p.is_empty())
                .map(|pair| {
                    let (name, id) = pair.split_once('=').unwrap();
                    (name.to_string(), id.parse().unwrap())
                })
                .collect();
            same("0.0 0.0 none".to_string(), call(script, "Refs.Program.state", &[])?)?;
            same(
                "True".to_string(),
                call(
                    script,
                    "Refs.Program.fire",
                    &[i(listeners["onLayout"]), s("onLayout"), s("{\"layout\":{\"x\":4,\"y\":8,\"width\":100,\"height\":50},\"pageX\":14,\"pageY\":18}")],
                )?,
            )?;
            same(
                "True".to_string(),
                call(
                    script,
                    "Refs.Program.fire",
                    &[
                        i(listeners["onScroll"]),
                        s("onScroll"),
                        s("{\"contentOffset\":{\"x\":0,\"y\":42.5},\"contentSize\":{\"width\":100,\"height\":900},\"layoutMeasurement\":{\"width\":100,\"height\":300}}"),
                    ],
                )?,
            )?;
            same("42.5 85.0 4.0,8.0,100.0,50.0,14.0,18.0".to_string(), call(script, "Refs.Program.state", &[])?)?;
            same(format!("{} {{\"x\":0,\"y\":120,\"animated\":true}}", listeners["onScroll"]), call(script, "Refs.Program.scroll", &[])?)
        })
    });
}

// ---- ReanimatedParityTests -------------------------------------------------------------------------------------------

fn motion_log(name: &str) -> Result<String, String> {
    let source = file("ReanimatedParityTests").konst("Motion").to_string();
    using(made(&source, "motion.asl")?, |script| text(script, name, &[]))
}

#[test]
fn parity_springs_and_decays() {
    fact(&method("ReanimatedParityTests", "SpringsAndDecaysMoveFrameForFrameAsReanimatedsMaths"), || {
        let log = motion_log("Motion.Program.springs")?;
        for line in [
            "default 10:71.270 20:95.957 30:99.530 40:99.950 50:100.000\n",
            "bouncy 10:113.871 20:118.751 30:86.058 40:102.705 50:102.191 60:98.085 70:100.473 80:100.245 90:99.741 100:100.078 110:100.026 120:99.965 130:100.012 140:100.002 142:100.000\n",
            "duration 10:115.724 20:97.749 30:100.274 40:99.978 50:99.998 59:100.000\n",
            "free 10:155.146 20:263.744 30:318.700 40:338.802 50:344.115 60:345.130 64:345.222\n",
            "clamp 4:50.000\n",
            "rubber 10:280.099 20:303.948 30:149.899 40:50.000\n",
        ] {
            has(&log, line)?;
        }
        Ok(())
    });
}

#[test]
fn parity_shared_values_of_any_kind() {
    fact(&method("ReanimatedParityTests", "SharedValuesOfAnyKindAnimateEachNumberNatively"), || {
        let log = motion_log("Motion.Program.values")?;
        for line in [
            "bool true true\n",
            "tint rgba(186, 186, 186, 1.0) true true\n",
            "tint rgba(255, 255, 255, 1.0)\n",
            "point 100.0 -50.0\n",
            "turn 45deg\n",
            "stopped false\n",
            "custom 60 true\ncustom false\n",
            "mapper 6.0\n",
        ] {
            has(&log, line)?;
        }
        Ok(())
    });
}

#[test]
fn parity_colours_mix() {
    fact(&method("ReanimatedParityTests", "ColoursMixAsReanimatedsColourSpaces"), || {
        let source = file("ReanimatedParityTests").konst("Motion").to_string();
        let mixed = using(made(&source, "motion.asl")?, |script| call(script, "Motion.Program.colours", &[]))?;
        same(
            "rgba(186, 0, 186, 1.0) rgba(255, 0, 255, 1.0) rgba(146, 92, 167, 1.0) rgba(255, 0, 0, 0.5) rgba(128, 128, 128, 1.0)".to_string(),
            mixed,
        )
    });
}

#[test]
fn parity_layout_animations() {
    fact(&method("ReanimatedParityTests", "LayoutAnimationsAreReanimatedsPresetsAsTracks"), || {
        let q = |t: &str| t.replace('\'', "\"");
        let source = file("ReanimatedParityTests").konst("Layouts").to_string();
        let specs = using(made(&source, "layouts.asl")?, |script| text(script, "Layouts.Program.specs", &[]))?;
        let lines: Vec<&str> = specs.split('\n').collect();
        same(
            q("{'tracks':[{'c':'opacity','from':0,'move':{'k':'delay','delay':40,'reduceMotion':'system','animation':{'k':'timing','to':1,'duration':250}}},{'c':'translateY','from':-25,'move':{'k':'delay','delay':40,'reduceMotion':'system','animation':{'k':'timing','to':0,'duration':250}}}]}"),
            lines[0].to_string(),
        )?;
        has(lines[1], &q("{'c':'translateX','from':0,'move':{'k':'timing','to':-25"))?;
        has(lines[2], &q("'animations':[{'k':'timing','to':1.2,'duration':330},{'k':'timing','to':0.9,'duration':90},{'k':'timing','to':1.1,'duration':90},{'k':'timing','to':1,'duration':90}]"))?;
        has(lines[3], &q("'k':'spring','to':{'op':'min','a':[{'s':'W','k':-1},{'op':'+','a':[{'s':'W','k':-1},{'s':'x','k':-1}]}]},'damping':14"))?;
        has(lines[4], &q("{'c':'opacity','from':0,'move':{'k':'sequence','animations':[{'k':'timing','to':0.5,'duration':300,'easing':'quad'},{'k':'timing','to':1,'duration':700,'easing':'linear'}]}}"))?;
        has(lines[4], &q("{'c':'rotate','from':45,'move':{'k':'timing','to':0,'duration':1000,'easing':'linear"))?;
        has(lines[5], &q("{'tracks':[{'c':'translateX','move':{'k':'spring','to':0"))?;
        has(lines[6], &q("'easing':{'f':'out','e':'exp'}"))?;
        has(lines[6], &q("'easing':'bounce"))?;
        has(lines[6], &q("{'op':'abs','a':[{'s':'dx','k':1}]}"))?;
        has(lines[7], &q("{'c':'opacity','from':0.5}"))?;
        has(lines[7], &q("{'c':'translateY','from':{'s':'h','k':-1}"))?;
        // `"callback":\d+\}$`
        let callback = lines[7].strip_suffix('}').and_then(|l| l.rfind("\"callback\":").map(|at| &l[at + 11..]));
        holds(callback.is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit())), || format!("no callback at the end of {}", lines[7]))?;
        has(lines[8], &q("{'c':'rotate','from':57.29577951308232"))?;
        has(lines[9], &q("{'c':'skewX','from':-45,'move':{'k':'sequence','animations':[{'k':'timing','to':10,'duration':210}"))?;
        same("null", lines[10])?;
        has(lines[11], &q("{'c':'translateX','move':{'k':'delay','delay':300,'animation':{'k':'timing','to':0,'duration':300}}}"))?;
        same("null", lines[12])
    });
}

#[test]
fn parity_css_animations_and_transitions() {
    fact(&method("ReanimatedParityTests", "CSSAnimationsTransitionsAndLayoutAnimationConfig"), || {
        let source = file("ReanimatedParityTests").konst("Screen").to_string();
        using(made(&source, "screen.asl")?, |script| {
            call(script, "Screen.Program.show", &[])?;
            let first = text(script, "Screen.Program.take", &[])?;
            has(&first, " 0 0.00\n")?;
            lacks(&first, "animationName")?;
            lacks(&first, "transitionProperty")?;
            lacks(&first, "enter=")?;
            has(&first, "exit={\"tracks\"")?;

            call(script, "Screen.Program.frame", &[d(0.05)])?;
            let half = text(script, "Screen.Program.take", &[])?;
            has(&half, " 0 0.50\n")?;

            call(script, "Screen.Program.widen", &[])?;
            call(script, "Screen.Program.take", &[])?;
            call(script, "Screen.Program.frame", &[d(0.05)])?;
            let widening = text(script, "Screen.Program.take", &[])?;
            has(&widening, "width=150")?;
            call(script, "Screen.Program.frame", &[d(0.06)])?;
            let wide = text(script, "Screen.Program.take", &[])?;
            has(&wide, "width=200")?;
            has(&format!("{widening}{wide}"), " 0 1.00\n")?;
            call(script, "Screen.Program.frame", &[d(0.1)])?;
            lacks(&call(script, "Screen.Program.take", &[])?, " 0 0.")?;

            call(script, "Screen.Program.addLater", &[])?;
            let later = text(script, "Screen.Program.take", &[])?;
            has(&later, "enter={\"tracks\"")?;

            call(script, "Screen.Program.closeConfig", &[])?;
            let gone = text(script, "Screen.Program.take", &[])?;
            let cleared = gone.find("exit=null");
            let removed = gone.find("remove ");
            holds(matches!((cleared, removed), (Some(c), Some(r)) if r > c), || gone.clone())
        })
    });
}

// ---- TailwindTests ---------------------------------------------------------------------------------------------------

fn tailwind() -> Result<Script, String> {
    made(file("TailwindTests").konst("Source"), "tailwind.asl")
}

fn json(text: &str) -> Result<Json, String> {
    serde_json::from_str(text).map_err(|e| format!("{e}: {text}"))
}

fn style(script: &Script, classes: &str) -> Result<Json, String> {
    json(&call(script, "Example.Program.style", &[s(classes)])?)
}

/// `node.ToString()`: a string's text, anything else as JSON.
fn shown(node: &Json) -> String {
    match node {
        Json::String(t) => t.clone(),
        other => other.to_string(),
    }
}

/// `node[key]!.ToString()`.
fn field(node: &Json, key: &str) -> Result<String, String> {
    node.get(key).map(shown).ok_or_else(|| format!("no {key} in {node}"))
}

/// `node[key]!.GetValue<double>()`.
fn number(node: &Json, key: &str) -> Result<f64, String> {
    node.get(key).and_then(Json::as_f64).ok_or_else(|| format!("no number {key} in {node}"))
}

fn is_null(node: &Json, key: &str) -> bool {
    node.get(key).is_none_or(Json::is_null)
}

#[test]
fn tailwind_utilities_become_styles() {
    fact(&method("TailwindTests", "UtilitiesBecomeStyles"), || {
        using(tailwind()?, |script| {
            call(script, "Example.Program.window", &[d(1280.0), d(720.0)])?;
            call(script, "Example.Program.device", &[s("windows"), s("light")])?;

            let bx = style(script, "flex-1 flex-row items-center justify-between gap-2 p-4 px-6 -mt-2 w-1/2 h-[37px] max-w-md rounded-xl bg-slate-900")?;
            same(1.0, number(&bx, "flexGrow")?)?;
            same("row", &field(&bx, "flexDirection")?)?;
            same("space-between", &field(&bx, "justifyContent")?)?;
            same(8.0, number(&bx, "columnGap")?)?;
            same(16.0, number(&bx, "paddingTop")?)?;
            same(24.0, number(&bx, "paddingLeft")?)?;
            same(-8.0, number(&bx, "marginTop")?)?;
            same("50%", &field(&bx, "width")?)?;
            same(37.0, number(&bx, "height")?)?;
            same(448.0, number(&bx, "maxWidth")?)?;
            same(12.0, number(&bx, "borderRadius")?)?;
            same("#0f172a", &field(&bx, "backgroundColor")?)?;

            let text = style(script, "text-2xl font-bold text-white/50 tracking-wide leading-tight uppercase truncate")?;
            same(24.0, number(&text, "fontSize")?)?;
            same(700.0, number(&text, "fontWeight")?)?;
            same("rgba(255, 255, 255, 0.5)", &field(&text, "color")?)?;
            same("0.025em", &field(&text, "letterSpacing")?)?;
            same("1.25", &field(&text, "lineHeight")?)?;
            same("ellipsis", &field(&text, "textOverflow")?)?;

            let moved = style(script, "-translate-x-1/2 rotate-45 scale-110 shadow-md shadow-black/40 bg-[#1a2b3c] text-[13px] [aspect-ratio:3/2] grid-cols-3")?;
            same("translateX(-50%) translateY(0px) rotate(45deg) scaleX(1.1) scaleY(1.1)", &field(&moved, "transform")?)?;
            same("0 4px 6px -1px rgba(0, 0, 0, 0.4), 0 2px 4px -2px rgba(0, 0, 0, 0.4)", &field(&moved, "boxShadow")?)?;
            same("#1a2b3c", &field(&moved, "backgroundColor")?)?;
            same(13.0, number(&moved, "fontSize")?)?;
            same("repeat(3, minmax(0, 1fr))", &field(&moved, "gridTemplateColumns")?)?;
            holds(!is_null(&moved, "aspectRatio"), || format!("no aspectRatio in {moved}"))?;

            same("#3b82f6".to_string(), call(script, "Example.Program.color", &[s("blue-500")])?)?;
            same("rgba(0, 0, 0, 0.5)".to_string(), call(script, "Example.Program.color", &[s("black/50")])?)
        })
    });
}

#[test]
fn tailwind_variants() {
    fact(&method("TailwindTests", "VariantsFollowStateScreenSchemeAndPlatform"), || {
        using(tailwind()?, |script| {
            call(script, "Example.Program.window", &[d(874.0), d(402.0)])?;
            call(script, "Example.Program.device", &[s("ios"), s("dark")])?;
            let all = json(&call(
                script,
                "Example.Program.states",
                &[s("bg-white p-2 md:p-8 lg:p-12 dark:bg-black ios:mt-1 android:mt-9 landscape:flex-row hover:bg-red-500 active:bg-red-700 focus:ring-2 disabled:opacity-50 group-hover:p-1 nope")],
            )?)?;
            let style_of = &all["style"];
            same("#000000", &field(style_of, "backgroundColor")?)?;
            same(32.0, number(style_of, "paddingTop")?)?;
            same(4.0, number(style_of, "marginTop")?)?;
            same("row", &field(style_of, "flexDirection")?)?;
            same("#ef4444", &field(&all["hoverStyle"], "backgroundColor")?)?;
            same("#b91c1c", &field(&all["pressedStyle"], "backgroundColor")?)?;
            has(&field(&all["focusedStyle"], "boxShadow")?, "0 0 0 2px")?;
            same(0.5, number(&all["disabledStyle"], "opacity")?)?;
            let unknown: Vec<String> = all["unknown"].as_array().map(|a| a.iter().map(shown).collect()).unwrap_or_default();
            same(vec!["group-hover:p-1".to_string(), "nope".to_string()], unknown)?;

            call(script, "Example.Program.window", &[d(400.0), d(800.0)])?;
            call(script, "Example.Program.device", &[s("android"), s("light")])?;
            let narrow = style(script, "bg-white p-2 md:p-8 dark:bg-black ios:mt-1 android:mt-9 landscape:flex-row")?;
            same("#ffffff", &field(&narrow, "backgroundColor")?)?;
            same(8.0, number(&narrow, "paddingTop")?)?;
            same(36.0, number(&narrow, "marginTop")?)?;
            holds(is_null(&narrow, "flexDirection"), || format!("a flexDirection in {narrow}"))
        })
    });
}

#[test]
fn tailwind_config_extends_the_theme() {
    fact(&method("TailwindTests", "ConfigExtendsTheTheme"), || {
        using(tailwind()?, |script| {
            call(script, "Example.Program.configure", &[])?;
            let st = style(script, "bg-brand-500 text-ink p-18 border-blue-500")?;
            same("#44aa88", &field(&st, "backgroundColor")?)?;
            same("#101010", &field(&st, "color")?)?;
            same(72.0, number(&st, "paddingTop")?)?;
            same("#3b82f6", &field(&st, "borderTopColor")?)
        })
    });
}

#[test]
fn tailwind_components_take_class_name() {
    fact(&method("TailwindTests", "ComponentsTakeClassName"), || {
        using(tailwind()?, |script| {
            call(script, "Example.Program.window", &[d(1280.0), d(720.0)])?;
            let made = json(&call(script, "Example.Program.button", &[b(false)])?)?;
            let st = made["style"].as_array().ok_or_else(|| format!("no style array in {made}"))?;
            same("#3b82f6", &field(&st[0], "backgroundColor")?)?;
            same(3.0, number(&st[1], "margin")?)?;
            same("#1d4ed8", &field(&made["pressed"], "backgroundColor")?)?;
            same("#ffffff", &field(&made["text"], "color")?)?;

            let disabled = json(&call(script, "Example.Program.button", &[b(true)])?)?;
            same(0.5, number(&disabled["style"][1], "opacity")?)
        })
    });
}

// ---- ExpoTests and LinkingTests: the test is the host ------------------------------------------------------------------

/// The script's requests since last taken: the Expo calls among them.
fn requests(script: &Script, from: &str) -> Result<Vec<Json>, String> {
    let taken = call(script, from, &[])?;
    if taken.is_empty() {
        return Ok(Vec::new());
    }
    let all = json(&taken)?;
    Ok(all.as_array().cloned().unwrap_or_default().into_iter().filter(|r| r.is_object() && r.get("op").map(shown).as_deref() == Some("expo")).collect())
}

/// Answers a call (`to(id, json, error)`) and runs the event loop.
fn answer(script: &Script, request: &Json, json: &str, error: &str, to: &str) -> Checked {
    let id = request["id"].as_i64().ok_or_else(|| format!("no id in {request}"))? as i32;
    call(script, to, &[i(id), s(json), s(error)])?;
    event_loop(script)
}

fn method_of(request: &Json) -> String {
    shown(&request["method"])
}

fn by_method(all: Vec<Json>) -> HashMap<String, Json> {
    all.into_iter().map(|c| (method_of(&c), c)).collect()
}

#[test]
fn expo_calls_reach_the_host() {
    fact(&method("ExpoTests", "CallsReachTheHostAndAnswersSettleThem"), || {
        const ANSWER: &str = "Example.Program.answer";
        const REQUESTS: &str = "Example.Program.requests";
        let source = file("ExpoTests").konst("Source").to_string();
        using(made(&source, "expo.asl")?, |script| {
            call(script, "Example.Program.start", &[])?;
            event_loop(script)?;

            let mut calls: HashMap<String, Json> = HashMap::new();
            for c in requests(script, REQUESTS)? {
                let m = method_of(&c);
                let key = if m == "notifications.schedule" { format!("{m}:{}", shown(&c["args"]["request"]["content"]["title"])) } else { m };
                calls.insert(key, c);
            }
            let get = |key: &str| calls.get(key).cloned().ok_or_else(|| format!("no request {key}"));

            let harvest = get("notifications.schedule:Crops")?;
            same("harvest", &shown(&harvest["args"]["request"]["identifier"]))?;
            same("timeInterval", &shown(&harvest["args"]["request"]["trigger"]["type"]))?;
            same(Some(60), harvest["args"]["request"]["trigger"]["seconds"].as_i64())?;
            same("daily", &shown(&get("notifications.schedule:Daily")?["args"]["request"]["trigger"]["type"]))?;

            same(Some(4), get("notifications.setChannel")?["args"]["channel"]["importance"].as_i64())?;
            same("farm", &shown(&get("notifications.setChannel")?["args"]["channel"]["id"]))?;
            same(Some(true), get("notifications.setHandler")?["args"]["has"].as_bool())?;
            holds(calls.contains_key("haptics.feel"), || "no haptics.feel".into())?;
            same("accelerometer", &shown(&get("sensors.watch")?["args"]["sensor"]))?;

            answer(script, &get("notifications.schedule:Crops")?, "{\"identifier\":\"harvest\"}", "", ANSWER)?;
            let daily = get("notifications.schedule:Daily")?;
            let daily_id = shown(&daily["args"]["request"]["identifier"]);
            answer(script, &daily, &format!("{{\"identifier\":\"{daily_id}\"}}"), "", ANSWER)?;
            answer(script, &get("notifications.schedule:Broken")?, "null", "'never' is not a trigger", ANSWER)?;
            answer(script, &get("permissions.get")?, "{\"status\":\"undetermined\",\"granted\":false,\"canAskAgain\":true,\"expires\":\"never\"}", "", ANSWER)?;
            answer(script, &get("sensors.watch")?, "7", "", ANSWER)?;

            let notification = "{\"date\":1,\"request\":{\"identifier\":\"harvest\",\"content\":{\"title\":\"Crops\"},\"trigger\":null}}";
            call(script, "Example.Program.emit", &[s("notification_received"), s(notification)])?;
            call(
                script,
                "Example.Program.emit",
                &[s("notification_response"), s(&format!("{{\"notification\":{notification},\"actionIdentifier\":\"expo.modules.notifications.actions.DEFAULT\"}}"))],
            )?;
            call(script, "Example.Program.emit", &[s("sensor:7"), s("{\"x\":0.5,\"y\":0,\"z\":-1,\"timestamp\":2}")])?;
            event_loop(script)?;

            let after = requests(script, REQUESTS)?;
            let present: Vec<&Json> = after.iter().filter(|c| method_of(c) == "notifications.present").collect();
            same(1, present.len())?;
            same("harvest", &shown(&present[0]["args"]["identifier"]))?;
            same(Some(true), present[0]["args"]["behavior"]["shouldShowBanner"].as_bool())?;

            call(script, "Example.Program.stop", &[])?;
            event_loop(script)?;
            holds(
                requests(script, REQUESTS)?.iter().any(|c| method_of(c) == "sensors.unwatch" && c["args"]["id"].as_i64() == Some(7)),
                || "no sensors.unwatch of 7".into(),
            )?;

            same(
                "scheduled harvest\ndaily made an id: true\nrejected: 'never' is not a trigger\npermission undetermined granted=false\nhandling harvest\n\
                 tapped harvest expo.modules.notifications.actions.DEFAULT\nx 0.5"
                    .to_string(),
                trimmed(&call(script, "Example.Program.log", &[])?),
            )
        })
    });
}

#[test]
fn expo_pickers_files_and_tracking() {
    fact(&method("ExpoTests", "PickersFilesAndTrackingAskTheHostAsExpoDoes"), || {
        const ANSWER: &str = "Files.Program.answer";
        let source = file("ExpoTests").konst("FilesSource").to_string();
        using(made(&source, "expo-files.asl")?, |script| {
            call(script, "Files.Program.start", &[])?;
            event_loop(script)?;
            let calls = by_method(requests(script, "Files.Program.requests")?);
            let get = |key: &str| calls.get(key).cloned().ok_or_else(|| format!("no request {key}"));

            let library = get("picker.library")?["args"].clone();
            same("[\"images\",\"videos\"]", &library["mediaTypes"].to_string())?;
            same(Some(0.5), library["quality"].as_f64())?;
            same("application/pdf", &shown(&get("picker.documents")?["args"]["type"]))?;
            same(Some(1), get("files.upload")?["args"]["uploadType"].as_i64())?;
            same("avatar", &shown(&get("files.upload")?["args"]["fieldName"]))?;
            same("file:///data/documents/save.json", &shown(&get("files.readAsString")?["args"]["uri"]))?;
            same("base64", &shown(&get("files.readAsString")?["args"]["encoding"]))?;

            answer(script, &get("picker.library")?, "{\"canceled\":false,\"assets\":[{\"uri\":\"file:///data/cache/a.jpg\",\"width\":512,\"height\":512}]}", "", ANSWER)?;
            answer(script, &get("picker.documents")?, "{\"canceled\":true,\"assets\":null}", "", ANSWER)?;
            answer(script, &get("files.upload")?, "{\"status\":201,\"headers\":{},\"body\":\"ok\"}", "", ANSWER)?;
            answer(script, &get("files.readAsString")?, "null", "File 'save.json' does not exist", ANSWER)?;
            answer(script, &get("permissions.request")?, "{\"status\":\"granted\",\"granted\":true,\"canAskAgain\":true,\"expires\":\"never\"}", "", ANSWER)?;

            let reads: Vec<Json> = requests(script, "Files.Program.requests")?.into_iter().filter(|c| method_of(c) == "tracking.advertisingId").collect();
            same(1, reads.len())?;
            answer(script, &reads[0], "\"6D92078A-8246-4BA4-AE5B-76104861E7DC\"", "", ANSWER)?;
            same("6D92078A-8246-4BA4-AE5B-76104861E7DC".to_string(), call(script, "Files.Program.id", &[])?)?;

            same(
                "picked file:///data/cache/a.jpg 512\ndocuments canceled true\nuploaded 201 ok\nread failed: File 'save.json' does not exist\ntracking granted"
                    .to_string(),
                trimmed(&call(script, "Files.Program.text", &[])?),
            )
        })
    });
}

#[test]
fn expo_location_and_bluetooth() {
    fact(&method("ExpoTests", "LocationAndBluetoothAskTheHostAsExpoAndBlePlxDo"), || {
        const ANSWER: &str = "Radio.Program.answer";
        let source = file("ExpoTests").konst("RadioSource").to_string();
        using(made(&source, "expo-radio.asl")?, |script| {
            call(script, "Radio.Program.start", &[])?;
            event_loop(script)?;
            let calls = by_method(requests(script, "Radio.Program.requests")?);
            let get = |key: &str| calls.get(key).cloned().ok_or_else(|| format!("no request {key}"));

            same(Some(4), get("location.current")?["args"]["accuracy"].as_i64())?;
            same(Some(10.0), get("location.watch")?["args"]["distanceInterval"].as_f64())?;
            same("[\"0000180d-0000-1000-8000-00805f9b34fb\"]", &get("ble.startScan")?["args"]["uuids"].to_string())?;
            same("00002a37-0000-1000-8000-00805f9b34fb", &shown(&get("ble.monitor")?["args"]["characteristic"]))?;

            answer(script, &get("location.current")?, "{\"coords\":{\"latitude\":47.0,\"longitude\":28.8},\"timestamp\":1}", "", ANSWER)?;
            answer(script, &get("location.watch")?, "5", "", ANSWER)?;
            answer(script, &get("ble.startScan")?, "null", "", ANSWER)?;
            answer(script, &get("ble.connect")?, "{\"id\":\"AA:BB\",\"name\":\"Heart\",\"mtu\":185}", "", ANSWER)?;
            answer(script, &get("ble.monitor")?, "null", "", ANSWER)?;
            answer(script, &get("ble.read")?, "null", "The characteristic was not found", ANSWER)?;

            call(script, "Radio.Program.emit", &[s("location:5"), s("{\"coords\":{\"latitude\":47.1,\"longitude\":28.9},\"timestamp\":2}")])?;
            call(script, "Radio.Program.emit", &[s("ble.scan"), s("{\"id\":\"AA:BB\",\"name\":\"Heart\",\"rssi\":-60}")])?;
            call(
                script,
                "Radio.Program.emit",
                &[
                    s("ble.value"),
                    s("{\"deviceID\":\"AA:BB\",\"serviceUUID\":\"0000180d-0000-1000-8000-00805f9b34fb\",\"uuid\":\"00002a37-0000-1000-8000-00805f9b34fb\",\"value\":\"AEg=\"}"),
                ],
            )?;
            call(
                script,
                "Radio.Program.emit",
                &[
                    s("ble.value"),
                    s("{\"deviceID\":\"CC:DD\",\"serviceUUID\":\"0000180d-0000-1000-8000-00805f9b34fb\",\"uuid\":\"00002a37-0000-1000-8000-00805f9b34fb\",\"value\":\"other\"}"),
                ],
            )?;
            call(script, "Radio.Program.stop", &[])?;
            event_loop(script)?;
            let stopped: Vec<String> = requests(script, "Radio.Program.requests")?.iter().map(method_of).collect();
            holds(stopped.iter().any(|m| m == "location.unwatch"), || format!("no location.unwatch in {stopped:?}"))?;
            holds(stopped.iter().any(|m| m == "ble.unmonitor"), || format!("no ble.unmonitor in {stopped:?}"))?;

            same(
                "here 47.0\nconnected AA:BB mtu 185\nfailed true\nmoved 28.9\nseen Heart -60\nbeat AEg=".to_string(),
                trimmed(&call(script, "Radio.Program.text", &[])?),
            )
        })
    });
}

#[test]
fn linking_a_link_is_taken_apart() {
    let f = file("LinkingTests");
    let source = f.konst("Source").to_string();
    let rows: Vec<(String, (String, String, String))> = f
        .rows("ALinkIsTakenApartAsExpoDoes")
        .into_iter()
        .map(|row| (row[0].str().to_string(), (source.clone(), row[0].str().to_string(), row[1].str().to_string())))
        .collect();
    run_table(&method("LinkingTests", "ALinkIsTakenApartAsExpoDoes"), rows, |_, (source, url, expected)| {
        using(made(source, "links.asl")?, |script| same(expected.clone(), call(script, "Links.Program.parsed", &[s(url)])?))
    });
}

#[test]
fn linking_links_come_in_and_go_out() {
    fact(&method("LinkingTests", "LinksComeInAndGoOut"), || {
        const ANSWER: &str = "Links.Program.answer";
        let source = file("LinkingTests").konst("Source").to_string();
        using(made(&source, "links.asl")?, |script| {
            call(script, "Links.Program.start", &[])?;
            event_loop(script)?;
            let calls = requests(script, "Links.Program.requests")?;
            let find = |m: &str, url: Option<&str>| {
                calls
                    .iter()
                    .find(|c| method_of(c) == m && url.is_none_or(|u| c.get("args").and_then(|a| a.get("url")).map(shown).as_deref() == Some(u)))
                    .cloned()
                    .ok_or_else(|| format!("no request {m} {url:?}"))
            };

            answer(script, &find("linking.initialUrl", None)?, "\"sampleapp://event/summer?code=AB12\"", "", ANSWER)?;
            answer(script, &find("linking.openUrl", Some("https://example.com"))?, "true", "", ANSWER)?;
            answer(script, &find("linking.openUrl", Some("nothing://here"))?, "false", "", ANSWER)?;
            answer(script, &find("linking.scheme", None)?, "\"sampleapp\"", "", ANSWER)?;
            let browser = find("webBrowser.open", None)?;
            same("#111111", &shown(&browser["args"]["options"]["toolbarColor"]))?;
            answer(script, &browser, "{\"type\":\"cancel\"}", "", ANSWER)?;

            call(script, "Links.Program.emit", &[s("url"), s("{\"url\":\"sampleapp://servers?address=play.example.com\"}")])?;
            event_loop(script)?;

            let log = text(script, "Links.Program.text", &[])?;
            for line in [
                "started with sampleapp://event/summer?code=AB12\n",
                "opened true\n",
                "refused: Nothing opens 'nothing://here'\n",
                "made sampleapp://event/summer?code=AB%2012\n",
                "browser cancel\n",
                "came sampleapp://servers?address=play.example.com\n",
            ] {
                has(&log, line)?;
            }
            Ok(())
        })
    });
}
