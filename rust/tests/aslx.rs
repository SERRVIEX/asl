//! The C# `Tests/Unit/ASLXTests.cs`: the compiled file (`.aslx`, `Docs/ASLX.md`), the format, the verifier, the
//! linker against a host, and damaged files, which must be refused cleanly (an `ASLXException`, never a panic or a
//! hang).

use std::cell::Cell;
use std::rc::Rc;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use asl::bytecode::op::Op;
use asl::image::codec::{ASLXCodec, ASLXException, WTF8};
use asl::image::file::*;
use asl::image::host::ASLXHost;
use asl::image::{ASLXCache, ASLX};
use asl::runtime::value::Value;
use asl::scripting::asl_options::ASLOptions;
use asl::scripting::asl_script::ASLScript;
use asl::scripting::asl_script_create::ASLScriptError;
use asl::source::SourceFile;

mod support;
use support::{fact, run_table};

const ASLX_TESTS: &str = "ASL.Tests.Unit.ASLXTests.";

const RICH: &str = r#"module Game;
import { List, Map } from System.Collections;
import { Exception } from System;

enum Mood { Calm, Angry }

interface Shape { function area(): int; }

class Box implements Shape
{
    w: int;
    h: int;
    public Box(w: int, h: int) { self.w = w; self.h = h; }
    public function area(): int { return self.w * self.h; }
}

class Pair<T>
{
    a: T;
    b: T;
    public Pair(a: T, b: T) { self.a = a; self.b = b; }
    public function first(): T { return self.a; }
}

public function total(shapes: List<Shape>): int
{
    let sum = 0;
    foreach (const s in shapes) { sum += s.area(); }
    return sum;
}

public function safe(n: int): string
{
    try
    {
        if (n < 0) { throw new Exception("negative"); }
        return $"ok {n}";
    }
    catch (Exception e)
    {
        return e.message();
    }
}

public function pick(m: Mood): string
{
    switch (m)
    {
        case Mood.Calm: return "calm";
        default: return "angry";
    }
}

const shapes = new List<Shape>();
shapes.add(new Box(2, 3));
shapes.add(new Box(1, 4));
const p = new Pair<string>("x", "y");
const words = new Map<string, int>();
words.set("a", 1);
const add = (x: int) => x + total(shapes);
return $"{total(shapes)} {p.first()} {safe(-1)} {safe(2)} {add(1)} {pick(Mood.Angry)} {words.count()}";"#;

const RICH_ANSWER: &str = "10 x negative ok 2 11 angry 1";

const PLAYERS_API: &str = r#"module Game
{
    public class Players
    {
        public extern static function setGlow(player: int, color: int): void;
        public extern static function health(player: int): int;
    }
}"#;

fn rich_options(strip: bool) -> ASLOptions {
    let mut options = ASLOptions::new();
    options.file_name = "rich.asl".to_string();
    options.strip = strip;
    options
}

fn named(file_name: &str) -> ASLOptions {
    let mut options = ASLOptions::new();
    options.file_name = file_name.to_string();
    options
}

fn hosted(host: ASLXHost) -> ASLOptions {
    let mut options = ASLOptions::new();
    options.host = Some(Rc::new(host));
    options
}

fn compile(source: &str, options: &ASLOptions) -> Vec<u8> {
    match ASLX::compile(source, Some(options)) {
        Ok(compiled) => compiled.bytes,
        Err(failed) => panic!("does not compile: {}", failed),
    }
}

fn compiled() -> Vec<u8> {
    compile(RICH, &rich_options(false))
}

// A file changed through its tables, then written again (a fresh content hash): what only the verifier can refuse
fn edited(bytes: &[u8], edit: impl FnOnce(&mut ASLXFile)) -> Vec<u8> {
    let mut file = ASLXCodec::read(bytes, true).expect("the file reads");
    edit(&mut file);
    ASLXCodec::write(&mut file)
}

fn rehashed(mut bytes: Vec<u8>) -> Vec<u8> {
    let hash = ASLXCodec::content_hash(&bytes);
    bytes[48..80].copy_from_slice(&hash);
    bytes
}

fn instructions(file: &mut ASLXFile) -> impl Iterator<Item = &mut ASLXInstruction> {
    file.functions.iter_mut().flat_map(|f| f.blocks.iter_mut()).flat_map(|b| b.iter_mut())
}

fn load(bytes: &[u8], options: Option<ASLOptions>) -> Result<Rc<dyn ASLScript>, ASLScriptError> {
    <dyn ASLScript>::load(bytes, options)
}

// Refused through the file: its problems
fn problems(bytes: &[u8], options: Option<ASLOptions>) -> Vec<String> {
    match load(bytes, options) {
        Err(ASLScriptError::Image(refused)) => refused.problems,
        Err(other) => panic!("expected the file refused, got another error: {}", other),
        Ok(script) => {
            script.dispose();
            panic!("expected the file refused, it loaded")
        }
    }
}

fn run(script: &Rc<dyn ASLScript>) -> String {
    let ran = script.run(&[]).unwrap_or_else(|e| panic!("it threw: {}", e.message()));
    let answer = ran.map(|value| {
        let any: &dyn std::any::Any = &*value;
        if let Some(s) = any.downcast_ref::<String>() {
            s.clone()
        } else if let Some(n) = any.downcast_ref::<i32>() {
            n.to_string()
        } else if let Some(n) = any.downcast_ref::<i64>() {
            n.to_string()
        } else {
            "<something else>".to_string()
        }
    });
    answer.unwrap_or_default()
}

// How a file fared, made on a thread of its own (a hang is noticed, not waited out)
#[derive(Debug)]
#[allow(dead_code)] // the texts are for the failure message
enum Fared {
    Loaded,
    Refused(String),
    Threw(String),
    Else(String),
}

fn fared(bytes: Vec<u8>) -> Fared {
    let (send, receive) = mpsc::channel();
    std::thread::Builder::new()
        .stack_size(64 << 20)
        .spawn(move || {
            let mut options = ASLOptions::new();
            options.time_limit = Duration::from_secs(1);
            options.memory_limit = 64 << 20;
            let outcome = match <dyn ASLScript>::load(&bytes, Some(options)) {
                Ok(script) => {
                    script.dispose();
                    Fared::Loaded
                }
                Err(ASLScriptError::Image(refused)) => Fared::Refused(refused.message()),
                Err(ASLScriptError::Script(thrown)) => Fared::Threw(thrown.message().to_string()),
                Err(other) => Fared::Else(other.to_string()),
            };
            let _ = send.send(outcome);
        })
        .expect("a thread");
    receive.recv_timeout(Duration::from_secs(20)).expect("loading the file hung (or the thread panicked)")
}

// Refused cleanly: an ASLXException, nothing else, and soon
fn refused(bytes: Vec<u8>) {
    let outcome = fared(bytes);
    assert!(matches!(outcome, Fared::Refused(_)), "expected the file refused, got {:?}", outcome);
}

// A small, fixed random: which bytes are damaged needs no more
struct Random(u64);

impl Random {
    fn next(&mut self, below: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % below as u64) as usize
    }
}

fn a_compiled_file_runs_as_the_source_does_body() {
    let script = load(&compiled(), None).unwrap_or_else(|e| panic!("{}", e));
    assert_eq!(RICH_ANSWER, run(&script));
    script.dispose();
}

fn the_header_says_what_the_file_is_body() {
    let bytes = compiled();
    assert_eq!(b"ASLX", &bytes[..4]);
    assert_eq!(ASLXFormat::VERSION, u16::from_le_bytes([bytes[8], bytes[9]]));
    let file = ASLXCodec::read(&bytes, true).unwrap();
    assert_eq!("asl 1", file.compiler_version);
    assert_eq!("rich", file.module_name);
    assert_eq!(vec!["rich.asl".to_string()], file.files);
    assert_ne!(0, file.flags & ASLXFormat::FLAG_DEBUG);
    let expected = ASLX::source_hash("rich", &[Rc::new(SourceFile::new("rich.asl", RICH))], &[], false, true);
    assert_eq!(expected, ASLX::source_hash_of(&bytes).unwrap());
}

fn reading_and_writing_again_gives_the_same_bytes_body() {
    let bytes = compiled();
    assert!(bytes == ASLXCodec::write(&mut ASLXCodec::read(&bytes, true).unwrap()));
    let stripped = compile(RICH, &rich_options(true));
    assert!(stripped == ASLXCodec::write(&mut ASLXCodec::read(&stripped, true).unwrap()));
}

// What the compiler makes, the verifier passes: every corpus program compiled to a file is checked as a file from
// elsewhere is, one case a program
#[test]
fn every_corpus_program_compiles_to_a_file_the_verifier_passes() {
    let corpus = support::cs::tests_dir().join("corpus");
    let mut names: Vec<String> = std::fs::read_dir(&corpus)
        .expect("the corpus")
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "asl"))
        .map(|p| p.file_name().unwrap().to_string_lossy().to_string())
        .collect();
    names.sort();
    let cases = names.into_iter().map(|n| (n.clone(), corpus.join(n))).collect();
    run_table(&format!("{ASLX_TESTS}EveryCorpusProgramCompilesToAFileTheVerifierPasses"), cases, |name, path| {
        let source = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
        let compiled = ASLX::compile(&source, Some(&named(name))).map_err(|e| format!("does not compile: {}", e))?;
        let problems = ASLX::check(&compiled.bytes, None);
        if problems.is_empty() {
            Ok(())
        } else {
            Err(format!("{:?}", problems))
        }
    });
}

#[test]
fn the_same_source_compiles_to_the_same_bytes_body() {
    let first = compiled();

    // Whatever else the process compiled and ran between, generics of the same names among it
    let other = <dyn ASLScript>::forge(
        "import { List } from System.Collections;\nclass Box { v: int; public Box(v: int) { self.v = v; } }\nconst l = new List<Box>(); l.add(new Box(3));\nreturn l.count();",
        Some(named("other.asl")),
    )
    .unwrap_or_else(|e| panic!("{}", e));
    assert_eq!("1", run(&other));
    other.dispose();

    let second = compiled();
    assert!(first == second, "the second compile made other bytes");
}

fn stripping_drops_the_debug_information_and_still_runs_body() {
    let full = compiled();
    let stripped = compile(RICH, &rich_options(true));
    assert!(stripped.len() < full.len());
    let file = ASLXCodec::read(&stripped, true).unwrap();
    assert!(file.debug.is_none());
    assert_eq!(0, file.flags & ASLXFormat::FLAG_DEBUG);
    assert_ne!(0, file.flags & ASLXFormat::FLAG_STRIPPED);
    let script = load(&stripped, None).unwrap_or_else(|e| panic!("{}", e));
    assert_eq!(RICH_ANSWER, run(&script));
    script.dispose();
}

fn the_cache_gives_back_the_file_for_the_same_source_set_body() {
    let folder = std::env::temp_dir().join(format!("aslx-cache-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    let entries = |folder: &std::path::Path| -> Vec<std::path::PathBuf> {
        std::fs::read_dir(folder)
            .map(|d| d.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.extension().is_some_and(|x| x == "aslx")).collect())
            .unwrap_or_default()
    };
    let cache = Rc::new(ASLXCache::new(&folder));
    let options = || {
        let mut options = named("rich.asl");
        options.cache = Some(cache.clone());
        options
    };
    let forge_and_run = || {
        let script = <dyn ASLScript>::forge(RICH, Some(options())).unwrap_or_else(|e| panic!("{}", e));
        assert_eq!(RICH_ANSWER, run(&script));
        script.dispose();
    };

    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        forge_and_run();
        assert_eq!(1, entries(&folder).len());
        forge_and_run();
        assert_eq!(1, entries(&folder).len());

        // A damaged entry is compiled again, not loaded
        let entry = entries(&folder).remove(0);
        let mut damaged = std::fs::read(&entry).unwrap();
        *damaged.last_mut().unwrap() ^= 0x55;
        std::fs::write(&entry, &damaged).unwrap();
        forge_and_run();
        assert!(damaged != std::fs::read(&entry).unwrap());
    }));
    let _ = std::fs::remove_dir_all(&folder);
    if let Err(panic) = outcome {
        std::panic::resume_unwind(panic);
    }
}

fn a_native_the_host_does_not_provide_is_named_with_its_signature_body() {
    let compile_host = ASLXHost { sources: vec![Rc::new(SourceFile::new("players.asl", PLAYERS_API))], ..Default::default() };
    let mut options = named("glow.asl");
    options.host = Some(Rc::new(compile_host));
    let bytes = compile("module Game; Players.setGlow(1, Players.health(1)); return 0;", &options);

    let natives = |list: &[(&str, &str)]| Some(list.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect());
    let host = ASLXHost { natives: natives(&[("Game.Players.health", "Game.Players.health(int): int")]), ..Default::default() };
    assert!(problems(&bytes, Some(hosted(host)))
        .contains(&"needs Game.Players.setGlow(int, int): void — not provided by this host".to_string()));

    let wrong_name = ASLXHost {
        natives: natives(&[("Game.Players.health", "Game.Players.health(int): int"), ("Game.Other.setGlow", "Game.Players.setGlow(int, int): void")]),
        ..Default::default()
    };
    assert!(ASLX::check(&bytes, Some(&wrong_name))
        .contains(&"needs Game.Players.setGlow(int, int): void — not provided by this host".to_string()));

    let other = ASLXHost {
        natives: natives(&[("Game.Players.health", "Game.Players.health(int): int"), ("Game.Players.setGlow", "Game.Players.setGlow(int): void")]),
        ..Default::default()
    };
    assert!(problems(&bytes, Some(hosted(other)))
        .contains(&"needs Game.Players.setGlow(int, int): void — this host provides Game.Players.setGlow(int): void".to_string()));

    let full = ASLXHost {
        natives: natives(&[("Game.Players.health", "Game.Players.health(int): int"), ("Game.Players.setGlow", "Game.Players.setGlow(int, int): void")]),
        ..Default::default()
    };
    let script = load(&bytes, Some(hosted(full))).unwrap_or_else(|e| panic!("{}", e));
    let glowed = Rc::new(Cell::new(-1i64));
    let seen = glowed.clone();
    script.bind(
        "Game.Players.setGlow",
        Rc::new(move |_, a| {
            seen.set(a[1].bits());
            Ok(Value::null())
        }),
    );
    script.bind("Game.Players.health", Rc::new(|_, _| Ok(Value::int(77))));
    run(&script);
    script.dispose();
    assert_eq!(77, glowed.get());
}

fn what_the_host_refuses_is_not_loaded_body() {
    let bytes = compiled();
    let refusing = || ASLXHost {
        name: "the test host".to_string(),
        refused: vec![("System.Collections.Map".to_string(), "no maps here".to_string())],
        ..Default::default()
    };
    let said = problems(&bytes, Some(hosted(refusing())));
    assert!(
        said.iter().any(|p| p.starts_with("uses System.Collections.Map") && p.ends_with("refused by the test host: no maps here")),
        "{:?}",
        said
    );

    // Refused through forge too: the source path loads the same file
    let mut options = hosted(refusing());
    options.file_name = "rich.asl".to_string();
    assert!(matches!(<dyn ASLScript>::forge(RICH, Some(options)), Err(ASLScriptError::Image(_))));

    // What it does not refuse loads
    let allowing = ASLXHost { refused: vec![("System.IO".to_string(), "no files".to_string())], ..Default::default() };
    let script = load(&bytes, Some(hosted(allowing))).unwrap_or_else(|e| panic!("{}", e));
    assert_eq!(RICH_ANSWER, run(&script));
    script.dispose();
}

// The C# links on a worker (`Task.Run`) and loads on the test's thread; a Rust library is its thread's own, so the
// file is linked ahead of its load on the thread it runs on, which is the part of the C# that is not the thread
fn a_file_linked_on_a_worker_loads_where_it_runs_once_body() {
    let compile_host = ASLXHost { sources: vec![Rc::new(SourceFile::new("players.asl", PLAYERS_API))], ..Default::default() };
    let mut options = named("glow.asl");
    options.host = Some(Rc::new(compile_host));
    let bytes = compile("module Game; Players.setGlow(1, Players.health(1)); return 0;", &options);
    let natives = |list: &[(&str, &str)]| Some(list.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect());
    let host = || ASLXHost {
        natives: natives(&[("Game.Players.health", "Game.Players.health(int): int"), ("Game.Players.setGlow", "Game.Players.setGlow(int, int): void")]),
        ..Default::default()
    };

    // linked (read, verified, linked), then loaded and run
    let linked = <dyn ASLScript>::link(&bytes, Some(&host())).unwrap_or_else(|e| panic!("{}", e));
    assert!(linked.ready());
    {
        let script = <dyn ASLScript>::load_linked(&linked, Some(hosted(host()))).unwrap_or_else(|e| panic!("{}", e));
        let glowed = Rc::new(Cell::new(-1i64));
        let seen = glowed.clone();
        script.bind(
            "Game.Players.setGlow",
            Rc::new(move |_, a| {
                seen.set(a[1].bits());
                Ok(Value::null())
            }),
        );
        script.bind("Game.Players.health", Rc::new(|_, _| Ok(Value::int(77))));
        run(&script);
        script.dispose();
        assert_eq!(77, glowed.get());
    }

    // once: a second load, or a load after it was let go of, is refused
    assert!(!linked.ready());
    let again = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| <dyn ASLScript>::load_linked(&linked, Some(hosted(host())))));
    assert!(again.is_err(), "a linked file loaded twice");
    let unused = <dyn ASLScript>::link(&compiled(), None).unwrap();
    unused.dispose();
    unused.dispose();
    let after = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| <dyn ASLScript>::load_linked(&unused, None)));
    assert!(after.is_err(), "a disposed linked file loaded");

    // what the host does not provide is refused by the link
    let narrow = ASLXHost { natives: natives(&[("Game.Players.health", "Game.Players.health(int): int")]), ..Default::default() };
    assert!(<dyn ASLScript>::link(&bytes, Some(&narrow)).is_err());

    // a rich file the same way: what it runs is what the source runs
    let rich = <dyn ASLScript>::load_linked(&<dyn ASLScript>::link(&compiled(), None).unwrap(), None).unwrap_or_else(|e| panic!("{}", e));
    assert_eq!(RICH_ANSWER, run(&rich));
    rich.dispose();
}

fn an_import_this_runtime_does_not_have_is_named_body() {
    let bytes = edited(&compiled(), |file| {
        file.imports.iter_mut().find(|i| i.name == "List").unwrap().name = "Lisst".to_string();
    });
    let said = problems(&bytes, None);
    assert!(said.iter().any(|p| p.contains("System.Collections.Lisst") && p.contains("not in this runtime's library")), "{:?}", said);
}

fn an_import_whose_signature_changed_is_named_body() {
    let bytes = edited(&compiled(), |file| {
        let add = file.imports.iter_mut().find(|i| i.kind == ASLXImport::METHOD && i.name == "add").unwrap();
        add.signature = add.signature.replacen('(', "(int, ", usize::MAX);
    });
    refused(bytes);
}

fn the_host_description_round_trips_through_json_body() {
    let host = ASLXHost {
        name: "Game".to_string(),
        sources: vec![Rc::new(SourceFile::new("players.asl", PLAYERS_API))],
        natives: Some(vec![("Game.Players.health".to_string(), "Game.Players.health(int): int".to_string())]),
        refused: vec![("System.IO".to_string(), "no files".to_string())],
    };
    let back = ASLXHost::from_json(&host.to_json()).unwrap();
    assert_eq!("Game", back.name);
    assert_eq!(PLAYERS_API, &**back.sources[0].text());
    assert_eq!(host.natives, back.natives);
    assert_eq!(Some("no files"), back.why("System.IO.File.read"));
    assert_eq!(None, back.why("System.Collections.List"));
    assert!(ASLXHost::from_json("{\"format\":\"something else\"}").is_err());
}

fn a_host_described_from_its_declarations_provides_their_externs_body() {
    let host = ASLXHost::describe(
        "Game",
        vec![Rc::new(SourceFile::new("players.asl", PLAYERS_API))],
        vec![("System.IO".to_string(), "no files".to_string())],
    )
    .unwrap_or_else(|e| panic!("{}", e));
    assert_eq!(
        Some(vec![
            ("Game.Players.health".to_string(), "Game.Players.health(int): int".to_string()),
            ("Game.Players.setGlow".to_string(), "Game.Players.setGlow(int, int): void".to_string()),
        ]),
        host.natives
    );

    // What a program compiled against it needs, it provides
    let host = Rc::new(host);
    let mut options = named("glow.asl");
    options.host = Some(host.clone());
    let image = compile("module Game; Players.setGlow(1, Players.health(1)); return 0;", &options);
    assert_eq!(Vec::<String>::new(), ASLX::check(&image, Some(&host)));
    assert_eq!(Some("no files"), host.why("System.IO.File.read"));
}

// --- the verifier: files well formed as bytes, wrong as programs

fn a_jump_outside_the_function_is_refused_body() {
    let bytes = edited(&compiled(), |file| {
        let ip = instructions(file).find(|i| i.operands.iter().any(|o| o.kind == ASLXOperand::BLOCK)).unwrap();
        ip.operands.iter_mut().find(|o| o.kind == ASLXOperand::BLOCK).unwrap().index = 9999;
    });
    let said = problems(&bytes, None);
    assert!(said.iter().any(|p| p.contains("block 9999 does not exist")), "{:?}", said);
}

fn a_register_past_the_functions_is_refused_body() {
    let bytes = edited(&compiled(), |file| {
        let ip = instructions(file).find(|i| i.operands.iter().any(|o| o.kind == ASLXOperand::REGISTER)).unwrap();
        ip.operands.iter_mut().find(|o| o.kind == ASLXOperand::REGISTER).unwrap().index = 100000;
    });
    refused(bytes);
}

fn a_register_read_before_it_is_written_is_refused_body() {
    let bytes = edited(&compiled(), |file| {
        // The first instruction of a function reads what its last writes
        let reads = |i: &ASLXInstruction| i.operands.iter().any(|o| o.kind == ASLXOperand::REGISTER);
        let function = file.functions.iter_mut().find(|f| f.blocks.len() > 1 && f.blocks[0].iter().any(reads)).unwrap();
        let last = function
            .blocks
            .iter()
            .flatten()
            .filter(|i| i.flags & ASLXInstruction::HAS_RESULT != 0 && i.flags & ASLXInstruction::RESULT_IS_SLOT == 0)
            .last()
            .unwrap()
            .result;
        let reader = function.blocks[0].iter_mut().find(|i| reads(i)).unwrap();
        reader.operands.iter_mut().find(|o| o.kind == ASLXOperand::REGISTER).unwrap().index = last;
    });
    let said = problems(&bytes, None);
    assert!(said.iter().any(|p| p.contains("before it is defined") || p.contains("defined twice")), "{:?}", said);
}

fn a_symbol_past_the_tables_is_refused_body() {
    let bytes = edited(&compiled(), |file| {
        let past = file.symbol_count() as i32 + 5;
        instructions(file).find(|i| i.symbol >= 0).unwrap().symbol = past;
    });
    refused(bytes);
}

fn a_slot_outside_the_frame_is_refused_body() {
    let bytes = edited(&compiled(), |file| {
        let ip = instructions(file).find(|i| i.operands.iter().any(|o| o.kind == ASLXOperand::SLOT)).unwrap();
        ip.operands.iter_mut().find(|o| o.kind == ASLXOperand::SLOT).unwrap().index = 1 << 20;
    });
    refused(bytes);
}

fn a_number_read_as_a_reference_is_refused_body() {
    // The kind of file the fuzz found crashing the runtime: a field read from a number
    let bytes = edited(&compiled(), |file| {
        let load = instructions(file).find(|i| i.op == Op::FieldLoad as u8 && i.operands.len() == 1).unwrap();
        load.operands[0] = ASLXOperand { kind: ASLXOperand::INTEGER, constant: 0x7fff_0000, ..Default::default() };
    });
    let said = problems(&bytes, None);
    assert!(said.iter().any(|p| p.contains("which it is never given") || p.contains("before it is defined")), "{:?}", said);
}

fn an_arithmetic_result_typed_as_a_reference_is_refused_body() {
    let bytes = edited(&compiled(), |file| {
        let add = instructions(file).find(|i| i.op == Op::Add as u8).unwrap();
        add.r#type = ASLXBytecodeType { kind: 7, aggregate: -1 };
    });
    let said = problems(&bytes, None);
    assert!(said.iter().any(|p| p.contains("which it never does")), "{:?}", said);
}

fn a_number_stored_into_a_reference_local_is_refused_body() {
    let bytes = edited(&compiled(), |file| {
        for function in &mut file.functions {
            let locals: Vec<i32> = function
                .blocks
                .iter()
                .flatten()
                .filter(|i| i.op == Op::Alloca as u8 && i.r#type.kind == 7)
                .map(|i| i.result)
                .collect();
            let store = function.blocks.iter_mut().flatten().find(|i| {
                i.op == Op::Store as u8 && i.operands[1].kind == ASLXOperand::REGISTER && locals.contains(&i.operands[1].index)
            });
            if let Some(store) = store {
                store.operands[0] = ASLXOperand { kind: ASLXOperand::INTEGER, constant: 0x7fff_0000, ..Default::default() };
                return;
            }
        }

        panic!("no reference local is stored to");
    });
    let said = problems(&bytes, None);
    assert!(said.iter().any(|p| p.contains("is kept") || p.contains("never given")), "{:?}", said);
}

fn reading_through_a_parameter_not_taken_by_address_is_refused_body() {
    let source = "function bump(ref n: int, m: int): void { n = n + m; }\nlet x = 1;\nbump(ref x, 2);\nreturn x;";
    let good = compile(source, &named("bump.asl"));
    let script = load(&good, None).unwrap_or_else(|e| panic!("{}", e));
    assert_eq!("3", run(&script));
    script.dispose();

    // bump reads through m, a number it was given, instead of n
    let bytes = edited(&good, |file| {
        let bump = file.functions.iter_mut().find(|f| f.name.ends_with("bump")).unwrap();
        for ip in bump.blocks.iter_mut().flatten() {
            if ip.op == Op::Load as u8 || ip.op == Op::Store as u8 {
                for operand in &mut ip.operands {
                    if operand.kind == ASLXOperand::PARAMETER && operand.index == 0 {
                        operand.index = 1;
                    }
                }
            }
        }
    });
    let said = problems(&bytes, None);
    assert!(said.iter().any(|p| p.contains("does not take by address")), "{:?}", said);
}

fn a_call_with_the_wrong_number_of_values_is_refused_body() {
    let bytes = edited(&compiled(), |file| {
        let call = instructions(file).find(|i| i.op == Op::Call as u8 && i.operands.len() > 1).unwrap();
        call.operands.pop();
    });
    refused(bytes);
}

fn a_block_without_an_end_is_refused_body() {
    let bytes = edited(&compiled(), |file| {
        let function = file.functions.iter_mut().find(|f| f.blocks[0].len() > 1).unwrap();
        function.blocks[0].pop();
    });
    refused(bytes);
}

fn an_unknown_opcode_is_refused_body() {
    let bytes = edited(&compiled(), |file| file.functions[0].blocks[0][0].op = 250);
    refused(bytes);
}

fn a_type_that_contains_itself_is_refused_body() {
    let bytes = edited(&compiled(), |file| {
        let first = file.definitions.iter().position(|d| d.kind == ASLXDefinition::TYPE_KIND && d.container >= 0).unwrap();
        let me = (file.imports.len() + first) as i32;
        file.definitions[first].container = me;
    });
    refused(bytes);
}

fn a_budget_that_does_not_match_is_refused_body() {
    let bytes = edited(&compiled(), |file| file.budget.instructions += 1);
    refused(bytes);
}

// --- damaged bytes

fn every_flipped_byte_is_refused_body() {
    let bytes = compiled();
    let mut random = Random(1234);
    for n in 0..300 {
        let mut damaged = bytes.clone();
        let at = if n < 80 { n } else { random.next(damaged.len()) };
        damaged[at] ^= 1 << random.next(8);
        refused(damaged);
    }
}

fn checks_mutated_bytecode_without_execution_row(seed: u64, strip: bool) {
    let bytes = compile(RICH, &rich_options(strip));
    let mut random = Random(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let clock = Instant::now();
    let rounds: usize = std::env::var("ASLX_FUZZ_ROUNDS").ok().and_then(|r| r.parse().ok()).unwrap_or(1500);
    let mut refused = 0;
    for _ in 0..rounds {
        let mut damaged = bytes.clone();
        let flips = 1 + random.next(3);
        for _ in 0..flips {
            let at = 80 + random.next(damaged.len() - 80);
            damaged[at] = if random.next(4) == 0 { random.next(256) as u8 } else { damaged[at] ^ (1 << random.next(8)) };
        }

        // A changed constant may still be valid. Check through linking without running initializers.
        if !ASLX::check(&rehashed(damaged), None).is_empty() {
            refused += 1;
        }
    }

    assert!(refused > rounds * 2 / 3, "only {} of {} damaged files were refused", refused, rounds);
    assert!(clock.elapsed() < Duration::from_secs((rounds / 5).max(1) as u64), "{} damaged files took {:?}", rounds, clock.elapsed());
}

#[test]
fn checks_mutated_bytecode_without_execution() {
    let cases = vec![("4321 stripped".to_string(), (4321u64, true)), ("77".to_string(), (77, false)), ("2024".to_string(), (2024, false))];
    run_table(&format!("{ASLX_TESTS}ChecksMutatedBytecodeWithoutExecution"), cases, |_, &(seed, strip)| {
        checks_mutated_bytecode_without_execution_row(seed, strip);
        Ok(())
    });
}

fn every_truncation_is_refused_body() {
    let bytes = compile(RICH, &rich_options(true));
    let mut length = 0;
    while length < bytes.len() {
        refused(bytes[..length].to_vec());
        if length >= 80 {
            refused(rehashed(bytes[..length].to_vec()));
        }

        length += if length < 200 { 1 } else { 7 };
    }
}

fn oversized_counts_are_refused_without_allocating_body() {
    let bytes = compile(RICH, &rich_options(true));
    let file = ASLXCodec::read(&bytes, true).unwrap();

    // Each section's first number (a count in every section) made huge, the file rehashed
    for section in 0..9 {
        let directory = 80 + section * 12;
        let offset = i32::from_le_bytes(bytes[directory + 4..directory + 8].try_into().unwrap()) as usize;
        for huge in [&[0xffu8, 0xff, 0xff, 0xff, 0x07][..], &[0xff, 0xff, 0xff, 0x7f][..]] {
            let mut damaged = bytes.clone();
            damaged[offset..offset + huge.len()].copy_from_slice(huge);
            refused(rehashed(damaged));
        }
    }

    assert!(!file.functions.is_empty());
}

fn a_file_that_is_not_one_is_refused_body() {
    refused(Vec::new());
    refused(b"ASLX".to_vec());
    refused(vec![0u8; 4096]);
    let mut future = compiled();
    future[8] = 99;
    let error: ASLXException = match load(&rehashed(future), None) {
        Err(ASLScriptError::Image(refused)) => refused,
        _ => panic!("a future version loaded"),
    };
    assert!(error.message().contains("format version 99"), "{}", error.message());
}

fn a_logical_shift_accepts_a_numeric_parameter_but_refuses_a_reference_count_body() {
    let source = "function shifted(value: int, count: int, reference: string): int { return value >>> count; }";
    let good = compile(source, &ASLOptions::new());
    let script = load(&good, None).unwrap_or_else(|e| panic!("it does not load: {}", e));
    let arguments: Vec<Option<asl::runtime::foreign::HostObject>> =
        vec![Some(Rc::new(-1i32)), Some(Rc::new(1i32)), Some(Rc::new("not a shift count".to_string()))];
    let got = script.call("shifted", &arguments).unwrap_or_else(|e| panic!("it threw: {}", e.message()));
    let any: &dyn std::any::Any = &*got.expect("a value");
    assert_eq!(any.downcast_ref::<i32>().copied().or_else(|| any.downcast_ref::<i64>().map(|n| *n as i32)), Some(i32::MAX));
    script.dispose();

    let bytes = edited(&good, |file| {
        let function = file.functions.iter_mut().find(|f| f.name.ends_with("shifted")).expect("shifted is compiled");
        let shifts: Vec<&mut ASLXInstruction> = function.blocks.iter_mut().flatten().filter(|i| i.op == Op::Ushr as u8).collect();
        assert_eq!(shifts.len(), 1);
        for shift in shifts {
            shift.operands[1] = ASLXOperand { kind: ASLXOperand::PARAMETER, index: 2, ..Default::default() };
        }
    });
    let said = problems(&bytes, None);
    assert!(said.iter().any(|p| p.contains("reference parameter") && p.contains("which it is never given")), "{:?}", said);
}

// ---- the C# `ASLXCompactMetadataTests`: the runtime catalog kept packed, its records decoded on demand -------------

use asl::image::compact_metadata::ASLXCompactMetadata;
use asl::image::library_metadata::LibraryMetadata;
use asl::image::runtime_catalog::ASLXRuntimeCatalog;
use asl::scripting::standard_library::StandardLibrary;
use asl::semantics::compilation::Compilation;
use asl::semantics::symbol::{AggregateKind, ModuleSymbol, Symbol, TypeSymbol};

fn catalog_bytes() -> Vec<u8> {
    LibraryMetadata::read_catalog(&StandardLibrary::runtime_folder()).expect("the runtime catalog reads")
}

fn reencode(compact: &ASLXCompactMetadata) -> Vec<u8> {
    let mut reconstructed: ASLXFile = (**compact.file()).clone();
    reconstructed.definitions = (0..compact.definition_count()).map(|i| compact.definition(i)).collect();
    reconstructed.types = (0..compact.type_count()).map(|i| compact.r#type(i)).collect();
    ASLXCodec::write(&mut reconstructed)
}

fn every_deferred_record_matches_the_complete_verified_reader_body() {
    let bytes = catalog_bytes();
    let mut complete = ASLX::read_verified(&bytes).expect("the catalog verifies");
    let compact = ASLXCompactMetadata::read_verified(&bytes).expect("the catalog verifies");
    assert_eq!(complete.definitions.len(), compact.definition_count());
    assert_eq!(complete.types.len(), compact.type_count());
    assert!(compact.file().definitions.is_empty());
    assert!(compact.file().types.is_empty());

    for (i, d) in complete.definitions.iter().enumerate() {
        let arity = if d.kind == ASLXDefinition::TYPE_KIND { d.own_arity } else { 0 };
        assert_eq!((d.kind, d.name.as_str(), d.container, arity, d.file), compact.definition_header(i), "definition {}", i);
    }

    // Writing every deferred record again compares every field written: method defaults, nested owners,
    // constraints, generated types, every kind of type reference
    assert!(ASLXCodec::write(&mut complete) == reencode(&compact));
}

fn caller_mutation_cannot_change_a_record_after_verification_body() {
    let mut bytes = catalog_bytes();
    let expected = ASLXCodec::write(&mut ASLX::read_verified(&bytes).unwrap());
    let compact = ASLXCompactMetadata::read_verified(&bytes).unwrap();
    bytes.fill(0xFF);
    assert!(expected == reencode(&compact));
}

fn invalid_unrequested_records_are_rejected_during_verification(corrupt_type_reference: bool) {
    let mut file = ASLX::read_verified(&catalog_bytes()).unwrap();
    if corrupt_type_reference {
        let symbols = file.symbol_count() as i32;
        let r#type = file.types.iter_mut().rev().find(|t| t.tag == ASLXTypeRef::AGGREGATE).unwrap();
        r#type.symbol = symbols;
    } else {
        let types = file.types.len() as i32;
        let method = file.definitions.iter_mut().rev().find(|d| d.kind == ASLXDefinition::METHOD_KIND).unwrap();
        method.return_type = types;
    }

    // The writer gives it a sound content hash: what refuses it is the verifier, before anything is asked of it
    let corrupted = ASLXCodec::write(&mut file);
    assert!(ASLXCompactMetadata::read_verified(&corrupted).is_err());
}

#[test]
fn invalid_unrequested_records_are_rejected_during_verification_rows() {
    let cases = vec![("definition".to_string(), false), ("type reference".to_string(), true)];
    run_table("ASL.Tests.Unit.ASLXCompactMetadataTests.InvalidUnrequestedRecordsAreRejectedDuringVerification", cases, |_, &corrupt| {
        invalid_unrequested_records_are_rejected_during_verification(corrupt);
        Ok(())
    });
}

// ---- the C# `ASLXTextDecodingTests` -------------------------------------------------------------------------------

fn all_ascii_bytes_including_null_are_preserved_body() {
    let bytes: Vec<u8> = (0..128u8).collect();
    let expected: String = bytes.iter().map(|&b| b as char).collect();
    assert_eq!(WTF8::decode(&bytes), Some(expected));
    assert_eq!(WTF8::decode(&[]), Some(String::new()));
}

const DECODING: &str = "ASL.Tests.Unit.ASLXTextDecodingTests.";

#[test]
fn non_ascii_keeps_its_wtf8_semantics() {
    let cases = ["names/caf\u{e9}/\u{6c34}", "ascii\u{1F600}tail"].iter().map(|t| (t.to_string(), t.to_string())).collect();
    run_table(&format!("{DECODING}NonAsciiKeepsItsWtf8Semantics"), cases, |_, text| {
        let back = WTF8::decode(&WTF8::encode(text));
        if back.as_deref() == Some(text.as_str()) {
            Ok(())
        } else {
            Err(format!("{back:?}"))
        }
    });
}

// A lone surrogate round-trips (a Rust string holds one as its stand-in, `Literals::lone_surrogate`), its WTF-8 the
// surrogate's own three bytes
#[test]
fn unpaired_surrogates_are_not_replaced() {
    let cases = vec![("0xd800".to_string(), (0xD800u16, [0xEDu8, 0xA0, 0x80])), ("0xdc00".to_string(), (0xDC00, [0xED, 0xB0, 0x80]))];
    run_table(&format!("{DECODING}UnpairedSurrogatesAreNotReplaced"), cases, |_, (unit, bytes)| {
        let text = format!("prefix{}suffix", asl::semantics::literals::Literals::lone_surrogate(*unit));
        let encoded = WTF8::encode(&text);
        if !encoded.windows(3).any(|w| w == bytes) {
            return Err(format!("its WTF-8 is {encoded:?}"));
        }
        let back = WTF8::decode(&encoded);
        if back.as_deref() == Some(text.as_str()) {
            Ok(())
        } else {
            Err(format!("{back:?}"))
        }
    });
}

#[test]
fn an_ascii_prefix_does_not_hide_invalid_trailing_encoding() {
    let rows: Vec<Vec<u8>> = vec![vec![0x61, 0x80], vec![0x61, 0xc0, 0x80], vec![0x61, 0xe2, 0x82], vec![0xed, 0xa0, 0x80, 0xed, 0xb0, 0x80]];
    let cases = rows.into_iter().map(|r| (format!("{r:x?}"), r)).collect();
    run_table(&format!("{DECODING}AnAsciiPrefixDoesNotHideInvalidTrailingEncoding"), cases, |_, bytes| match WTF8::decode(bytes) {
        None => Ok(()),
        Some(text) => Err(format!("read as {text:?}")),
    });
}

// ---- the C# `RuntimeCatalogTests`: library types made from the catalog only as they are looked up ---------------

fn new_catalog() -> ASLXRuntimeCatalog {
    ASLXRuntimeCatalog::new(ASLXCompactMetadata::read_verified(&catalog_bytes()).unwrap()).expect("the catalog loads")
}

fn module_types(library: &Compilation, name: &str) -> Vec<TypeSymbol> {
    library.module_named(name).map(|m| m.types()).unwrap_or_default()
}

fn expo_types(library: &Compilation) -> usize {
    let names: Vec<String> = library.modules().keys().filter(|k| k.starts_with("Expo")).cloned().collect();
    names.iter().map(|n| module_types(library, n).len()).sum()
}

fn numeric_lookups_leave_unrelated_libraries_unmaterialized_body() {
    let sources = StandardLibrary::are_sources_loaded();
    let compiler = StandardLibrary::is_compiler_loaded();
    let catalog = new_catalog();
    let library = catalog.compilation();
    assert!(catalog.materialized_definition_count() < catalog.definition_count());
    assert!(module_types(&library, "React.Native").is_empty());
    assert_eq!(expo_types(&library), 0);

    let math = library.find_type("System.Math", -1).expect("System.Math");
    assert!(!math.members_ref().is_empty());
    let count = catalog.materialized_definition_count();
    assert!(library.find_type("System.Math", -1) == Some(math.clone()));
    assert_eq!(count, catalog.materialized_definition_count());
    assert!(count < catalog.definition_count());
    assert!(module_types(&library, "React.Native").is_empty());
    assert_eq!(expo_types(&library), 0);
    assert_eq!(sources, StandardLibrary::are_sources_loaded());
    assert_eq!(compiler, StandardLibrary::is_compiler_loaded());
    assert!(library.files().is_empty());
    assert!(library.bodies().is_empty());
    assert!(library.static_initializers().is_empty());
}

fn later_expansion_keeps_existing_symbols_and_trusted_file_identities_body() {
    let catalog = new_catalog();
    let library = catalog.compilation();
    let math = library.find_type("System.Math", -1).unwrap();
    let math_members: Vec<Symbol> = math.members_ref().clone();
    let math_file = math.file().unwrap();
    let before = catalog.materialized_definition_count();

    let animated = library.find_type("React.Native.Animated", -1).unwrap();
    let values: Vec<TypeSymbol> =
        animated.members_ref().iter().filter_map(|m| if let Symbol::Type(t) = m { Some(t.clone()) } else { None }).filter(|t| t.name() == "Value").collect();
    assert_eq!(values.len(), 1);
    let value = &values[0];
    assert!(value.container() == Some(Symbol::Type(animated.clone())));
    assert!(library.find_type("React.Native.AnimatedValue", -1) == value.base_symbol());
    assert!(catalog.materialized_definition_count() > before);
    assert!(library.find_type("System.Math", -1) == Some(math.clone()));
    assert!(Rc::ptr_eq(&math_file, &math.file().unwrap()));
    assert!(math_members == *math.members_ref());
    assert!(catalog.owns(&math_file));
    assert!(catalog.owns(&value.file().unwrap()));
    assert!(!catalog.owns(&Rc::new(SourceFile::new(math_file.name().to_string(), ""))));

    let list = library.find_type("System.Collections.List", 1).unwrap();
    let interfaces: Vec<_> = list.interfaces().iter().filter_map(|t| t.as_aggregate()).filter(|a| a.definition().name() == "IList").collect();
    assert_eq!(interfaces.len(), 1);
    let list_interface = &interfaces[0];
    assert!(library.find_type("System.Collections.IList", 1) == Some(list_interface.definition()));
    assert!(!list_interface.definition().members_ref().is_empty());
    let argument = list_interface.type_arguments()[0].as_type_parameter().expect("a type parameter");
    assert!(list.type_parameters()[0] == argument.symbol());
    let complete = catalog.materialized_definition_count();
    assert!(library.find_type("System.Collections.List", 1) == Some(list.clone()));
    assert!(library.find_type("React.Native.Animated", -1) == Some(animated.clone()));
    assert_eq!(complete, catalog.materialized_definition_count());
}

fn type_arity_lookup_does_not_accept_an_already_loaded_wrong_arity(first: i32, second: i32) {
    let catalog = new_catalog();
    let library = catalog.compilation();
    let a = library.find_type("System.Action", first).unwrap();
    let b = library.find_type("System.Action", second).unwrap();
    assert_eq!(first, a.own_arity());
    assert_eq!(second, b.own_arity());
    assert!(a != b);
    assert!(library.find_type("System.Action", -1) == Some(if first == 0 { a.clone() } else { b.clone() }));
    assert!(library.find_type("System.Action", first) == Some(a));
    assert!(library.find_type("System.Action", second) == Some(b));
}

#[test]
fn type_arity_lookup_does_not_accept_an_already_loaded_wrong_arity_rows() {
    let cases = vec![("0, 1".to_string(), (0, 1)), ("1, 0".to_string(), (1, 0))];
    run_table("ASL.Tests.Unit.RuntimeCatalogTests.TypeArityLookupDoesNotAcceptAnAlreadyLoadedWrongArity", cases, |_, &(first, second)| {
        type_arity_lookup_does_not_accept_an_already_loaded_wrong_arity(first, second);
        Ok(())
    });
}

fn omitted_arity_still_finds_the_unmaterialized_non_generic_overload_body() {
    let catalog = new_catalog();
    let generic = catalog.compilation().find_type("System.Action", 1).unwrap();
    let plain = catalog.compilation().find_type("System.Action", -1).unwrap();
    assert_eq!(1, generic.own_arity());
    assert_eq!(0, plain.own_arity());
    assert!(generic != plain);
}

fn an_image_module_overlay_finds_later_library_types_and_keeps_its_own_exact_arity_body() {
    let catalog = new_catalog();
    let image = Compilation::with_library(catalog.compilation());
    let module = ModuleSymbol::new("System");
    let own = TypeSymbol::new("Action", AggregateKind::Class);
    Symbol::Type(own.clone()).set_container(Some(Symbol::Module(module.clone())));
    assert!(module.declare(&own));
    image.adopt_image(vec![module], Vec::new(), vec![own.clone()]);

    assert!(image.find_type("System.Action", 0) == Some(own.clone()));
    let generic = image.find_type("System.Action", 1).unwrap();
    assert_eq!(1, generic.own_arity());
    assert!(catalog.compilation().find_type("System.Action", 1) == Some(generic));
    assert!(image.find_type("System.Action", -1) == Some(own));
    let math = image.find_type("System.Math", -1).unwrap();
    assert!(catalog.compilation().find_type("System.Math", -1) == Some(math.clone()));
    assert!(image.find_type("Math", -1) == Some(math));
}

fn nested_compilation_wrappers_keep_the_catalog_lookup_and_its_arity_rules_body() {
    let catalog = new_catalog();
    let wrapper = Compilation::with_library(Compilation::with_library(catalog.compilation()));
    let generic = wrapper.find_type("System.Action", 1).unwrap();
    let plain = wrapper.find_type("System.Action", -1).unwrap();
    assert_eq!(1, generic.own_arity());
    assert_eq!(0, plain.own_arity());
    assert!(catalog.compilation().find_type("System.Action", 1) == Some(generic));
    assert!(catalog.compilation().find_type("System.Action", 0) == Some(plain));
    assert!(wrapper.find_type("React.Native.Animated", -1) == catalog.compilation().find_type("React.Native.Animated", -1));
}

// The C# looks the types up from four threads at once; a Rust catalog is its thread's own, so the same lookups are
// interleaved in every order instead: each type is made once, whole
fn interleaved_lookups_publish_one_complete_symbol_for_each_type_body() {
    let catalog = new_catalog();
    let names = ["System.Math", "System.Arrays", "React.Native.Animated", "System.Collections.List"];
    let mut results: Vec<Vec<TypeSymbol>> = Vec::new();
    for reader in 0..4 {
        let mut found: Vec<Option<TypeSymbol>> = vec![None; names.len()];
        for offset in 0..names.len() {
            let index = (reader + offset) % names.len();
            let r#type = catalog.compilation().find_type(names[index], -1).unwrap();
            assert!(!r#type.members_ref().is_empty());
            assert!(catalog.owns(&r#type.file().unwrap()));
            found[index] = Some(r#type);
        }

        results.push(found.into_iter().map(Option::unwrap).collect());
    }

    for i in 0..names.len() {
        for result in &results {
            assert!(result[i] == results[0][i]);
        }
    }
}

// ---- the format checked against the C# runtime's --------------------------------------------------------------

// The C# runtime's standard-library catalog, in the adjacent csharp directory
fn csharp_catalog() -> std::path::PathBuf {
    support::cs::csharp_dir().join("Library/Runtime/standard-library.aslx")
}

// The Rust generator writes the C# catalog's bytes for the same library: every byte but the header's source hash
// (each implementation's own inputs) and so its content hash. Given the C# file's source hash, all of them
#[test]
fn the_generated_catalog_is_the_csharp_catalogs_bytes() {
    let Ok(csharp) = std::fs::read(csharp_catalog()) else { return };
    // Only the same library compiles to the same catalog: a C# library changed and not yet copied here is not compared
    let fingerprint = std::fs::read_to_string(csharp_catalog().with_extension("fingerprint")).unwrap();
    if fingerprint.trim() != ASLX::library_fingerprint() {
        eprintln!("the C# library is not this one: its catalog is not compared");
        return;
    }

    let mut source_hash = [0u8; 32];
    source_hash.copy_from_slice(&csharp[16..48]);
    let made = LibraryMetadata::catalog(&StandardLibrary::folder(), source_hash).expect("the library compiles to a catalog");
    let differ = made.bytes.iter().zip(&csharp).position(|(a, b)| a != b);
    assert!(made.bytes.len() == csharp.len() && differ.is_none(), "{} bytes against {}, first difference at {:?}", made.bytes.len(), csharp.len(), differ);
    assert_eq!(fingerprint.trim(), made.library_fingerprint);
}

// The C# runtime's catalog loads here, and its types are what the Rust catalog makes of its own
#[test]
fn the_csharp_catalog_loads() {
    let Ok(csharp) = std::fs::read(csharp_catalog()) else { return };
    let catalog = ASLXRuntimeCatalog::new(ASLXCompactMetadata::read_verified(&csharp).expect("the C# catalog verifies")).expect("it loads");
    let ours = new_catalog();
    for name in ["System.Math", "System.Collections.List", "React.Native.Animated"] {
        let theirs = catalog.compilation().find_type(name, -1).unwrap();
        let mine = ours.compilation().find_type(name, -1).unwrap();
        let signatures = |t: &TypeSymbol| -> Vec<String> { t.members_ref().iter().filter_map(|m| m.as_method()).map(|m| m.signature()).collect() };
        assert_eq!(signatures(&theirs), signatures(&mine), "{}", name);
    }
}

// ---- each fact as the C# method it is, counted for it ------------------------------------------------------------

#[test]
fn a_compiled_file_runs_as_the_source_does() {
    fact("ASL.Tests.Unit.ASLXTests.ACompiledFileRunsAsTheSourceDoes", || {
        a_compiled_file_runs_as_the_source_does_body();
        Ok(())
    });
}

#[test]
fn the_header_says_what_the_file_is() {
    fact("ASL.Tests.Unit.ASLXTests.TheHeaderSaysWhatTheFileIs", || {
        the_header_says_what_the_file_is_body();
        Ok(())
    });
}

#[test]
fn reading_and_writing_again_gives_the_same_bytes() {
    fact("ASL.Tests.Unit.ASLXTests.ReadingAndWritingAgainGivesTheSameBytes", || {
        reading_and_writing_again_gives_the_same_bytes_body();
        Ok(())
    });
}

#[test]
fn the_same_source_compiles_to_the_same_bytes() {
    fact("ASL.Tests.Unit.ASLXTests.TheSameSourceCompilesToTheSameBytes", || {
        the_same_source_compiles_to_the_same_bytes_body();
        Ok(())
    });
}

#[test]
fn stripping_drops_the_debug_information_and_still_runs() {
    fact("ASL.Tests.Unit.ASLXTests.StrippingDropsTheDebugInformationAndStillRuns", || {
        stripping_drops_the_debug_information_and_still_runs_body();
        Ok(())
    });
}

#[test]
fn the_cache_gives_back_the_file_for_the_same_source_set() {
    fact("ASL.Tests.Unit.ASLXTests.TheCacheGivesBackTheFileForTheSameSourceSet", || {
        the_cache_gives_back_the_file_for_the_same_source_set_body();
        Ok(())
    });
}

#[test]
fn a_native_the_host_does_not_provide_is_named_with_its_signature() {
    fact("ASL.Tests.Unit.ASLXTests.ANativeTheHostDoesNotProvideIsNamedWithItsSignature", || {
        a_native_the_host_does_not_provide_is_named_with_its_signature_body();
        Ok(())
    });
}

#[test]
fn what_the_host_refuses_is_not_loaded() {
    fact("ASL.Tests.Unit.ASLXTests.WhatTheHostRefusesIsNotLoaded", || {
        what_the_host_refuses_is_not_loaded_body();
        Ok(())
    });
}

#[test]
fn an_import_this_runtime_does_not_have_is_named() {
    fact("ASL.Tests.Unit.ASLXTests.AnImportThisRuntimeDoesNotHaveIsNamed", || {
        an_import_this_runtime_does_not_have_is_named_body();
        Ok(())
    });
}

#[test]
fn an_import_whose_signature_changed_is_named() {
    fact("ASL.Tests.Unit.ASLXTests.AnImportWhoseSignatureChangedIsNamed", || {
        an_import_whose_signature_changed_is_named_body();
        Ok(())
    });
}

#[test]
fn the_host_description_round_trips_through_json() {
    fact("ASL.Tests.Unit.ASLXTests.TheHostDescriptionRoundTripsThroughJSON", || {
        the_host_description_round_trips_through_json_body();
        Ok(())
    });
}

#[test]
fn a_host_described_from_its_declarations_provides_their_externs() {
    fact("ASL.Tests.Unit.ASLXTests.AHostDescribedFromItsDeclarationsProvidesTheirExterns", || {
        a_host_described_from_its_declarations_provides_their_externs_body();
        Ok(())
    });
}

#[test]
fn a_jump_outside_the_function_is_refused() {
    fact("ASL.Tests.Unit.ASLXTests.AJumpOutsideTheFunctionIsRefused", || {
        a_jump_outside_the_function_is_refused_body();
        Ok(())
    });
}

#[test]
fn a_register_past_the_functions_is_refused() {
    fact("ASL.Tests.Unit.ASLXTests.ARegisterPastTheFunctionsIsRefused", || {
        a_register_past_the_functions_is_refused_body();
        Ok(())
    });
}

#[test]
fn a_register_read_before_it_is_written_is_refused() {
    fact("ASL.Tests.Unit.ASLXTests.ARegisterReadBeforeItIsWrittenIsRefused", || {
        a_register_read_before_it_is_written_is_refused_body();
        Ok(())
    });
}

#[test]
fn a_symbol_past_the_tables_is_refused() {
    fact("ASL.Tests.Unit.ASLXTests.ASymbolPastTheTablesIsRefused", || {
        a_symbol_past_the_tables_is_refused_body();
        Ok(())
    });
}

#[test]
fn a_slot_outside_the_frame_is_refused() {
    fact("ASL.Tests.Unit.ASLXTests.ASlotOutsideTheFrameIsRefused", || {
        a_slot_outside_the_frame_is_refused_body();
        Ok(())
    });
}

#[test]
fn a_number_read_as_a_reference_is_refused() {
    fact("ASL.Tests.Unit.ASLXTests.ANumberReadAsAReferenceIsRefused", || {
        a_number_read_as_a_reference_is_refused_body();
        Ok(())
    });
}

#[test]
fn an_arithmetic_result_typed_as_a_reference_is_refused() {
    fact("ASL.Tests.Unit.ASLXTests.AnArithmeticResultTypedAsAReferenceIsRefused", || {
        an_arithmetic_result_typed_as_a_reference_is_refused_body();
        Ok(())
    });
}

#[test]
fn a_number_stored_into_a_reference_local_is_refused() {
    fact("ASL.Tests.Unit.ASLXTests.ANumberStoredIntoAReferenceLocalIsRefused", || {
        a_number_stored_into_a_reference_local_is_refused_body();
        Ok(())
    });
}

#[test]
fn reading_through_a_parameter_not_taken_by_address_is_refused() {
    fact("ASL.Tests.Unit.ASLXTests.ReadingThroughAParameterNotTakenByAddressIsRefused", || {
        reading_through_a_parameter_not_taken_by_address_is_refused_body();
        Ok(())
    });
}

#[test]
fn a_call_must_use_the_callees_result_class() {
    fact("ASL.Tests.Unit.ASLXTests.ACallMustUseTheCalleesResultClass", || {
        let bytes = edited(&compiled(), |file| {
            let methods: std::collections::HashSet<_> = file.functions.iter().map(|f| f.symbol).collect();
            let call = instructions(file).find(|i| {
                i.op == Op::Call as u8 && methods.contains(&i.symbol) && i.flags & ASLXInstruction::HAS_RESULT != 0
            }).unwrap();
            call.r#type = ASLXBytecodeType { kind: if call.r#type.kind == 7 { 3 } else { 7 }, aggregate: -1 };
        });
        assert!(ASLX::check(&bytes, None).iter().any(|p| p.contains("wrong result class")));
        Ok(())
    });
}

#[test]
fn a_method_cannot_have_two_bodies() {
    fact("ASL.Tests.Unit.ASLXTests.AMethodCannotHaveTwoBodies", || {
        let bytes = edited(&compiled(), |file| {
            let mut methods = file.functions.iter_mut().filter(|f| f.symbol >= 0);
            let first = methods.next().unwrap().symbol;
            methods.next().unwrap().symbol = first;
        });
        assert!(ASLX::check(&bytes, None).iter().any(|p| p.contains("more than one body")));
        Ok(())
    });
}

#[test]
fn register_tracking_has_a_bounded_working_set() {
    fact("ASL.Tests.Unit.ASLXTests.RegisterTrackingHasABoundedWorkingSet", || {
        // At 65,536 registers a block needs 8 KiB. The next block would exceed 64 MiB.
        let bytes = edited(&compiled(), |file| {
            let function = &mut file.functions[0];
            function.register_count = ASLXFormat::MOST_REGISTERS;
            let block = vec![ASLXInstruction { op: Op::Ret as u8, ..Default::default() }];
            function.blocks = vec![block; 8193];
        });
        assert!(ASLX::check(&bytes, None).iter().any(|p| p.contains("verification budget")));
        Ok(())
    });
}

#[test]
fn slot_reservations_are_bounded_before_addition() {
    fact("ASL.Tests.Unit.ASLXTests.SlotReservationsAreBoundedBeforeAddition", || {
        let bytes = edited(&compiled(), |file| {
            let mut allocation = file.functions.iter().flat_map(|f| &f.blocks[0]).find(|i| i.op == Op::Alloca as u8).unwrap().clone();
            allocation.flags |= ASLXInstruction::HAS_EXTRAS;
            allocation.extras |= ASLXInstruction::EXTRA_INTEGER;
            allocation.integer = i64::MAX;
            file.functions[0].blocks[0] = vec![allocation.clone(), allocation, ASLXInstruction { op: Op::Ret as u8, ..Default::default() }];
        });
        assert!(ASLX::check(&bytes, None).iter().any(|p| p.contains("too many slots")));
        Ok(())
    });
}

#[test]
fn a_call_with_the_wrong_number_of_values_is_refused() {
    fact("ASL.Tests.Unit.ASLXTests.ACallWithTheWrongNumberOfValuesIsRefused", || {
        a_call_with_the_wrong_number_of_values_is_refused_body();
        Ok(())
    });
}

#[test]
fn a_block_without_an_end_is_refused() {
    fact("ASL.Tests.Unit.ASLXTests.ABlockWithoutAnEndIsRefused", || {
        a_block_without_an_end_is_refused_body();
        Ok(())
    });
}

#[test]
fn an_unknown_opcode_is_refused() {
    fact("ASL.Tests.Unit.ASLXTests.AnUnknownOpcodeIsRefused", || {
        an_unknown_opcode_is_refused_body();
        Ok(())
    });
}

#[test]
fn a_type_that_contains_itself_is_refused() {
    fact("ASL.Tests.Unit.ASLXTests.ATypeThatContainsItselfIsRefused", || {
        a_type_that_contains_itself_is_refused_body();
        Ok(())
    });
}

#[test]
fn a_budget_that_does_not_match_is_refused() {
    fact("ASL.Tests.Unit.ASLXTests.ABudgetThatDoesNotMatchIsRefused", || {
        a_budget_that_does_not_match_is_refused_body();
        Ok(())
    });
}

#[test]
fn every_flipped_byte_is_refused() {
    fact("ASL.Tests.Unit.ASLXTests.EveryFlippedByteIsRefused", || {
        every_flipped_byte_is_refused_body();
        Ok(())
    });
}

#[test]
fn every_truncation_is_refused() {
    fact("ASL.Tests.Unit.ASLXTests.EveryTruncationIsRefused", || {
        every_truncation_is_refused_body();
        Ok(())
    });
}

#[test]
fn oversized_counts_are_refused_without_allocating() {
    fact("ASL.Tests.Unit.ASLXTests.OversizedCountsAreRefusedWithoutAllocating", || {
        oversized_counts_are_refused_without_allocating_body();
        Ok(())
    });
}

#[test]
fn a_file_that_is_not_one_is_refused() {
    fact("ASL.Tests.Unit.ASLXTests.AFileThatIsNotOneIsRefused", || {
        a_file_that_is_not_one_is_refused_body();
        Ok(())
    });
}

#[test]
fn a_logical_shift_accepts_a_numeric_parameter_but_refuses_a_reference_count() {
    fact("ASL.Tests.Unit.ASLXTests.ALogicalShiftAcceptsANumericParameterButRefusesAReferenceCount", || {
        a_logical_shift_accepts_a_numeric_parameter_but_refuses_a_reference_count_body();
        Ok(())
    });
}

#[test]
fn every_deferred_record_matches_the_complete_verified_reader() {
    fact("ASL.Tests.Unit.ASLXCompactMetadataTests.EveryDeferredRecordMatchesTheCompleteVerifiedReader", || {
        every_deferred_record_matches_the_complete_verified_reader_body();
        Ok(())
    });
}

#[test]
fn caller_mutation_cannot_change_a_record_after_verification() {
    fact("ASL.Tests.Unit.ASLXCompactMetadataTests.CallerMutationCannotChangeARecordAfterVerification", || {
        caller_mutation_cannot_change_a_record_after_verification_body();
        Ok(())
    });
}

#[test]
fn all_ascii_bytes_including_null_are_preserved() {
    fact("ASL.Tests.Unit.ASLXTextDecodingTests.AllAsciiBytesIncludingNullArePreserved", || {
        all_ascii_bytes_including_null_are_preserved_body();
        Ok(())
    });
}

#[test]
fn numeric_lookups_leave_unrelated_libraries_unmaterialized() {
    fact("ASL.Tests.Unit.RuntimeCatalogTests.NumericLookupsLeaveUnrelatedLibrariesUnmaterialized", || {
        numeric_lookups_leave_unrelated_libraries_unmaterialized_body();
        Ok(())
    });
}

#[test]
fn later_expansion_keeps_existing_symbols_and_trusted_file_identities() {
    fact("ASL.Tests.Unit.RuntimeCatalogTests.LaterExpansionKeepsExistingSymbolsAndTrustedFileIdentities", || {
        later_expansion_keeps_existing_symbols_and_trusted_file_identities_body();
        Ok(())
    });
}

#[test]
fn omitted_arity_still_finds_the_unmaterialized_non_generic_overload() {
    fact("ASL.Tests.Unit.RuntimeCatalogTests.OmittedArityStillFindsTheUnmaterializedNonGenericOverload", || {
        omitted_arity_still_finds_the_unmaterialized_non_generic_overload_body();
        Ok(())
    });
}

#[test]
fn an_image_module_overlay_finds_later_library_types_and_keeps_its_own_exact_arity() {
    fact("ASL.Tests.Unit.RuntimeCatalogTests.AnImageModuleOverlayFindsLaterLibraryTypesAndKeepsItsOwnExactArity", || {
        an_image_module_overlay_finds_later_library_types_and_keeps_its_own_exact_arity_body();
        Ok(())
    });
}

#[test]
fn nested_compilation_wrappers_keep_the_catalog_lookup_and_its_arity_rules() {
    fact("ASL.Tests.Unit.RuntimeCatalogTests.NestedCompilationWrappersKeepTheCatalogLookupAndItsArityRules", || {
        nested_compilation_wrappers_keep_the_catalog_lookup_and_its_arity_rules_body();
        Ok(())
    });
}

#[test]
fn interleaved_lookups_publish_one_complete_symbol_for_each_type() {
    fact("ASL.Tests.Unit.RuntimeCatalogTests.ConcurrentLookupsPublishOneCompleteSymbolForEachType", || {
        interleaved_lookups_publish_one_complete_symbol_for_each_type_body();
        Ok(())
    });
}

#[test]
fn a_file_linked_on_a_worker_loads_where_it_runs_once() {
    fact("ASL.Tests.Unit.ASLXTests.AFileLinkedOnAWorkerLoadsWhereItRunsOnce", || {
        a_file_linked_on_a_worker_loads_where_it_runs_once_body();
        Ok(())
    });
}
