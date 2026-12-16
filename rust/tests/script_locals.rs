mod support;

use std::cell::Cell;
use std::rc::Rc;

use asl::bytecode::op::Op;
use asl::image::ASLX;
use asl::runtime::value::Value;
use asl::scripting::asl_options::ASLOptions;
use asl::scripting::asl_script::ASLScript;
use support::{cs::CsFile, expect, fact, forge, run_plain, run_table};

const CASES: &str = "Unit/ScriptLocalTests.cs";

fn options() -> ASLOptions {
    let mut options = ASLOptions::new();
    options.standard_library = false;
    options
}

#[test]
fn private_counters_use_local_storage() {
    fact("ASL.Tests.Unit.ScriptLocalTests.PrivateCountersUseLocalStorage", || {
        let cases = CsFile::load(CASES);
        let source = cases.konst("Counters");
        let (_, module, _) = <dyn ASLScript>::compile(source, Some(&options())).map_err(|e| e.to_string())?;
        let body = module.functions.iter().find(|f| f.borrow().symbol().is_some_and(|m| m.is_script_body())).unwrap().borrow();
        for block in &body.blocks {
            assert!(block.borrow().instructions.iter().all(|ip| !matches!(ip.op, Op::StaticLoad | Op::StaticStore)));
        }
        check_runs(source, "210", "210")
    });
}

#[test]
fn scope_aliases_and_width_survive_reload() {
    let cases: Vec<_> = CsFile::load(CASES)
        .rows("ScopeAliasesAndWidthSurviveReload")
        .into_iter()
        .map(|row| (row[0].str().to_string(), (row[1].str().to_string(), row[2].str().to_string())))
        .collect();
    assert!(!cases.is_empty());
    run_table("ASL.Tests.Unit.ScriptLocalTests.ScopeAliasesAndWidthSurviveReload", cases, |first, (second, source)| {
        check_runs(source, first, second)
    });
}

#[test]
fn reentry_can_replace_the_value_read_after_a_call() {
    fact("ASL.Tests.Unit.ScriptLocalTests.ReentryCanReplaceTheValueReadAfterACall", || {
        let cases = CsFile::load(CASES);
        let script = forge(cases.konst("Nested"), options())?;
        let weak = Rc::downgrade(&script);
        let count = Rc::new(Cell::new(0));
        let calls = count.clone();
        script.bind("Bridge.next", Rc::new(move |_, _| {
            calls.set(calls.get() + 1);
            if calls.get() == 2 {
                let result = weak.upgrade().unwrap().run(&[])?;
                assert_eq!(result.unwrap().downcast_ref::<i32>(), Some(&6));
            }
            Ok(Value::int(calls.get()))
        }));
        expect(Some("6"), run_plain(&script))?;
        assert_eq!(count.get(), 4);
        script.dispose();
        Ok(())
    });
}

fn check_runs(source: &str, first: &str, second: &str) -> Result<(), String> {
    let script = forge(source, options())?;
    let bytes = ASLX::compile(source, Some(&options())).map_err(|e| e.to_string())?.bytes;
    let loaded = <dyn ASLScript>::load(&bytes, None).map_err(|e| e.to_string())?;
    for program in [script, loaded] {
        expect(Some(first), run_plain(&program))?;
        expect(Some(second), run_plain(&program))?;
        program.dispose();
    }
    Ok(())
}
