mod support;

use asl::bytecode::bytecode_instruction::OperandKind;
use asl::bytecode::op::Op;
use asl::image::ASLX;
use asl::scripting::asl_options::ASLOptions;
use asl::scripting::asl_script::ASLScript;
use support::{cs::CsFile, expect, forge, run_plain, run_table};

const CASES: &str = "Unit/RangePropagationTests.cs";

#[test]
fn prove_impossible_paths() {
    cases("ProveImpossiblePaths", true);
}

#[test]
fn keep_unproven_paths_and_faults() {
    cases("KeepUnprovenPathsAndFaults", false);
}

fn cases(name: &str, inspect: bool) {
    let file = CsFile::load(CASES);
    let rows: Vec<_> = file.rows(name).into_iter()
        .map(|row| (row[0].str().to_owned(), row[1].str().to_owned())).collect();
    assert_eq!(rows.len(), 9);
    run_table(&format!("ASL.Tests.Unit.RangePropagationTests.{name}"), rows, move |expected, source| {
        if inspect {
            let (_, module, _) = <dyn ASLScript>::compile(source, None).map_err(|e| e.to_string())?;
            let probe = module.functions.iter().find(|f| f.borrow().name().ends_with(".probe")).unwrap().borrow();
            for block in &probe.blocks {
                for ip in &block.borrow().instructions {
                    assert!(!ip.operands.iter().any(|o| o.kind() == OperandKind::Immediate && o.constant() == 999));
                    assert!(!matches!(ip.op, Op::Mul | Op::Rem) && !ip.case_values.contains(&-2));
                }
            }
        }
        let direct = forge(source, ASLOptions::new())?;
        let bytes = ASLX::compile(source, None).map_err(|e| e.to_string())?.bytes;
        let loaded = <dyn ASLScript>::load(&bytes, None).map_err(|e| e.to_string())?;
        for program in [direct, loaded] {
            expect(Some(expected), run_plain(&program))?;
            program.dispose();
        }
        Ok(())
    });
}
