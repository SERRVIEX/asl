mod support;

use asl::image::ASLX;
use asl::scripting::asl_options::ASLOptions;
use asl::scripting::asl_script::ASLScript;
use support::{cs::CsFile, expect, forge, run_plain, run_table};

#[test]
fn preserves_values_and_errors() {
    let cases: Vec<_> = CsFile::load("Unit/ForgeJsonRoundTripTests.cs")
        .rows("PreservesValuesAndErrors")
        .into_iter()
        .map(|row| (row[0].str().to_string(), row[1].str().to_string()))
        .collect();
    assert!(!cases.is_empty());
    run_table("ASL.Tests.Unit.ForgeJsonRoundTripTests.PreservesValuesAndErrors", cases, |expected, source| {
        let options = ASLOptions::new();
        let script = forge(source, options.clone())?;
        let bytes = ASLX::compile(source, Some(&options)).map_err(|e| e.to_string())?.bytes;
        let loaded = <dyn ASLScript>::load(&bytes, None).map_err(|e| e.to_string())?;
        for program in [script, loaded] {
            expect(Some(expected), run_plain(&program))?;
            program.dispose();
        }
        Ok(())
    });
}

#[test]
fn host_text_keeps_code_points() {
    support::fact("ASL.Tests.Unit.ForgeJsonRoundTripTests.HostTextKeepsCodePoints", || {
        let cases = CsFile::load("Unit/ForgeJsonRoundTripTests.cs");
        let script = forge(cases.konst("HostText"), ASLOptions::new())?;
        for text in ["", "ascii", "Grüße", "水😀é", "🌎🌍🌏"] {
            let actual = script.call_as::<String>("encode", &[Some(std::rc::Rc::new(text.to_string()))]).unwrap();
            assert_eq!(actual, Some(format!("{}:\"{text}\"", text.chars().count())));
        }
        script.dispose();
        Ok(())
    });
}
