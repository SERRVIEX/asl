mod support;

use std::rc::Rc;

use asl::bytecode::op::Op;
use asl::image::ASLX;
use asl::scripting::asl_options::ASLOptions;
use asl::scripting::asl_script::ASLScript;
use support::{cs::CsFile, expect, forge, run_plain, run_table, show};

#[test]
fn specialize_constant_arguments() {
    cases("SpecializeConstantArguments", 8, |expected, source| {
        let (_, module, _) = <dyn ASLScript>::compile(source, None).map_err(|e| e.to_string())?;
        let probe = module.functions.iter().find(|f| f.borrow().name().ends_with(".probe")).unwrap().borrow();
        assert_eq!(probe.blocks.len(), 1);
        assert!(!probe.blocks[0].borrow().instructions.iter().any(|ip| ip.op == Op::Call));
        assert!(module.functions.iter().any(|f| f.borrow().name().ends_with(".select") && f.borrow().blocks.len() > 1));
        check(source, expected, false)
    });
}

#[test]
fn bound_variants_and_keep_the_named_entry() {
    cases("BoundVariantsAndKeepTheNamedEntry", 1, |expected, source| {
        let (_, module, _) = <dyn ASLScript>::compile(source, None).map_err(|e| e.to_string())?;
        let probe = module.functions.iter().find(|f| f.borrow().name().ends_with(".probe")).unwrap().borrow();
        let calls: usize = probe.blocks.iter().map(|b| {
            b.borrow().instructions.iter().filter(|ip| ip.op == Op::Call).count()
        }).sum();
        assert_eq!(calls, 2);
        check(source, expected, true)
    });
}

#[test]
fn keep_evaluation_order_faults_and_dispatch() {
    cases("KeepEvaluationOrderFaultsAndDispatch", 8, |expected, source| check(source, expected, false));
}

fn cases(name: &str, count: usize, body: fn(&str, &String) -> Result<(), String>) {
    let file = CsFile::load("Unit/FunctionSpecializationTests.cs");
    let rows: Vec<_> = file.rows(name).into_iter()
        .map(|row| (row[0].str().to_owned(), row[1].str().to_owned())).collect();
    assert_eq!(rows.len(), count);
    run_table(&format!("ASL.Tests.Unit.FunctionSpecializationTests.{name}"), rows, body);
}

fn check(source: &str, expected: &str, check_entry: bool) -> Result<(), String> {
    let direct = forge(source, ASLOptions::new())?;
    let bytes = ASLX::compile(source, None).map_err(|e| e.to_string())?.bytes;
    let loaded = <dyn ASLScript>::load(&bytes, None).map_err(|e| e.to_string())?;
    for program in [direct, loaded] {
        expect(Some(expected), run_plain(&program))?;
        if check_entry {
            let result = program.call("select", &[Some(Rc::new(5i32)), Some(Rc::new(42i32))])
                .map_err(|e| e.message().to_string())?;
            assert_eq!(show(&result.unwrap()), "47");
        }
        program.dispose();
    }
    Ok(())
}
