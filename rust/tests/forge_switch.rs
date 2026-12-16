mod support;

use asl::bytecode::op::Op;
use asl::image::ASLX;
use asl::scripting::asl_options::ASLOptions;
use asl::scripting::asl_script::ASLScript;
use support::{cs::CsFile, fact, forge};

#[test]
fn sparse_and_dense_tables_dispatch_at_long_limits() {
    fact("ASL.Tests.Unit.ForgeSwitchTests.SparseAndDenseTablesDispatchAtLongLimits", || {
        let cases = CsFile::load("Unit/ForgeSwitchTests.cs");
        let source = cases.konst("Source");
        let (_, module, _) = <dyn ASLScript>::compile(source, None).map_err(|e| e.to_string())?;
        let body = module.functions.iter().find(|f| f.borrow().name().ends_with(".classify")).unwrap().borrow();
        assert!(body.blocks.iter().any(|block| block.borrow().instructions.iter().any(|ip| {
            ip.op == Op::Switch && ip.case_values.contains(&i64::MIN) && ip.case_values.contains(&i64::MAX)
        })));

        let direct = forge(source, ASLOptions::new())?;
        let bytes = ASLX::compile(source, None).map_err(|e| e.to_string())?.bytes;
        let loaded = <dyn ASLScript>::load(&bytes, None).map_err(|e| e.to_string())?;
        for program in [direct, loaded] {
            let classify = program.function1::<i64, i32>("classify");
            for (key, expected) in [(i64::MIN, 1), (0, 2), (i64::MAX, 3), (-1, 4)] {
                assert_eq!(classify(key).map_err(|e| e.message().to_owned())?, Some(expected));
            }

            let nearby = program.function1::<i64, i32>("nearby");
            for (key, expected) in [(i64::MAX - 2, 5), (i64::MAX - 1, 6), (i64::MAX, 7), (i64::MIN, 6)] {
                assert_eq!(nearby(key).map_err(|e| e.message().to_owned())?, Some(expected));
            }
            program.dispose();
        }
        Ok(())
    });
}
