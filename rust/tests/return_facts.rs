mod support;

use asl::bytecode::op::Op;
use asl::image::ASLX;
use asl::scripting::asl_options::ASLOptions;
use asl::scripting::asl_script::ASLScript;
use support::{cs::CsFile, expect, forge, run_plain, run_table};

const CASES: &str = "Unit/ReturnFactsTests.cs";

#[test]
fn fold_users_and_keep_calls() {
    let file = CsFile::load(CASES);
    let rows: Vec<_> = file.rows("FoldUsersAndKeepCalls").into_iter()
        .map(|row| (row[1].str().to_owned(), row[0].str().to_owned())).collect();
    assert_eq!(rows.len(), 5);
    run_table("ASL.Tests.Unit.ReturnFactsTests.FoldUsersAndKeepCalls", rows, move |example, expected| {
        let source = file.konst(example);
        let (_, module, _) = <dyn ASLScript>::compile(source, None).map_err(|e| e.to_string())?;
        let probe = module.functions.iter().find(|f| f.borrow().name().ends_with(".probe")).unwrap().borrow();
        assert_eq!(probe.blocks.len(), 1);
        let calls = probe.blocks[0].borrow().instructions.iter().filter(|ip| ip.op == Op::Call).count();
        assert_eq!(calls, if example == "Overloads" { 2 } else { 1 });
        check(source, expected)
    });
}

#[test]
fn respect_alternative_results_and_unwind() {
    let file = CsFile::load(CASES);
    let rows: Vec<_> = file.rows("RespectAlternativeResultsAndUnwind").into_iter()
        .map(|row| (row[0].str().to_owned(), row[1].str().to_owned())).collect();
    assert_eq!(rows.len(), 5);
    run_table("ASL.Tests.Unit.ReturnFactsTests.RespectAlternativeResultsAndUnwind", rows, |expected, source| {
        check(source, expected)
    });
}

fn check(source: &str, expected: &str) -> Result<(), String> {
    let direct = forge(source, ASLOptions::new())?;
    let bytes = ASLX::compile(source, None).map_err(|e| e.to_string())?.bytes;
    let loaded = <dyn ASLScript>::load(&bytes, None).map_err(|e| e.to_string())?;
    for program in [direct, loaded] {
        expect(Some(expected), run_plain(&program))?;
        program.dispose();
    }
    Ok(())
}
