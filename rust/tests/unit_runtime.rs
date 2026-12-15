//! The C# `Tests/Unit` cases of running scripts on Forge: `GcStressTests`, `ForgeTests`, `ForgeHostTests`,
//! `RuntimeTests`, `LifetimeTests` and `ForeignTests`, each counted under its C# method's name.
//!
//! Every case runs alone (the C# "Limits" collection runs alone too): Forge's heap, owners and forced threshold are
//! one for the process. Tables of cases, sources and the recorded answers are read from the C# tree at test time.

mod support;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use asl::bytecode::bytecode_generator::BytecodeGenerator;
use asl::bytecode::bytecode_instruction::{BytecodeModule, FunctionRef};
use asl::bytecode::layout::Layout;
use asl::diagnostics::Severity;
use asl::forge::forge_compiler::ForgeCompiler;
use asl::forge::forge_foreign::ForgeForeign;
use asl::forge::forge_function::ForgeFunction;
use asl::forge::forge_gate::ForgeGate;
use asl::forge::forge_module::ForgeModule;
use asl::forge::sweeper::Sweeper;
use asl::runtime::foreign::{Foreign, HostObject};
use asl::runtime::host_functions::HostException;
use asl::runtime::runtime_layout::RuntimeLayout;
use asl::runtime::script_context::ScriptContext;
use asl::runtime::value::Value;
use asl::scripting::asl_instance::ASLInstance;
use asl::scripting::asl_options::ASLOptions;
use asl::scripting::asl_runtime::ASLRuntime;
use asl::scripting::asl_script::ASLScript;
use asl::semantics::compilation::Compilation;
use asl::source::SourceFile;
use support::cs::{tests_dir, CsFile};
use support::show;

// ---- What the cases share

const UNIT: &str = "ASL.Tests.Unit.";

// A C# `[Fact]` (`Class.Method`): run alone, on a big-stack thread, counted for the C# method
fn fact<F: FnOnce() + Send + 'static>(method: &str, body: F) {
    support::fact(&format!("{UNIT}{method}"), move || {
        body();
        Ok(())
    });
}

// A C# `[Theory]`: one case a row, named by `name`
fn theory<C: Send + 'static>(method: &str, rows: Vec<(String, C)>, body: impl Fn(&str, &C) + Send + 'static) {
    support::run_table(&format!("{UNIT}{method}"), rows, move |name, row| {
        body(name, row);
        Ok(())
    });
}

// `Sweeper.ForcedThreshold = bytes` until dropped (the C#'s `finally { Sweeper.ForcedThreshold = null; }`)
struct Forced;

impl Forced {
    fn at(bytes: i64) -> Forced {
        Sweeper::set_forced_threshold(Some(bytes));
        Forced
    }
}

impl Drop for Forced {
    fn drop(&mut self) {
        Sweeper::set_forced_threshold(None);
    }
}

// A script, disposed when dropped (the C#'s `using`)
struct Script(Rc<dyn ASLScript>);

impl std::ops::Deref for Script {
    type Target = Rc<dyn ASLScript>;
    fn deref(&self) -> &Rc<dyn ASLScript> {
        &self.0
    }
}

impl Drop for Script {
    fn drop(&mut self) {
        self.0.dispose();
    }
}

fn named(file_name: &str) -> ASLOptions {
    support::runtime_catalog_bootstrap();
    let mut options = ASLOptions::new();
    options.file_name = file_name.to_string();
    options
}

fn forged(source: &str, options: ASLOptions) -> Script {
    Script(support::forge(source, options).unwrap_or_else(|e| panic!("does not compile: {e}")))
}

fn plain(source: &str) -> Script {
    forged(source, ASLOptions::new())
}

// `script.Run()?.ToString()`, a throw a failure
fn ran(script: &(dyn ASLScript + 'static)) -> String {
    match script.run(&[]) {
        Ok(value) => value.map(|v| show(&v)).unwrap_or_default(),
        Err(e) => panic!("it threw: {}", e.message()),
    }
}

fn call(script: &(dyn ASLScript + 'static), name: &str, arguments: &[Option<HostObject>]) -> String {
    match script.call(name, arguments) {
        Ok(value) => value.map(|v| show(&v)).unwrap_or_else(|| "null".into()),
        Err(e) => panic!("{name} threw: {}", e.message()),
    }
}

fn instance(value: Option<HostObject>) -> Rc<dyn ASLInstance> {
    value.and_then(|v| v.downcast_ref::<Rc<dyn ASLInstance>>().cloned()).expect("an object")
}

fn int(value: i32) -> Option<HostObject> {
    Some(Rc::new(value))
}

fn text(value: &str) -> Option<HostObject> {
    Some(Rc::new(value.to_string()))
}

fn number(value: &Option<HostObject>) -> i64 {
    let value = value.as_ref().expect("a number");
    if let Some(n) = value.downcast_ref::<i32>() {
        return *n as i64;
    }
    if let Some(n) = value.downcast_ref::<i64>() {
        return *n;
    }
    panic!("not a number: {}", show(value))
}

// What a panicking body unwound with (the C#'s `Assert.Throws` of a host-side exception), or that it did not
fn panicked<R>(body: impl FnOnce() -> R) -> Option<String> {
    match catch_unwind(AssertUnwindSafe(body)) {
        Ok(_) => None,
        Err(payload) => Some(
            payload
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| payload.downcast_ref::<&str>().map(|s| s.to_string()))
                .unwrap_or_else(|| "a panic".into()),
        ),
    }
}

// The C# `ObjectDisposedException`: a panic saying the object is disposed, or an error saying so
fn refused_as_disposed<R>(what: &str, body: impl FnOnce() -> Result<R, asl::scripting::asl_exception::ASLException>) {
    match catch_unwind(AssertUnwindSafe(body)) {
        Ok(Ok(_)) => panic!("{what}: a disposed script's object was used"),
        Ok(Err(e)) => assert!(e.message().contains("disposed"), "{what}: {}", e.message()),
        Err(payload) => {
            let said = payload.downcast_ref::<String>().cloned().or_else(|| payload.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default();
            assert!(said.contains("disposed"), "{what}: {said}");
        }
    }
}

// The library's sources (the C#'s `corpus/lib`, its own library copied beside the tests): this implementation's own
fn library() -> Vec<(String, String)> {
    fn walk(at: &Path, into: &mut Vec<PathBuf>) {
        let mut entries: Vec<PathBuf> = std::fs::read_dir(at).unwrap().map(|e| e.unwrap().path()).collect();
        entries.sort();
        for path in entries {
            if path.is_dir() {
                walk(&path, into);
            } else if path.extension().is_some_and(|e| e == "asl") {
                into.push(path);
            }
        }
    }

    let mut paths = Vec::new();
    walk(&Path::new(env!("CARGO_MANIFEST_DIR")).join("library"), &mut paths);
    paths
        .into_iter()
        .map(|p| (p.file_name().unwrap().to_string_lossy().to_string(), std::fs::read_to_string(&p).unwrap()))
        .collect()
}

fn errors(compilation: &Compilation) -> String {
    compilation
        .diagnostics()
        .items()
        .iter()
        .filter(|d| d.severity >= Severity::Error)
        .map(|d| d.format(None))
        .collect::<Vec<_>>()
        .join("\n")
}

// ---- GcStressTests

// The areas the C# runs again under collections: (area, file, the tables, the prelude constant)
const AREAS: [(&str, &str, &[&str], &str); 18] = [
    ("functions", "Language/FunctionTests.cs", &["Cases"], ""),
    ("props", "Library/PropsTests.cs", &["Cases"], ""),
    ("classes", "Language/ClassTests.cs", &["Cases"], ""),
    ("control", "Language/ControlFlowTests.cs", &["Cases"], ""),
    ("exceptions", "Language/ExceptionTests.cs", &["Cases"], ""),
    ("collections", "Library/CollectionTests.cs", &["Cases"], ""),
    ("library", "Library/LibraryTests.cs", &["Cases"], "Prelude"),
    ("text", "Language/TextTests.cs", &["Cases"], "Prelude"),
    ("any", "Language/AnyTests.cs", &["Cases", "RuntimeCalls"], "Prelude"),
    ("narrowing", "Language/NarrowingTests.cs", &["Cases"], "Prelude"),
    ("numbers", "Language/NumberTests.cs", &["Cases"], ""),
    ("generics", "Language/GenericTests.cs", &["Cases"], ""),
    ("patterns", "Language/PatternTests.cs", &["Cases"], ""),
    ("interfaces", "Language/InterfaceTests.cs", &["Cases"], ""),
    ("unions", "Language/UnionTests.cs", &["Cases"], ""),
    ("closures", "Language/ClosureTests.cs", &["Cases"], ""),
    ("iterators", "Language/IteratorTests.cs", &["Cases"], ""),
    ("operators", "Language/OperatorTests.cs", &["Cases"], ""),
];

struct AreaCase {
    area: String,
    expected: Option<String>,
    source: String,
    host: Option<String>,
}

// The C#'s AnyTests.BindHost: the host class `DynamicHost.Counter`
fn bind_dynamic_host(script: &(dyn ASLScript + 'static)) {
    struct Counter {
        value: Cell<i32>,
    }

    Foreign::<Counter>::new(script.host(), "DynamicHost.Counter")
        .r#static("create", 0, |_| {
            let made: HostObject = Rc::new(Counter { value: Cell::new(0) });
            Ok(Foreign::of(Some(&made)))
        })
        .method("add", 1, |c, a| {
            c.value.set(c.value.get() + a[0].bits() as i32);
            Ok(Value::int(c.value.get() as i64))
        });
    script.host().bind_arity(
        "DynamicHost.Counter.apply",
        2,
        Rc::new(|context, a| {
            let n = Foreign::r#as::<Counter>(&a[0]).map(|c| c.value.get()).unwrap_or(0);
            Ok(context.invoke(a[1].object(), &[Value::int(n as i64)])?)
        }),
    );
}

#[test]
fn every_case_gives_its_answer_while_the_collector_runs_constantly() {
    let mut rows = Vec::new();
    for (area, path, tables, prelude) in AREAS {
        let file = CsFile::load(path);
        let prelude = if prelude.is_empty() { String::new() } else { file.konst(prelude).to_string() };
        let host = (area == "any").then(|| file.konst("HostDeclarations").to_string());
        for table in tables {
            for (name, items) in file.dict(table) {
                rows.push((
                    format!("{area}/{name}"),
                    AreaCase { area: area.to_string(), expected: items[0].shown(), source: format!("{prelude}{}", items[1].str()), host: host.clone() },
                ));
            }
        }
    }

    support::run_table(&format!("{UNIT}GcStressTests.EveryCaseGivesItsAnswerWhileTheCollectorRunsConstantly"), rows, |name, case| {
        let _forced = Forced::at(512);
        let short = name.split_once('/').map(|(_, n)| n).unwrap_or(name);
        let sources: Vec<(&str, &str)> = case.host.as_deref().map(|h| vec![("dynamic-host.asl", h)]).unwrap_or_default();
        let script = support::forge(&case.source, support::options(&format!("{short}.asl"), &sources))?;
        if case.area == "any" {
            bind_dynamic_host(&*script);
        }
        let got = support::run_settled(&script);
        script.dispose();
        support::expect(case.expected.as_deref(), got)
    });
}

#[test]
fn each_stress_gives_its_answer() {
    let file = CsFile::load("Unit/GcStressTests.cs");
    let rows: Vec<(String, (Option<String>, String))> =
        file.dict("Stress").iter().map(|(name, items)| (name.clone(), (items[0].shown(), items[1].str().to_string()))).collect();
    support::run_table(&format!("{UNIT}GcStressTests.EachStressGivesItsAnswer"), rows, |name, (expected, source)| {
        let mut options = support::options(&format!("{name}.asl"), &[]);
        options.time_limit = Duration::from_secs(60);
        support::expect(expected.as_deref(), support::answer(source, options))
    });
}

#[test]
fn garbage_made_for_long_comes_back_and_what_is_held_stays() {
    fact("GcStressTests.GarbageMadeForLongComesBackAndWhatIsHeldStays", || {
        let mut options = named("churn.asl");
        options.time_limit = Duration::from_secs(60);
        let script = forged(
            r#"import { List } from System.Collections;
class Node { public value: int; public next: Node; public Node(v: int) { self.value = v; } }
const kept = new List<Node>();
function churn(rounds: int): int
{
    let sum = 0;
    for (let r = 0; r < rounds; r++)
    {
        // A ring nobody holds once the round is over, and one node kept from every hundredth
        const first = new Node(r);
        let at = first;
        for (let i = 1; i < 50; i++) { at.next = new Node(i); at = at.next; }
        at.next = first;
        if (r % 100 == 0) { kept.add(first); }
        sum += at.next.value;
    }
    return sum;
}
function check(): int { let sum = 0; for (let i = 0; i < kept.count(); i++) { sum += kept[i].next.next.value; } return sum; }
return 0;"#,
            options,
        );
        ran(&**script);
        assert_eq!(call(&**script, "churn", &[int(2000)]), "1999000");
        let held = Sweeper::live();
        for _ in 0..5 {
            assert_eq!(call(&**script, "churn", &[int(2000)]), "1999000");
        }

        // Five more times the garbage, and what is held after it grows only by the kept nodes' rings
        assert!(Sweeper::live() < held + (8 << 20), "held {held} then {}", Sweeper::live());
        assert_eq!(call(&**script, "check", &[]), (120 * 2).to_string());
    });
}

#[test]
fn what_the_host_holds_outlives_every_collection() {
    fact("GcStressTests.WhatTheHostHoldsOutlivesEveryCollection", || {
        let _forced = Forced::at(1024);
        let script = plain(
            r#"import { List } from System.Collections;
class Bag { public items = new List<string>(); public function put(s: string) { self.items.add(s); } public function text(): string { let t = ""; foreach (const s in self.items) { t += s; } return t; } }
function make(): Bag { const b = new Bag(); b.put("a"); return b; }
function garbage(n: int): int { let t = 0; for (let i = 0; i < n; i++) { const s = "x" + i; t += s.length; } return t; }
function adder(k: int): (x: int) => int { const pad = "p" + k; return (x: int) => x + k + pad.length - 2; }
return 0;"#,
        );
        ran(&**script);
        let bag = instance(script.call("make", &[]).unwrap());
        let made = script.create("Bag", &[]).unwrap_or_else(|e| panic!("{e}"));
        let add = instance(script.call("adder", &[int(5)]).unwrap());
        for i in 0..20 {
            call(&**script, "garbage", &[int(500)]);
            bag.call("put", &[text(&format!("b{i}"))]).unwrap();
            made.call("put", &[text(&i.to_string())]).unwrap();
        }

        assert!(show(&bag.call("text", &[]).unwrap().unwrap()).starts_with("ab0b1b2"));
        assert_eq!(show(&made.call("text", &[]).unwrap().unwrap()), "012345678910111213141516171819");
        assert_eq!(show(&add.invoke(&[int(10)]).unwrap().unwrap()), "15");
    });
}

#[test]
fn a_host_callback_that_makes_garbage_leaves_the_scripts_values_whole() {
    fact("GcStressTests.AHostCallbackThatMakesGarbageLeavesTheScriptsValuesWhole", || {
        let _forced = Forced::at(1024);
        let script = plain(
            r#"class Bridge { public extern static function back(n: int): int; }
function work(n: int): int { return n * 2; }
function run(): string
{
    let t = "";
    for (let i = 0; i < 200; i++)
    {
        const before = "v" + i;
        const got = Bridge.back(i);
        t = before + ":" + got;
    }
    return t;
}
return 0;"#,
        );
        let me = Rc::downgrade(&script.0);
        script.bind(
            "Bridge.back",
            Rc::new(move |_, a| {
                let script = me.upgrade().expect("the script");
                let worked = number(&script.call("work", &[int(a[0].bits() as i32)])?);
                let one = number(&script.call("work", &[int(1)])?);
                Ok(Value::int(worked + one - 2))
            }),
        );
        ran(&**script);
        assert_eq!(call(&**script, "run", &[]), "v199:398");
    });
}

#[test]
fn many_scripts_live_at_once_each_keeping_its_own_state() {
    fact("GcStressTests.ManyScriptsLiveAtOnceEachKeepingItsOwnState", || {
        let _forced = Forced::at(4096);
        let mut scripts = Vec::new();
        for i in 0..40 {
            let script = forged(
                &format!(
                    "import {{ List }} from System.Collections;
const seen = new List<string>();
function note(s: string): int {{ seen.add(s + \"{i}\"); return seen.count(); }}
function last(): string {{ return seen[seen.count() - 1]; }}
return 0;"
                ),
                named(&format!("s{i}.asl")),
            );
            ran(&**script);
            scripts.push(script);
        }

        for round in 0..10 {
            for script in scripts.iter() {
                assert_eq!(call(&***script, "note", &[text(&format!("r{round}"))]), (round + 1).to_string());
            }

            // Every other one dropped halfway, the rest go on
            if round == 5 {
                let mut i = scripts.len() as i32 - 1;
                while i >= 0 {
                    scripts.remove(i as usize);
                    i -= 2;
                }
            }
        }

        assert_eq!(scripts.len(), 20);
        assert_eq!(call(&**scripts[0], "last", &[]), "r90");
        assert_eq!(call(&**scripts[19], "last", &[]), "r938");
    });
}

// The C# runs the deep calls on a thread of its own with a 32 MB stack. A Rust script is its thread's (its
// values are `Rc`s), so it cannot be handed to another thread: the case's own thread has a big stack, and the
// deep calls run on it.
#[test]
fn how_deep_a_script_recurses_is_the_host_threads_stack() {
    fact("GcStressTests.HowDeepAScriptRecursesIsTheHostThreadsStack", || {
        let script = plain(
            r#"function depth(n: int): int { if (n == 0) { return 0; } const s = "n" + n; return 1 + depth(n - 1) + s.length - s.length; }
function tooDeep(): string { try { return "" + depth(10000000); } catch (StackOverflowException e) { return "caught"; } }
return 0;"#,
        );
        ran(&**script);
        assert_eq!(call(&**script, "depth", &[int(20000)]), "20000");
        assert_eq!(call(&**script, "tooDeep", &[]), "caught");
        assert_eq!(call(&**script, "tooDeep", &[]), "caught");
        assert_eq!(call(&**script, "depth", &[int(500)]), "500");
    });
}

#[test]
fn host_arrays_keep_their_element_types() {
    let rows = [512i64, 8388608].iter().map(|&t| (format!("threshold: {t}"), t)).collect();
    theory("GcStressTests.HostArraysKeepTheirElementTypes", rows, |_, &threshold| {
        let _forced = Forced::at(threshold);
        let script = plain(
            r#"function identify(value: any): string { return value.getType() + " " + value[0]; }
return 0;"#,
        );
        ran(&**script);
        assert_eq!(call(&**script, "identify", &[Some(Rc::new(vec![3i32]))]), "int[] 3");
        assert_eq!(call(&**script, "identify", &[Some(Rc::new(vec![2.5f64]))]), "double[] 2.5");
        assert_eq!(call(&**script, "identify", &[Some(Rc::new(vec![1.5f32]))]), "float[] 1.5");
        assert_eq!(call(&**script, "identify", &[Some(Rc::new(vec!['z']))]), "char[] z");
        assert_eq!(call(&**script, "identify", &[Some(Rc::new(vec!["hi".to_string()]))]), "string[] hi");
        assert_eq!(call(&**script, "identify", &[Some(Rc::new(vec![true]))]), "bool[] true");
    });
}

#[test]
fn dynamic_field_cycles_are_collected_with_their_objects() {
    fact("GcStressTests.DynamicFieldCyclesAreCollectedWithTheirObjects", || {
        let _forced = Forced::at(512);
        let script = plain(
            r#"function grow(): int
{
    const o: any = {};
    for (let i = 0; i < 40; i++) o["f" + i] = { value: i };
    o.self = o;
    return o.f39.value;
}
return 0;"#,
        );
        ran(&**script);
        let collect = || {
            let _gate = ForgeGate::enter();
            unsafe { Sweeper::collect(std::ptr::null_mut()) };
        };
        collect();
        let before = Sweeper::live();
        for _ in 0..30 {
            assert_eq!(call(&**script, "grow", &[]), "39");
        }
        collect();
        assert!(Sweeper::live() <= before, "dynamic fields retained {} bytes", Sweeper::live() - before);
    });
}

#[test]
fn an_object_of_a_disposed_script_says_so() {
    fact("GcStressTests.AnObjectOfADisposedScriptSaysSo", || {
        let script = support::forge("class Hero { public hp = 3; } return 0;", ASLOptions::new()).unwrap();
        ran(&*script);
        let hero = script.create("Hero", &[]).unwrap_or_else(|e| panic!("{e}"));
        script.dispose();
        refused_as_disposed("get", || hero.get("hp"));
        refused_as_disposed("call", || hero.call("toString", &[]));
        refused_as_disposed("set", || hero.set("hp", int(1)));
    });
}

#[test]
fn what_a_disposed_script_left_with_the_host_never_reaches_the_collector() {
    fact("GcStressTests.WhatADisposedScriptLeftWithTheHostNeverReachesTheCollector", || {
        let _forced = Forced::at(1024);
        let mut left: Vec<Box<dyn std::any::Any>> = Vec::new();
        let mut hero = None;
        for i in 0..30 {
            let script = forged(
                r#"import { List } from System.Collections;
class Hero { public name = "h"; public friends = new List<Hero>(); }
class Oops extends Exception { public Oops() { super("oops"); } }
function party(): List<Hero> { const l = new List<Hero>(); for (let i = 0; i < 20; i++) { const h = new Hero(); h.friends.add(h); l.add(h); } return l; }
function fail(): int { throw new Oops(); }
function many(): Hero[] { return [new Hero(), new Hero()]; }
return 0;"#,
                named(&format!("left{i}.asl")),
            );
            ran(&**script);
            left.push(Box::new(script.call("party", &[]).unwrap()));
            let made = script.create("Hero", &[]).unwrap_or_else(|e| panic!("{e}"));
            if i == 0 {
                hero = Some(made.clone());
            }
            left.push(Box::new(made));
            match script.call("fail", &[]) {
                Ok(_) => panic!("fail() returned"),
                Err(e) => left.push(Box::new(e)),
            }
            left.push(Box::new(script.call("many", &[]).unwrap()));
        }

        // Every one of them after its script: a collection marks none of them
        let after = plain("function garbage(): int { let t = 0; for (let i = 0; i < 2000; i++) { t += (\"g\" + i).length; } return t; } return 0;");
        ran(&**after);
        assert_eq!(call(&**after, "garbage", &[]), "8890");
        let hero = hero.unwrap();
        refused_as_disposed("get", || hero.get("name"));
        drop(left);
    });
}

#[test]
fn what_a_host_function_kept_of_a_disposed_script_never_reaches_the_collector() {
    fact("GcStressTests.WhatAHostFunctionKeptOfADisposedScriptNeverReachesTheCollector", || {
        let _forced = Forced::at(1024);
        let kept: Rc<RefCell<Vec<Value>>> = Rc::new(RefCell::new(Vec::new()));
        for i in 0..20 {
            let script = forged(
                r#"import { List } from System.Collections;
class Hero { public name = "h"; public friends = new List<Hero>(); }
struct Spot { public hero: Hero; public x: int; public Spot(h: Hero) { self.hero = h; self.x = 1; } }
class Bridge { public extern static function keep(h: Hero, all: Hero[], list: List<Hero>, spot: Spot): int; }
function give(): int
{
    const h = new Hero();
    h.friends.add(h);
    const list = new List<Hero>();
    list.add(h);
    return Bridge.keep(h, [h, new Hero()], list, new Spot(h));
}
return 0;"#,
                named(&format!("kept{i}.asl")),
            );
            let into = kept.clone();
            script.bind(
                "Bridge.keep",
                Rc::new(move |_, a| {
                    into.borrow_mut().extend(a.iter().cloned());
                    Ok(Value::int(a.len() as i64))
                }),
            );
            ran(&**script);
            assert_eq!(call(&**script, "give", &[]), "4");
        }

        // Every script gone, its objects still in the host's hands: their class ids are free and taken again by classes of
        // many more references, and a collection marks none of what was kept (it would read them by those classes)
        let mut later = Vec::new();
        for i in 0..20 {
            let next = forged(
                r#"class Wide { public a = "a"; public b = "b"; public c = "c"; public d = "d"; public e = "e"; public f = "f"; public g = "g"; public h = "h"; }
class Wider extends Wide { public i = "i"; public j = "j"; public k = "k"; }
class Widest extends Wider { public l = "l"; public m = "m"; }
function garbage(): int { let t = 0; for (let i = 0; i < 300; i++) { const w = new Widest(); t += (w.a + i).length; } return t; }
return 0;"#,
                named(&format!("wide{i}.asl")),
            );
            ran(&**next);
            assert_eq!(call(&**next, "garbage", &[]), "1090");
            later.push(next);
        }

        drop(later);
        assert_eq!(kept.borrow().len(), 80);
    });
}

#[test]
fn an_object_of_one_script_is_not_given_to_another() {
    fact("GcStressTests.AnObjectOfOneScriptIsNotGivenToAnother", || {
        let one = plain("class Hero { public hp = 3; } function hp(h: Hero): int { return h.hp; } return 0;");
        let two = plain("class Hero { public hp = 4; } function hp(h: Hero): int { return h.hp; } return 0;");
        ran(&**one);
        ran(&**two);
        let hero: HostObject = Rc::new(one.create("Hero", &[]).unwrap_or_else(|e| panic!("{e}")));
        assert_eq!(call(&**one, "hp", &[Some(hero.clone())]), "3");
        // The C#'s ArgumentException
        let refused = panicked(|| two.call("hp", &[Some(hero.clone())]));
        assert!(refused.as_deref().is_some_and(|s| s.contains("another script")), "{refused:?}");
    });
}

// ---- ForgeTests

/// The C#'s `Support/Expected`: a function's recorded answers (`golden/recorded/forge-answers.txt`), what each call
/// returned or the exception it ended with, keyed `name/size(arguments)#n`; when the instruction count differs, the one
/// answer recorded for the call whatever its size.
struct Recorded {
    calls: HashMap<String, i32>,
    failure: Option<(String, String)>,
}

fn answers() -> &'static (HashMap<String, String>, HashMap<String, String>) {
    static ANSWERS: std::sync::OnceLock<(HashMap<String, String>, HashMap<String, String>)> = std::sync::OnceLock::new();
    ANSWERS.get_or_init(|| {
        let mut answers = HashMap::new();
        let file = std::fs::read_to_string(tests_dir().join("golden").join("recorded").join("forge-answers.txt")).expect("the recorded answers");
        for line in file.lines() {
            let bang = line.find(" !");
            let equals = line.find(" = ");
            match (equals, bang) {
                (Some(e), b) if b.is_none_or(|b| e < b) => {
                    answers.insert(line[..e].to_string(), line[e + 3..].to_string());
                }
                (_, Some(b)) => {
                    answers.insert(line[..b].to_string(), line[b + 1..].to_string());
                }
                _ => {}
            }
        }

        let mut grouped: HashMap<String, Vec<String>> = HashMap::new();
        for (key, value) in answers.iter() {
            grouped.entry(without_size(key)).or_default().push(value.clone());
        }
        let stable = grouped
            .into_iter()
            .filter(|(_, values)| values.iter().all(|v| v == &values[0]))
            .map(|(key, values)| (key, values[0].clone()))
            .collect();
        (answers, stable)
    })
}

fn without_size(key: &str) -> String {
    let Some(arguments) = key.find('(') else { return key.to_string() };
    match key[..arguments].rfind('/') {
        Some(slash) if key[slash + 1..arguments].parse::<i32>().is_ok() => format!("{}{}", &key[..slash], &key[arguments..]),
        _ => key.to_string(),
    }
}

impl Recorded {
    fn new() -> Recorded {
        Recorded { calls: HashMap::new(), failure: None }
    }

    // The recorded answer to calling the function with these arguments (their bits)
    fn execute(&mut self, function: &FunctionRef, arguments: &[i64]) -> i64 {
        let (name, size) = {
            let f = function.borrow();
            (f.name().to_string(), f.blocks.iter().map(|b| b.borrow().instructions.len()).sum::<usize>())
        };
        let mut key = format!("{name}/{size}({})", arguments.iter().map(|a| a.to_string()).collect::<Vec<_>>().join(","));
        let repeat = *self.calls.get(&key).unwrap_or(&0);
        self.calls.insert(key.clone(), repeat + 1);
        key += &format!("#{repeat}");
        let (all, stable) = answers();
        let answer = all.get(&key).or_else(|| stable.get(&without_size(&key))).unwrap_or_else(|| panic!("no recorded answer for {key}"));
        if let Some(failure) = answer.strip_prefix('!') {
            let colon = failure.find(": ").unwrap();
            self.failure = Some((failure[..colon].to_string(), failure[colon + 2..].to_string()));
            return 0;
        }

        self.failure = None;
        answer.parse().unwrap()
    }
}

fn source_of(name: &str) -> String {
    CsFile::load("Unit/ForgeTests.cs").konst(name).to_string()
}

// A compilation of these sources (no standard library but what is added), its bytecode, and the recorded answers
fn generated(name: &str, sources: Vec<(String, String)>) -> (Compilation, Rc<BytecodeModule>) {
    let compilation = Compilation::new();
    for (file, text) in sources {
        compilation.add_source(Rc::new(SourceFile::new(file, text)));
    }
    compilation.declare();
    compilation.bind_bodies();
    assert!(!compilation.diagnostics().has_errors(), "{}", errors(&compilation));
    let mut module = BytecodeModule::new(name);
    BytecodeGenerator::new(compilation.clone(), &mut module).generate_all();
    (compilation, Rc::new(module))
}

fn function_named(module: &BytecodeModule, name: &str) -> FunctionRef {
    module.functions.iter().find(|f| f.borrow().name() == name).cloned().unwrap_or_else(|| panic!("no {name}"))
}

fn lowered(function: &FunctionRef) -> ForgeFunction {
    let mut reason = None;
    ForgeCompiler::compile(function, &mut reason).unwrap_or_else(|| panic!("not lowered: {}", reason.unwrap_or_default()))
}

fn lowered_in(module: &ForgeModule, function: &FunctionRef) -> ForgeFunction {
    let mut reason = None;
    module.compile(function, &mut reason).unwrap_or_else(|| panic!("not lowered: {}", reason.unwrap_or_default()))
}

// Forge ran or faulted as the recorded call did, and gave the same answer
fn agrees(recorded: &Recorded, slow: i64, forge: &ForgeFunction, arguments: &[i64]) {
    let mut quick = 0;
    let ran = forge.try_run(arguments, &mut quick);
    assert_eq!(recorded.failure.is_none(), ran, "{arguments:?}: recorded {:?}, forge {:?}", recorded.failure, forge.failure());
    if ran {
        assert_eq!(slow, quick, "{arguments:?}");
    }
}

const INTS: [i64; 10] = [0, 1, -1, 7, 255, 256, -129, 1000, i32::MAX as i64, i32::MIN as i64];

#[test]
fn integers_give_the_recorded_answer() {
    let rows = ["F.N.wrap", "F.N.wide", "F.N.bytes", "F.N.reals", "F.N.singles", "F.N.loops", "F.N.pick", "F.N.andOr", "F.N.bits", "F.N.switches", "F.N.shapes"]
        .iter()
        .map(|n| (n.to_string(), ()))
        .collect();
    theory("ForgeTests.IntegersGiveTheRecordedAnswer", rows, |name, _| {
        let _gate = ForgeGate::enter();
        let (_compilation, module) = generated("F", vec![("f.asl".into(), source_of("Source"))]);
        let function = function_named(&module, name);
        let mut recorded = Recorded::new();
        let forge = lowered(&function);
        let two = function.borrow().parameter_types.len() > 1;
        for a in INTS {
            for b in if two { INTS.to_vec() } else { vec![0] } {
                let first = if name.ends_with("reals") || name.ends_with("singles") || name.ends_with("loops") { a.clamp(-5, 5000) } else { a };
                let arguments = if two { vec![first, b] } else { vec![first] };
                let slow = recorded.execute(&function, &arguments);
                assert_eq!(slow, forge.run(&arguments), "{name}{arguments:?}");
            }
        }
        forge.dispose();
    });
}

#[test]
fn reals_give_the_recorded_answer() {
    let rows = ["F.N.saturate", "F.N.inside"].iter().map(|n| (n.to_string(), ())).collect();
    theory("ForgeTests.RealsGiveTheRecordedAnswer", rows, |name, _| {
        let _gate = ForgeGate::enter();
        let (_compilation, module) = generated("F", vec![("f.asl".into(), source_of("Source"))]);
        let function = function_named(&module, name);
        let mut recorded = Recorded::new();
        let forge = lowered(&function);
        // .NET's double.NaN is the negative quiet NaN
        let nan = f64::from_bits(0xFFF8_0000_0000_0000);
        let reals = [0.0, -0.0, 0.5, -1.5, 1e300, -1e300, nan, f64::INFINITY, 1.9999, -2.0f64];
        let two = function.borrow().parameter_types.len() > 1;
        for x in reals {
            for y in if two { reals.to_vec() } else { vec![0.0] } {
                let bits: Vec<i64> = if two { vec![Value::real2(x).bits(), Value::real2(y).bits()] } else { vec![Value::real2(x).bits()] };
                let slow = recorded.execute(&function, &bits);
                assert_eq!(slow, forge.run(&bits), "{name}({x}, {y})");
            }
        }
        forge.dispose();
    });
}

#[test]
fn a_division_by_zero_faults() {
    fact("ForgeTests.ADivisionByZeroFaults", || {
        let _gate = ForgeGate::enter();
        let (_compilation, module) = generated("F", vec![("f.asl".into(), source_of("Source"))]);
        let function = function_named(&module, "F.N.divide");
        let mut recorded = Recorded::new();
        let forge = lowered(&function);
        let values = [0, 1, -1, 7, -7, i64::MIN, i64::MAX];
        for a in values {
            for b in values {
                let slow = recorded.execute(&function, &[a, b]);
                agrees(&recorded, slow, &forge, &[a, b]);
            }
        }
        forge.dispose();
    });
}

#[test]
fn arrays_give_the_recorded_answer_and_leave_faults_to_it() {
    fact("ForgeTests.ArraysGiveTheRecordedAnswerAndLeaveFaultsToIt", || {
        let _gate = ForgeGate::enter();
        for name in ["F.N.sieve", "F.N.outside"] {
            let (_compilation, module) = generated("F", vec![("f.asl".into(), source_of("Source"))]);
            let function = function_named(&module, name);
            let mut recorded = Recorded::new();
            let forge = lowered(&function);
            for n in [-1, 0, 1, 2, 3, 4, 100, 10000] {
                let slow = recorded.execute(&function, &[n]);
                agrees(&recorded, slow, &forge, &[n]);
            }
            forge.dispose();
        }
    });
}

#[test]
fn calls_give_the_recorded_answer() {
    fact("ForgeTests.CallsGiveTheRecordedAnswer", || {
        let _gate = ForgeGate::enter();
        let (_compilation, module) = generated("F", vec![("f.asl".into(), source_of("Source"))]);
        let mut recorded = Recorded::new();
        let forge_module = ForgeModule::new(Some(module.clone()));
        for name in ["F.N.calls", "F.N.fib", "F.N.deep"] {
            let function = function_named(&module, name);
            let forge = lowered_in(&forge_module, &function);
            for n in [-7i64, 0, 1, 2, 5, 9, 13, 19, 100, 20000] {
                let argument = if name == "F.N.fib" { n.clamp(-1, 22) } else { n };
                let slow = recorded.execute(&function, &[argument]);
                let mut quick = 0;
                let ran = forge.try_run(&[argument], &mut quick);
                // Handing a call back (calls nested too deep) is always allowed; finishing one the
                // interpreter faults on, or with another answer, never is
                if recorded.failure.is_some() {
                    assert!(!ran, "{name}({argument})");
                }
                if ran {
                    assert_eq!(slow, quick, "{name}({argument})");
                }
            }
        }
        forge_module.dispose();
    });
}

fn classes_give_the_recorded_answer_body() {
    let _gate = ForgeGate::enter();
    let (_compilation, module) = generated("C", vec![("c.asl".into(), source_of("Classes"))]);
    let mut recorded = Recorded::new();
    let forge_module = ForgeModule::new(Some(module.clone()));
    for name in ["C.P.zoo", "C.P.boxes", "C.P.chain", "C.P.trees", "C.P.missing"] {
        let function = function_named(&module, name);
        let forge = lowered_in(&forge_module, &function);
        for n in [-4, 0, 1, 3, 6, 7, 50, 299, 999] {
            let slow = recorded.execute(&function, &[n]);
            agrees(&recorded, slow, &forge, &[n]);
        }
    }
    forge_module.dispose();
}

const LIST_SOURCE: &str = r#"module L
{
    import { List, Iterator } from System.Collections;

    public class Item
    {
        public weight: long;
        public Item(weight: long) { self.weight = weight; }
    }

    public static class P
    {
        public static function ints(n: int): long
        {
            const list = new List<int>();
            for (let i = 0; i < (n < 0 ? -n : n) % 5000; i++) { list.add(i * 3 - 7); }
            let total: long = 0;
            foreach (const v in list) { total += v; }
            for (let i = 0; i < list.count(); i++) { total += list.get(i) * 2; }
            if (list.count() > 2) { list.set(1, 99); list.removeAt(0); total += list.get(0); }
            return total + list.count();
        }

        public static function items(n: int): long
        {
            const items = new List<Item>();
            for (let i = 0; i < (n < 0 ? -n : n) % 3000; i++) { items.add(new Item((long)i * 11)); }
            let total: long = 0;
            foreach (const item in items) { total += item.weight; }
            const it = items.getIterator();
            while (it.next()) { total -= it.current().weight / 2; }
            return total;
        }

        public static function reals(n: int): long
        {
            const reals = new List<double>();
            for (let i = 0; i < (n < 0 ? -n : n) % 2000; i++) { reals.add((double)i * 0.5); }
            let total = 0.0;
            foreach (const r in reals) { total += r; }
            return (long)(total * 4.0);
        }

        public static function outOfRange(n: int): long
        {
            const list = new List<int>();
            list.add(n);
            return list.get(n);
        }
    }
}"#;

fn the_librarys_list_gives_the_interpreters_answer_body() {
    let _gate = ForgeGate::enter();
    RuntimeLayout::clear();
    Layout::clear();
    let mut sources = library();
    sources.push(("l.asl".into(), LIST_SOURCE.into()));
    let (_compilation, module) = generated("L", sources);
    let mut recorded = Recorded::new();
    let forge_module = ForgeModule::new(Some(module.clone()));
    for name in ["L.P.ints", "L.P.items", "L.P.reals", "L.P.outOfRange"] {
        let function = function_named(&module, name);
        let forge = lowered_in(&forge_module, &function);
        for n in [-3, 0, 1, 2, 3, 17, 1000, 4999] {
            let slow = recorded.execute(&function, &[n]);
            agrees(&recorded, slow, &forge, &[n]);
        }
    }
    forge_module.dispose();
}

#[test]
fn classes_survive_collections_every_2_kilobytes() {
    fact("ForgeTests.ClassesSurviveCollectionsEvery2Kilobytes", || {
        let before = Sweeper::collections();
        {
            let _forced = Forced::at(2 * 1024);
            classes_give_the_recorded_answer_body();
            the_librarys_list_gives_the_interpreters_answer_body();
        }
        assert!(Sweeper::collections() - before > 50, "only {} collections ran", Sweeper::collections() - before);
    });
}

#[test]
fn classes_give_the_recorded_answer() {
    fact("ForgeTests.ClassesGiveTheRecordedAnswer", classes_give_the_recorded_answer_body);
}

#[test]
fn the_librarys_list_gives_the_interpreters_answer() {
    fact("ForgeTests.TheLibrarysListGivesTheInterpretersAnswer", the_librarys_list_gives_the_interpreters_answer_body);
}

#[test]
fn strings_give_the_recorded_answer() {
    fact("ForgeTests.StringsGiveTheRecordedAnswer", || {
        let _gate = ForgeGate::enter();
        let (_compilation, module) = generated("T", vec![("t.asl".into(), source_of("Texts"))]);
        let mut recorded = Recorded::new();
        let forge_module = ForgeModule::new(Some(module.clone()));
        for threshold in [None, Some(2 * 1024)] {
            let _forced = threshold.map(Forced::at);
            for name in ["T.P.build", "T.P.outOfRange"] {
                let function = function_named(&module, name);
                let forge = lowered_in(&forge_module, &function);
                for n in [-2, 0, 1, 2, 3, 4, 7, 12, 100] {
                    let slow = recorded.execute(&function, &[n]);
                    agrees(&recorded, slow, &forge, &[n]);
                }
            }
        }
        forge_module.dispose();
    });
}

const STATICS_SOURCE: &str = r#"module S
{
    import { List } from System.Collections;

    public class Cell
    {
        public value: long;
        public next: Cell;
        public Cell(value: long, next: Cell) { self.value = value; self.next = next; }
    }

    public static class Counter
    {
        public static count: int = 7;
        public static small: byte = (byte)250;
        public static scale: double = 1.5;
        public static label: string = "start";
        public static totals: long[] = new long[4];
        public static chain: Cell = null;
        public static log: List<string> = new List<string>();
    }

    public static class P
    {
        public static function step(n: int): long
        {
            Counter.count += n;
            Counter.small = (byte)(Counter.small + 3);
            Counter.scale *= 1.25;
            Counter.label = Counter.label + n;
            Counter.totals[(n < 0 ? -n : n) % 4] += (long)n * 10;
            for (let i = 0; i < 50; i++) { Counter.chain = new Cell((long)i + (long)n, Counter.chain); }
            Counter.log.add("step " + n);
            let sum: long = 0;
            for (let c = Counter.chain; c != null; c = c.next) { sum += c.value; }
            return (long)Counter.count * 1000 + (long)Counter.small + (long)(Counter.scale * 100.0)
                + (long)Counter.label.length * 7 + Counter.totals[1] + sum + (long)Counter.log.count();
        }
    }
}"#;

#[test]
fn statics_give_the_recorded_answer_and_last() {
    fact("ForgeTests.StaticsGiveTheRecordedAnswerAndLast", || {
        let _gate = ForgeGate::enter();
        RuntimeLayout::clear();
        Layout::clear();
        let mut sources = library();
        sources.push(("s.asl".into(), STATICS_SOURCE.into()));
        let (compilation, module) = generated("S", sources);
        let mut recorded = Recorded::new();
        let forge_module = ForgeModule::new(Some(module.clone()));
        forge_module.initialize_statics(&compilation);
        let function = function_named(&module, "S.P.step");
        let forge = lowered_in(&forge_module, &function);
        {
            let _forced = Forced::at(2 * 1024);
            for n in [1, 2, -3, 5, 0, 9, 4, 4, 13, -1] {
                let slow = recorded.execute(&function, &[n]);
                let mut quick = 0;
                assert!(forge.try_run(&[n], &mut quick), "{n}: {:?}", forge.failure());
                assert_eq!(slow, quick, "{n}");
            }
        }
        forge_module.dispose();
    });
}

const EXCEPTIONS_SOURCE: &str = r#"module E
{
    import { Exception, OutOfRangeException, NullReferenceException, DivideByZeroException, InvalidCastException } from System;

    public class Broken extends Exception
    {
        public code: int;
        public Broken(message: string, code: int) { super(message); self.code = code; }
    }

    public class Node { public next: Node; public value: int; }

    public class Animal { }

    public class Cat extends Animal { }

    public class Dog extends Animal { }

    public static class P
    {
        private static log: string = "";

        private static function deep(n: int): int
        {
            if (n == 0) { throw new Broken("deep down", 42); }
            try { return deep(n - 1) + 1; }
            finally { log = log + "f" + n; }
        }

        private static function mix(h: long, text: string): long
        {
            let r = h * 31 + (long)text.length;
            for (let i = 0; i < text.length; i++) { r = r * 131 + (long)text[i]; }
            return r;
        }

        public static function run(n: int): long
        {
            log = "";
            let h: long = 0;
            const small = new int[3];
            const nothing: Node = null;
            const thing: Animal = new Dog();

            try { h += (long)(10 / (n - 2)); } catch (DivideByZeroException e) { h = mix(h, "div:" + e.message()); }
            try { h += (long)small[n]; } catch (OutOfRangeException e) { h = mix(h, "idx:" + e.message()); }
            try { h += (long)nothing.value; } catch (NullReferenceException e) { h = mix(h, "null:" + e.message()); }
            try { h += (long)"abc"[n]; } catch (Exception e) { h = mix(h, "str:" + e.message()); }
            try { const bad: Cat = (Cat)thing; h += 1; } catch (InvalidCastException e) { h = mix(h, "cast:" + e.message()); }

            try
            {
                try { h += (long)deep((n < 0 ? -n : n) % 5); }
                catch (Broken b) { h = mix(h, "broken:" + b.message() + ":" + b.code); throw b; }
                finally { log = log + "|inner"; }
            }
            catch (Exception e) { h = mix(h, "outer:" + e.message()); }
            finally { log = log + "|outer"; }

            if (n == 7) { throw new Broken("uncaught " + n, 7); }
            if (n == 8) { const z = n - 8; return 1 / z; }
            return mix(h, log);
        }
    }
}"#;

#[test]
fn exceptions_give_the_recorded_answer() {
    fact("ForgeTests.ExceptionsGiveTheRecordedAnswer", || {
        let _gate = ForgeGate::enter();
        RuntimeLayout::clear();
        Layout::clear();
        let mut sources = library();
        sources.push(("e.asl".into(), EXCEPTIONS_SOURCE.into()));
        let (compilation, module) = generated("E", sources);
        let mut recorded = Recorded::new();
        let forge_module = ForgeModule::new(Some(module.clone()));
        forge_module.initialize_statics(&compilation);
        let function = function_named(&module, "E.P.run");
        let forge = lowered_in(&forge_module, &function);
        for n in [0, 1, 2, 3, 4, 5, 6, 7, 8, -1, 9] {
            let slow = recorded.execute(&function, &[n]);
            let mut quick = 0;
            let ran = forge.try_run(&[n], &mut quick);
            assert_eq!(recorded.failure.is_none(), ran, "n={n}: expected {:?}, forge {:?}", recorded.failure, forge.failure());
            if ran {
                assert_eq!(slow, quick, "n={n}");
            } else {
                assert_eq!(recorded.failure, forge.failure(), "n={n}");
            }
        }
        forge_module.dispose();
    });
}

#[test]
fn json_runs_on_forge() {
    fact("ForgeTests.JsonRunsOnForge", || {
        let _gate = ForgeGate::enter();
        let (_compilation, module) = generated(
            "O",
            vec![(
                "o.asl".into(),
                r#"module O
{
    public static class P
    {
        public static function length(n: int): int { const j = { a: n, b: [n, n + 1] }; return Object.keys(j).length * 100 + j.b[1]; }
    }
}"#
                .into(),
            )],
        );
        let forge = lowered(&function_named(&module, "O.P.length"));
        let mut result = 0;
        assert!(forge.try_run(&[7], &mut result), "{:?}", forge.failure());
        assert_eq!(result, 208);
        forge.dispose();
    });
}

// ---- ForgeHostTests

#[test]
fn host_calls_promises_and_handles_print_what_they_should() {
    fact("ForgeHostTests.HostCallsPromisesAndHandlesPrintWhatTheyShould", || {
        let file = CsFile::load("Unit/ForgeHostTests.cs");
        RuntimeLayout::clear();
        Layout::clear();
        let script = forged(file.konst("Source"), named("h.asl"));
        let host = script.host();
        host.bind("H.Native.twice", Rc::new(|_, a| Ok(Value::int(a[0].bits() * 2))));
        host.bind("H.Native.greet", Rc::new(|_, a| Ok(<dyn ScriptContext>::text(&format!("hello {}", Foreign::text(&a[0]))))));
        host.bind(
            "H.Native.split",
            Rc::new(|_, a| {
                let parts: Vec<Value> = Foreign::text(&a[0]).split(',').map(<dyn ScriptContext>::text).collect();
                Ok(<dyn ScriptContext>::array(&parts))
            }),
        );
        host.bind("H.Native.fails", Rc::new(|_, _| Err(HostException::invalid_operation("no luck"))));
        let text = call(&**script, "H.Program.run", &[]);
        // The expected text has the line endings the file was checked out with
        assert_eq!(text, file.konst("Expected").replace("\r\n", "\n"));
    });
}

// ---- RuntimeTests

// Compiled on its own, without the standard library, and run on Forge: what the entry gave, as C# shows it
fn run_files(files: Vec<(String, String)>, entry: &str, arguments: &[Option<HostObject>]) -> String {
    RuntimeLayout::clear();
    Layout::clear();
    let mut options = named(&files[0].0);
    options.standard_library = false;
    options.sources = files[1..].iter().map(|(n, t)| Rc::new(SourceFile::new(n.clone(), t.clone()))).collect();
    let script = forged(&files[0].1, options);
    call(&**script, entry, arguments)
}

fn run_one(source: &str, entry: &str, arguments: &[Option<HostObject>]) -> String {
    run_files(vec![("m.asl".into(), source.into())], entry, arguments)
}

fn module_of(body: &str) -> String {
    format!("module M\n{{\n    public static class Program\n    {{\n{body}\n    }}\n}}")
}

// The sources of RuntimeTests: the `var source = """..."""` of each fact, read from the C# file
fn runtime_source(method: &str) -> String {
    let strings = CsFile::load("Unit/RuntimeTests.cs").strings_in(method);
    // A library program is `("p.asl", """...""")`: its source the second
    let at = if strings.first().is_some_and(|s| s.ends_with(".asl")) { 1 } else { 0 };
    strings.into_iter().nth(at).unwrap_or_else(|| panic!("no source in {method}"))
}

macro_rules! runtime_fact {
    ($test:ident, $method:literal, $body:expr) => {
        #[test]
        fn $test() {
            fact(concat!("RuntimeTests.", $method), move || {
                let (got, expected): (String, &str) = $body($method);
                assert_eq!(got, expected);
            });
        }
    };
}

runtime_fact!(a_generic_is_one_function_per_set_of_arguments, "AGenericIsOneFunctionPerSetOfArguments", |m| (run_one(&runtime_source(m), "M.Program.ask", &[]), "42"));
runtime_fact!(a_generic_method_takes_its_arguments_from_the_call, "AGenericMethodTakesItsArgumentsFromTheCall", |m| (run_one(&runtime_source(m), "M.Program.ask", &[]), "9"));
runtime_fact!(a_virtual_on_a_generic_dispatches_to_the_right_instantiation, "AVirtualOnAGenericDispatchesToTheRightInstantiation", |m| (
    run_one(&runtime_source(m), "M.Program.ask", &[]),
    "7"
));
runtime_fact!(a_static_of_a_generic_is_one_per_closed_type, "AStaticOfAGenericIsOnePerClosedType", |m| (run_one(&runtime_source(m), "M.Program.ask", &[]), "1"));
runtime_fact!(a_closure_runs_and_reads_what_it_captured, "AClosureRunsAndReadsWhatItCaptured", |m| (run_one(&runtime_source(m), "M.Program.ask", &[]), "42"));
runtime_fact!(a_capture_is_taken_by_value_where_it_was_written, "ACaptureIsTakenByValueWhereItWasWritten", |m| (run_one(&runtime_source(m), "M.Program.ask", &[]), "3"));
runtime_fact!(a_closure_reaches_the_enclosing_instance, "AClosureReachesTheEnclosingInstance", |m| (run_one(&runtime_source(m), "M.Program.ask", &[]), "8"));
runtime_fact!(an_iterator_yields_and_resumes, "AnIteratorYieldsAndResumes", |m| (run_one(&runtime_source(m), "M.Program.ask", &[]), "30"));
runtime_fact!(an_iterator_ends_when_it_breaks, "AnIteratorEndsWhenItBreaks", |m| (run_one(&runtime_source(m), "M.Program.ask", &[]), "5"));
runtime_fact!(arithmetic_and_locals, "ArithmeticAndLocals", |m| (run_one(&module_of(&runtime_source(m)), "M.Program.add", &[int(3), int(4)]), "14"));
runtime_fact!(a_loop_runs_to_the_end, "ALoopRunsToTheEnd", |m| (run_one(&module_of(&runtime_source(m)), "M.Program.sum", &[int(100)]), "5050"));
runtime_fact!(recursion_costs_script_memory_and_not_the_host_stack, "RecursionCostsScriptMemoryAndNotTheHostStack", |m| (
    run_one(&module_of(&runtime_source(m)), "M.Program.fib", &[int(20)]),
    "6765"
));
runtime_fact!(a_short_circuit_does_not_evaluate_its_right_side, "AShortCircuitDoesNotEvaluateItsRightSide", |m| (
    run_one(&module_of(&runtime_source(m)), "M.Program.count", &[]),
    "0"
));
runtime_fact!(strings_compare_by_what_they_hold, "StringsCompareByWhatTheyHold", |m| (run_one(&module_of(&runtime_source(m)), "M.Program.same", &[]), "True"));
runtime_fact!(a_field_narrows_to_its_declared_width, "AFieldNarrowsToItsDeclaredWidth", |m| (run_one(&runtime_source(m), "M.Program.wrapped", &[]), "44"));
runtime_fact!(an_array_is_walked_by_index, "AnArrayIsWalkedByIndex", |m| (run_one(&module_of(&runtime_source(m)), "M.Program.total", &[]), "10"));
runtime_fact!(a_virtual_call_reaches_the_override, "AVirtualCallReachesTheOverride", |m| (run_one(&runtime_source(m), "M.Program.ask", &[]), "4"));
runtime_fact!(a_division_by_zero_is_caught, "ADivisionByZeroIsCaught", |m| (run_one(&module_of(&runtime_source(m)), "M.Program.guarded", &[int(0)]), "-1"));
runtime_fact!(a_field_initialiser_runs, "AFieldInitialiserRuns", |m| (run_one(&runtime_source(m), "M.Program.ask", &[]), "7"));

fn with_library(program: (&str, String)) -> Vec<(String, String)> {
    let mut files = library();
    files.push((program.0.to_string(), program.1));
    files
}

runtime_fact!(a_list_from_the_standard_library_holds_and_returns_ints, "AListFromTheStandardLibraryHoldsAndReturnsInts", |m| (
    run_files(with_library(("p.asl", runtime_source(m))), "P.Program.ask", &[]),
    "45"
));
runtime_fact!(math_reaches_the_host, "MathReachesTheHost", |m| (run_files(with_library(("p.asl", runtime_source(m))), "P.Program.ask", &[]), "12"));

#[test]
fn an_example_from_the_corpus_runs_whole() {
    fact("RuntimeTests.AnExampleFromTheCorpusRunsWhole", || {
        // The end of the pipeline, on something nobody wrote for a test: one of the corpus examples,
        // compiled against the whole standard library and run to the string it returns.
        let example = std::fs::read_to_string(tests_dir().join("corpus").join("collections.asl")).unwrap();
        let got = run_files(with_library(("collections.asl", example)), "Example.Program.run", &[]);
        assert!(!got.is_empty() && got != "null");
    });
}

// ---- LifetimeTests

fn waiting() -> String {
    CsFile::load("Unit/LifetimeTests.cs").konst("Waiting").to_string()
}

fn count_of(script: &(dyn ASLScript + 'static)) -> i64 {
    number(&script.call("count", &[]).unwrap_or_else(|e| panic!("{e}")))
}

#[test]
fn a_disposed_script_with_timers_waiting_lets_go_of_them() {
    fact("LifetimeTests.ADisposedScriptWithTimersWaitingLetsGoOfThem", || {
        let before = ASLRuntime::live();
        {
            let script = plain(&waiting());
            call(&**script, "start", &[]);
            let mut i = 0;
            while i < 5 && count_of(&**script) == 0 {
                std::thread::sleep(Duration::from_millis(2));
                script.run_event_loop().unwrap();
                i += 1;
            }

            assert!(count_of(&**script) > 0);
        }

        ASLRuntime::collect();
        assert!(ASLRuntime::live() - before < 64 * 1024, "{} bytes still held", ASLRuntime::live() - before);
    });
}

#[test]
fn a_disposed_script_refuses_what_comes_after() {
    fact("LifetimeTests.ADisposedScriptRefusesWhatComesAfter", || {
        let script = support::forge(&waiting(), ASLOptions::new()).unwrap();
        call(&*script, "start", &[]);
        script.dispose();
        refused_as_disposed("call", || script.call("count", &[]));
        let _ = panicked(|| script.run_event_loop());
        script.dispose();
    });
}

#[test]
fn one_script_ending_leaves_another_running() {
    fact("LifetimeTests.OneScriptEndingLeavesAnotherRunning", || {
        let stays = plain(&waiting());
        let goes = support::forge(&waiting(), ASLOptions::new()).unwrap();
        call(&**stays, "start", &[]);
        call(&*goes, "start", &[]);
        goes.dispose();
        ASLRuntime::collect();

        let mut ran = 0;
        let mut i = 0;
        while i < 50 && ran < 3 {
            std::thread::sleep(Duration::from_millis(2));
            stays.run_event_loop().unwrap();
            ran = count_of(&**stays);
            i += 1;
        }

        assert!(ran >= 3, "the one left ran {ran} times");
    });
}

#[test]
fn a_promise_that_never_settles_is_said_so() {
    fact("LifetimeTests.APromiseThatNeverSettlesIsSaidSo", || {
        let script = plain(
            r#"import { Promise } from System;
async function wait(): Promise<int> { await new Promise<int>((resolve, reject) => { }); return 1; }
return wait();"#,
        );
        // The C#'s InvalidOperationException
        let said = panicked(|| {
            let ran = script.run(&[]).unwrap();
            script.run_until_settled(ran)
        });
        assert!(said.as_deref().is_some_and(|s| s.contains("never settles")), "{said:?}");
    });
}

#[test]
fn recursion_past_the_stack_is_caught_and_the_script_goes_on() {
    fact("LifetimeTests.RecursionPastTheStackIsCaughtAndTheScriptGoesOn", || {
        let script = plain(
            r#"import { Exception, StackOverflowException } from System;
function down(n: int): int { return n == 0 ? 0 : 1 + down(n - 1); }
function deep(n: int): int { try { return down(n); } catch (StackOverflowException e) { return -1; } }
return deep(1000) + " " + deep(100000000) + " " + down(500) + " " + deep(100000000);"#,
        );
        assert_eq!(ran(&**script), "1000 -1 500 -1");
    });
}

#[test]
fn recursion_past_the_stack_uncaught_is_an_exception_for_the_host() {
    fact("LifetimeTests.RecursionPastTheStackUncaughtIsAnExceptionForTheHost", || {
        let script = plain(
            r#"function down(n: int): int { return n == 0 ? 0 : 1 + down(n - 1); }
return down(100000000);"#,
        );
        match script.run(&[]) {
            Ok(v) => panic!("it returned {:?}", v.map(|v| show(&v))),
            Err(e) => assert!(e.message().contains("StackOverflow"), "{}", e.message()),
        }
    });
}

// ---- ForeignTests

struct Counter {
    value: Cell<i32>,
}

impl Counter {
    fn add(&self, amount: i32) {
        self.value.set(self.value.get() + amount);
    }
}

thread_local! {
    static ONE: HostObject = Rc::new(Counter { value: Cell::new(0) });
}

fn one() -> Rc<Counter> {
    ONE.with(|one| one.clone()).downcast::<Counter>().ok().unwrap()
}

// The script on Forge, the host's Counter bound to it
fn foreign_run(body: &str) -> String {
    let file = CsFile::load("Unit/ForeignTests.cs");
    RuntimeLayout::clear();
    Layout::clear();
    let mut options = named("script.asl");
    options.sources = vec![Rc::new(SourceFile::new("host.asl", file.konst("HostDeclarations").to_string()))];
    let script = forged(
        &format!(
            "module Example\n{{\n    public static class Program\n    {{\n        public static function run(): string\n        {{\n            {body}\n        }}\n    }}\n}}"
        ),
        options,
    );
    Foreign::<Counter>::new(script.host(), "Host.Counter")
        .get("value", |c| Ok(Value::int(c.value.get() as i64)))
        .set("value", |c, v| {
            c.value.set(v.bits() as i32);
            Ok(())
        })
        .method("add", 1, |c, a| {
            c.add(a[0].bits() as i32);
            Ok(Value::default())
        })
        .shown_as(|c| format!("Counter({})", c.value.get()))
        .r#static("one", 0, |_| Ok(ONE.with(|one| Foreign::of(Some(one)))))
        .r#static("none", 0, |_| Ok(Foreign::of(None)))
        .r#static("fresh", 0, |_| {
            let made: HostObject = Rc::new(Counter { value: Cell::new(0) });
            Ok(Foreign::of(Some(&made)))
        });
    match script.run(&[]) {
        Ok(Some(v)) => v.downcast_ref::<String>().cloned().unwrap_or_default(),
        Ok(None) => String::new(),
        Err(e) => panic!("it threw: {}", e.message()),
    }
}

#[test]
fn a_script_writes_through_to_the_hosts_object() {
    fact("ForeignTests.AScriptWritesThroughToTheHostsObject", || {
        one().value.set(0);
        assert_eq!(
            foreign_run(
                r#"let c: Host.Counter = Host.Counter.one();
c.value = 7;
c.add(4);
return "" + c.value;"#
            ),
            "11"
        );

        // The point: the object the test is holding changed, not a copy of it.
        assert_eq!(one().value.get(), 11);
    });
}

#[test]
fn the_same_object_handed_over_twice_is_the_same_reference() {
    fact("ForeignTests.TheSameObjectHandedOverTwiceIsTheSameReference", || {
        assert_eq!(
            foreign_run(
                r#"let a: Host.Counter = Host.Counter.one();
let b: Host.Counter = Host.Counter.one();
return a == b ? "yes" : "no";"#
            ),
            "yes"
        );
    });
}

#[test]
fn an_object_that_is_not_there_is_null() {
    fact("ForeignTests.AnObjectThatIsNotThereIsNull", || {
        assert_eq!(
            foreign_run(
                r#"let missing: Host.Counter = Host.Counter.none();
return missing == null ? "yes" : "no";"#
            ),
            "yes"
        );
    });
}

// The C# host object's own `ToString()`; a Rust host object (a `dyn Any`) has none, so the host says it through
// the binding (`Foreign::shown_as`)
#[test]
fn the_host_says_what_its_object_prints_as() {
    fact("ForeignTests.TheHostSaysWhatItsObjectPrintsAs", || {
        one().value.set(3);
        assert_eq!(
            foreign_run(
                r#"let c: Host.Counter = Host.Counter.one();
return "" + c;"#
            ),
            "Counter(3)"
        );
    });
}

#[test]
fn a_getter_and_its_setter_are_not_the_same_binding() {
    fact("ForeignTests.AGetterAndItsSetterAreNotTheSameBinding", || {
        // Both are `Host.Counter.value`; only the argument count tells them apart, and reading one
        // bound by name alone would run the setter and answer nothing.
        one().value.set(41);
        assert_eq!(
            foreign_run(
                r#"let c: Host.Counter = Host.Counter.one();
return "" + c.value;"#
            ),
            "41"
        );
    });
}

#[test]
fn forge_lets_go_of_host_objects_no_script_holds() {
    fact("ForeignTests.ForgeLetsGoOfHostObjectsNoScriptHolds", || {
        // Two thousand objects made by the host and dropped by the script; collecting every few
        // kilobytes, the table of held objects has to stay small rather than keep them all
        let _forced = Forced::at(4096);
        assert_eq!(
            foreign_run(
                r#"let last: int = 0;
for (let i = 0; i < 2000; i = i + 1)
{
    const c = Host.Counter.fresh();
    c.add(i);
    last = c.value;
}

return "" + last;"#
            ),
            "1999"
        );
        assert!(ForgeForeign::held() < 1000, "{} host objects still held", ForgeForeign::held());
    });
}
