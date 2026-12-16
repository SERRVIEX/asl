mod support;

use asl::bytecode::bytecode_instruction::BytecodeInstruction;
use asl::bytecode::op::Op;
use asl::image::ASLX;
use asl::scripting::asl_options::ASLOptions;
use asl::scripting::asl_script::ASLScript;
use support::{cs::CsFile, expect, forge, run_plain, run_table};

const CASES: &str = "Unit/ReferenceFactsTests.cs";

#[test]
fn fold_observations() {
    let file = CsFile::load(CASES);
    let rows: Vec<_> = file.rows("FoldObservations").into_iter()
        .map(|row| (row[0].str().to_owned(), row[1].str().to_owned())).collect();
    assert_eq!(rows.len(), 6);
    run_table("ASL.Tests.Unit.ReferenceFactsTests.FoldObservations", rows, |expected, source| {
        let (_, module, _) = <dyn ASLScript>::compile(source, None).map_err(|e| e.to_string())?;
        let probe = module.functions.iter().find(|f| f.borrow().name().ends_with(".probe")).unwrap().borrow();
        let has = |test: fn(&BytecodeInstruction) -> bool| {
            probe.blocks.iter().any(|b| b.borrow().instructions.iter().any(test))
        };
        assert!(!has(|ip| matches!(ip.op, Op::StringLen | Op::StringIndex | Op::ArrayLen
            | Op::StrEq | Op::StrNe | Op::IsInst | Op::DynamicTruthy)
            || ip.r#type.is_managed_pointer() && matches!(ip.op, Op::CmpEq | Op::CmpNe | Op::BrEq | Op::BrNe)));
        if source.contains("new int[3]") { assert!(has(|ip| ip.op == Op::ArrayNew)); }
        check(source, expected)
    });
}

#[test]
fn refine_on_matching_edge() {
    let file = CsFile::load(CASES);
    let rows: Vec<_> = file.rows("RefineOnMatchingEdge").into_iter()
        .map(|row| (row[0].str().to_owned(), row[1].str().to_owned())).collect();
    assert_eq!(rows.len(), 2);
    run_table("ASL.Tests.Unit.ReferenceFactsTests.RefineOnMatchingEdge", rows, |expected, source| {
        let (_, module, _) = <dyn ASLScript>::compile(source, None).map_err(|e| e.to_string())?;
        let probe = module.functions.iter().find(|f| f.borrow().name().ends_with(".probe")).unwrap().borrow();
        let mut checks = 0;
        for block in &probe.blocks {
            for ip in &block.borrow().instructions {
                assert!(!matches!(ip.op, Op::StringLen | Op::StringIndex));
                checks += matches!(ip.op, Op::StrEq | Op::StrNe | Op::CmpEq | Op::CmpNe | Op::BrEq | Op::BrNe) as usize;
            }
        }
        assert_eq!(checks, 1);
        check(source, expected)
    });
}

#[test]
fn preserve_identity_faults_and_assignments() {
    let file = CsFile::load(CASES);
    let rows: Vec<_> = file.rows("PreserveIdentityFaultsAndAssignments").into_iter()
        .map(|row| (row[0].str().to_owned(), row[1].str().to_owned())).collect();
    assert_eq!(rows.len(), 10);
    run_table("ASL.Tests.Unit.ReferenceFactsTests.PreserveIdentityFaultsAndAssignments", rows, |expected, source| {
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
