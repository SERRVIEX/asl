// The ASL compiler: source to a compiled file (.aslx), the one form the runtime loads (Docs/ASLX.md). The same
// command line as the C# runtime's `aslc`, and the same bytes out for the same source.
//
//   aslc file.asl [-I dir]... [--no-project] [--host-api api.json] [--strip] [-o file.aslx]
//       compiles file.asl, with every .asl under each -I folder as the modules it may import, against a host's API;
//       writes file.aslx beside it unless -o says where. Errors as file:line:col: severity CODE: message; exit 1.
//       The nearest asl.json in the file's folder or above it adds its "include" entries after the -I folders (as
//       the language server does; scripting::asl_project_file); --no-project leaves it out.
//   aslc --dump file.aslx       the file's tables and code as text
//   aslc --check file.aslx [--host-api api.json]
//       read, verified and linked against this runtime and the host, not run: "ok", or every problem (exit 1)
//   aslc --run file.aslx [--host-api api.json]
//       loads the file and runs it: what it prints, then what it gives back
//   aslc --bench file.asl [-I dir]... [--host-api api.json] [-n 20] [--run]
//       times loading it from source (compile, then load) against loading its .aslx, best and median of n loads after a
//       warm-up; --run also times running it each way
//   aslc --library-metadata [--check] [--root dir] [-o standard-library.aslx]
//       generates the standard library's runtime metadata (library/Runtime: the catalog, its fingerprint, manifest and
//       hash inventory) from the crate folder `dir` (this crate's by default); --check only checks they are current
//
// Exit codes: 0 done, 1 the program does not compile (or the file does not load), 2 the command line or a file is wrong.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Instant;

use asl::diagnostics::{Diagnostic, Severity};
use asl::image::library_metadata::LibraryMetadata;
use asl::image::{round_trip, ASLXHost, ASLX};
use asl::runtime::foreign::HostObject;
use asl::scripting::asl_options::ASLOptions;
use asl::scripting::asl_project_file::{self, ASLProjectFile};
use asl::scripting::asl_script::ASLScript;
use asl::source::SourceFile;

fn main() {
    // The compiler recurses as deep as the program nests: a thread with room for it
    let code = std::thread::Builder::new().stack_size(256 << 20).spawn(run).expect("a thread").join().unwrap_or(1);
    std::process::exit(code);
}

fn usage() {
    eprint!(
        "usage: aslc file.asl [-I include_dir]... [--no-project] [--host-api api.json] [--strip] [-o file.aslx]\n       aslc --dump file.aslx\n       aslc --check file.aslx [--host-api api.json]\n       aslc --run file.aslx [--host-api api.json]\n       aslc --bench file.asl [-I include_dir]... [--host-api api.json] [-n 20] [--run]\n       aslc --library-metadata [--check] [--root dir] [-o standard-library.aslx]\n"
    );
}

fn run() -> i32 {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut input: Option<String> = None;
    let mut output: Option<String> = None;
    let mut host_api: Option<String> = None;
    let mut strip = false;
    let mut dump = false;
    let mut check = false;
    let mut bench = false;
    let mut run = false;
    let mut no_project = false;
    let mut repeats = 20usize;
    let mut includes: Vec<String> = Vec::new();
    let mut library_metadata = false;
    let mut root: Option<String> = None;

    let mut i = 0;
    while i < args.len() {
        let arg = args[i].clone();
        let mut value = || -> Option<String> {
            if i + 1 < args.len() {
                i += 1;
                return Some(args[i].clone());
            }

            eprintln!("aslc: {} needs a value", arg);
            None
        };

        match arg.as_str() {
            "-o" => match value() {
                Some(v) => output = Some(v),
                None => return 2,
            },
            "-I" => match value() {
                Some(v) => includes.push(v),
                None => return 2,
            },
            "--host-api" => match value() {
                Some(v) => host_api = Some(v),
                None => return 2,
            },
            "--root" => match value() {
                Some(v) => root = Some(v),
                None => return 2,
            },
            "--library-metadata" => library_metadata = true,
            "--strip" => strip = true,
            "--dump" => dump = true,
            "--check" => check = true,
            "--bench" => bench = true,
            "--run" => run = true,
            "--no-project" => no_project = true,
            "-n" => match value().and_then(|n| n.parse::<usize>().ok()).filter(|n| *n > 0) {
                Some(n) => repeats = n,
                None => {
                    eprintln!("aslc: -n needs a count");
                    return 2;
                }
            },
            "-h" | "--help" => {
                usage();
                return 0;
            }
            _ => {
                if arg.starts_with("-I") && arg.len() > 2 {
                    includes.push(arg[2..].to_string());
                } else if arg.starts_with('-') {
                    eprintln!("aslc: unknown option {}", arg);
                    usage();
                    return 2;
                } else if let Some(first) = &input {
                    eprintln!("aslc: one file at a time ({}, {})", first, arg);
                    return 2;
                } else {
                    input = Some(arg.clone());
                }
            }
        }

        i += 1;
    }

    if library_metadata {
        return metadata(root, output, check);
    }

    let Some(input) = input else {
        usage();
        return 2;
    };

    if !Path::new(&input).is_file() {
        eprintln!("{}: error: no such file", input);
        return 2;
    }

    let mut host: Option<Rc<ASLXHost>> = None;
    if let Some(path) = &host_api {
        match ASLXHost::load(path) {
            Ok(loaded) => host = Some(Rc::new(loaded)),
            Err(why) => {
                eprintln!("{}: error: {}", path, why);
                return 2;
            }
        }
    }

    if dump || check || (run && !bench) {
        let bytes = match std::fs::read(&input) {
            Ok(bytes) => bytes,
            Err(e) => {
                eprintln!("{}: error: {}", input, e);
                return 2;
            }
        };

        if dump {
            return match ASLX::dump(&bytes) {
                Ok(text) => {
                    print!("{}", text);
                    0
                }
                Err(e) => {
                    for problem in &e.problems {
                        eprintln!("{}: error: {}", input, problem);
                    }

                    1
                }
            };
        }

        if check {
            let problems = ASLX::check(&bytes, host.as_deref());
            for problem in &problems {
                eprintln!("{}: error: {}", input, problem);
            }

            if problems.is_empty() {
                println!("ok");
            }

            return if problems.is_empty() { 0 } else { 1 };
        }

        return run_file(&input, &bytes, host);
    }

    // The modules a program may import: every .asl under the include folders, named by their path inside it
    let entry_path = std::fs::canonicalize(&input).unwrap_or_else(|_| PathBuf::from(&input));
    let file_name = Path::new(&input).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let mut paths: HashMap<String, String> = HashMap::new();
    paths.insert(file_name.clone(), input.clone());
    let mut sources: Vec<Rc<SourceFile>> = Vec::new();
    for include in &includes {
        if !Path::new(include).is_dir() {
            eprintln!("{}: error: no such include folder", include);
            return 2;
        }

        let mut files = Vec::new();
        walk(Path::new(include), &mut files);
        files.sort_by(|a, b| ordinal(&a.to_string_lossy(), &b.to_string_lossy()));
        for file in files {
            if std::fs::canonicalize(&file).map(|p| p == entry_path).unwrap_or(false) {
                continue;
            }

            let relative = file.strip_prefix(include).unwrap_or(&file);
            let name = relative.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>().join("/");
            if paths.contains_key(&name) {
                continue;
            }

            let text = match std::fs::read_to_string(&file) {
                Ok(text) => text,
                Err(e) => {
                    eprintln!("{}: error: {}", file.display(), e);
                    return 2;
                }
            };
            paths.insert(name.clone(), file.to_string_lossy().into_owned());
            sources.push(Rc::new(SourceFile::new(name, text)));
        }
    }

    // The nearest asl.json: its include entries after the -I folders (a module's made declarations left out where its
    // source is here already)
    if !no_project {
        let folder = entry_path.parent().map(Path::to_path_buf).unwrap_or_else(|| PathBuf::from("."));
        match ASLProjectFile::find(&folder) {
            Err(e) => {
                eprintln!("{}: error: not a project file", e);
                return 2;
            }
            Ok(None) => {}
            Ok(Some(project)) => {
                if let Some(missing) = project.missing().first() {
                    eprintln!("{}: error: \"{}\" names no file or folder", project.path.display(), missing);
                    return 2;
                }

                let entry_text = std::fs::read_to_string(&input).unwrap_or_default();
                let declared: std::collections::HashSet<String> = sources
                    .iter()
                    .map(|s| s.text().to_string())
                    .chain(std::iter::once(entry_text))
                    .filter_map(|t| asl_project_file::module_name(&t))
                    .collect();
                for (file, name) in project.files(&declared) {
                    let same = std::fs::canonicalize(&file).map(|p| p == entry_path).unwrap_or(false);
                    if same || paths.contains_key(&name) {
                        continue;
                    }

                    let text = match std::fs::read_to_string(&file) {
                        Ok(text) => text,
                        Err(e) => {
                            eprintln!("{}: error: {}", file.display(), e);
                            return 2;
                        }
                    };
                    paths.insert(name.clone(), file.to_string_lossy().into_owned());
                    sources.push(Rc::new(SourceFile::new(name, text)));
                }
            }
        }
    }

    if let Some(host) = &host {
        for api in &host.sources {
            paths.entry(api.name().to_string()).or_insert_with(|| format!("{}#{}", host_api.as_deref().unwrap_or("api.json"), api.name()));
        }
    }

    let source = match std::fs::read_to_string(&input) {
        Ok(text) => text,
        Err(e) => {
            eprintln!("{}: error: {}", input, e);
            return 2;
        }
    };

    let options = ASLOptions { file_name, sources, host, strip, ..ASLOptions::new() };
    if bench {
        return bench_it(&input, &source, &options, repeats, run);
    }

    let line = |d: &Diagnostic| -> String {
        let severity = match d.severity {
            Severity::Warning => "warning",
            Severity::Fatal => "fatal",
            _ => "error",
        };
        match &d.file {
            None => format!("{}: {} {}: {} [{}]", input, severity, d.number(), d.message, d.code()),
            Some(file) => {
                let at = file.position_of(d.span.start);
                let path = paths.get(file.name()).cloned().unwrap_or_else(|| file.name().to_string());
                format!("{}:{}:{}: {} {}: {} [{}]", path, at.line, at.column, severity, d.number(), d.message, d.code())
            }
        }
    };

    let compiled = match ASLX::compile(&source, Some(&options)) {
        Ok(compiled) => compiled,
        Err(errors) => {
            for error in errors.errors() {
                eprintln!("{}", line(error));
            }

            let count = errors.errors().len();
            eprintln!("aslc: {}: {} error{}", input, count, if count == 1 { "" } else { "s" });
            return 1;
        }
    };

    for warning in &compiled.warnings {
        eprintln!("{}", line(warning));
    }

    let output = output.unwrap_or_else(|| Path::new(&input).with_extension("aslx").to_string_lossy().into_owned());
    if let Some(folder) = std::path::absolute(&output).ok().and_then(|p| p.parent().map(Path::to_path_buf)) {
        let _ = std::fs::create_dir_all(folder);
    }

    if let Err(e) = std::fs::write(&output, &compiled.bytes) {
        eprintln!("{}: error: {}", output, e);
        return 2;
    }

    println!("{}: {} bytes", output, compiled.bytes.len());
    0
}

fn ordinal(a: &str, b: &str) -> std::cmp::Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}

fn walk(folder: &Path, files: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(folder) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk(&path, files);
        } else if path.extension().is_some_and(|x| x == "asl") {
            files.push(path);
        }
    }
}

// Loads a compiled file and runs it: what it prints, then what it gives back
fn run_file(input: &str, bytes: &[u8], host: Option<Rc<ASLXHost>>) -> i32 {
    let options = ASLOptions { host, ..ASLOptions::new() };
    let script = match <dyn ASLScript>::load(bytes, Some(options)) {
        Ok(script) => script,
        Err(e) => {
            eprintln!("{}: error: {}", input, e);
            return 1;
        }
    };

    let ran = script.run(&[]).and_then(|value| script.run_until_settled(value));
    let code = match ran {
        Ok(value) => {
            if let Some(value) = value {
                println!("{}", show(&value));
            }

            0
        }
        Err(thrown) => {
            eprintln!("{}: error: {}", input, thrown.message());
            1
        }
    };

    script.dispose();
    code
}

// A value as the C# runtime's `ToString()` shows it
fn show(value: &HostObject) -> String {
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
        return round_trip(*n);
    }

    if let Some(n) = any.downcast_ref::<f32>() {
        return round_trip(*n as f64);
    }

    if let Some(b) = any.downcast_ref::<bool>() {
        return if *b { "True" } else { "False" }.to_string();
    }

    if let Some(c) = any.downcast_ref::<char>() {
        return c.to_string();
    }

    "(an object)".to_string()
}

// Loading from source (compile, then load the file made in memory) against loading the compiled file
fn bench_it(input: &str, source: &str, options: &ASLOptions, repeats: usize, and_run: bool) -> i32 {
    let image = match ASLX::compile(source, Some(options)) {
        Ok(compiled) => compiled.bytes,
        Err(errors) => {
            for error in errors.errors() {
                eprintln!("{}", error.format(None));
            }

            return 1;
        }
    };

    let time = |load: &dyn Fn() -> Rc<dyn ASLScript>| -> (Vec<f64>, Vec<f64>) {
        let warm = load();
        if and_run {
            let _ = warm.run(&[]);
        }

        warm.dispose();
        let mut loads = Vec::with_capacity(repeats);
        let mut runs = Vec::new();
        for _ in 0..repeats {
            let clock = Instant::now();
            let script = load();
            loads.push(clock.elapsed().as_secs_f64() * 1000.0);
            if and_run {
                let clock = Instant::now();
                let _ = script.run(&[]);
                runs.push(clock.elapsed().as_secs_f64() * 1000.0);
            }

            script.dispose();
        }

        (loads, runs)
    };

    let of = |times: &[f64]| -> String {
        if times.is_empty() {
            return "-".to_string();
        }

        let mut sorted = times.to_vec();
        sorted.sort_by(|a, b| a.total_cmp(b));
        format!("best {:.2} ms, median {:.2} ms", sorted[0], sorted[sorted.len() / 2])
    };

    let mut compile = Vec::with_capacity(repeats);
    for _ in 0..repeats {
        let clock = Instant::now();
        let _ = ASLX::compile(source, Some(options));
        compile.push(clock.elapsed().as_secs_f64() * 1000.0);
    }

    let (from_source, run_source) = time(&|| <dyn ASLScript>::forge(source, Some(options.clone())).expect("it compiled once"));
    let (from_image, run_image) = time(&|| <dyn ASLScript>::load(&image, Some(options.clone())).expect("it loaded once"));
    println!("{}: {} chars of source, {} bytes compiled, {} times each", input, source.encode_utf16().count(), image.len(), repeats);
    println!("  compile to .aslx      {}", of(&compile));
    println!("  load from source      {}", of(&from_source));
    println!("  load from .aslx       {}", of(&from_image));
    if and_run {
        println!("  run (from source)     {}", of(&run_source));
        println!("  run (from .aslx)      {}", of(&run_image));
    }

    0
}

// The standard library's runtime metadata, generated or checked
fn metadata(root: Option<String>, output: Option<String>, check: bool) -> i32 {
    let root = root.map(PathBuf::from).unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")));
    if !root.join("Cargo.toml").is_file() || !root.join("library").is_dir() {
        eprintln!("aslc: not an ASL crate folder: {}", root.display());
        return 2;
    }

    let output = output.map(PathBuf::from).unwrap_or_else(|| LibraryMetadata::default_output(&root));
    let done = if check { LibraryMetadata::check(&root, &output) } else { LibraryMetadata::generate(&root, &output) };
    match done {
        Ok(line) => {
            println!("{}", line);
            0
        }
        Err(why) => {
            eprintln!("{}", why);
            1
        }
    }
}
