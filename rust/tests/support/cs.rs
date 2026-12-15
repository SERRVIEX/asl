//! Reads the C# test files of `csharp/Tests` at test time: their string constants, the case
//! dictionaries (`["name"] = ("expected", """source"""),`) and `[InlineData(...)]` rows, so the Rust
//! tests run the very cases the C# ones do.

use std::collections::HashMap;
use std::path::PathBuf;

/// The C# tests, `csharp/Tests` beside this implementation; `ASL_CSHARP_TESTS` when set.
pub fn tests_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("ASL_CSHARP_TESTS") {
        return PathBuf::from(dir);
    }

    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../csharp/Tests")
}

/// The C# implementation: `csharp` beside this one.
pub fn csharp_dir() -> PathBuf {
    tests_dir().join("..")
}

/// A host can opt into the bridge contract tests by supplying its implementation.
pub fn bridge_path() -> Option<PathBuf> {
    std::env::var_os("ASL_TEST_BRIDGE").filter(|path| !path.is_empty()).map(PathBuf::from)
}

#[derive(Clone, Debug, PartialEq)]
pub enum Val {
    Str(String),
    /// Anything else, as its C# text (a number, `true`, `null`, an identifier...).
    Raw(String),
    Tuple(Vec<Val>),
    List(Vec<Val>),
}

impl Val {
    pub fn str(&self) -> &str {
        match self {
            Val::Str(s) => s,
            Val::Raw(s) => s,
            _ => panic!("not a string: {self:?}"),
        }
    }

    /// The value as C#'s `ToString()` of the literal would be.
    pub fn shown(&self) -> Option<String> {
        match self {
            Val::Str(s) => Some(s.clone()),
            Val::Raw(r) if r == "null" => None,
            Val::Raw(r) if r == "true" => Some("True".into()),
            Val::Raw(r) if r == "false" => Some("False".into()),
            Val::Raw(r) => {
                let t = r.trim_end_matches(['L', 'd', 'f', 'D', 'F', 'm', 'M', 'u', 'U']).replace('_', "");
                if t.contains(['.', 'e', 'E']) && !t.starts_with("0x") {
                    if let Ok(n) = t.parse::<f64>() {
                        return Some(super::real(n, 17));
                    }
                }
                Some(t)
            }
            other => Some(format!("{other:?}")),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Str(String),
    Ident(String),
    Num(String),
    Punct(char),
}

pub struct CsFile {
    pub consts: HashMap<String, String>,
    pub dicts: HashMap<String, Vec<(String, Vec<Val>)>>,
    /// `[InlineData(...)]` rows by the method they are for.
    pub inline: Vec<(String, Vec<Val>)>,
    toks: Vec<Tok>,
}

/// A `[Fact]` that forges one source and compares what `Run()` gave with one text.
#[derive(Clone, Debug)]
pub struct Fact {
    pub method: String,
    pub source: String,
    pub file_name: Option<String>,
    pub expected: String,
    /// Whether the run was `RunUntilSettled`.
    pub settled: bool,
    /// Whether the comparison normalised line endings and trailing space.
    pub trimmed: bool,
    /// Whether it must not compile, `expected` what the error says (anything when empty).
    pub compile_error: bool,
    /// Whether running it throws, `expected` the exception's code (`ASL807`).
    pub throws: bool,
}

/// What a `[Fact]` that calls into its script by name does, as far as these steps can say it.
#[derive(Clone, Debug)]
pub enum Step {
    /// `script.Call("Name", args)`, its answer kept as text when `into` names a variable.
    Call { name: String, args: Vec<Val>, into: Option<String> },
    /// `Assert.Contains(text, var)` (or `DoesNotContain`, `!contains`), `Assert.Equal(text, var)`.
    Check { kind: &'static str, text: String, of: String },
}

#[derive(Clone, Debug)]
pub struct CallFact {
    pub method: String,
    pub source: String,
    pub file_name: Option<String>,
    pub steps: Vec<Step>,
}

impl Fact {
    fn compile(mut self) -> Fact {
        self.compile_error = true;
        self
    }
}

impl CsFile {
    pub fn load(relative: &str) -> CsFile {
        let path = tests_dir().join(relative);
        let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        CsFile::parse(&text)
    }

    pub fn dict(&self, name: &str) -> &[(String, Vec<Val>)] {
        self.dicts.get(name).map(|d| d.as_slice()).unwrap_or_else(|| panic!("no dictionary {name}"))
    }

    pub fn konst(&self, name: &str) -> &str {
        self.consts.get(name).map(|s| s.as_str()).unwrap_or_else(|| panic!("no const {name}"))
    }

    pub fn rows(&self, method: &str) -> Vec<&Vec<Val>> {
        self.inline.iter().filter(|(m, _)| m == method).map(|(_, r)| r).collect()
    }

    /// Every string literal of a test method's body, each alone, in the order written (none joined by `+`, a
    /// `$"..."` one with its holes as written, a local const's literal where it is declared): from its name to
    /// the next `[Fact]` or `[Theory]`.
    pub fn literals_in(&self, method: &str) -> Vec<String> {
        let toks = &self.toks;
        let start = (1..toks.len())
            .find(|&i| toks[i] == Tok::Ident(method.into()) && toks.get(i + 1) == Some(&Tok::Punct('(')) && toks[i - 1] == Tok::Ident("void".into()))
            .unwrap_or_else(|| panic!("no method {method}"));
        let end = (start..toks.len())
            .find(|&i| toks[i] == Tok::Punct('[') && matches!(toks.get(i + 1), Some(Tok::Ident(n)) if n == "Fact" || n == "Theory"))
            .unwrap_or(toks.len());
        toks[start..end].iter().filter_map(|t| if let Tok::Str(s) = t { Some(s.clone()) } else { None }).collect()
    }

    pub fn parse(text: &str) -> CsFile {
        let toks = lex(text);
        let mut file = CsFile { consts: HashMap::new(), dicts: HashMap::new(), inline: Vec::new(), toks: Vec::new() };
        let mut pending_rows: Vec<Vec<Val>> = Vec::new();
        let mut i = 0;
        while i < toks.len() {
            // const string NAME = expr;
            if toks[i] == Tok::Ident("const".into()) && toks.get(i + 1) == Some(&Tok::Ident("string".into())) {
                if let (Some(Tok::Ident(name)), Some(Tok::Punct('='))) = (toks.get(i + 2), toks.get(i + 3)) {
                    let mut j = i + 4;
                    let v = value(&toks, &mut j, &file.consts);
                    if let Val::Str(s) = v {
                        file.consts.insert(name.clone(), s);
                    }
                    i = j;
                    continue;
                }
            }
            // Dictionary<...> NAME = new() { entries }   (also `NAME => new()`)
            if toks[i] == Tok::Ident("Dictionary".into()) {
                // skip the generic arguments
                let mut j = i + 1;
                if toks.get(j) == Some(&Tok::Punct('<')) {
                    let mut depth = 0;
                    while j < toks.len() {
                        match toks[j] {
                            Tok::Punct('<') => depth += 1,
                            Tok::Punct('>') => {
                                depth -= 1;
                                if depth == 0 {
                                    j += 1;
                                    break;
                                }
                            }
                            _ => {}
                        }
                        j += 1;
                    }
                }
                if let (Some(Tok::Ident(name)), Some(Tok::Punct('='))) = (toks.get(j), toks.get(j + 1)) {
                    let name = name.clone();
                    let mut k = j + 2;
                    if toks.get(k) == Some(&Tok::Ident("new".into())) && toks.get(k + 1) == Some(&Tok::Punct('(')) && toks.get(k + 3) == Some(&Tok::Punct('{')) {
                        k += 4;
                        let mut entries = Vec::new();
                        while k < toks.len() && toks[k] != Tok::Punct('}') {
                            // ["name"] = ( ... ),
                            if toks[k] == Tok::Punct('[') {
                                let key = match &toks[k + 1] {
                                    Tok::Str(s) => s.clone(),
                                    other => panic!("key {other:?}"),
                                };
                                k += 3; // [ "k" ]
                                assert_eq!(toks[k], Tok::Punct('='));
                                k += 1;
                                let v = value(&toks, &mut k, &file.consts);
                                let items = match v {
                                    Val::Tuple(items) => items,
                                    other => vec![other],
                                };
                                entries.push((key, items));
                                if toks.get(k) == Some(&Tok::Punct(',')) {
                                    k += 1;
                                }
                            } else {
                                k += 1;
                            }
                        }
                        file.dicts.insert(name, entries);
                        i = k + 1;
                        continue;
                    }
                }
            }
            // [InlineData(args)]
            if toks[i] == Tok::Punct('[') && toks.get(i + 1) == Some(&Tok::Ident("InlineData".into())) {
                let mut j = i + 2;
                let v = value(&toks, &mut j, &file.consts);
                pending_rows.push(match v {
                    Val::Tuple(items) => items,
                    other => vec![other],
                });
                i = j;
                continue;
            }
            // the method the rows are for
            if !pending_rows.is_empty() && toks[i] == Tok::Ident("void".into()) || !pending_rows.is_empty() && toks[i] == Tok::Ident("async".into()) {
                let mut j = i + 1;
                while let Some(Tok::Ident(n)) = toks.get(j) {
                    if toks.get(j + 1) == Some(&Tok::Punct('(')) {
                        for row in pending_rows.drain(..) {
                            file.inline.push((n.clone(), row));
                        }
                        break;
                    }
                    j += 1;
                }
            }
            i += 1;
        }
        file.toks = toks;
        file
    }

    /// The string values written in a method's body, in order, its local consts' declarations among them (literals
    /// joined by `+` are one, a const is its text): what a test that checks more than one shape can say reads its sources and expectations from.
    pub fn strings_of(&self, method: &str) -> Vec<String> {
        let toks = &self.toks;
        let Some(start) = (0..toks.len().saturating_sub(2)).find(|&i| {
            // the declaration: its return type (a name, a generic's `>`, a nullable's `?`) before it
            (matches!(&toks[i], Tok::Ident(v) if v != "new" && v != "return") || toks[i] == Tok::Punct('>') || toks[i] == Tok::Punct('?'))
                && toks[i + 1] == Tok::Ident(method.into())
                && toks[i + 2] == Tok::Punct('(')
        }) else {
            panic!("no method {method}")
        };
        let end = (start..toks.len())
            .find(|&i| toks[i] == Tok::Punct('[') && matches!(toks.get(i + 1), Some(Tok::Ident(n)) if n == "Fact" || n == "Theory"))
            .unwrap_or(toks.len());
        let mut out = Vec::new();
        let mut i = start;
        while i < end {
            if matches!(toks[i], Tok::Str(_)) {
                if let Val::Str(s) = value(toks, &mut i, &self.consts) {
                    out.push(s);
                }
                continue;
            }
            i += 1;
        }
        out
    }

    /// The rows of a `TheoryData<...> NAME => new() { { a, b }, ... }` (or of one value a row: `[a, b]`).
    pub fn theory_data(&self, name: &str) -> Vec<Vec<Val>> {
        let toks = &self.toks;
        let Some(at) = (0..toks.len().saturating_sub(2)).find(|&i| toks[i] == Tok::Ident(name.into()) && toks[i + 1] == Tok::Punct('=') && toks[i + 2] == Tok::Punct('>'))
        else {
            panic!("no theory data {name}")
        };
        let mut i = at + 3;
        if toks.get(i) == Some(&Tok::Ident("new".into())) {
            i += 3; // new ( )
            assert_eq!(toks[i], Tok::Punct('{'));
            i += 1;
            let mut rows = Vec::new();
            while toks[i] != Tok::Punct('}') {
                if toks[i] == Tok::Punct('{') {
                    i += 1;
                    rows.push(list(toks, &mut i, '}', &self.consts));
                } else {
                    i += 1;
                }
            }
            rows
        } else {
            assert_eq!(toks[i], Tok::Punct('['));
            i += 1;
            list(toks, &mut i, ']', &self.consts).into_iter().map(|v| vec![v]).collect()
        }
    }

    /// The file's `[Fact]`s of the one shape: `ASLScript.Forge(source, ...)` then
    /// `Assert.Equal(expected, ...Run()...)`.
    /// The `[Fact]`s that forge one source and then call into it by name: the calls and the checks on what they
    /// answered, up to the first statement these steps cannot say (a split, a regex, a host binding).
    pub fn call_facts(&self) -> Vec<CallFact> {
        let toks = &self.toks;
        let starts: Vec<usize> = (0..toks.len())
            .filter(|&i| toks[i] == Tok::Punct('[') && matches!(toks.get(i + 1), Some(Tok::Ident(n)) if n == "Fact" || n == "Theory"))
            .collect();
        let mut out = Vec::new();
        for (n, &start) in starts.iter().enumerate() {
            if toks[start + 1] != Tok::Ident("Fact".into()) {
                continue;
            }
            let end = starts.get(n + 1).copied().unwrap_or(toks.len());
            let range = &toks[start..end];
            let ident = |i: usize, s: &str| range.get(i) == Some(&Tok::Ident(s.into()));
            let punct = |i: usize, c: char| range.get(i) == Some(&Tok::Punct(c));
            if range.contains(&Tok::Ident("Bind".into())) || range.contains(&Tok::Ident("Foreign".into())) {
                continue;
            }
            let Some(method) = (0..range.len()).find_map(|i| match (&range[i], range.get(i + 1), range.get(i + 2)) {
                (Tok::Ident(v), Some(Tok::Ident(name)), Some(Tok::Punct('('))) if v == "void" => Some(name.clone()),
                _ => None,
            }) else {
                continue;
            };
            let Some(forge) = (0..range.len()).find(|&i| ident(i, "Forge") && punct(i + 1, '(')) else { continue };
            let mut j = forge + 2;
            let Val::Str(source) = value(range, &mut j, &self.consts) else { continue };
            let mut file_name = None;
            while j + 2 < range.len() && !punct(j, ';') {
                if ident(j, "FileName") {
                    if let Tok::Str(f) = &range[j + 2] {
                        file_name = Some(f.clone());
                    }
                }
                j += 1;
            }
            j += 1;
            // `script.Call[<T>](args)`: the call's name and arguments, `at` past it (and past `.ReplaceLineEndings(..)`)
            let call_at = |at: &mut usize| -> Option<(String, Vec<Val>)> {
                let mut i = *at;
                if !(ident(i, "script") && punct(i + 1, '.') && ident(i + 2, "Call")) {
                    return None;
                }
                i += 3;
                if punct(i, '<') {
                    while !punct(i, '>') {
                        i += 1;
                    }
                    i += 1;
                }
                if !punct(i, '(') {
                    return None;
                }
                i += 1;
                let args = list(range, &mut i, ')', &self.consts);
                if punct(i, '.') && ident(i + 1, "ReplaceLineEndings") {
                    i += 2;
                    let _ = value(range, &mut i, &self.consts);
                }
                let name = match args.first() {
                    Some(Val::Str(n)) => n.clone(),
                    _ => return None,
                };
                *at = i;
                Some((name, args[1..].to_vec()))
            };
            let mut steps = Vec::new();
            let mut temp = 0;
            while j < range.len() {
                // string x = script.Call<string>(...)...;
                if (ident(j, "string") || ident(j, "var")) && matches!(range.get(j + 1), Some(Tok::Ident(_))) && punct(j + 2, '=') {
                    let Tok::Ident(var) = &range[j + 1] else { unreachable!() };
                    let mut k = j + 3;
                    match call_at(&mut k) {
                        Some((name, args)) if punct(k, ';') => {
                            steps.push(Step::Call { name, args, into: Some(var.clone()) });
                            j = k + 1;
                            continue;
                        }
                        _ => break,
                    }
                }
                // script.Call(...);
                if ident(j, "script") {
                    let mut k = j;
                    match call_at(&mut k) {
                        Some((name, args)) if punct(k, ';') => {
                            steps.push(Step::Call { name, args, into: None });
                            j = k + 1;
                            continue;
                        }
                        _ => break,
                    }
                }
                // Assert.Contains / DoesNotContain / Equal (text, var or a call)
                if ident(j, "Assert") && punct(j + 1, '.') {
                    let kind = match &range[j + 2] {
                        Tok::Ident(k) if k == "Contains" => "contains",
                        Tok::Ident(k) if k == "DoesNotContain" => "lacks",
                        Tok::Ident(k) if k == "Equal" => "equal",
                        _ => break,
                    };
                    let mut k = j + 4;
                    let text = match value(range, &mut k, &self.consts) {
                        Val::Str(t) => t,
                        _ => break,
                    };
                    if !punct(k, ',') {
                        break;
                    }
                    k += 1;
                    let of = if let Some((name, args)) = call_at(&mut k) {
                        temp += 1;
                        let var = format!("$call{temp}");
                        steps.push(Step::Call { name, args, into: Some(var.clone()) });
                        var
                    } else if let Some(Tok::Ident(var)) = range.get(k) {
                        k += 1;
                        var.clone()
                    } else {
                        break;
                    };
                    if !(punct(k, ')') && punct(k + 1, ';')) {
                        break;
                    }
                    steps.push(Step::Check { kind, text, of });
                    j = k + 2;
                    continue;
                }
                if punct(j, '}') {
                    break;
                }
                break;
            }
            if steps.iter().any(|s| matches!(s, Step::Check { .. })) {
                out.push(CallFact { method, source, file_name, steps });
            }
        }
        out
    }

    pub fn facts(&self) -> Vec<Fact> {
        self.facts_with(&[])
    }

    /// The facts, also those that make their script through one of the file's helpers: its name, what it puts
    /// before the source, and whether it runs it until settled.
    pub fn facts_with(&self, helpers: &[(&str, String, bool)]) -> Vec<Fact> {
        let toks = &self.toks;
        let starts: Vec<usize> = (0..toks.len())
            .filter(|&i| toks[i] == Tok::Punct('[') && matches!(toks.get(i + 1), Some(Tok::Ident(n)) if n == "Fact" || n == "Theory"))
            .collect();
        let mut facts = Vec::new();
        for (n, &start) in starts.iter().enumerate() {
            if toks[start + 1] != Tok::Ident("Fact".into()) {
                continue;
            }
            let end = starts.get(n + 1).copied().unwrap_or(toks.len());
            let range = &toks[start..end];
            let Some(method) = (0..range.len()).find_map(|i| match (&range[i], range.get(i + 1), range.get(i + 2)) {
                (Tok::Ident(v), Some(Tok::Ident(name)), Some(Tok::Punct('('))) if v == "void" => Some(name.clone()),
                _ => None,
            }) else {
                continue;
            };
            // the locals first, then the file's
            let mut scope = self.consts.clone();
            let mut i = 0;
            while i + 3 < range.len() {
                if range[i] == Tok::Ident("const".into()) && range[i + 1] == Tok::Ident("string".into()) {
                    if let (Tok::Ident(name), Tok::Punct('=')) = (&range[i + 2], &range[i + 3]) {
                        let mut j = i + 4;
                        if let Val::Str(v) = value(range, &mut j, &scope) {
                            scope.insert(name.clone(), v);
                        }
                        i = j;
                        continue;
                    }
                }
                i += 1;
            }
            let has_anywhere = |name: &str| range.contains(&Tok::Ident(name.into()));
            // a fact that binds the host, calls in by name or makes several scripts in a loop is more than these can say
            if has_anywhere("Bind") || has_anywhere("Foreign") || has_anywhere("Call") || has_anywhere("RunEventLoop") || has_anywhere("for") {
                continue;
            }
            // the calls that make a script: `ASLScript.Forge(source, ...)` or one of the file's helpers
            let calls: Vec<(usize, Option<&(&str, String, bool)>)> = (0..range.len())
                .filter_map(|i| match (&range[i], range.get(i + 1)) {
                    (Tok::Ident(n), Some(Tok::Punct('('))) if n == "Forge" => Some((i, None)),
                    (Tok::Ident(n), Some(Tok::Punct('(')))
                        if i > 0 && range[i - 1] != Tok::Punct('.') && range.get(i + 2) != Some(&Tok::Punct(')')) =>
                    {
                        helpers.iter().find(|h| h.0 == n.as_str()).map(|h| (i, Some(h)))
                    }
                    _ => None,
                })
                .collect();
            let made = |at: usize| -> Option<(String, Option<String>, Option<bool>)> {
                let (_, helper) = calls.iter().find(|(i, _)| *i == at)?;
                let mut j = at + 2;
                let Val::Str(source) = value(range, &mut j, &scope) else { return None };
                let mut file_name = None;
                let mut k = j;
                while k + 2 < range.len() && range[k] != Tok::Punct(';') {
                    if range[k] == Tok::Ident("FileName".into()) {
                        if let Tok::Str(f) = &range[k + 2] {
                            file_name = Some(f.clone());
                        }
                    }
                    k += 1;
                }
                Some(match helper {
                    Some((_, prefix, settled)) => (format!("{prefix}{source}"), file_name, Some(*settled)),
                    None => (source, file_name, None),
                })
            };
            // one that must not compile
            if has_anywhere("ASLCompileException") {
                let Some(&(at, _)) = calls.first() else { continue };
                let Some((source, file_name, _)) = made(at) else { continue };
                let says = (at..range.len().saturating_sub(4))
                    .find(|&i| range[i] == Tok::Ident("Assert".into()) && range[i + 2] == Tok::Ident("Contains".into()))
                    .and_then(|i| {
                        let mut j = i + 4;
                        match value(range, &mut j, &scope) {
                            Val::Str(s) => Some(s),
                            _ => None,
                        }
                    });
                facts.push(Fact { method, source, file_name, expected: says.unwrap_or_default(), settled: false, trimmed: false, compile_error: false, throws: false }.compile());
                continue;
            }
            // each `Assert.Equal(expected, what)`: of the call inside it, else of the last one before it
            let asserts: Vec<usize> = (0..range.len().saturating_sub(3))
                .filter(|&i| range[i] == Tok::Ident("Assert".into()) && range[i + 2] == Tok::Ident("Equal".into()) && range[i + 3] == Tok::Punct('('))
                .collect();
            let mut n = 0;
            for assert in asserts {
                let mut j = assert + 4;
                let Some(expected) = value(range, &mut j, &scope).shown() else { continue };
                let from = j;
                let mut depth = 0;
                while j < range.len() {
                    match &range[j] {
                        Tok::Punct('(') => depth += 1,
                        Tok::Punct(')') => {
                            if depth == 0 {
                                break;
                            }
                            depth -= 1;
                        }
                        _ => {}
                    }
                    j += 1;
                }
                let rest = &range[from..j];
                let has = |name: &str| rest.contains(&Tok::Ident(name.into()));
                if has("Replace") {
                    continue;
                }
                let inside = calls.iter().find(|(i, _)| (from..j).contains(i)).map(|(i, _)| *i);
                let before = calls.iter().rev().find(|(i, _)| *i < assert).map(|(i, _)| *i);
                let throws = has("Code");
                let at = match inside {
                    Some(at) => at,
                    None if has("Run") || throws || has("said") => match before {
                        Some(at) => at,
                        None => continue,
                    },
                    None => continue,
                };
                let Some((source, file_name, settled_by)) = made(at) else { continue };
                let settled = settled_by.unwrap_or_else(|| has_anywhere("RunUntilSettled"));
                let name = if n == 0 { method.clone() } else { format!("{method}#{n}") };
                n += 1;
                facts.push(Fact { method: name, source, file_name, expected, settled, trimmed: has("TrimEnd") || has("Trim"), compile_error: false, throws });
            }
        }
        facts
    }
}

// A value: string literals (and consts) joined by `+`, tuples, `[...]` lists, anything else raw
fn value(toks: &[Tok], i: &mut usize, consts: &HashMap<String, String>) -> Val {
    let first = atom(toks, i, consts);
    let mut acc = first;
    while toks.get(*i) == Some(&Tok::Punct('+')) {
        *i += 1;
        let next = atom(toks, i, consts);
        acc = match (acc, next) {
            (Val::Str(a), Val::Str(b)) => Val::Str(a + &b),
            (Val::Str(a), Val::Raw(b)) => Val::Str(a + &b),
            (a, b) => Val::Raw(format!("{a:?}+{b:?}")),
        };
    }
    acc
}

fn atom(toks: &[Tok], i: &mut usize, consts: &HashMap<String, String>) -> Val {
    match toks.get(*i) {
        Some(Tok::Str(s)) => {
            *i += 1;
            Val::Str(s.clone())
        }
        Some(Tok::Punct('(')) => {
            *i += 1;
            let items = list(toks, i, ')', consts);
            if items.len() == 1 {
                // a parenthesised value stays a tuple of one: the caller unwraps
                Val::Tuple(items)
            } else {
                Val::Tuple(items)
            }
        }
        Some(Tok::Punct('[')) => {
            *i += 1;
            Val::List(list(toks, i, ']', consts))
        }
        Some(Tok::Punct('-')) => {
            *i += 1;
            match atom(toks, i, consts) {
                Val::Raw(r) => Val::Raw(format!("-{r}")),
                other => other,
            }
        }
        Some(Tok::Num(n)) => {
            *i += 1;
            Val::Raw(n.clone())
        }
        Some(Tok::Ident(name))
            if name == "new" && toks.get(*i + 1) == Some(&Tok::Punct('[')) && toks.get(*i + 2) == Some(&Tok::Punct(']')) && toks.get(*i + 3) == Some(&Tok::Punct('{')) =>
        {
            // new[] { a, b }: a list
            *i += 4;
            Val::List(list(toks, i, '}', consts))
        }
        Some(Tok::Ident(name)) => {
            // new X(...), a call, a member path: taken whole
            let mut text = String::new();
            let mut depth = 0;
            while let Some(t) = toks.get(*i) {
                match t {
                    Tok::Punct('(') | Tok::Punct('[') | Tok::Punct('{') => depth += 1,
                    Tok::Punct(')') | Tok::Punct(']') | Tok::Punct('}') => {
                        if depth == 0 {
                            break;
                        }
                        depth -= 1;
                    }
                    Tok::Punct(',') | Tok::Punct('+') if depth == 0 => break,
                    _ => {}
                }
                match t {
                    Tok::Ident(s) | Tok::Num(s) => {
                        if !text.is_empty() && text.ends_with(|c: char| c.is_alphanumeric()) {
                            text.push(' ');
                        }
                        text.push_str(s)
                    }
                    Tok::Str(s) => text.push_str(&format!("{s:?}")),
                    Tok::Punct(c) => text.push(*c),
                }
                *i += 1;
            }
            if let Some(c) = consts.get(name.as_str()) {
                // the const itself, or it with its line endings made one (`Expected.ReplaceLineEndings("\n").TrimEnd()`)
                if text == *name || text.starts_with(&format!("{name}.ReplaceLineEndings")) {
                    return Val::Str(c.clone());
                }
            }
            Val::Raw(text)
        }
        other => panic!("unexpected {other:?}"),
    }
}

fn list(toks: &[Tok], i: &mut usize, close: char, consts: &HashMap<String, String>) -> Vec<Val> {
    let mut items = Vec::new();
    while toks.get(*i) != Some(&Tok::Punct(close)) {
        let v = value(toks, i, consts);
        // a lone parenthesised value is itself
        items.push(match v {
            Val::Tuple(mut one) if one.len() == 1 => one.remove(0),
            v => v,
        });
        if toks.get(*i) == Some(&Tok::Punct(',')) {
            *i += 1;
        }
    }
    *i += 1;
    items
}

fn lex(text: &str) -> Vec<Tok> {
    let s: Vec<char> = text.replace("\r\n", "\n").chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < s.len() {
        let c = s[i];
        if c.is_whitespace() {
            i += 1;
        } else if c == '/' && s.get(i + 1) == Some(&'/') {
            while i < s.len() && s[i] != '\n' {
                i += 1;
            }
        } else if c == '/' && s.get(i + 1) == Some(&'*') {
            i += 2;
            while i + 1 < s.len() && !(s[i] == '*' && s[i + 1] == '/') {
                i += 1;
            }
            i += 2;
        } else if c == '"' || (c == '@' && s.get(i + 1) == Some(&'"')) || (c == '$' && matches!(s.get(i + 1), Some('"') | Some('$') | Some('@'))) {
            // count `$`s and `@`
            let mut dollars = 0;
            let mut verbatim = false;
            while s[i] == '$' || s[i] == '@' {
                if s[i] == '$' {
                    dollars += 1;
                } else {
                    verbatim = true;
                }
                i += 1;
            }
            let mut quotes = 0;
            while s.get(i + quotes) == Some(&'"') {
                quotes += 1;
            }
            if quotes >= 3 {
                i += quotes;
                let start = i;
                // find the closing run of the same number of quotes
                loop {
                    if (0..quotes).all(|k| s.get(i + k) == Some(&'"')) {
                        break;
                    }
                    i += 1;
                }
                let body: String = s[start..i].iter().collect();
                i += quotes;
                out.push(Tok::Str(raw(&body, dollars)));
            } else if quotes == 2 && !verbatim && dollars == 0 {
                i += 2;
                out.push(Tok::Str(String::new()));
            } else {
                i += 1;
                let mut v = String::new();
                loop {
                    let ch = s[i];
                    if verbatim {
                        if ch == '"' {
                            if s.get(i + 1) == Some(&'"') {
                                v.push('"');
                                i += 2;
                                continue;
                            }
                            i += 1;
                            break;
                        }
                        v.push(ch);
                        i += 1;
                    } else {
                        if ch == '"' {
                            i += 1;
                            break;
                        }
                        if ch == '\\' {
                            let e = s[i + 1];
                            i += 2;
                            match e {
                                'n' => v.push('\n'),
                                't' => v.push('\t'),
                                'r' => v.push('\r'),
                                '0' => v.push('\0'),
                                'u' => {
                                    let hex: String = s[i..i + 4].iter().collect();
                                    v.push(char::from_u32(u32::from_str_radix(&hex, 16).unwrap()).unwrap_or('\u{FFFD}'));
                                    i += 4;
                                }
                                other => v.push(other),
                            }
                            continue;
                        }
                        if dollars > 0 && (ch == '{' || ch == '}') && s.get(i + 1) == Some(&ch) {
                            v.push(ch);
                            i += 2;
                            continue;
                        }
                        v.push(ch);
                        i += 1;
                    }
                }
                out.push(Tok::Str(v));
            }
        } else if c == '\'' {
            // a char literal
            let mut j = i + 1;
            let mut v = String::new();
            while s[j] != '\'' {
                if s[j] == '\\' {
                    v.push(s[j]);
                    j += 1;
                }
                v.push(s[j]);
                j += 1;
            }
            out.push(Tok::Num(format!("'{v}'")));
            i = j + 1;
        } else if c.is_ascii_digit() || (c == '.' && s.get(i + 1).is_some_and(|d| d.is_ascii_digit())) {
            let start = i;
            while i < s.len() && (s[i].is_ascii_alphanumeric() || s[i] == '.' || s[i] == '_') {
                if s[i] == '.' && !s.get(i + 1).is_some_and(|d| d.is_ascii_digit()) {
                    break;
                }
                i += 1;
            }
            out.push(Tok::Num(s[start..i].iter().collect()));
        } else if c.is_alphabetic() || c == '_' {
            let start = i;
            while i < s.len() && (s[i].is_alphanumeric() || s[i] == '_') {
                i += 1;
            }
            out.push(Tok::Ident(s[start..i].iter().collect()));
        } else {
            out.push(Tok::Punct(c));
            i += 1;
        }
    }
    out
}

// A raw string's text: one line as it is; several with the closing line's indentation taken off
fn raw(body: &str, dollars: usize) -> String {
    let text = if !body.contains('\n') {
        body.to_string()
    } else {
        let mut lines: Vec<&str> = body.split('\n').collect();
        // the first line (after the opening quotes) is empty; the last is the closing indentation
        let last = lines.pop().unwrap();
        let indent = last.len();
        lines.remove(0);
        lines.iter().map(|l| if l.len() >= indent { &l[indent..] } else { l.trim_start() }).collect::<Vec<_>>().join("\n")
    };
    if dollars > 0 {
        // interpolated raw strings are not evaluated: the holes are left as written
        text
    } else {
        text
    }
}

/// What a test method of the file holds, read for a hand-written `[Fact]`: its `const string` locals and its string
/// values in order (each literal or const, `+` chains joined).
impl CsFile {
    fn method_range(&self, method: &str) -> &[Tok] {
        let toks = &self.toks;
        let start = (1..toks.len())
            .find(|&i| toks[i] == Tok::Ident(method.into()) && toks.get(i + 1) == Some(&Tok::Punct('(')) && matches!(&toks[i - 1], Tok::Ident(_)))
            .unwrap_or_else(|| panic!("no method {method}"));
        let end = (start..toks.len())
            .find(|&i| toks[i] == Tok::Punct('[') && matches!(toks.get(i + 1), Some(Tok::Ident(n)) if n == "Fact" || n == "Theory"))
            .unwrap_or(toks.len());
        &toks[start..end]
    }

    /// The method's `const string NAME = ...;` locals, over the file's consts.
    pub fn locals(&self, method: &str) -> HashMap<String, String> {
        let range = self.method_range(method);
        let mut scope = self.consts.clone();
        let mut i = 0;
        while i + 3 < range.len() {
            if range[i] == Tok::Ident("const".into()) && range[i + 1] == Tok::Ident("string".into()) {
                if let (Tok::Ident(name), Tok::Punct('=')) = (&range[i + 2], &range[i + 3]) {
                    let mut j = i + 4;
                    if let Val::Str(v) = value(range, &mut j, &scope) {
                        scope.insert(name.clone(), v);
                    }
                    i = j;
                    continue;
                }
            }
            i += 1;
        }
        scope
    }

    /// A local const of the method (or the file's).
    pub fn local(&self, method: &str, name: &str) -> String {
        self.locals(method).remove(name).unwrap_or_else(|| panic!("no const {name} in {method}"))
    }

    /// The string values the method's body writes, in order, its locals' declarations left out.
    pub fn strings_in(&self, method: &str) -> Vec<String> {
        let range = self.method_range(method);
        let scope = self.locals(method);
        let mut out = Vec::new();
        let mut i = 0;
        while i < range.len() {
            if range[i] == Tok::Ident("const".into()) && range.get(i + 1) == Some(&Tok::Ident("string".into())) {
                while i < range.len() && range[i] != Tok::Punct(';') {
                    i += 1;
                }
                continue;
            }
            let starts = match &range[i] {
                Tok::Str(_) => true,
                Tok::Ident(n) => scope.contains_key(n) && range.get(i + 1) != Some(&Tok::Punct('(')),
                _ => false,
            };
            if starts && i > 0 && range[i - 1] != Tok::Punct('+') {
                let mut j = i;
                if let Val::Str(s) = value(range, &mut j, &scope) {
                    out.push(s);
                    i = j.max(i + 1);
                    continue;
                }
            }
            i += 1;
        }
        out
    }
}
