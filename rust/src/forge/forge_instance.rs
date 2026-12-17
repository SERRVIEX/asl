use std::any::Any;
use std::fmt;
use std::rc::Rc;

use crate::bytecode::bytecode_instruction::FunctionRef;
use crate::forge::forge_calls::ForgeCalls;
use crate::forge::forge_gate::ForgeGate;
use crate::forge::forge_json_objects::ForgeJSONObjects;
use crate::forge::forge_roots::ForgeReference;
use crate::forge::forge_runtime::{ForgeCallee, ForgeStack};
use crate::forge::forge_script::ForgeScript;
use crate::forge::forge_structs::ForgeStructs;
use crate::forge::forge_values::ForgeValues;
use crate::forge::sweeper::Sweeper;
use crate::runtime::foreign::HostObject;
use crate::runtime::runtime_layout::RuntimeLayout;
use crate::runtime::script_context::ScriptContext;
use crate::runtime::script_object::ScriptObject;
use crate::scripting::asl_exception::ASLException;
use crate::scripting::asl_instance::ASLInstance;
use crate::scripting::asl_script::ASLScript;
use crate::semantics::symbol::FieldSymbol;

/// One of a Forge script's objects (or delegates), held by the host.
///
/// Kept alive on Sweeper for as long as the host holds this.
pub struct ForgeInstance {
    reference: ForgeReference,
    script: Option<Rc<ForgeScript>>,
}

impl ForgeInstance {
    /// The script it belongs to, when it is known.
    pub(crate) fn from(&self) -> Option<&Rc<ForgeScript>> {
        self.script.as_ref()
    }

    /// The block; once its script is gone, it is let go of with it.
    ///
    /// # Panics
    /// The script this object belongs to is disposed (the C# `ObjectDisposedException`).
    pub fn block(&self) -> *mut u64 {
        if self.script.as_ref().is_some_and(|s| s.is_disposed()) {
            panic!(
                "Cannot access a disposed object. Object name: '{}': the script this object belongs to is disposed",
                self.type_name().unwrap_or_else(|| "ASLInstance".to_string())
            );
        }

        self.reference.block()
    }

    // Held under its script's owner (or the one given, when the script is not at hand): let go of with that script
    pub fn new(block: *mut u64, script: Option<Rc<ForgeScript>>, owner: i32) -> ForgeInstance {
        let owner = script.as_ref().map(|s| s.owner()).unwrap_or(owner);
        ForgeInstance { reference: ForgeReference::new(block, owner), script }
    }

    fn script(&self) -> &Rc<ForgeScript> {
        self.script.as_ref().unwrap_or_else(|| panic!("an exception object reads its fields only"))
    }

    fn method(&self, script: &ForgeScript, member: &str, arity: i32) -> Option<FunctionRef> {
        let mut at = self.reference.r#type();
        while let Some(link) = at {
            // A generic's instantiation keeps its methods under the generic's name, the type's arguments last:
            // `List<int>`'s get is `List.get<int>`
            let qualified = link.qualified_name();
            let name = match link.instantiated_from() {
                Some(generic) if qualified.starts_with(&generic.qualified_name()) => {
                    let generic_name = generic.qualified_name();
                    format!("{}.{}{}", generic_name, member, &qualified[generic_name.len()..])
                }
                _ => format!("{}.{}", qualified, member),
            };
            let found = script.module().functions.iter().find(|f| {
                let f = f.borrow();
                f.name() == name && f.parameter_types.len() as i32 == arity
            });
            if let Some(found) = found {
                return Some(found.clone());
            }

            at = link.base_symbol();
        }

        None
    }

    fn field(&self, member: &str) -> (Rc<RuntimeLayout>, usize, FieldSymbol) {
        // A disposed script's types have let go of their members: said as disposed before they are looked in
        self.block();
        if let Some(r#type) = self.reference.r#type() {
            if let Some(field) = <dyn ScriptContext>::field_of(Some(&r#type), member) {
                return (RuntimeLayout::of(&r#type), RuntimeLayout::index_of(Some(&r#type), &field) as usize, field);
            }
        }

        panic!("'{}' has no field or property '{}' (Parameter 'member')", self.type_name().unwrap_or_default(), member);
    }
}

impl ASLInstance for ForgeInstance {
    fn type_name(&self) -> Option<String> {
        self.reference.r#type().map(|t| t.qualified_name())
    }

    fn get(&self, member: &str) -> Result<Option<HostObject>, ASLException> {
        ForgeCalls::catching(|| {
            let _gate = ForgeGate::enter();
            if let Some(script) = self.script.as_ref() {
                if let Some(getter) = self.method(script, member, 1) {
                    return script.invoke(&getter, Some(self), &[]);
                }
            }

            let (layout, index, field) = self.field(member);
            unsafe {
                let word = ForgeStructs::read_field(ForgeStack::calling(), self.block(), &layout, index);
                ForgeValues::object_of(word, Some(&field.r#type()), self.script.as_ref())
            }
        })
    }

    fn set(&self, member: &str, value: Option<HostObject>) -> Result<(), ASLException> {
        ForgeCalls::catching(|| {
            let _gate = ForgeGate::enter();
            if let Some(script) = self.script.as_ref() {
                if let Some(setter) = self.method(script, member, 2) {
                    script.invoke(&setter, Some(self), &[value]);
                    return;
                }
            }

            let (layout, index, field) = self.field(member);
            unsafe {
                let word = ForgeValues::argument_of(ForgeStack::calling(), value.as_ref(), Some(&field.r#type()), member);
                ForgeStructs::write_field(ForgeStack::calling(), self.block(), &layout, index, word);
            }
        })
    }

    fn call(&self, method: &str, arguments: &[Option<HostObject>]) -> Result<Option<HostObject>, ASLException> {
        let script = self.script().clone();
        if script.is_disposed() {
            panic!("Cannot access a disposed object. Object name: 'ForgeInstance'.");
        }

        let Some((function, full)) = ForgeScript::with_defaults(|arity| self.method(&script, method, arity), arguments, 1) else {
            panic!(
                "'{}' has no method '{}' taking {} argument{} (Parameter 'method')",
                self.type_name().unwrap_or_default(),
                method,
                arguments.len(),
                if arguments.len() == 1 { "" } else { "s" }
            );
        };

        ForgeCalls::catching(|| script.invoke(&function, Some(self), &full))
    }

    fn invoke(&self, arguments: &[Option<HostObject>]) -> Result<Option<HostObject>, ASLException> {
        let _gate = ForgeGate::enter();
        let block = self.block();
        if unsafe { Sweeper::kind_of(*block) } != Sweeper::KIND_DELEGATE {
            panic!("'{}' is not a delegate", self.type_name().unwrap_or_else(|| "this".to_string()));
        }

        let script = self.script().clone();
        let callee = unsafe { *block.add(2) } as *mut ForgeCallee;
        let Some(function) = script.lowered().function_of(callee) else {
            panic!("the delegate's function is not the script's");
        };

        // A carried target (a closure's captures, a method's object) goes first, as the script passes it
        let target = unsafe { *block.add(1) };
        ForgeCalls::catching(|| {
            if target == 0 {
                return script.invoke(&function, None, arguments);
            }

            let carried = ForgeInstance::new(target as *mut u64, Some(script.clone()), 0);
            script.invoke(&function, Some(&carried), arguments)
        })
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl fmt::Display for ForgeInstance {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        let _gate = ForgeGate::enter();
        let text = unsafe { ForgeJSONObjects::text_of(ForgeStack::calling(), self.block()) };
        out.write_str(&text)
    }
}
