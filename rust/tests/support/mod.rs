//! What the tests share: making a script as the C# tests do, showing what it gave back as C#'s
//! `ToString()` would, and running a table of cases each on its own, a failure noted rather than ending
//! the table.

#![allow(dead_code)]

pub mod cases;
pub mod cs;

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::rc::Rc;
use std::time::Duration;

use asl::forge::forge_instance::ForgeInstance;
use asl::runtime::foreign::HostObject;
use asl::scripting::asl_instance::ASLInstance;
use asl::scripting::asl_options::ASLOptions;
use asl::scripting::asl_script::ASLScript;
use asl::source::SourceFile;

/// The options the C# tests make: the file's name and more sources.
pub fn options(file_name: &str, sources: &[(&str, &str)]) -> ASLOptions {
    runtime_catalog_bootstrap();
    let mut options = ASLOptions::new();
    options.file_name = file_name.to_string();
    options.time_limit = Duration::from_secs(5);
    options.sources = sources.iter().map(|(n, t)| Rc::new(SourceFile::new(n.to_string(), t.to_string()))).collect();
    options
}

/// The C# `Support/RuntimeCatalogBootstrap`: with `ASL_TEST_RUNTIME_CATALOG=1` the library's metadata catalog is
/// loaded before a test compiles anything (on the test's thread, whose library it is), so every compiled source
/// is linked against the catalog rather than the compiler's library. Without it, a thread compiling first reuses the
/// compiler's library.
pub fn runtime_catalog_bootstrap() {
    if std::env::var("ASL_TEST_RUNTIME_CATALOG").as_deref() == Ok("1") {
        let _ = asl::scripting::standard_library::StandardLibrary::runtime();
    }
}

/// `ASLScript.Forge(source, options)`, its errors as text.
pub fn forge(source: &str, options: ASLOptions) -> Result<Rc<dyn ASLScript>, String> {
    runtime_catalog_bootstrap();
    <dyn ASLScript>::forge(source, Some(options)).map_err(|e| e.to_string())
}

/// `script.RunUntilSettled(script.Run())?.ToString()`: None for null, the thrown exception's message
/// as an Err.
pub fn run_settled(script: &Rc<dyn ASLScript>) -> Result<Option<String>, String> {
    let ran = script.run(&[]).map_err(|e| e.message().to_string())?;
    let settled = script.run_until_settled(ran).map_err(|e| e.message().to_string())?;
    Ok(settled.map(|v| show(&v)))
}

/// `script.Run()?.ToString()`.
pub fn run_plain(script: &Rc<dyn ASLScript>) -> Result<Option<String>, String> {
    let ran = script.run(&[]).map_err(|e| e.message().to_string())?;
    Ok(ran.map(|v| show(&v)))
}

/// Forge then run until settled: what a case gives.
pub fn answer(source: &str, options: ASLOptions) -> Result<Option<String>, String> {
    let script = forge(source, options)?;
    let got = run_settled(&script);
    script.dispose();
    got
}

/// A host value as C#'s `ToString()` shows it.
pub fn show(value: &HostObject) -> String {
    let any: &dyn std::any::Any = &**value;
    if let Some(s) = any.downcast_ref::<String>() {
        return s.clone();
    }
    if let Some(n) = any.downcast_ref::<i32>() {
        return n.to_string();
    }
    if let Some(n) = any.downcast_ref::<i64>() {
        return n.to_string();
    }
    if let Some(n) = any.downcast_ref::<u8>() {
        return n.to_string();
    }
    if let Some(n) = any.downcast_ref::<f64>() {
        return real(*n, 17);
    }
    if let Some(n) = any.downcast_ref::<f32>() {
        return real(*n as f64, 9).replace(&format!("{}", *n as f64), &format!("{}", n));
    }
    if let Some(b) = any.downcast_ref::<bool>() {
        return if *b { "True".into() } else { "False".into() };
    }
    if let Some(c) = any.downcast_ref::<char>() {
        return c.to_string();
    }
    if let Some(i) = any.downcast_ref::<Rc<dyn ASLInstance>>() {
        if let Some(f) = i.as_any().downcast_ref::<ForgeInstance>() {
            return f.to_string();
        }
        return i.type_name().unwrap_or_default();
    }
    if any.is::<Vec<Option<HostObject>>>() {
        return "System.Object[]".into();
    }
    format!("<{:?}>", any.type_id())
}

// A double as .NET Core shows it: the shortest text that reads back, exponent from 1E+15
pub fn real(n: f64, _digits: usize) -> String {
    if n.is_nan() {
        return "NaN".into();
    }
    if n.is_infinite() {
        return if n > 0.0 { "∞".into() } else { "-∞".into() };
    }
    let a = n.abs();
    if a != 0.0 && (a >= 1e15 || a < 1e-4) {
        let e = format!("{:e}", n); // 1.5e20
        let (m, x) = e.split_once('e').unwrap();
        let x: i32 = x.parse().unwrap();
        return format!("{}E{}{:02}", m, if x < 0 { '-' } else { '+' }, x.abs());
    }
    format!("{}", n)
}

/// One case's outcome.
pub struct Outcome {
    pub name: String,
    pub failure: Option<String>,
}

/// Runs `body` for every case on one big-stack thread (Forge nests on the host's stack, and the library
/// is compiled once a thread), each caught alone; prints what failed, and fails when any did.
///
/// One table at a time in the process: Forge's statics (its heap, its class ids) are one for the process, as
/// the C#'s, while the compiled library and its symbols (`Rc`s) are each thread's own, so two threads
/// compiling and running at once would share what is not theirs to share.
pub fn run_table<C: Send + 'static, F: Fn(&str, &C) -> Result<(), String> + Send + 'static>(label: &str, cases: Vec<(String, C)>, body: F) {
    static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let label = label.to_string();
    let handle = std::thread::Builder::new()
        .stack_size(256 << 20)
        .spawn(move || {
            let filter = std::env::var("ASL_CASE").ok();
            let mut failures = Vec::new();
            let mut ran = 0;
            for (name, case) in &cases {
                if filter.as_ref().is_some_and(|f| !name.contains(f.as_str())) {
                    continue;
                }
                ran += 1;
                let result = catch_unwind(AssertUnwindSafe(|| body(name, case)));
                let failure = match result {
                    Ok(Ok(())) => None,
                    Ok(Err(why)) => Some(why),
                    Err(panic) => Some(format!(
                        "PANIC {}",
                        panic.downcast_ref::<String>().cloned().or_else(|| panic.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default()
                    )),
                };
                if let Some(why) = failure {
                    failures.push(format!("  {name}: {}", why.chars().take(600).collect::<String>()));
                }
            }
            (ran, failures)
        })
        .unwrap();
    let (ran, failures) = handle.join().unwrap_or_else(|_| (0, vec!["the table's thread died".into()]));
    record_parity(&label, ran - failures.len().min(ran), ran);
    println!("{label}: {} of {} passed", ran - failures.len().min(ran), ran);
    if !failures.is_empty() {
        panic!("{label}: {} of {ran} failed\n{}", failures.len(), failures.join("\n"));
    }
}

/// Expected `Some(text)` equals what came back.
pub fn expect(expected: Option<&str>, got: Result<Option<String>, String>) -> Result<(), String> {
    match got {
        Ok(g) if g.as_deref() == expected => Ok(()),
        Ok(g) => Err(format!("expected {:?}, got {:?}", expected, g)),
        Err(e) => Err(format!("expected {:?}, failed: {}", expected, e)),
    }
}

/// The compile fails, saying `says`.
pub fn expect_compile_error(says: &str, source: &str, options: ASLOptions) -> Result<(), String> {
    match <dyn ASLScript>::forge(source, Some(options)) {
        Ok(_) => Err(format!("compiled, expected an error saying {says:?}")),
        Err(e) => {
            let text = e.to_string();
            if text.contains(says) {
                Ok(())
            } else {
                Err(format!("expected an error saying {says:?}, got: {text}"))
            }
        }
    }
}

/// Where each C# test method's count goes: `tools/parity.py` compares them with the C# suite's list
/// (`tests/csharp-tests.txt`). A label that is a C# method's full name (`ASL.Tests.Unit.SyntaxTests.EachCaseGivesItsAnswer`)
/// counts for it; a table run with `ASL_CASE` set counts for nothing.
pub fn parity_dir() -> std::path::PathBuf {
    std::env::var_os("ASL_PARITY_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("asl-parity"))
}

/// Records that `passed` of `ran` cases of the C# test method `method` passed.
pub fn record_parity(method: &str, passed: usize, ran: usize) {
    if !method.starts_with("ASL.Tests.") || std::env::var("ASL_CASE").is_ok() {
        return;
    }
    let dir = parity_dir();
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(dir.join(format!("{method}.txt")), format!("{passed} {ran}
"));
}

/// One C# `[Fact]`: `body` run on a big-stack thread, its failure the test's, counted for `method` (the C# method's
/// full name).
pub fn fact<F: FnOnce() -> Result<(), String> + Send + 'static>(method: &str, body: F) {
    let once = std::sync::Mutex::new(Some(body));
    run_table(method, vec![(String::from("fact"), ())], move |_, _| {
        let body = once.lock().unwrap().take().expect("a fact runs once");
        body()
    });
}
