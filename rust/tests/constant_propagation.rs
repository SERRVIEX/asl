mod support;

use asl::bytecode::op::Op;
use asl::image::ASLX;
use asl::scripting::asl_options::ASLOptions;
use asl::scripting::asl_script::ASLScript;
use support::{cs::CsFile, expect, forge, run_plain, run_table};

const CASES: &str = "Unit/ConstantPropagationTests.cs";

#[test]
fn equal_inputs_leave_one_path() {
    let file = CsFile::load(CASES);
    let rows: Vec<_> = file.rows("EqualInputsLeaveOnePath").into_iter()
        .map(|row| (row[1].str().to_owned(), row[0].str().to_owned())).collect();
    assert_eq!(rows.len(), 2);
    run_table("ASL.Tests.Unit.ConstantPropagationTests.EqualInputsLeaveOnePath", rows, move |example, expected| {
        let source = file.konst(example);
        let (_, module, _) = <dyn ASLScript>::compile(source, None).map_err(|e| e.to_string())?;
        let probe = module.functions.iter().find(|f| f.borrow().name().ends_with(".probe")).unwrap().borrow();
        assert_eq!(probe.blocks.len(), 1);
        let block = probe.blocks[0].borrow();
        assert!(!block.instructions.iter().any(|ip| matches!(ip.op, Op::Mul | Op::Switch | Op::BrIf) || !ip.case_targets.is_empty()));
        assert_eq!(block.instructions.iter().filter(|ip| ip.op == Op::Add).count(), 1);
        check(source, expected)
    });
}

#[test]
fn changing_facts_and_value_widths() {
    let file = CsFile::load(CASES);
    let rows: Vec<_> = file.rows("ChangingFactsAndValueWidths").into_iter()
        .map(|row| (row[0].str().to_owned(), row[1].str().to_owned())).collect();
    assert!(!rows.is_empty());
    run_table("ASL.Tests.Unit.ConstantPropagationTests.ChangingFactsAndValueWidths", rows, |expected, source| {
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
