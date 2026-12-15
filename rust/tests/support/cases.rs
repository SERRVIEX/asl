//! The kinds of case the C# tests check, and the tables of them read from the C# files.

use std::rc::Rc;

use asl::diagnostics::Severity;
use asl::semantics::compilation::Compilation;
use asl::source::SourceFile;

use super::cs::{CallFact, CsFile, Fact, Step, Val};
use super::*;

/// The file's facts that call into their script by name, as cases.
pub fn call_facts(file: &CsFile) -> Vec<(String, CallFact)> {
    file.call_facts().into_iter().map(|f| (f.method.clone(), f)).collect()
}

fn argument(v: &Val) -> Option<asl::runtime::foreign::HostObject> {
    match v {
        Val::Str(s) => Some(Rc::new(s.clone())),
        Val::Raw(r) if r == "true" || r == "false" => Some(Rc::new(r == "true")),
        Val::Raw(r) if r.contains('.') => Some(Rc::new(r.trim_end_matches(['d', 'D']).parse::<f64>().unwrap_or(0.0))),
        Val::Raw(r) => Some(Rc::new(r.parse::<i32>().unwrap_or(0))),
        _ => None,
    }
}

/// Forges the fact's source, makes its calls and checks what they answered.
pub fn check_calls(_name: &str, fact: &CallFact) -> Result<(), String> {
    let script = forge(&fact.source, options(fact.file_name.as_deref().unwrap_or("fact.asl"), &[]))?;
    let mut vars: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    let result = (|| {
        for step in &fact.steps {
            match step {
                Step::Call { name, args, into } => {
                    let args: Vec<_> = args.iter().map(argument).collect();
                    let got = script.call(name, &args).map_err(|e| format!("{name}: {}", e.message()))?;
                    if let Some(var) = into {
                        vars.insert(var.clone(), got.map(|g| show(&g)).unwrap_or_default().replace("\r\n", "\n"));
                    }
                }
                Step::Check { kind, text, of } => {
                    let got = vars.get(of).ok_or_else(|| format!("no {of}"))?;
                    let ok = match *kind {
                        "contains" => got.contains(text.as_str()),
                        "lacks" => !got.contains(text.as_str()),
                        _ => got == text,
                    };
                    if !ok {
                        return Err(format!("{kind} {text:?} failed on:\n{got}"));
                    }
                }
            }
        }
        Ok(())
    })();
    script.dispose();
    result
}

/// What a case is: how it is run and what it must give.
#[derive(Clone)]
pub enum Case {
    /// Forge, run until settled, `?.ToString()` equal to this.
    Settled { source: String, expected: Option<String>, sources: Vec<(String, String)> },
    /// Forge, `Run()` (not settled), equal to this.
    Plain { source: String, expected: Option<String> },
    /// Forge fails, its message containing this (any error when empty).
    CompileError { source: String, says: String },
    /// `ASLScript.Compile` fails, its first error line naming main.asl and this.
    ImportError { source: String, says: String, sources: Vec<(String, String)> },
    /// A `[Fact]`: forge, run, compare.
    Fact(Fact),
    /// A bare compilation (no library), its first error containing this.
    FirstError { source: String, says: String },
}

pub fn check(name: &str, case: &Case) -> Result<(), String> {
    match case {
        Case::Settled { source, expected, sources } => {
            let s: Vec<(&str, &str)> = sources.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
            expect(expected.as_deref(), answer(source, options(&format!("{name}.asl"), &s)))
        }
        Case::Plain { source, expected } => {
            let script = forge(source, options(&format!("{name}.asl"), &[]))?;
            let got = run_plain(&script);
            script.dispose();
            expect(expected.as_deref(), got)
        }
        Case::Fact(f) if f.compile_error => expect_compile_error(&f.expected, &f.source, options(f.file_name.as_deref().unwrap_or("fact.asl"), &[])),
        Case::Fact(f) if f.throws => {
            let script = forge(&f.source, options(f.file_name.as_deref().unwrap_or("fact.asl"), &[]))?;
            let ran = script.run(&[]).and_then(|v| script.run_until_settled(v));
            script.dispose();
            match ran {
                Ok(v) => Err(format!("expected it to throw {}, it gave {:?}", f.expected, v.map(|v| show(&v)))),
                Err(e) if e.code() == f.expected => Ok(()),
                Err(e) => Err(format!("expected {}, threw {} ({})", f.expected, e.code(), e.message())),
            }
        }
        Case::Fact(f) => {
            let script = forge(&f.source, options(f.file_name.as_deref().unwrap_or("fact.asl"), &[]))?;
            let got = if f.settled { run_settled(&script) } else { run_plain(&script) };
            script.dispose();
            let norm = |t: &str| if f.trimmed { t.replace("\r\n", "\n").trim_end().to_string() } else { t.to_string() };
            match got {
                Ok(Some(g)) if norm(&g) == norm(&f.expected) => Ok(()),
                Ok(g) => Err(format!("expected:\n{}\ngot:\n{}", f.expected, g.unwrap_or_else(|| "null".into()))),
                Err(e) => Err(format!("failed: {e}")),
            }
        }
        Case::CompileError { source, says } => expect_compile_error(says, source, options(&format!("{name}.asl"), &[])),
        Case::ImportError { source, says, sources } => {
            let s: Vec<(&str, &str)> = sources.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
            let options = options("main.asl", &s);
            match <dyn asl::scripting::asl_script::ASLScript>::compile(source, Some(&options)) {
                Ok(_) => Err(format!("compiled, expected an error naming {says:?}")),
                Err(e) => {
                    let first = e.message().split('\n').find(|l| l.contains("error ASL")).unwrap_or("").to_string();
                    if first.contains("main.asl") && first.contains(says.as_str()) {
                        Ok(())
                    } else {
                        Err(format!("first error {first:?} should name main.asl and {says:?}; all: {}", e.message()))
                    }
                }
            }
        }
        Case::FirstError { source, says } => {
            let compilation = Compilation::new();
            let file = Rc::new(SourceFile::new("m.asl", source.clone()));
            compilation.add_source(file.clone());
            compilation.declare();
            compilation.bind_bodies();
            let errors: Vec<String> =
                compilation.diagnostics().items().iter().filter(|d| d.severity >= Severity::Error).map(|d| d.format(Some(&file))).collect();
            match errors.first() {
                None => Err(format!("no error, expected one naming {says:?}")),
                Some(first) if first.contains(says.as_str()) => Ok(()),
                Some(first) => Err(format!("first error {first:?} does not name {says:?}")),
            }
        }
    }
}

/// A table of the file's: its cases settled, with a prelude and more sources.
pub fn settled(file: &CsFile, dict: &str, prelude: &str, sources: &[(&str, &str)]) -> Vec<(String, Case)> {
    file.dict(dict)
        .iter()
        .map(|(name, items)| {
            (
                name.clone(),
                Case::Settled {
                    source: format!("{prelude}{}", items[1].str()),
                    expected: items[0].shown(),
                    sources: sources.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect(),
                },
            )
        })
        .collect()
}

pub fn errors(file: &CsFile, dict: &str, prelude: &str) -> Vec<(String, Case)> {
    file.dict(dict)
        .iter()
        .map(|(name, items)| (format!("{name}!"), Case::CompileError { source: format!("{prelude}{}", items[1].str()), says: items[0].str().to_string() }))
        .collect()
}

/// `[InlineData(body, expected)]` rows run as `Run(prefix + body)`.
pub fn plain_rows(file: &CsFile, method: &str, prefix: &str) -> Vec<(String, Case)> {
    file.rows(method)
        .into_iter()
        .enumerate()
        .map(|(i, row)| (format!("{method}#{i}"), Case::Plain { source: format!("{prefix}{}", row[0].str()), expected: row[1].shown() }))
        .collect()
}

/// `[InlineData(body)]` or `(body, says)` rows that must not compile.
pub fn failing_rows(file: &CsFile, method: &str, prefix: &str) -> Vec<(String, Case)> {
    file.rows(method)
        .into_iter()
        .enumerate()
        .map(|(i, row)| {
            (
                format!("{method}#{i}"),
                Case::CompileError { source: format!("{prefix}{}", row[0].str()), says: row.get(1).map(|v| v.str().to_string()).unwrap_or_default() },
            )
        })
        .collect()
}

/// `(body, named)` rows checked on a bare compilation of `prefix + body + suffix`.
pub fn first_error_rows(file: &CsFile, method: &str, prefix: &str, suffix: &str) -> Vec<(String, Case)> {
    file.rows(method)
        .into_iter()
        .enumerate()
        .map(|(i, row)| (format!("{method}#{i}"), Case::FirstError { source: format!("{prefix}{}{suffix}", row[0].str()), says: row[1].str().to_string() }))
        .collect()
}


/// The file's `[Fact]`s of the one shape, as cases.
pub fn facts(file: &CsFile) -> Vec<(String, Case)> {
    facts_with(file, &[])
}

/// The facts, those made through the file's helpers too (see [`CsFile::facts_with`]).
pub fn facts_with(file: &CsFile, helpers: &[(&str, String, bool)]) -> Vec<(String, Case)> {
    file.facts_with(helpers).into_iter().map(|f| (f.method.clone(), Case::Fact(f))).collect()
}
