//! The host binding cases use the same call sites as the C# tests.

mod support;

use std::rc::Rc;

use asl::image::{ASLXHost, ASLX};
use asl::runtime::value::Value;
use asl::scripting::asl_options::ASLOptions;
use asl::scripting::asl_script::ASLScript;
use asl::scripting::asl_script_create::ASLScriptError;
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

#[test]
fn loading_a_linked_file_checks_host_permissions() {
    fact("ASL.Tests.Unit.HostBindingTests.LoadingALinkedFileChecksHostPermissions", || {
        let file = CsFile::load("Unit/HostBindingTests.cs");
        let image = ASLX::compile(&file.consts["Source"], None).unwrap().bytes;
        let options = |host| Some(ASLOptions { host: Some(Rc::new(host)), ..ASLOptions::new() });
        let none = ASLXHost { natives: Some(vec![]), ..Default::default() };
        let unrestricted = <dyn ASLScript>::link(&image, None).unwrap();
        assert!(matches!(<dyn ASLScript>::load_linked(&unrestricted, options(none)), Err(ASLScriptError::Image(_))));
        assert!(!unrestricted.ready());

        let mut host = ASLXHost {
            natives: Some(vec![
                ("Bridge.read".into(), "Bridge.read(int): int".into()),
                ("Bridge.tick".into(), "Bridge.tick(): int".into()),
                ("Bridge.sum".into(), "Bridge.sum(int, int, int, int, int): int".into()),
            ]),
            refused: vec![("Files".into(), "no files".into())],
            ..Default::default()
        };
        let changed = <dyn ASLScript>::link(&image, Some(&host)).unwrap();
        let equivalent = <dyn ASLScript>::link(&image, Some(&host)).unwrap();
        let inherited = <dyn ASLScript>::link(&image, Some(&host)).unwrap();
        host.refused.push(("Bridge.read".into(), "disabled".into()));
        assert!(matches!(<dyn ASLScript>::load_linked(&changed, options(host.clone())), Err(ASLScriptError::Image(_))));
        host.refused.pop();
        host.refused[0].1 = "unavailable".into();
        host.natives.as_mut().unwrap().reverse();
        let explicit = <dyn ASLScript>::load_linked(&equivalent, options(host)).unwrap();
        let inherited = <dyn ASLScript>::load_linked(&inherited, None).unwrap();
        for script in [explicit, inherited] {
            script.bind("Bridge.read", Rc::new(|_, a| Ok(Value::int(a[0].bits() + 1))));
            assert_eq!(script.call_as::<i32>("sample", &[Some(Rc::new(7_i32))]).unwrap(), Some(8));
            script.dispose();
        }
        Ok(())
    });
}

#[test]
fn host_policies_reject_malformed_lists_and_entries() {
    fact("ASL.Tests.Unit.HostBindingTests.HostPoliciesRejectMalformedListsAndEntries", || {
        let file = CsFile::load("Unit/HostBindingTests.cs");
        for policy in file.consts["MalformedPolicies"].lines().map(str::trim).filter(|p| !p.is_empty()) {
            let json = format!(r#"{{"format":"asl-host-api/1",{policy}}}"#);
            let error = ASLXHost::from_json(&json).err().unwrap_or_else(|| panic!("accepted {json}"));
            assert!(error.contains(policy.split('"').nth(1).unwrap()), "{error}");
        }

        assert!(ASLXHost::from_json(r#"{"format":"asl-host-api/1"}"#).unwrap().natives.is_none());
        assert!(ASLXHost::from_json(&ASLXHost::default().to_json()).unwrap().natives.is_none());
        let host = ASLXHost::from_json(r#"{"format":"asl-host-api/1","natives":[],"refused":[{"name":"Bridge"}]}"#).unwrap();
        assert_eq!(host.natives, Some(vec![]));
        assert_eq!(host.why("Bridge.read"), Some("refused by the host"));
        Ok(())
    });
}
