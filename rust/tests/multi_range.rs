mod support;

use asl::bytecode::bytecode_instruction::OperandKind;
use asl::image::ASLX;
use asl::scripting::asl_options::ASLOptions;
use asl::scripting::asl_script::ASLScript;
use support::{cs::CsFile, expect, forge, run_plain, run_table};

const CASES: &str = "Unit/MultiRangeTests.cs";

#[test]
fn remove_impossible_values_and_defaults() {
    cases("RemoveImpossibleValuesAndDefaults", true);
}

#[test]
fn preserve_reachable_values_and_effects() {
    cases("PreserveReachableValuesAndEffects", false);
}

fn cases(name: &str, inspect: bool) {
    let file = CsFile::load(CASES);
    let rows: Vec<_> = file.rows(name).into_iter()
        .map(|row| (row[0].str().to_owned(), row[1].str().to_owned())).collect();
    assert_eq!(rows.len(), if inspect { 10 } else { 7 });
    run_table(&format!("ASL.Tests.Unit.MultiRangeTests.{name}"), rows, move |expected, source| {
        if inspect {
            let (_, module, _) = <dyn ASLScript>::compile(source, None).map_err(|e| e.to_string())?;
            let probe = module.functions.iter().find(|f| f.borrow().name().ends_with(".probe")).unwrap().borrow();
            for block in &probe.blocks {
                for ip in &block.borrow().instructions {
                    assert!(!ip.operands.iter().any(|o| o.kind() == OperandKind::Immediate && o.constant() == 999));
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
