//! Predecessor-specific paths through shared conditional and switch blocks.

mod support;

use asl::bytecode::op::Op;
use asl::image::ASLX;
use asl::scripting::asl_options::ASLOptions;
use asl::scripting::asl_script::ASLScript;
use support::{cs::CsFile, expect, fact, forge, run_plain, run_table};

const CASES: &str = "Unit/JumpThreadingTests.cs";

#[test]
fn bypass_known_tests() {
    cases("BypassKnownTests", 5, true);
}

#[test]
fn shared_switch_labels_take_different_edges() {
    fact("ASL.Tests.Unit.JumpThreadingTests.SharedSwitchLabelsTakeDifferentEdges", || {
        let source = CsFile::load(CASES).local("SharedSwitchLabelsTakeDifferentEdges", "source");
        let (_, module, _) = <dyn ASLScript>::compile(&source, None).map_err(|e| e.to_string())?;
        let probe = module.functions.iter().find(|f| f.borrow().name().ends_with(".probe")).unwrap().borrow();
        let entry = probe.blocks[0].borrow();
        assert_eq!(entry.code().len(), 1);
        let dispatch = &entry.code()[0];
        assert_eq!(dispatch.op, Op::Switch);
        assert_eq!(dispatch.case_targets.len(), 2);
        assert_ne!(dispatch.case_targets[0], dispatch.case_targets[1]);
        for target in &dispatch.case_targets {
            assert_eq!(target.borrow().code().len(), 1);
            assert_eq!(target.borrow().code()[0].op, Op::Ret);
        }
        check(&source, "123")
    });
}

#[test]
fn bypass_repeated_predicate() {
    cases("BypassRepeatedPredicate", 2, true);
}

#[test]
fn preserve_required_work() {
    cases("PreserveRequiredWork", 10, false);
}

fn cases(name: &str, count: usize, inspect: bool) {
    let file = CsFile::load(CASES);
    let rows: Vec<_> = file.rows(name).into_iter()
        .map(|row| (row[0].str().to_owned(), row[1].str().to_owned())).collect();
    assert_eq!(rows.len(), count);
    let repeated = name == "BypassRepeatedPredicate";
    run_table(&format!("ASL.Tests.Unit.JumpThreadingTests.{name}"), rows, move |expected, source| {
        if inspect {
            let (_, module, _) = <dyn ASLScript>::compile(source, None).map_err(|e| e.to_string())?;
            let probe = module.functions.iter().find(|f| f.borrow().name().ends_with(".probe")).unwrap().borrow();
            if repeated {
                let entry = probe.blocks[0].borrow();
                let target = entry.code().last().unwrap().args().last().unwrap().block().unwrap();
                assert_eq!(target.borrow().code().len(), 1);
                assert_eq!(target.borrow().code()[0].op, Op::Ret);
                return check(source, expected);
            }
            assert_eq!(probe.blocks.len(), 3);
            assert_eq!(probe.blocks[0].borrow().code().len(), 1);
            assert_eq!(probe.blocks[0].borrow().code()[0].op, Op::BrIf);
            for block in &probe.blocks {
                assert!(!block.borrow().code().iter().any(|ip| matches!(ip.op, Op::Alloca | Op::Store | Op::Switch | Op::Mul)));
            }
        }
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
