//! The C# `Tests/Language` cases, read from its files: each table of named cases, each row of `[InlineData]` and
//! each `[Fact]` (its sources and expectations read from the method's body), run on the Rust runtime with the answer
//! the C# test wants. Each C# test method runs as one table under its full name, one case a C# case.

mod support;

use std::cell::RefCell;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::rc::Rc;

use asl::runtime::foreign::HostObject;
use asl::scripting::asl_options::ASLOptions;
use asl::scripting::asl_script::ASLScript;
use support::cases::*;
use support::cs::CsFile;
use support::*;

const NS: &str = "ASL.Tests.Language";

/// One C# test class: its methods run one after another, each a table counted under its full name; a failing
/// one noted, the rest still run, the test failing at the end.
struct Class {
    name: &'static str,
    failed: Vec<String>,
}

impl Class {
    fn new(name: &'static str) -> Class {
        Class { name, failed: Vec::new() }
    }

    fn label(&self, method: &str) -> String {
        format!("{NS}.{}.{method}", self.name)
    }

    fn table<C: Send + 'static, F: Fn(&str, &C) -> Result<(), String> + Send + 'static>(&mut self, method: &str, cases: Vec<(String, C)>, body: F) {
        let label = self.label(method);
        assert!(!cases.is_empty(), "{label}: no cases read");
        if catch_unwind(AssertUnwindSafe(|| run_table(&label, cases, body))).is_err() {
            self.failed.push(label);
        }
    }

    fn cases(&mut self, method: &str, cases: Vec<(String, Case)>) {
        self.table(method, cases, check);
    }

    fn fact<F: FnOnce() -> Result<(), String> + Send + 'static>(&mut self, method: &str, body: F) {
        let label = self.label(method);
        if catch_unwind(AssertUnwindSafe(|| fact(&label, body))).is_err() {
            self.failed.push(label);
        }
    }

    fn done(self) {
        assert!(self.failed.is_empty(), "failed: {}", self.failed.join(", "));
    }
}

/// A method's string literals, each alone, in order (see [`CsFile::literals_in`]).
fn strings(file: &CsFile, method: &str) -> Vec<String> {
    file.literals_in(method)
}

fn opts(file_name: &str) -> ASLOptions {
    options(file_name, &[])
}

/// `ASLScript.Forge(source)` then `Run()` (or `RunUntilSettled(Run())`), the value as it came.
fn value_of(source: &str, options: ASLOptions, settled: bool) -> Result<Option<HostObject>, String> {
    let script = forge(source, options)?;
    let ran = script.run(&[]).and_then(|v| if settled { script.run_until_settled(v) } else { Ok(v) });
    script.dispose();
    ran.map_err(|e| e.message().to_string())
}

/// `Assert.Equal(expected, ...)` where `expected` is an `int`: the value is one, and this one.
fn is_int(expected: i32, got: Result<Option<HostObject>, String>) -> Result<(), String> {
    match got? {
        Some(v) if (&*v as &dyn std::any::Any).downcast_ref::<i32>() == Some(&expected) => Ok(()),
        Some(v) => Err(format!("expected the int {expected}, got {}", show(&v))),
        None => Err(format!("expected the int {expected}, got null")),
    }
}

/// `Assert.Equal("text", ...)`.
fn is_text(expected: &str, got: Result<Option<HostObject>, String>) -> Result<(), String> {
    match got? {
        Some(v) if (&*v as &dyn std::any::Any).downcast_ref::<String>().map(|s| s.as_str()) == Some(expected) => Ok(()),
        Some(v) => Err(format!("expected {expected:?}, got {:?}", show(&v))),
        None => Err(format!("expected {expected:?}, got null")),
    }
}

/// What forging `source` failed with; an error when it compiled.
fn compile_error(source: &str, options: ASLOptions) -> Result<String, String> {
    match <dyn ASLScript>::forge(source, Some(options)) {
        Ok(script) => {
            script.dispose();
            Err("it compiled; an ASLCompileException was expected".into())
        }
        Err(e) => Ok(e.to_string()),
    }
}

/// The `ASLException` running `source` threw: its code and its script's message.
fn thrown(source: &str, options: ASLOptions) -> Result<(String, String), String> {
    let script = forge(source, options)?;
    let ran = script.run(&[]);
    script.dispose();
    match ran {
        Ok(v) => Err(format!("expected an ASLException, it gave {:?}", v.map(|v| show(&v)))),
        Err(e) => Ok((e.code().to_string(), e.script_message().to_string())),
    }
}

fn contains(text: &str, part: &str) -> Result<(), String> {
    if text.contains(part) {
        Ok(())
    } else {
        Err(format!("{part:?} is not in:\n{text}"))
    }
}

fn equal(expected: &str, got: &str) -> Result<(), String> {
    if expected == got {
        Ok(())
    } else {
        Err(format!("expected {expected:?}, got {got:?}"))
    }
}

#[test]
fn any_tests() {
    use asl::runtime::foreign::Foreign;
    use asl::runtime::value::Value;
    use std::cell::Cell;

    struct Counter {
        value: Cell<i32>,
    }

    let file = CsFile::load("Language/AnyTests.cs");
    let prelude = file.konst("Prelude").to_string();
    let host = file.konst("HostDeclarations").to_string();
    let mut c = Class::new("AnyTests");

    c.cases("EachCaseGivesItsAnswer", settled(&file, "Cases", &prelude, &[("dynamic-host.asl", &host)]));
    c.cases("AMisuseIsACompileErrorThatNamesWhat", first_error_rows(&file, "AMisuseIsACompileErrorThatNamesWhat", "", " return 0;"));

    // Dynamic calls, some through a host class (`DynamicHost.Counter`) bound as the C#'s `BindHost` binds it
    let runtime: Vec<(String, (String, String))> =
        file.dict("RuntimeCalls").iter().map(|(n, items)| (n.clone(), (items[0].str().to_string(), format!("{prelude}{}", items[1].str())))).collect();
    let bound = host.clone();
    c.table("RuntimeCallsGiveTheirAnswer", runtime, move |name, (expected, source)| {
        let script = forge(source, options(&format!("{name}.asl"), &[("dynamic-host.asl", &bound)]))?;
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
                let counter = Foreign::r#as::<Counter>(&a[0]);
                let n = counter.map(|c| c.value.get()).unwrap_or(0);
                Ok(context.invoke(a[1].object(), &[Value::int(n as i64)])?)
            }),
        );
        let got = run_settled(&script);
        script.dispose();
        expect(Some(expected), got)
    });

    let s = strings(&file, "TypedFunctionsDoNotBuildDynamicEntries");
    c.fact("TypedFunctionsDoNotBuildDynamicEntries", move || {
        let script = forge(&s[0], opts("script.asl"))?;
        let dynamic = script.module().dynamic_parameters().len();
        let got = run_plain(&script);
        script.dispose();
        if dynamic != 0 {
            return Err(format!("{dynamic} dynamic entries built"));
        }
        expect(Some("6"), got)
    });

    let s = strings(&file, "DynamicEntriesLowerOnTheirFirstCall");
    c.fact("DynamicEntriesLowerOnTheirFirstCall", move || {
        use asl::forge::forge_script::ForgeScript;
        let script = forge(&s[0], opts("script.asl"))?;
        let result = (|| {
            let lowered = script.as_any().downcast_ref::<ForgeScript>().ok_or("not a Forge script")?.lowered().clone();
            let module = script.module().clone();
            let entries: Vec<_> = module
                .functions
                .iter()
                .filter(|f| f.borrow().symbol().is_some_and(|symbol| module.dynamic_parameters().contains_key(symbol)))
                .cloned()
                .collect();
            if entries.is_empty() {
                return Err("no dynamic entries".to_string());
            }
            if entries.iter().any(|e| lowered.count_of(e) != 0) {
                return Err("a dynamic entry was lowered before its first call".into());
            }
            expect(Some("6"), run_plain(&script))?;
            if !entries.iter().any(|e| lowered.count_of(e) > 0) {
                return Err("no dynamic entry was lowered by its call".into());
            }
            expect(Some("6"), run_plain(&script))
        })();
        script.dispose();
        result
    });
    c.done();
}

#[test]
fn async_tests() {
    let file = CsFile::load("Language/AsyncTests.cs");
    let mut c = Class::new("AsyncTests");
    // `Settled(source)`, its answer `source` then `expected`
    for method in [
        "AwaitsInsideExpressionsKeepTheirOrderAndValues",
        "LoopsAndLocalsSurviveEveryAwait",
        "AnAsyncMethodSeesItsObject",
        "RejectionsAreCaughtWhereTheyAreAwaited",
        "PromisesChainRaceAndCarryNothing",
        "ThenTakesAFunctionThatGivesNothing",
    ] {
        let s = strings(&file, method);
        c.fact(method, move || is_text(&s[1], value_of(&s[0], opts("script.asl"), true)));
    }
    // `Assert.Equal(expected, Settled(source))`, as many times as written
    for method in ["AsyncArrowsAwaitWhatTheyCaptureAndGiveBackTheirPromise", "AsyncArrowsGoWhereFunctionsAreTaken"] {
        let s = strings(&file, method);
        c.fact(method, move || {
            assert!(s.len() % 2 == 0 && !s.is_empty());
            for pair in s.chunks(2) {
                is_text(&pair[0], value_of(&pair[1], opts("script.asl"), true))?;
            }
            Ok(())
        });
    }
    // `script.Run()` equal to the text
    for method in ["AVirtualCallInsideATryRunsTheOverride", "ACatchInAnIteratorReadsItsException", "AKeywordNamesAMethod"] {
        let s = strings(&file, method);
        c.fact(method, move || is_text(&s[1], value_of(&s[0], opts("script.asl"), false)));
    }

    let s = strings(&file, "ARejectionNobodyHandlesIsReported");
    c.fact("ARejectionNobodyHandlesIsReported", move || {
        let output = Rc::new(RefCell::new(Vec::<u8>::new()));
        let mut options = opts("script.asl");
        options.output = Some(output.clone());
        value_of(&s[0], options, true)?;
        let said = String::from_utf8_lossy(&output.borrow()).to_string();
        contains(&said, &s[1])?;
        contains(&said, &s[2])
    });

    let s = strings(&file, "AwaitWhereItCannotStopSaysSo");
    c.fact("AwaitWhereItCannotStopSaysSo", move || {
        let message = compile_error(&s[0], opts("script.asl"))?;
        contains(&message, &s[1])?;
        contains(&message, &s[2])
    });

    let s = strings(&file, "AClassExtendingAGenericInstantiationGetsItsFieldsSet");
    c.fact("AClassExtendingAGenericInstantiationGetsItsFieldsSet", move || {
        // `Run()?.ToString()?.Replace("true", "True")`
        let got = value_of(&s[0], opts("script.asl"), false)?.map(|v| show(&v).replace(s[2].as_str(), &s[3]));
        expect(Some(&s[1]), Ok(got))
    });

    // The error's id, then a typed one's answer
    let s = strings(&file, "AVariableReadInItsOwnInitializerNeedsItsType");
    c.fact("AVariableReadInItsOwnInitializerNeedsItsType", move || {
        assert_eq!(s.len(), 4);
        let message = compile_error(&s[0], opts("script.asl"))?;
        contains(&message, &s[1])?;
        is_text(&s[2], value_of(&s[3], opts("script.asl"), true))
    });

    let s = strings(&file, "AnAwaitInAFunctionThatIsNotAsyncIsAnError");
    c.fact("AnAwaitInAFunctionThatIsNotAsyncIsAnError", move || {
        assert_eq!(s.len(), 2);
        for source in &s {
            compile_error(source, opts("script.asl"))?;
        }
        Ok(())
    });
    c.done();
}

#[test]
fn class_tests() {
    let file = CsFile::load("Language/ClassTests.cs");
    let mut c = Class::new("ClassTests");
    c.cases("EachCaseGivesItsAnswer", settled(&file, "Cases", "", &[]));
    c.cases("EachMistakeIsACompileErrorSayingWhat", errors(&file, "Errors", ""));
    let s = strings(&file, "ScriptsWithTheSameUnionWrittenAlikeEachHaveTheirOwn");
    c.fact("ScriptsWithTheSameUnionWrittenAlikeEachHaveTheirOwn", move || {
        // `$$"""...{{i}}..."""` and `"c" + i`, for i 0 to 2
        let expected = &s[1];
        for i in 0..3 {
            is_text(&format!("{expected}{i}"), value_of(&s[0].replace("{{i}}", &i.to_string()), opts("script.asl"), false))?;
        }
        Ok(())
    });
    c.done();
}

#[test]
fn closure_tests() {
    let file = CsFile::load("Language/ClosureTests.cs");
    let mut c = Class::new("ClosureTests");
    c.cases("EachCaseGivesItsAnswer", settled(&file, "Cases", "", &[]));
    c.done();
}

#[test]
fn control_flow_tests() {
    let file = CsFile::load("Language/ControlFlowTests.cs");
    let mut c = Class::new("ControlFlowTests");
    c.cases("EachCaseGivesItsAnswer", settled(&file, "Cases", "", &[]));
    c.cases("EachMistakeIsACompileErrorSayingWhat", errors(&file, "Errors", ""));
    c.done();
}

#[test]
fn exception_tests() {
    let file = CsFile::load("Language/ExceptionTests.cs");
    let mut c = Class::new("ExceptionTests");
    c.cases("EachCaseGivesItsAnswer", settled(&file, "Cases", "", &[]));
    c.cases("EachMistakeIsACompileErrorSayingWhat", errors(&file, "Errors", ""));
    c.done();
}

#[test]
fn function_tests() {
    let file = CsFile::load("Language/FunctionTests.cs");
    let mut c = Class::new("FunctionTests");
    c.cases("EachCaseGivesItsAnswer", settled(&file, "Cases", "", &[]));
    c.cases("FunctionsDeclaredInsideOthersAreChecked", failing_rows(&file, "FunctionsDeclaredInsideOthersAreChecked", ""));
    for method in ["AnOverrideOfAPlainMethodIsAnError", "AnOverrideOfNothingIsAnError"] {
        let s = strings(&file, method);
        c.fact(method, move || contains(&compile_error(&s[0], opts("script.asl"))?, &s[1]));
    }
    let s = strings(&file, "AnAsyncFunctionWrittenInPlaceGivesBackItsPromise");
    c.fact("AnAsyncFunctionWrittenInPlaceGivesBackItsPromise", move || is_int(4, value_of(&s[0], opts("script.asl"), true)));
    let s = strings(&file, "FunctionsDeclaredInsideOthersSeeTheirLocalsAndCallThemselves");
    c.fact("FunctionsDeclaredInsideOthersSeeTheirLocalsAndCallThemselves", move || is_text(&s[1], value_of(&s[0], opts("script.asl"), true)));
    c.done();
}

#[test]
fn generic_tests() {
    let file = CsFile::load("Language/GenericTests.cs");
    let mut c = Class::new("GenericTests");
    c.cases("EachCaseGivesItsAnswer", settled(&file, "Cases", "", &[]));
    c.done();
}

#[test]
fn interface_tests() {
    let file = CsFile::load("Language/InterfaceTests.cs");
    let mut c = Class::new("InterfaceTests");
    c.cases("EachCaseGivesItsAnswer", settled(&file, "Cases", "", &[]));
    c.done();
}

#[test]
fn iterator_tests() {
    let file = CsFile::load("Language/IteratorTests.cs");
    let mut c = Class::new("IteratorTests");
    c.cases("EachCaseGivesItsAnswer", settled(&file, "Cases", "", &[]));
    c.done();
}

#[test]
fn language_tests() {
    let file = CsFile::load("Language/LanguageTests.cs");
    let header = file.konst("Header").to_string();
    let mut c = Class::new("LanguageTests");
    for method in ["SwitchOnAnEnumMatchesEveryMember", "ATypeTestCanNameWhatItFound", "ASwitchCanBeAValue", "ANewObjectCanBeFilledInWhereItIsMade"] {
        c.cases(method, plain_rows(&file, method, &header));
    }
    let keywords = strings(&file, "TheKeywordsAnswerTheirStatics");
    // `Run(import + body)`
    c.cases("TheKeywordsAnswerTheirStatics", plain_rows(&file, "TheKeywordsAnswerTheirStatics", &format!("{header}{}", keywords[0])));

    // `Run(body)` is `Header + body`, run (not settled)
    let run = move |body: &str| value_of(&format!("{header}{body}"), opts("language.asl"), false);
    let r = run.clone();
    let s = strings(&file, "AStructNobodyAssignedIsZerosNotNull");
    c.fact("AStructNobodyAssignedIsZerosNotNull", move || is_text(&s[1], r(&s[0])));
    let r = run.clone();
    let s = strings(&file, "AFloatPrintsItsOwnDigits");
    c.fact("AFloatPrintsItsOwnDigits", move || is_text(&s[0], r(&s[1])));
    let r = run.clone();
    let s = strings(&file, "OverloadsOfAGenericTypeStayApartOnceInstantiated");
    c.fact("OverloadsOfAGenericTypeStayApartOnceInstantiated", move || is_text(&s[1], r(&s[0])));
    let r = run.clone();
    let s = strings(&file, "ListsAnswerQueriesInAChain");
    c.fact("ListsAnswerQueriesInAChain", move || is_text(&s[1], r(&s[0].replace(s[2].as_str(), ""))));
    let r = run.clone();
    let s = strings(&file, "ADefaultIsAPropertysFirstValue");
    c.fact("ADefaultIsAPropertysFirstValue", move || is_int(5, r(&s[0])));

    let header = file.konst("Header").to_string();
    let s = strings(&file, "ASwitchValueWithNoMatchingArmIsAFault");
    let h = header.clone();
    c.fact("ASwitchValueWithNoMatchingArmIsAFault", move || equal(&s[1], &thrown(&format!("{h}{}", s[0]), opts("language.asl"))?.0));
    let s = strings(&file, "ParsingTextThatIsNotANumberIsAFormatFault");
    c.fact("ParsingTextThatIsNotANumberIsAFormatFault", move || equal(&s[0], &thrown(&format!("{header}{}", s[1]), opts("language.asl"))?.0));
    c.done();
}

#[test]
fn module_tests() {
    let file = CsFile::load("Language/ModuleTests.cs");
    let named = [
        ("shop.asl", "Shop"), ("shop-more.asl", "ShopMore"), ("ui.asl", "Ui"), ("order.asl", "Order"),
        ("counter.asl", "Counter"), ("bumper.asl", "Bumper"), ("model.asl", "Model"), ("bank.asl", "Bank"),
    ];
    let modules: Vec<(String, String)> = named.iter().map(|(n, c)| (n.to_string(), file.konst(c).to_string())).collect();
    let borrowed: Vec<(&str, &str)> = modules.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    let mut c = Class::new("ModuleTests");
    c.cases("EachCaseGivesItsAnswer", settled(&file, "Cases", "", &borrowed));
    let imports = file
        .rows("AnImportThatCannotBeSaysWhich")
        .into_iter()
        .enumerate()
        .map(|(i, row)| {
            (
                format!("AnImportThatCannotBeSaysWhich#{i}"),
                Case::ImportError { source: row[0].str().to_string(), says: row[1].str().to_string(), sources: modules.clone() },
            )
        })
        .collect();
    c.cases("AnImportThatCannotBeSaysWhich", imports);

    // ["return 0;", "main.asl", "other.asl", "error ASL", "'mark' is internal", "other.asl(5,"]
    let s = strings(&file, "InternalReachesTheFamilyAndNoFurther");
    let other = file.konst("Other").to_string();
    c.fact("InternalReachesTheFamilyAndNoFurther", move || {
        let mut sources: Vec<(&str, &str)> = modules.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
        sources.push((&s[2], &other));
        let options = options(&s[1], &sources);
        let failed = match <dyn ASLScript>::compile(&s[0], Some(&options)) {
            Ok(_) => return Err("it compiled".into()),
            Err(e) => e.message().to_string(),
        };
        let errors: Vec<&str> = failed.split('\n').filter(|l| l.contains(s[3].as_str())).collect();
        if errors.len() != 1 {
            return Err(format!("expected one error, got {}:\n{failed}", errors.len()));
        }
        contains(errors[0], &s[4])?;
        contains(errors[0], &s[5])
    });
    c.done();
}

#[test]
fn narrowing_tests() {
    let file = CsFile::load("Language/NarrowingTests.cs");
    let prelude = file.konst("Prelude").to_string();
    let mut c = Class::new("NarrowingTests");
    c.cases("EachCaseGivesItsAnswer", settled(&file, "Cases", &prelude, &[]));
    c.cases("WhatIsNotProvedIsNotKnown", first_error_rows(&file, "WhatIsNotProvedIsNotKnown", "", " return 0;"));
    c.done();
}

#[test]
fn number_tests() {
    use asl::runtime::integer_conversion::IntegerConversion;

    let file = CsFile::load("Language/NumberTests.cs");
    let mut c = Class::new("NumberTests");
    c.cases("EachCaseGivesItsAnswer", settled(&file, "Cases", "", &[]));

    // A real's bits wrapped to 64, then to each host integer's width
    let rows: Vec<(String, (String, String))> = file
        .rows("WrappedRealBitsFitEveryHostIntegerWidth")
        .into_iter()
        .map(|row| (row[0].str().to_string(), (row[0].str().to_string(), row[1].str().to_string())))
        .collect();
    c.table("WrappedRealBitsFitEveryHostIntegerWidth", rows, |_, (kind, expected)| {
        let values = [300.7, -300.7, 3e10, 1e19, f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1e300];
        let answers: Vec<String> = values
            .iter()
            .map(|&value| {
                let bits = IntegerConversion::from_real(value);
                match kind.as_str() {
                    "sbyte" => (bits as i8).to_string(),
                    "byte" => (bits as u8).to_string(),
                    "short" => (bits as i16).to_string(),
                    "ushort" | "char" => (bits as u16).to_string(),
                    "int" => (bits as i32).to_string(),
                    "uint" => (bits as u32).to_string(),
                    "ulong" => (bits as u64).to_string(),
                    _ => bits.to_string(),
                }
            })
            .collect();
        equal(expected, &answers.join(" "))
    });

    // Every exponent, both signs, a random significand: the wrap equals the exact integer mod 2^64. (The C#'s
    // `new Random(41)` sequence is .NET's own; any significands test the same.)
    c.fact("RealIntegerWrappingMatchesExactArithmeticAtEveryExponent", || {
        let mut state: u64 = 41;
        let mut next = || {
            state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = state;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^ (z >> 31)
        };
        for exponent in 0u64..2048 {
            for sign in [0u64, 1 << 63] {
                let bits = sign | (exponent << 52) | (next() & 0xF_FFFF_FFFF_FFFF);
                let value = f64::from_bits(bits);
                // the exact truncated integer, mod 2^64
                let magnitude: u64 = if exponent == 0x7FF || exponent == 0 {
                    0
                } else {
                    let significand = (bits & 0xF_FFFF_FFFF_FFFF) | (1 << 52);
                    let shift = exponent as i64 - 1075;
                    if shift >= 64 {
                        0
                    } else if shift >= 0 {
                        ((significand as u128) << shift) as u64
                    } else if -shift > 52 {
                        0
                    } else {
                        significand >> (-shift)
                    }
                };
                let expected = if sign != 0 { 0u64.wrapping_sub(magnitude) } else { magnitude };
                let got = IntegerConversion::from_real(value) as u64;
                if got != expected {
                    return Err(format!("{value:e} (bits {bits:#x}): expected {expected}, got {got}"));
                }
            }
        }
        Ok(())
    });
    c.done();
}

#[test]
fn operator_tests() {
    let file = CsFile::load("Language/OperatorTests.cs");
    let mut c = Class::new("OperatorTests");
    c.cases("EachCaseGivesItsAnswer", settled(&file, "Cases", "", &[]));
    c.done();
}

#[test]
fn order_and_format_tests() {
    let file = CsFile::load("Language/OrderAndFormatTests.cs");
    let header = file.konst("Header").to_string();
    let mut c = Class::new("OrderAndFormatTests");
    for method in ["ThingsSortInTheirOwnOrder", "HolesTakeAWidthAndAFormat", "TypeTestsWorkOnStringsNumbersAndJson"] {
        c.cases(method, plain_rows(&file, method, &header));
    }
    c.cases(
        "TheNearestOverloadWinsWhereverItIsDeclared",
        plain_rows(&file, "TheNearestOverloadWinsWhereverItIsDeclared", &format!("{header}{}", file.konst("Overloads"))),
    );

    let h = header.clone();
    let s = strings(&file, "SortingIsStableAndMatchesDotNetOnManyValues");
    c.fact("SortingIsStableAndMatchesDotNetOnManyValues", move || is_text(&s[1], value_of(&format!("{h}{}", s[0]), opts("order.asl"), false)));
    let h = header.clone();
    let s = strings(&file, "AClassWithNoOrderSaysSoWhenSorted");
    c.fact("AClassWithNoOrderSaysSoWhenSorted", move || {
        let (code, message) = thrown(&format!("{h}{}", s[0]), opts("order.asl"))?;
        equal(&s[1], &code)?;
        contains(&message, &s[2])
    });
    let s = strings(&file, "ABadFormatIsAFaultNotACrash");
    c.fact("ABadFormatIsAFaultNotACrash", move || contains(&thrown(&format!("{header}{}", s[0]), opts("order.asl"))?.1, &s[1]));
    c.done();
}

#[test]
fn pattern_tests() {
    let file = CsFile::load("Language/PatternTests.cs");
    let mut c = Class::new("PatternTests");
    c.cases("EachCaseGivesItsAnswer", settled(&file, "Cases", "", &[]));
    c.done();
}

/// StaticInitializerTests: a module's static initialiser runs after the ones whose statics it reads, from source
/// and from a compiled file. The consumer is declared first, and its helper reads a computed static from the later
/// module; the local and switch cases put that read inside records in the bound tree.
#[test]
fn static_initializer_tests() {
    let file = CsFile::load("Language/StaticInitializerTests.cs");
    let method = "DependenciesRunFirstFromSourceAndCompiledFiles";
    // ["main.asl", "earlier.asl", the earlier module ({{body}} its hole), "later.asl", the later module, the source]
    let s = strings(&file, method);
    let cases: Vec<(String, (bool, String))> =
        file.rows(method).iter().enumerate().map(|(i, row)| (format!("{method}#{i}"), (row[0].str() == "true", row[1].str().to_string()))).collect();
    let mut c = Class::new("StaticInitializerTests");
    c.table(method, cases, move |_, (image, body)| {
        let earlier = s[2].replace("{{body}}", body);
        let options = options(&s[0], &[(&s[1], &earlier), (&s[3], &s[4])]);
        let script = if *image {
            let bytes = asl::image::ASLX::compile(&s[5], Some(&options)).map_err(|e| e.to_string())?.bytes;
            <dyn ASLScript>::load(&bytes, None).map_err(|e| e.to_string())?
        } else {
            forge(&s[5], options)?
        };
        let ran = script.run(&[]).map_err(|e| e.message().to_string());
        script.dispose();
        is_int(42, ran)
    });
    c.done();
}

#[test]
fn sugar_tests() {
    let file = CsFile::load("Language/SugarTests.cs");
    let pets = file.konst("Pets").to_string();
    let mut c = Class::new("SugarTests");
    let mut methods: Vec<String> = file.inline.iter().map(|(m, _)| m.clone()).collect();
    methods.dedup();
    for method in methods {
        let rows = if file.rows(&method)[0].len() == 1 || method == "MisusesAreExplained" {
            failing_rows(&file, &method, &pets)
        } else {
            plain_rows(&file, &method, &pets)
        };
        c.cases(&method, rows);
    }
    for method in ["NullConditionalEvaluatesItsTargetOnce", "NullConditionalCallForItsEffectOnly"] {
        let p = pets.clone();
        let s = strings(&file, method);
        c.fact(method, move || is_int(1, value_of(&format!("{p}{}", s[0]), opts("sugar.asl"), false)));
    }
    c.done();
}

#[test]
fn text_tests() {
    let file = CsFile::load("Language/TextTests.cs");
    let prelude = file.konst("Prelude").to_string();
    let mut c = Class::new("TextTests");
    c.cases("EachCaseGivesItsAnswer", settled(&file, "Cases", &prelude, &[]));

    // `Run(source)`: `Prelude + source`, settled, `?.ToString() ?? ""`
    let run = move |source: &str| -> Result<String, String> {
        Ok(value_of(&format!("{prelude}{source}"), opts("case.asl"), true)?.map(|v| show(&v)).unwrap_or_default())
    };
    let r = run.clone();
    let s = strings(&file, "TextTooLongToMakeIsAnExceptionNotAProcessOutOfMemory");
    c.fact("TextTooLongToMakeIsAnExceptionNotAProcessOutOfMemory", move || equal(&s[0], &r(&s[1])?));
    for method in ["NumbersAreFormattedAsAmericanEnglishEverywhere", "ABadNumberFormatIsAFormatException"] {
        let r = run.clone();
        let s = strings(&file, method);
        c.fact(method, move || equal(&s[0], &r(&s[1])?));
    }
    let s = strings(&file, "AnIndexOutsideAStringIsAnExceptionThatSaysWhere");
    c.fact("AnIndexOutsideAStringIsAnExceptionThatSaysWhere", move || contains(&run(&s[0])?, &s[1]));
    c.done();
}

#[test]
fn union_tests() {
    let file = CsFile::load("Language/UnionTests.cs");
    let mut c = Class::new("UnionTests");
    c.cases("EachCaseGivesItsAnswer", settled(&file, "Cases", "", &[]));
    // the method's literals: "m.asl", the declaration put before the body, " return 0;" after it
    let s = strings(&file, "WhatAMemberMayNotHaveIsAnError");
    c.cases("WhatAMemberMayNotHaveIsAnError", first_error_rows(&file, "WhatAMemberMayNotHaveIsAnError", &s[1], &s[2]));
    c.done();
}

#[test]
fn value_equality_tests() {
    let file = CsFile::load("Language/ValueEqualityTests.cs");
    let mut c = Class::new("ValueEqualityTests");
    c.cases("EachCaseGivesItsAnswer", settled(&file, "Cases", "", &[]));
    c.done();
}

/// What compiling `prelude + declarations` says, as `(severity is an error, formatted)`: its errors when it does not
/// compile, its warnings when it does.
fn diagnose(prelude: &str, declarations: &str) -> Vec<(bool, String)> {
    use asl::diagnostics::Severity;
    use asl::scripting::asl_script_create::ASLScriptError;
    let source = format!("{prelude}{declarations}\nreturn 0;");
    runtime_catalog_bootstrap();
    let shown = |d: &asl::diagnostics::Diagnostic| (d.severity >= Severity::Error, d.format(None));
    match <dyn ASLScript>::forge(&source, Some(opts("attributes.asl"))) {
        Ok(script) => {
            let warnings = script.warnings().iter().map(shown).collect();
            script.dispose();
            warnings
        }
        Err(ASLScriptError::Compile(e)) => e.errors().iter().map(shown).collect(),
        Err(e) => vec![(true, e.to_string())],
    }
}

#[test]
fn reflection_tests() {
    let file = CsFile::load("Language/ReflectionTests.cs");
    let prelude = file.konst("Prelude").to_string();
    let mut c = Class::new("ReflectionTests");
    c.cases("EachCaseGivesItsAnswer", settled(&file, "Cases", &prelude, &[]));
    let rows = |method: &str| -> Vec<(String, Vec<String>)> {
        file.rows(method).into_iter().enumerate().map(|(i, r)| (format!("{method}#{i}"), r.iter().map(|v| v.str().to_string()).collect())).collect()
    };
    let p = prelude.clone();
    c.table("AttributesAreCheckedLikeCalls", rows("AttributesAreCheckedLikeCalls"), move |_, row: &Vec<String>| {
        let said = diagnose(&p, &row[0]);
        if said.iter().any(|(error, text)| *error && text.contains(&row[1])) { Ok(()) } else { Err(format!("no error {}: {said:?}", row[1])) }
    });
    let p = prelude.clone();
    c.table("ConstantArgumentsAreAccepted", rows("ConstantArgumentsAreAccepted"), move |_, row: &Vec<String>| {
        let said = diagnose(&p, &row[0]);
        if said.iter().any(|(error, text)| *error || text.contains("ASL813")) { Err(format!("{said:?}")) } else { Ok(()) }
    });
    let p = prelude;
    c.table("UsingSomethingObsoleteWarns", rows("UsingSomethingObsoleteWarns"), move |_, row: &Vec<String>| {
        let said: Vec<_> = diagnose(&p, &row[0]).into_iter().filter(|(_, text)| text.contains("ASL813")).collect();
        match said.as_slice() {
            [(false, text)] if text.contains(&row[1]) => Ok(()),
            _ => Err(format!("expected one warning saying {:?}: {said:?}", row[1])),
        }
    });
    c.done();
}

#[test]
fn inline_tests() {
    let file = CsFile::load("Language/InlineTests.cs");
    let prelude = file.konst("Prelude").to_string();
    let mut c = Class::new("InlineTests");
    c.cases("EachCaseGivesItsAnswer", settled(&file, "Cases", &prelude, &[]));
    let s = strings(&file, "TheCallIsGone");
    c.fact("TheCallIsGone", move || {
        use asl::forge::forge_listing::ForgeListing;
        let mut options = opts("inline-listing.asl");
        options.listings = true;
        let script = forge(&s[0], options)?;
        let result = (|| {
            for name in ["pasted", "called"] {
                let twelve: HostObject = Rc::new(12i32);
                let got = script.call(name, &[Some(twelve)]).map_err(|e| e.message().to_string())?;
                expect(Some("9"), Ok(got.map(|v| show(&v))))?;
            }
            let listings = ForgeListing::of(&*script);
            let of = |name: &str| listings.iter().find(|(n, _)| n.ends_with(name)).map(|(_, l)| l.clone()).unwrap_or_default();
            if !of("called").contains("plain") {
                return Err(format!("the plain call is not in its listing: {}", of("called")));
            }
            if of("pasted").contains("clamp") {
                return Err(format!("the @Inline call is still a call: {}", of("pasted")));
            }
            Ok(())
        })();
        script.dispose();
        result
    });
    c.done();
}

#[test]
fn using_tests() {
    let file = CsFile::load("Language/UsingTests.cs");
    let prelude = file.konst("Prelude").to_string();
    let mut c = Class::new("UsingTests");
    c.cases("EachCaseGivesItsAnswer", settled(&file, "Cases", &prelude, &[]));
    c.done();
}

#[test]
fn ref_tests() {
    let file = CsFile::load("Language/RefTests.cs");
    let prelude = file.konst("Prelude").to_string();
    let mut c = Class::new("RefTests");
    c.cases("EachCaseGivesItsAnswer", settled(&file, "Cases", &prelude, &[]));
    let rows = |method: &str| -> Vec<(String, Vec<String>)> {
        file.rows(method).into_iter().enumerate().map(|(i, r)| (format!("{method}#{i}"), r.iter().map(|v| v.str().to_string()).collect())).collect()
    };
    let p = prelude.clone();
    c.table("WhatIsOnlyReadIsNotWritten", rows("WhatIsOnlyReadIsNotWritten"), move |_, row: &Vec<String>| {
        let said = diagnose(&p, &row[0]);
        if said.iter().any(|(error, text)| *error && text.contains(&row[1])) { Ok(()) } else { Err(format!("no error {}: {said:?}", row[1])) }
    });
    let p = prelude;
    c.table("AReferenceToAnObjectStillWritesItsFields", rows("AReferenceToAnObjectStillWritesItsFields"), move |_, row: &Vec<String>| {
        let said = diagnose(&p, &row[0]);
        if said.iter().any(|(error, _)| *error) { Err(format!("{said:?}")) } else { Ok(()) }
    });
    c.done();
}
