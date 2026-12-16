//! The host binding cases use the same call sites as the C# tests.

mod support;

use std::rc::Rc;

use asl::runtime::value::Value;
use asl::scripting::asl_script::ASLScript;
use support::{cs::CsFile, fact};

fn make() -> Rc<dyn ASLScript> {
    let file = CsFile::load("Unit/HostBindingTests.cs");
    <dyn ASLScript>::forge(&file.consts["Source"], None).unwrap_or_else(|e| panic!("{e}"))
}

#[test]
fn rebinding_an_active_site_affects_its_next_call() {
    fact("ASL.Tests.Unit.HostBindingTests.RebindingAnActiveSiteAffectsItsNextCall", || {
        let script = make();
        let sample = || script.call_as::<i32>("sample", &[Some(Rc::new(7_i32))]).unwrap();
        script.bind("Bridge.read", Rc::new(|_, a| Ok(Value::int(a[0].bits() + 1))));
        assert_eq!(sample(), Some(8));
        let weak = Rc::downgrade(&script);
        script.bind("Bridge.read", Rc::new(move |context, a| {
            context.host().bind_arity("Bridge.read", 1, Rc::new(|_, inner| Ok(Value::int(inner[0].bits() * 10))));
            let nested = weak.upgrade().unwrap().call_as::<i32>("sample", &[Some(Rc::new(3_i32))])?.unwrap();
            Ok(Value::int(nested as i64 + a[0].bits()))
        }));
        assert_eq!(sample(), Some(37));
        script.bind("Bridge.read", Rc::new(|_, _| Ok(Value::int(100))));
        assert_eq!(sample(), Some(70));
        script.bind_arity("Bridge.read", 1, Rc::new(|_, _| Ok(Value::int(42))));
        assert_eq!(sample(), Some(42));
        script.dispose();
        Ok(())
    });
}

#[test]
fn host_arguments_remain_independent() {
    fact("ASL.Tests.Unit.HostBindingTests.HostArgumentsRemainIndependent", || {
        let script = make();
        script.bind("Bridge.read", Rc::new(|_, a| Ok(a[0].clone())));
        script.bind("Bridge.sum", Rc::new(|_, a| Ok(Value::int(a.iter().map(Value::bits).sum()))));
        script.bind("Bridge.tick", Rc::new(|_, a| Ok(Value::int(a.len() as i64 + 1))));
        assert_eq!(script.call_as::<i32>("sample", &[Some(Rc::new(1_i32))]).unwrap(), Some(1));
        assert_eq!(script.call_as::<i32>("sample", &[Some(Rc::new(2_i32))]).unwrap(), Some(2));
        assert_eq!(script.call_as::<i32>("batch", &[]).unwrap(), Some(16));
        script.dispose();
        Ok(())
    });
}
