mod support;

use asl::bytecode::op::Op;
use asl::image::ASLX;
use asl::scripting::asl_options::ASLOptions;
use asl::scripting::asl_script::ASLScript;
use support::{cs::CsFile, expect, forge, run_plain, run_table};

#[test]
fn scalarize_local_values() {
    cases("ScalarizeLocalValues", 8, |code| {
        for &(_, op) in code {
            assert!(!matches!(op, Op::New | Op::ArrayNew | Op::FieldLoad | Op::FieldStore
                | Op::ArrayLen | Op::ArrayLoad | Op::ArrayStore));
        }
    });
}

#[test]
fn allocate_on_escaping_arm() {
    cases("AllocateOnEscapingArm", 4, |code| {
        let allocations: Vec<_> = code.iter().filter(|(_, op)| matches!(op, Op::New | Op::ArrayNew)).collect();
        assert_eq!(allocations.len(), 1);
        assert_ne!(allocations[0].0, 0);
    });
}

#[test]
fn preserve_observable_allocations() {
    cases("PreserveObservableAllocations", 11, |code| {
        assert!(code.iter().any(|(_, op)| *op == Op::ArrayNew));
    });
}

fn cases(name: &str, count: usize, inspect: fn(&[(usize, Op)])) {
    let file = CsFile::load("Unit/PartialEscapeTests.cs");
    let rows: Vec<_> = file.rows(name).into_iter()
        .map(|row| (row[0].str().to_owned(), row[1].str().to_owned())).collect();
    assert_eq!(rows.len(), count);
    run_table(&format!("ASL.Tests.Unit.PartialEscapeTests.{name}"), rows, move |expected, source| {
        let (_, module, _) = <dyn ASLScript>::compile(source, None).map_err(|e| e.to_string())?;
        let probe = module.functions.iter().find(|f| f.borrow().name().ends_with(".probe")).unwrap().borrow();
        let mut code = Vec::new();
        for (block, b) in probe.blocks.iter().enumerate() {
            code.extend(b.borrow().instructions.iter().map(|ip| (block, ip.op)));
        }
        inspect(&code);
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
