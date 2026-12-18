//! The C# `Tests/Unit/ForgeStringAllocationTests.cs`, its cases of the language: how a real and a boxed enum read as
//! text, and `split` keeping every piece while collections run. (Its last, that formatting and splitting make no
//! managed garbage, is .NET's own.)

mod support;

use std::rc::Rc;

use asl::forge::sweeper::Sweeper;
use asl::runtime::foreign::HostObject;
use asl::scripting::asl_script::ASLScript;
use support::*;

const TESTS: &str = "ASL.Tests.Unit.ForgeStringAllocationTests.";

fn arg<T: 'static>(value: T) -> Option<HostObject> {
    Some(Rc::new(value))
}

// What a function answered, as text
fn text(script: &Rc<dyn ASLScript>, name: &str, arguments: &[Option<HostObject>]) -> Result<String, String> {
    let answer = script.call(name, arguments).map_err(|e| format!("{name}: {}", e.message()))?;
    Ok(answer.map(|v| show(&v)).unwrap_or_default())
}

fn same(expected: &str, got: String) -> Result<(), String> {
    if got == expected {
        Ok(())
    } else {
        Err(format!("expected {expected:?}, got {got:?}"))
    }
}

// A fact over one script, disposed after
fn with_script(method: &str, source: &'static str, body: fn(&Rc<dyn ASLScript>) -> Result<(), String>) {
    fact(&format!("{TESTS}{method}"), move || {
        let script = forge(source, options("strings.asl", &[]))?;
        let result = body(&script);
        script.dispose();
        result
    });
}

#[test]
fn typed_and_boxed_reals_keep_their_precision_and_invariant_spelling() {
    const SOURCE: &str = r#"
        function format(value: double): string
        {
            const narrow = (float)value;
            const boxed: object = value;
            const boxedNarrow: object = narrow;
            return value.toString() + "|" + narrow.toString() + "|" + boxed.toString() + "|" + boxedNarrow.toString();
        }
        "#;
    with_script("TypedAndBoxedRealsKeepTheirPrecisionAndInvariantSpelling", SOURCE, |script| {
        let cases: [(f64, &str, &str); 11] = [
            (0.0, "0.0", "0.0"),
            (-0.0, "-0.0", "-0.0"),
            (-42.0, "-42.0", "-42.0"),
            (1.0 / 3.0, "0.3333333333333333", "0.33333334"),
            (1e-5, "1E-05", "1E-05"),
            (1e16, "10000000000000000.0", "1E+16"),
            (f64::from_bits(1), "5E-324", "0.0"),
            (f64::MIN, "-1.7976931348623157E+308", "-Infinity"),
            (f64::INFINITY, "Infinity", "Infinity"),
            (f64::NEG_INFINITY, "-Infinity", "-Infinity"),
            (f64::NAN, "NaN", "NaN"),
        ];
        for (value, wide, narrow) in cases {
            same(&format!("{wide}|{narrow}|{wide}|{narrow}"), text(script, "format", &[arg(value)])?)?;
        }
        Ok(())
    });
}

#[test]
fn boxed_enums_keep_the_member_name_or_the_numeric_fallback() {
    const SOURCE: &str = r#"
        enum Team { Red = 4, Blue = 5 }
        function label(value: int): string
        {
            const team: object = (Team)value;
            return team.toString();
        }
        "#;
    with_script("BoxedEnumsKeepTheMemberNameOrTheNumericFallback", SOURCE, |script| {
        same("Blue", text(script, "label", &[arg(5)])?)?;
        same("-1", text(script, "label", &[arg(-1)])?)
    });
}

#[test]
fn split_keeps_every_piece_across_collection() {
    const SOURCE: &str = r#"
        function parts(text: string, separator: string): string
        {
            const pieces = text.split(separator);
            return pieces.length + ":" + "|".join(pieces);
        }
        "#;
    with_script("SplitKeepsEveryPieceAcrossCollection", SOURCE, |script| {
        let parts = |text_: &str, separator: &str| text(script, "parts", &[arg(text_.to_string()), arg(separator.to_string())]);
        Sweeper::set_forced_threshold(Some(128));
        let result = (|| {
            same("1:", parts("", ",")?)?;
            same("1:abc", parts("abc", "")?)?;
            same("1:abc", parts("abc", "z")?)?;
            same("3:||a", parts("aaaaa", "aa")?)?;
            same("3:a|b|", parts("a\0b\0", "\0")?)?;
            same("5:|é||🦊|", parts("😀é😀😀🦊😀", "😀")?)?;
            let items: Vec<String> = (0..256).map(|i| format!("🦊{i}")).collect();
            same(&format!("256:{}", items.join("|")), parts(&items.join("::"), "::")?)
        })();
        Sweeper::set_forced_threshold(None);
        result
    });
}
