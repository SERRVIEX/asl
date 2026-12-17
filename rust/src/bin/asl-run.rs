// Runs ASL programs on Forge, the examples against their goldens, or any program.
//
//   asl-run                    every example that has a golden, compared against it
//   asl-run --bench            the benchmarks, the same way
//   asl-run <example> [-n 5]   just that one: what it returned, and its best time over n runs
//   asl-run file.asl [--plain] any program: its Program.run (--plain: only what it returned)
//   asl-run <file | folder> --check   compiled only, not run: every error and warning, or "ok" (a UI folder needs its host to run);
//   asl-run <file | folder> --fix     every .asl mended by the lint's sure fixes (unused imports, unreachable code);
//   asl-run <folder> --with <folder>   add modules alongside the include entries in the nearest asl.json
//   asl-run <example> --list   the Forge instructions each of its functions was lowered to
//   asl-run --cover            every function of every example lowered (none run): what cannot be
//   asl-run <example> -d       its bytecode
//   --aot <file>               the functions of the programs it ran, written as Rust; then
//                              ASL_AOT=<file> cargo run --release --features aot --target-dir target/aot -- ... runs them compiled
//   --collect-often            collects every 64 KB allocated: what a missed reference breaks, sooner
//
// One process for all of them; each program gets its own compilation, the standard library included.
//
// The examples and goldens are shared with the C# tests under csharp/Tests.

use std::cell::RefCell;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

use asl::aot::ForgeAOT;
use asl::bytecode::bytecode_printer::BytecodePrinter;
use asl::forge::forge_compiled::ForgeCompiled;
use asl::forge::forge_listing::ForgeListing;
use asl::forge::forge_stats::ForgeStats;
use asl::forge::sweeper::Sweeper;
use asl::runtime::value::Value;
use asl::scripting::asl_domains::ASLDomains;
use asl::scripting::asl_lint::ASLLint;
use asl::scripting::asl_options::ASLOptions;
use asl::scripting::asl_project_file::{self, ASLProjectFile};
use asl::scripting::asl_script::ASLScript;
use asl::scripting::asl_script_create::ASLScriptError;
use asl::scripting::react_app::ReactApp;
use asl::source::SourceFile;

#[cfg(feature = "aot")]
include!(env!("ASL_AOT"));

fn main() {
    #[cfg(feature = "aot")]
    compiled::register();

    // A script call nests on the host's stack, and the compiler as deep as the program nests: a thread with room
    let code = std::thread::Builder::new().stack_size(256 << 20).spawn(run).expect("a thread").join().unwrap_or(1);
    std::process::exit(code);
}

// The C# ASL's `Tests` folder
fn tests_folder() -> PathBuf {
    if let Some(given) = std::env::var_os("ASL_TESTS") {
        return PathBuf::from(given);
    }

    if let Ok(exe) = std::env::current_exe() {
        let mut at = exe.parent().map(Path::to_path_buf);
        while let Some(dir) = at {
            if dir.join("Tests").join("ASL.Tests.csproj").exists() {
                return dir.join("Tests");
            }
            at = dir.parent().map(Path::to_path_buf);
        }
    }

    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("csharp").join("Tests")
}

fn run() -> i32 {
    let tests = tests_folder();
    let corpus = tests.join("corpus");
    let goldens = tests.join("golden");

    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut only: Option<String> = None;
    let mut repeats = 1usize;
    let (mut bench, mut dump, mut plain, mut list, mut cover, mut check, mut fix) = (false, false, false, false, false, false, false);
    let mut with: Vec<String> = Vec::new();
    let mut aot: Option<(ForgeAOT, String)> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-n" => {
                i += 1;
                repeats = args.get(i).and_then(|n| n.parse().ok()).unwrap_or(1).max(1);
            }
            "-d" => dump = true,
            "--bench" => bench = true,
            "--plain" => plain = true,
            "--check" => check = true,
            "--fix" => fix = true,
            "--with" => {
                i += 1;
                with.extend(args.get(i).cloned());
            }
            "--aot" => {
                i += 1;
                aot = args.get(i).map(|file| (ForgeAOT::new(), file.clone()));
            }
            "--list" => list = true,
            "--cover" => cover = true,
            "--collect-often" => Sweeper::set_forced_threshold(Some(64 << 10)),
            other => only = Some(other.to_string()),
        }
        i += 1;
    }

    let programs: Vec<String> = match &only {
        Some(one) => vec![one.clone()],
        None => {
            let folder = if bench { goldens.join("bench") } else { goldens.clone() };
            let mut names: Vec<String> = std::fs::read_dir(&folder)
                .map(|d| {
                    d.filter_map(|e| e.ok().map(|e| e.path()))
                        .filter(|p| p.extension().is_some_and(|x| x == "txt"))
                        .filter_map(|p| p.file_stem().map(|s| s.to_string_lossy().to_string()))
                        .collect()
                })
                .unwrap_or_default();
            names.sort();
            names
        }
    };

    // --fix: every .asl of the file or folder mended by the fixes the compiler is sure of (unused imports, unreachable code)
    if fix {
        let mut mended = 0;
        for program in &programs {
            let folder = Path::new(program).is_dir();
            let mut files = if folder { asl_files(Path::new(program)) } else { vec![PathBuf::from(program)] };
            files.sort();
            for file in files {
                let Ok(text) = std::fs::read_to_string(&file) else { continue };
                let name = file.file_name().unwrap().to_string_lossy().to_string();
                let fixed = ASLLint::fix(&name, &text, &[]);
                if fixed == text {
                    continue;
                }
                if std::fs::write(&file, &fixed).is_err() {
                    continue;
                }
                let base = if folder { PathBuf::from(program) } else { Path::new(program).parent().map(Path::to_path_buf).unwrap_or_default() };
                println!("fixed {}", file.strip_prefix(&base).unwrap_or(&file).display());
                mended += 1;
            }
        }

        println!("{}", if mended == 0 { "nothing to fix".to_string() } else { format!("{mended} files fixed") });
        return 0;
    }

    let whole = Instant::now();
    let mut failed = 0;
    for program in &programs {
        // A folder is a program of several files: a UI's App.asl (its App mounted, as React's root.render does) or a
        // program's Main.asl, and the modules beside it
        let dir = Path::new(program);
        let entry = if dir.is_dir() && dir.join(ReactApp::FILE_NAME).exists() { ReactApp::FILE_NAME } else { "Main.asl" };
        let is_folder = dir.is_dir() && dir.join(entry).exists();
        let is_file = is_folder || (program.ends_with(".asl") && dir.is_file());
        let path = if is_folder {
            dir.join(entry)
        } else if is_file {
            PathBuf::from(program)
        } else {
            corpus.join(format!("{program}.asl"))
        };
        let modules = if is_folder {
            match modules_for_folder(dir, &path, &with) {
                Ok(modules) => modules,
                Err(message) => {
                    eprintln!("{message}");
                    failed += 1;
                    continue;
                }
            }
        } else {
            Vec::new()
        };

        if !path.exists() {
            println!("{:<14} no such program", program);
            failed += 1;
            continue;
        }

        let name = if is_file { path.file_stem().unwrap().to_string_lossy().to_string() } else { program.clone() };
        let file_name = path.file_name().unwrap().to_string_lossy().to_string();
        let mut options = ASLOptions::new();
        options.file_name = file_name.clone();
        options.listings = list;
        options.keep_bytecode = dump;
        options.sources = modules;
        options.approved_domains = Some(Arc::new(ASLDomains::any()));
        options.time_limit = std::time::Duration::ZERO;
        let clock = Instant::now();
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let source = if ReactApp::is_app(&path.to_string_lossy()) { ReactApp::with_mount(&text, &file_name) } else { text };
        let script = match <dyn ASLScript>::forge(&source, Some(options)) {
            Ok(script) => script,
            Err(ASLScriptError::Compile(errors)) => {
                if check {
                    for error in errors.errors() {
                        println!("{}", error.format(None));
                    }
                } else {
                    println!("{:<14} does not compile", name);
                    println!("{}", errors.message());
                }
                failed += 1;
                continue;
            }
            Err(other) => {
                println!("{:<14} does not load", name);
                println!("{other}");
                failed += 1;
                continue;
            }
        };

        if let Some((gathering, _)) = &aot {
            gathering.add(&*script);
        }

        let outcome = (|| {
            if check {
                // It compiles: what it warns of (the language's lint among them), then ok
                let warnings = script.warnings();
                for warning in &warnings {
                    println!("{}", warning.format(None));
                }
                println!("{}", if warnings.is_empty() { "ok".to_string() } else { format!("ok, {} warnings", warnings.len()) });
                return 0;
            }

            if dump {
                println!("{}", BytecodePrinter::print(script.module()));
            }

            if cover {
                let mut bad = 0;
                for (function, why) in ForgeListing::failures(&*script) {
                    println!("{:<14} {}: {}", name, function, why);
                    bad += 1;
                }
                return bad;
            }

            bind_demo_host(&script);
            script.prepare();
            let ready = clock.elapsed().as_secs_f64() * 1000.0;
            let mut result: Option<String> = None;
            let mut failure: Option<String> = None;
            let mut best = f64::MAX;
            for _ in 0..repeats {
                if failure.is_some() {
                    break;
                }
                let started = Instant::now();
                // A promise it gave back (`return main();`) is waited for, the event loop run until it settles
                // Then on, as long as timers wait: a script's setTimeout runs before the tool ends
                let ran = script.run(&[]).and_then(|r| script.run_until_settled(r)).and_then(|value| {
                    let mut wait = script.run_event_loop()?;
                    while wait >= 0 {
                        std::thread::sleep(std::time::Duration::from_millis(wait.min(50) as u64));
                        wait = script.run_event_loop()?;
                    }
                    Ok(value)
                });
                match ran {
                    Ok(value) => result = value.map(|v| shown(&v)),
                    Err(thrown) => failure = Some(format!("{}: {}", thrown.script_type(), thrown.script_message())),
                }
                best = best.min(started.elapsed().as_secs_f64() * 1000.0);
            }

            let text = result.unwrap_or_default();
            if plain {
                println!("{}", failure.clone().unwrap_or_else(|| text.trim_end_matches('\n').to_string()));
                return i32::from(failure.is_some());
            }

            if list {
                for (function, listing) in ForgeListing::of(&*script).into_iter().filter(|(n, _)| n.starts_with("Example.")) {
                    println!("-- {function}\n{listing}");
                }
            }

            // Line by line, whatever endings the checkout gave the golden (a Windows one has CRLF)
            let golden = golden_of(&goldens, &name);
            let verdict = if failure.is_some() {
                "THREW"
            } else {
                match &golden {
                    None => "ran",
                    Some(g) if lines(&std::fs::read_to_string(g).unwrap_or_default()) == lines(&text) => "MATCHES",
                    Some(_) => "DIFFERS",
                }
            };
            let times = if repeats > 1 { format!(" (best of {repeats})") } else { String::new() };
            println!("{:<14} {:<8} ready {:>6.0}ms   ran {:>8.2}ms{}", name, verdict, ready, best, times);
            if let Some(failure) = failure {
                println!("    {failure}");
                1
            } else if verdict == "DIFFERS" {
                first_difference(&std::fs::read_to_string(golden.unwrap()).unwrap_or_default(), &text);
                1
            } else {
                if golden.is_none() {
                    println!("{}", text.trim_end_matches('\n'));
                }
                0
            }
        })();
        script.dispose();
        failed += outcome;
    }

    if let Some((gathering, file)) = &aot {
        let code = gathering.write("compiled");
        if let Err(why) = std::fs::write(file, &code.text) {
            eprintln!("{file}: {why}");
            failed += 1;
        }
        println!("{} functions written to {file}", code.functions);
    }

    if ForgeCompiled::registered() > 0 && !plain {
        println!("{} functions ran compiled, {} interpreted", ForgeCompiled::attached(), ForgeCompiled::interpreted());
    }

    if !plain && !check {
        println!(
            "{}/{} in {}ms, Forge heap {}MB allocated",
            programs.len() as i32 - failed,
            programs.len(),
            whole.elapsed().as_millis(),
            ForgeStats::allocated_bytes() >> 20
        );
    }

    if failed == 0 {
        0
    } else {
        1
    }
}

// What a script gave back as the C# `ToString()` shows it
fn shown(value: &asl::runtime::foreign::HostObject) -> String {
    let any: &dyn std::any::Any = &**value;
    if let Some(s) = any.downcast_ref::<String>() {
        return s.clone();
    }
    if let Some(b) = any.downcast_ref::<bool>() {
        return if *b { "True".into() } else { "False".into() };
    }
    macro_rules! numbers {
        ($($t:ty),*) => {
            $(if let Some(n) = any.downcast_ref::<$t>() {
                return n.to_string();
            })*
        };
    }
    numbers!(i32, i64, u8, char, f32);
    if let Some(n) = any.downcast_ref::<f64>() {
        return if n.fract() == 0.0 && n.abs() < 1e15 { format!("{}", *n as i64) } else { n.to_string() };
    }
    String::new()
}

fn asl_files(folder: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut pending = vec![folder.to_path_buf()];
    while let Some(at) = pending.pop() {
        let Ok(entries) = std::fs::read_dir(&at) else { continue };
        for entry in entries.flatten() {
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

fn golden_of(goldens: &Path, program: &str) -> Option<PathBuf> {
    let plain = goldens.join(format!("{program}.txt"));
    if plain.exists() {
        return Some(plain);
    }
    let heavy = goldens.join("bench").join(format!("{program}.txt"));
    heavy.exists().then_some(heavy)
}

// A text's lines with LF endings, the last ones off
fn lines(text: &str) -> String {
    text.replace("\r\n", "\n").trim_end_matches('\n').to_string()
}

// Where the output first parts from the golden, both ways
fn first_difference(expected: &str, got: &str) {
    let want: Vec<String> = lines(expected).split('\n').map(str::to_string).collect();
    let have: Vec<String> = lines(got).split('\n').map(str::to_string).collect();
    let mut at = 0;
    while at < want.len() && at < have.len() && want[at] == have[at] {
        at += 1;
    }
    println!("    line {}: expected {}", at + 1, want.get(at).map(String::as_str).unwrap_or("(end)"));
    println!("    line {}: got      {}", at + 1, have.get(at).map(String::as_str).unwrap_or("(end)"));
}

// The host side of the guide's extern example (Example.NativeBuffer): buffers of longs, by handle
fn bind_demo_host(script: &Rc<dyn ASLScript>) {
    let buffers: Rc<RefCell<Vec<Vec<i64>>>> = Rc::new(RefCell::new(Vec::new()));
    let made = buffers.clone();
    script.bind(
        "Example.NativeBuffer.create",
        Rc::new(move |_, args| {
            made.borrow_mut().push(vec![0; args[0].bits().max(0) as usize]);
            Ok(Value::int(made.borrow().len() as i64 - 1))
        }),
    );
    let set = buffers.clone();
    script.bind(
        "Example.NativeBuffer.set",
        Rc::new(move |_, args| {
            set.borrow_mut()[args[0].bits() as usize][args[1].bits() as usize] = args[2].bits();
            Ok(Value::null())
        }),
    );
    script.bind("Example.NativeBuffer.sum", Rc::new(move |_, args| Ok(Value::int(buffers.borrow()[args[0].bits() as usize].iter().sum()))));
}

// Local sources, explicit --with folders and project includes may overlap. Compile each file once.
fn modules_for_folder(program: &Path, entry: &Path, with: &[String]) -> Result<Vec<Rc<SourceFile>>, String> {
    let mut modules = Vec::new();
    let mut seen = HashSet::from([entry.canonicalize().map_err(|e| e.to_string())?]);
    let mut add = |modules: &mut Vec<Rc<SourceFile>>, file: &Path, name: String| -> Result<(), String> {
        let error = |e| format!("{}: {e}", file.display());
        if seen.insert(file.canonicalize().map_err(error)?) {
            modules.push(Rc::new(SourceFile::new(name, std::fs::read_to_string(file).map_err(error)?)));
        }
        Ok(())
    };

    for folder in std::iter::once(program).chain(with.iter().map(Path::new)) {
        if !folder.is_dir() {
            return Err(format!("{}: no such folder", folder.display()));
        }
        let prefix = if folder == program { "" } else { "library/" };
        let mut files = asl_files(folder);
        files.sort();
        for file in files {
            let relative = file.strip_prefix(folder).unwrap_or(&file).to_string_lossy().replace('\\', "/");
            add(&mut modules, &file, format!("{prefix}{relative}"))?;
        }
    }

    if let Some(project) = ASLProjectFile::find(program)? {
        if let Some(missing) = project.missing().first() {
            return Err(format!("{}: \"{missing}\" names no file or folder", project.path.display()));
        }
        let declared = modules.iter().filter_map(|s| asl_project_file::module_name(s.text())).collect();
        for (file, name) in project.files(&declared) {
            add(&mut modules, &file, format!("library/{name}"))?;
        }
    }
    Ok(modules)
}
