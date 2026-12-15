//! The C# `Tests/E2E` cases: every example of `corpus/` on Forge against its golden, the seven-file roguelike
//! against what it printed, the apps of `AppTests` mounted on the headless screen stack and driven, the game's
//! channel bridge, and the command line (`asl-run`, `src/bin/asl-run.rs`) started as a process.

mod support;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::rc::Rc;

use asl::bytecode::bytecode_generator::BytecodeGenerator;
use asl::bytecode::bytecode_instruction::BytecodeModule;
use asl::bytecode::layout::Layout;
use asl::forge::forge_gate::ForgeGate;
use asl::forge::forge_module::ForgeModule;
use asl::forge::sweeper::Sweeper;
use asl::runtime::runtime_layout::RuntimeLayout;
use asl::scripting::react_app::ReactApp;
use asl::semantics::compilation::Compilation;
use asl::source::SourceFile;
use support::cs::{tests_dir, CsFile, Val};
use support::*;

const GOLDEN: &str = "ASL.Tests.E2E.GoldenTests";
const PROGRAM: &str = "ASL.Tests.E2E.ProgramTests";
const APP: &str = "ASL.Tests.E2E.AppTests";
const BRIDGE: &str = "ASL.Tests.E2E.BridgeTests";
const COMMAND_LINE: &str = "ASL.Tests.E2E.CommandLineTests";

fn normal(text: &str) -> String {
    text.replace("\r\n", "\n").trim_end_matches('\n').to_string()
}

fn txt_files(folder: &Path) -> Vec<PathBuf> {
    let mut names: Vec<PathBuf> = std::fs::read_dir(folder).unwrap().map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "txt")).collect();
    names.sort();
    names
}

fn asl_files(folder: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut pending = vec![folder.to_path_buf()];
    while let Some(at) = pending.pop() {
        for entry in std::fs::read_dir(&at).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                pending.push(path);
            } else if path.extension().is_some_and(|x| x == "asl") {
                found.push(path);
            }
        }
    }
    found
}

// ---- the C# `E2E/GoldenTests` -----------------------------------------------------------------------------------

/// The examples Forge runs entirely, at least.
const LOWERED: usize = 19;

/// The C# test folder's `corpus/lib`: the standard library and React (`../Library`), copied beside the examples.
fn library_folder() -> PathBuf {
    tests_dir().join("..").join("Library")
}

// Every example compiled with the library, generated and lowered function by function, its `Program.run` run on
// Forge alone (no script around it)
fn prints_goldens() -> Result<(), String> {
    let corpus = tests_dir().join("corpus");
    let mut library = asl_files(&library_folder());
    library.sort();
    let mut failures = Vec::new();
    let mut lowered = 0;
    for golden in txt_files(&tests_dir().join("golden")) {
        let example = golden.file_stem().unwrap().to_string_lossy().to_string();
        let _gate = ForgeGate::enter();
        RuntimeLayout::clear();
        Layout::clear();
        let compilation = Compilation::new();
        for path in library.iter().cloned().chain([corpus.join(format!("{example}.asl"))]) {
            let name = path.file_name().unwrap().to_string_lossy().to_string();
            compilation.add_source(Rc::new(SourceFile::new(name, std::fs::read_to_string(&path).unwrap())));
        }

        compilation.declare();
        compilation.bind_bodies();
        let mut module = BytecodeModule::new("Example");
        BytecodeGenerator::new(compilation.clone(), &mut module).generate_all();
        let module = Rc::new(module);

        let forge = ForgeModule::new(Some(module.clone()));
        forge.initialize_statics(&compilation);
        let run = module.functions.iter().find(|f| f.borrow().name() == "Example.Program.run").cloned();
        let mut reason = None;
        let entry = run.and_then(|run| forge.compile(&run, &mut reason));
        if let Some(entry) = entry {
            lowered += 1;
            let mut text = None;
            if !entry.try_run_to_text(&[], &mut text) {
                let (kind, message) = entry.failure().unwrap_or_default();
                failures.push(format!("{example}: ended with {kind}: {message}"));
            } else if normal(&std::fs::read_to_string(&golden).unwrap()) != text.unwrap_or_default().trim_end_matches('\n') {
                failures.push(format!("{example}: printed something else"));
            }
        }
        forge.dispose();
    }

    if !failures.is_empty() {
        return Err(failures.join("\n"));
    }
    if lowered < LOWERED {
        return Err(format!("only {lowered} examples lowered, fewer than {LOWERED}"));
    }
    Ok(())
}

#[test]
fn every_example_forge_runs_prints_its_golden() {
    fact(&format!("{GOLDEN}.EveryExampleForgeRunsPrintsItsGolden"), prints_goldens);
}

// Every example again with the collector running every 64 kilobytes: what a missing root or a stale reference does
// shows here, where a run that never reaches the threshold would hide it
fn survives_collecting() -> Result<(), String> {
    let corpus = tests_dir().join("corpus");
    let mut failures = Vec::new();
    Sweeper::set_forced_threshold(Some(64 * 1024));
    for golden in txt_files(&tests_dir().join("golden")) {
        let example = golden.file_stem().unwrap().to_string_lossy().to_string();
        let source = std::fs::read_to_string(corpus.join(format!("{example}.asl"))).unwrap();
        let printed = forge(&source, options(&format!("{example}.asl"), &[])).and_then(|script| {
            let printed = run_plain(&script);
            script.dispose();
            printed
        });
        match printed {
            Ok(text) if normal(&std::fs::read_to_string(&golden).unwrap()) == text.as_deref().unwrap_or_default().trim_end_matches('\n') => {}
            Ok(_) => failures.push(example),
            Err(thrown) => failures.push(format!("{example} ({thrown})")),
        }
    }
    Sweeper::set_forced_threshold(None);

    if failures.is_empty() {
        Ok(())
    } else {
        Err(format!("printed something else: {}", failures.join(", ")))
    }
}

#[test]
fn every_example_survives_collecting_often() {
    fact(&format!("{GOLDEN}.EveryExampleSurvivesCollectingOften"), survives_collecting);
}

// The benchmark programs of `corpus/` against their goldens in `golden/bench` (what the C#'s benchmark runs check):
// not a C# test, kept as one more check
fn prints_its_golden(example: &str, (source, golden): &(String, String)) -> Result<(), String> {
    let script = forge(source, options(&format!("{example}.asl"), &[]))?;
    let printed = run_plain(&script);
    script.dispose();
    let printed = printed?.unwrap_or_default();
    if normal(golden) == normal(&printed) {
        Ok(())
    } else {
        let g = normal(golden);
        let p = normal(&printed);
        let at = g.chars().zip(p.chars()).take_while(|(a, b)| a == b).count();
        Err(format!(
            "printed something else, from char {at}:\n  golden: {:?}\n  printed: {:?}",
            g.chars().skip(at.saturating_sub(40)).take(160).collect::<String>(),
            p.chars().skip(at.saturating_sub(40)).take(160).collect::<String>()
        ))
    }
}

#[test]
fn every_benchmark_prints_its_golden() {
    let cases = txt_files(&tests_dir().join("golden").join("bench"))
        .into_iter()
        .map(|p| {
            let example = p.file_stem().unwrap().to_string_lossy().to_string();
            let source = std::fs::read_to_string(tests_dir().join("corpus").join(format!("{example}.asl"))).unwrap();
            (example, (source, std::fs::read_to_string(&p).unwrap()))
        })
        .collect();
    run_table("BenchGoldens", cases, prints_its_golden);
}

// ---- the C# `E2E/ProgramTests` ----------------------------------------------------------------------------------

// The program of the folder `corpus/<program>` (its Main.asl and the modules beside it) run to the end, against
// `golden/programs/<program>.txt`
fn plays(program: &str) -> Result<(), String> {
    let folder = tests_dir().join("corpus").join(program);
    let mut modules: Vec<(String, String)> = std::fs::read_dir(&folder)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "asl") && p.file_name().unwrap() != "Main.asl")
        .map(|p| (p.file_name().unwrap().to_string_lossy().to_string(), std::fs::read_to_string(&p).unwrap()))
        .collect();
    modules.sort();
    let main = std::fs::read_to_string(folder.join("Main.asl")).unwrap();
    let expected = std::fs::read_to_string(tests_dir().join("golden").join("programs").join(format!("{program}.txt"))).unwrap();
    let sources: Vec<(&str, &str)> = modules.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    let printed = answer(&main, options("Main.asl", &sources))?.unwrap_or_default();
    if printed.trim_end() == expected.replace("\r\n", "\n").trim_end() {
        Ok(())
    } else {
        Err(format!("printed:\n{printed}"))
    }
}

#[test]
fn a_roguelike_of_seven_files_plays_the_same_game() {
    fact(&format!("{PROGRAM}.ARoguelikeOfSevenFilesPlaysTheSameGame"), || plays("game"));
}

#[test]
fn the_roguelike_survives_collecting_often() {
    fact(&format!("{PROGRAM}.TheRoguelikeSurvivesCollectingOften"), || {
        let before = Sweeper::forced_threshold();
        Sweeper::set_forced_threshold(Some(64 << 10));
        let played = plays("game");
        Sweeper::set_forced_threshold(before);
        played
    });
}

// ---- the C# `E2E/AppTests` --------------------------------------------------------------------------------------

#[test]
fn each_app_goes_through_its_screens() {
    let file = CsFile::load("E2E/AppTests.cs");
    let driver = file.konst("Driver").to_string();
    let cases: Vec<(String, (String, String, Vec<(String, String)>))> = file
        .dict("Apps")
        .iter()
        .map(|(name, items)| {
            let modules = match &items[2] {
                Val::List(ms) => ms
                    .iter()
                    .map(|m| match m {
                        Val::Tuple(p) => (p[0].str().to_string(), p[1].str().to_string()),
                        other => panic!("a module {other:?}"),
                    })
                    .collect(),
                Val::Raw(r) if r.starts_with("Array.Empty") => Vec::new(),
                other => panic!("modules {other:?}"),
            };
            (name.clone(), (items[0].str().to_string(), format!("{}\n{}{}", items[1].str(), driver, items[3].str()), modules))
        })
        .collect();
    run_table(&format!("{APP}.EachAppGoesThroughItsScreens"), cases, |_, (expected, source, modules)| {
        let sources: Vec<(&str, &str)> = modules.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
        expect(Some(expected), answer(source, options(ReactApp::FILE_NAME, &sources)))
    });
}

// ---- the C# `E2E/BridgeTests`: the game's own channel bridge, and the identities its subscribers are given ----------

/// The optional host bridge used in the C# tests.
fn bridge_source() -> Option<String> {
    let path = support::cs::bridge_path()?;
    Some(std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display())))
}

fn bridged(source: &str) -> Result<(), String> {
    let bridge = bridge_source().expect("the game's bridge");
    let script = forge(source, options("bridge-test.asl", &[("Bridge.asl", &bridge)]))?;
    let answer = run_plain(&script);
    script.dispose();
    match answer? {
        Some(text) if text == "True" => Ok(()),
        other => Err(format!("returned {other:?}")),
    }
}

// The C#'s `$$"""..."""` source with its holes filled: `{{name}}` the row's value as the C# writes it in
fn filled(template: &str, fill: impl Fn(&str) -> String) -> String {
    let mut out = String::new();
    let mut rest = template;
    while let Some(at) = rest.find("{{") {
        let end = at + rest[at..].find("}}").expect("a hole closed");
        out.push_str(&rest[..at]);
        out.push_str(&fill(&rest[at + 2..end]));
        rest = &rest[end + 2..];
    }
    out.push_str(rest);
    out
}

#[test]
fn null_fields_do_not_hide_a_changed_key() {
    if support::cs::bridge_path().is_none() {
        return;
    }
    let file = CsFile::load("E2E/BridgeTests.cs");
    let template = file.strings_of("NullFieldsDoNotHideAChangedKey").into_iter().find(|s| s.contains("Game.kept")).expect("the source");
    let cases: Vec<(String, String)> = file
        .rows("NullFieldsDoNotHideAChangedKey")
        .into_iter()
        .map(|row| {
            let (before, after, reuse) = (row[0].str().to_string(), row[1].str().to_string(), row[2].str() == "true");
            let source = filled(&template, |hole| {
                if hole.contains("reuse") {
                    reuse.to_string()
                } else if hole.contains("before") {
                    serde_json::to_string(&before).unwrap()
                } else if hole.contains("after") {
                    serde_json::to_string(&after).unwrap()
                } else {
                    panic!("a hole {hole}")
                }
            });
            (format!("{before} then {after}"), source)
        })
        .collect();
    run_table(&format!("{BRIDGE}.NullFieldsDoNotHideAChangedKey"), cases, |_, source| bridged(source));
}

#[test]
fn replacing_a_null_key_keeps_unchanged_children() {
    if support::cs::bridge_path().is_none() {
        return;
    }
    let source = CsFile::load("E2E/BridgeTests.cs").strings_of("ReplacingANullKeyKeepsUnchangedChildren").remove(0);
    fact(&format!("{BRIDGE}.ReplacingANullKeyKeepsUnchangedChildren"), move || bridged(&source));
}

// ---- the C# `E2E/CommandLineTests`: asl-run started as a process, as a person or a tool runs it ---------------------

/// A folder of its own for a test's files, deleted after.
struct Folder(PathBuf);

impl Folder {
    fn new() -> Folder {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let path = std::env::temp_dir().join(format!("asl-cli-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        Folder(path)
    }

    fn write(&self, name: &str, text: &str) -> String {
        let path = self.0.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
        path.to_string_lossy().to_string()
    }

    fn path(&self, name: &str) -> String {
        self.0.join(name).to_string_lossy().to_string()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

// asl-run (`src/bin/asl-run.rs`, built by cargo for the tests) run with these arguments: its exit code, and what it
// wrote out and to errors
fn run(arguments: &[&str]) -> (i32, String) {
    let ran = Command::new(env!("CARGO_BIN_EXE_asl-run")).args(arguments).env("ASL_TESTS", tests_dir()).output().expect("asl-run starts");
    (ran.status.code().unwrap_or(-1), String::from_utf8_lossy(&ran.stdout).to_string() + &String::from_utf8_lossy(&ran.stderr))
}

// The C# method's strings: its file names, sources, arguments and expectations, in the order written
fn strings(method: &str) -> Vec<String> {
    CsFile::load("E2E/CommandLineTests.cs").strings_of(method)
}

fn check(ok: bool, why: impl FnOnce() -> String) -> Result<(), String> {
    if ok {
        Ok(())
    } else {
        Err(why())
    }
}

#[test]
fn a_script_runs_and_prints_what_it_returned() {
    let s = strings("AScriptRunsAndPrintsWhatItReturned");
    fact(&format!("{COMMAND_LINE}.AScriptRunsAndPrintsWhatItReturned"), move || {
        let folder = Folder::new();
        let (code, output) = run(&[&folder.write(&s[0], &s[1]), &s[2]]);
        check(code == 0, || format!("exit {code}: {output}"))?;
        check(output.trim() == s[3], || format!("printed {output:?}"))
    });
}

#[test]
fn a_mistake_is_reported_with_its_line_and_fails() {
    let s = strings("AMistakeIsReportedWithItsLineAndFails");
    fact(&format!("{COMMAND_LINE}.AMistakeIsReportedWithItsLineAndFails"), move || {
        let folder = Folder::new();
        let (code, output) = run(&[&folder.write(&s[0], &s[1]), &s[2]]);
        check(code != 0, || format!("exit 0: {output}"))?;
        check(output.contains(&s[3]), || format!("no {:?} in {output}", s[3]))?;
        check(output.contains(&s[4]), || format!("no {:?} in {output}", s[4]))
    });
}

#[test]
fn a_fault_while_running_fails() {
    let s = strings("AFaultWhileRunningFails");
    fact(&format!("{COMMAND_LINE}.AFaultWhileRunningFails"), move || {
        let folder = Folder::new();
        let (code, output) = run(&[&folder.write(&s[0], &s[1]), &s[2]]);
        check(code != 0, || format!("exit 0: {output}"))?;
        check(output.contains(&s[3]), || format!("no {:?} in {output}", s[3]))
    });
}

#[test]
fn checking_compiles_only() {
    let s = strings("CheckingCompilesOnly");
    fact(&format!("{COMMAND_LINE}.CheckingCompilesOnly"), move || {
        // A loop that never ends: checked, never run
        let folder = Folder::new();
        let (code, output) = run(&[&folder.write(&s[0], &s[1]), &s[2]]);
        check(code == 0, || format!("exit {code}: {output}"))?;
        check(output.trim() == s[3], || format!("printed {output:?}"))
    });
}

#[test]
fn a_ui_folder_is_checked_with_its_modules() {
    // ui/App.asl, its text, ui/Card.asl, its text, "ui", --check, ok, ui/Card.asl, a wrong text, "ui", --check, the error
    let s = strings("AUIFolderIsCheckedWithItsModules");
    fact(&format!("{COMMAND_LINE}.AUIFolderIsCheckedWithItsModules"), move || {
        let folder = Folder::new();
        folder.write(&s[0], &s[1]);
        folder.write(&s[2], &s[3]);
        let (code, output) = run(&[&folder.path(&s[4]), &s[5]]);
        check(code == 0, || format!("exit {code}: {output}"))?;
        check(output.trim() == s[6], || format!("printed {output:?}"))?;

        folder.write(&s[7], &s[8]);
        let (failed_code, errors) = run(&[&folder.path(&s[9]), &s[10]]);
        check(failed_code != 0, || format!("exit 0: {errors}"))?;
        check(errors.contains(&s[11]), || format!("no {:?} in {errors}", s[11]))
    });
}

#[test]
fn a_folder_includes_shared_modules_once() {
    let s = strings("AFolderIncludesSharedModulesOnce");
    fact(&format!("{COMMAND_LINE}.AFolderIncludesSharedModulesOnce"), move || {
        let folder = Folder::new();
        folder.write(&s[0], &s[1]);
        folder.write(&s[2], &s[3]);
        folder.write(&s[4], &s[5]);
        let (code, output) = run(&[&folder.path(&s[6]), &s[7]]);
        check(code == 0, || format!("exit {code}: {output}"))?;
        check(output.trim() == s[8], || format!("printed {output:?}"))?;

        let (code, output) = run(&[&folder.path(&s[9]), &s[10], &folder.path(&s[11]), &s[12]]);
        check(code == 0, || format!("exit {code}: {output}"))?;
        check(output.trim() == s[13], || format!("printed {output:?}"))
    });
}

// `(\d+)/\1 in`: as many passed as there were
fn all_passed(output: &str) -> bool {
    output.lines().any(|line| {
        let Some(at) = line.find(" in ") else { return false };
        let Some((passed, of)) = line[..at].rsplit(' ').next().and_then(|n| n.split_once('/')) else { return false };
        !passed.is_empty() && passed.chars().all(|c| c.is_ascii_digit()) && passed == of
    })
}

#[test]
fn every_example_matches_its_golden() {
    let s = strings("EveryExampleMatchesItsGolden");
    fact(&format!("{COMMAND_LINE}.EveryExampleMatchesItsGolden"), move || {
        let (code, output) = run(&[]);
        check(code == 0, || format!("exit {code}: {output}"))?;
        check(all_passed(&output), || format!("not every one: {output}"))?;
        check(!output.contains(&s[1]), || format!("one differs: {output}"))
    });
}
