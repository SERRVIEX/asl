//! Generated JSON types follow their live values, including those in independent scripts.

mod support;

use std::rc::Rc;

use asl::forge::forge_types::ForgeTypes;
use asl::scripting::asl_runtime::ASLRuntime;
use asl::scripting::asl_script::ASLScript;
use support::{cs::CsFile, fact};

fn make() -> Rc<dyn ASLScript> {
    let file = CsFile::load("Unit/ForgeJsonLifetimeTests.cs");
    <dyn ASLScript>::forge(&file.consts["Source"], None).unwrap()
}

fn transient_types() -> usize {
    (1..ForgeTypes::count())
        .filter_map(ForgeTypes::find)
        .filter(|shape| shape.is_shape() && shape.name().contains("tempLayout"))
        .count()
}

#[test]
fn transient_types_are_reclaimed_while_the_script_is_live() {
    fact("ASL.Tests.Unit.ForgeJsonLifetimeTests.TransientTypesAreReclaimedWhileTheScriptIsLive", || {
        let script = make();
        ASLRuntime::collect();
        assert_eq!(script.call_as::<i32>("churn", &[]).unwrap(), Some(21000));
        assert!(transient_types() < 1500);
        ASLRuntime::collect();
        assert_eq!(transient_types(), 0);
        assert_eq!(script.call_as::<i32>("keep", &[]).unwrap(), Some(19));
        script.dispose();
        Ok(())
    });
}

#[test]
fn a_second_script_keeps_its_nested_layouts_after_unload_and_reuse() {
    fact("ASL.Tests.Unit.ForgeJsonLifetimeTests.ASecondScriptKeepsItsNestedLayoutsAfterUnloadAndReuse", || {
        let survivor = make();
        assert_eq!(survivor.call_as::<i32>("keep", &[]).unwrap(), Some(19));
        let other = make();
        assert_eq!(other.call_as::<i32>("keep", &[]).unwrap(), Some(19));
        assert_eq!(other.call_as::<i32>("churn", &[]).unwrap(), Some(21000));
        other.dispose();
        ASLRuntime::collect();
        assert_eq!(survivor.call_as::<i32>("churn", &[]).unwrap(), Some(21000));
        ASLRuntime::collect();
        assert_eq!(survivor.call_as::<String>("read", &[]).unwrap().as_deref(), Some(r#"{"anchor":[{"nested":{"hp":19}}]}"#));
        survivor.dispose();
        Ok(())
    });
}

#[test]
fn a_host_collection_preserves_distinct_layouts_in_the_suspended_frame() {
    fact("ASL.Tests.Unit.ForgeJsonLifetimeTests.AHostCollectionPreservesDistinctLayoutsInTheSuspendedFrame", || {
        let file = CsFile::load("Unit/ForgeJsonLifetimeTests.cs");
        let script = <dyn ASLScript>::forge(&file.consts["Reentrant"], None).unwrap();
        script.bind("Bridge.collect", Rc::new(|_, _| {
            ASLRuntime::collect();
            Ok(asl::runtime::value::Value::int(0))
        }));
        assert_eq!(script.call_as::<String>("process", &[]).unwrap().as_deref(), Some(r#"[{"a":1,"b":2},{"a:int,b":3}]"#));
        script.dispose();
        Ok(())
    });
}
