mod support;

use asl::bytecode::bytecode_instruction::OperandKind;
use asl::bytecode::op::Op;
use asl::image::ASLX;
use asl::scripting::asl_options::ASLOptions;
use asl::scripting::asl_script::ASLScript;
use support::{cs::CsFile, expect, forge, run_plain, run_table};

const CASES: &str = "Unit/KnownBitsTests.cs";

#[test]
fn partial_integer_facts_prove_constant_returns() {
    let file = CsFile::load(CASES);
    let rows: Vec<_> = file.rows("PartialIntegerFactsProveConstantReturns").into_iter()
        .map(|row| (row[0].str().to_owned(), row[1].str().to_owned())).collect();
    assert_eq!(rows.len(), 8);
    run_table("ASL.Tests.Unit.KnownBitsTests.PartialIntegerFactsProveConstantReturns", rows, |expected, source| {
        let (_, module, _) = <dyn ASLScript>::compile(source, None).map_err(|e| e.to_string())?;
        let body = module.functions.iter().find(|f| f.borrow().name().ends_with(".probe")).unwrap().borrow();
        assert_eq!(body.blocks.len(), 1);
        let block = body.blocks[0].borrow();
        assert_eq!(block.instructions.len(), 1);
        let ret = &block.instructions[0];
        assert_eq!(ret.op, Op::Ret);
        assert_eq!(ret.operands.len(), 1);
        assert_eq!(ret.operands[0].kind(), OperandKind::Immediate);
        assert_eq!(ret.operands[0].constant().to_string(), expected);
        check(source, expected)
    });
}

#[test]
fn unknown_bits_and_observable_operands_survive() {
    let file = CsFile::load(CASES);
    let rows: Vec<_> = file.rows("UnknownBitsAndObservableOperandsSurvive").into_iter()
        .map(|row| (row[0].str().to_owned(), row[1].str().to_owned())).collect();
    assert_eq!(rows.len(), 7);
    run_table("ASL.Tests.Unit.KnownBitsTests.UnknownBitsAndObservableOperandsSurvive", rows, |expected, source| {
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
