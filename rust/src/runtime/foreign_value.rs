use std::cell::RefCell;
use std::rc::{Rc, Weak};

use super::foreign::{HostObject, HostType};
use super::foreign_registry::ForeignRegistry;
use super::script_context::ScriptContext;
use super::script_object::{ScriptInstance, ScriptObject};
use super::value::Value;
use crate::semantics::symbol::TypeSymbol;

/// Reads the host's value into the fields a script will see, in declaration order.
pub type ForeignRead = Rc<dyn Fn(&HostObject) -> Vec<Value>>;

/// Builds the host's value back out of them.
pub type ForeignWrite = Rc<dyn Fn(&[Value]) -> HostObject>;

/// A host value type, mirrored as a struct of the language's own.
///
/// A handle is the wrong shape for a `Vector3` twice over. Value semantics go first: assigning
/// one has to copy, and a reference to a boxed struct does not — writing through it changes a copy
/// that was unboxed on the way in, so a setter appears to work and does nothing. And then speed:
/// every `v.X` through a handle is a call out to the host, which for the type a program touches
/// most is the wrong thing to make expensive.
///
/// So it is copied instead. The script gets a struct with the same fields, laid out and assigned by
/// the language's own rules, and reading `v.x` is a field load like any other. The crossing is
/// where the copy happens — once per value handed over, rather than once per member touched.
///
/// Operations belong on the script side. `Length`, `Dot`, `Normalized` written in ASL
/// run on the fields that are already there; the same three written as externs would copy a vector
/// out and back for every one of them.
pub struct ForeignValue {
    fields: Vec<(String, HostType)>,
    resolved: RefCell<Option<TypeSymbol>>,
    target: HostType,
    name: String,
    module: String,
    read: Option<ForeignRead>,
    write: Option<ForeignWrite>,
}

impl ForeignValue {
    /// The host type.
    pub fn target(&self) -> &HostType {
        &self.target
    }

    /// What a script calls it.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Which ASL module it is declared in.
    pub fn module(&self) -> &str {
        &self.module
    }

    /// What it is called, module and all.
    pub fn qualified_name(&self) -> String {
        format!("{}.{}", self.module, self.name)
    }

    /// Reads the host's value into the fields a script will see.
    pub fn read(&self) -> Option<&ForeignRead> {
        self.read.as_ref()
    }

    /// Builds the host's value back out of them.
    pub fn write(&self) -> Option<&ForeignWrite> {
        self.write.as_ref()
    }

    /// How many fields it has.
    pub fn count(&self) -> i32 {
        self.fields.len() as i32
    }

    pub(crate) fn new(_registry: Weak<ForeignRegistry>, target: HostType, name: String, module: String) -> ForeignValue {
        ForeignValue { fields: Vec::new(), resolved: RefCell::new(None), target, name, module, read: None, write: None }
    }

    /// Declares one field, in the order the marshallers use: `name` its name in the script, `type` what it is.
    pub fn field(&mut self, name: &str, r#type: HostType) -> &mut Self {
        self.fields.push((name.to_string(), r#type));
        self
    }

    /// Says how to copy the host's value in and out: `read` reads it into field values, in declaration
    /// order; `write` builds it from them.
    pub fn marshal(
        &mut self,
        read: impl Fn(&HostObject) -> Vec<Value> + 'static,
        write: impl Fn(&[Value]) -> HostObject + 'static,
    ) -> &mut Self {
        self.read = Some(Rc::new(read));
        self.write = Some(Rc::new(write));
        self
    }

    /// The host's value, as one of the script's structs (`context` where the struct's type is found):
    /// the script value, or nothing when the type was never resolved.
    pub fn from(&self, context: &dyn ScriptContext, value: &HostObject) -> Value {
        let Some(read) = &self.read else { return Value::default() };
        let Some(r#type) = self.resolve(context) else { return Value::default() };
        let Some(instance) = <dyn ScriptContext>::new_instance(Some(r#type)) else { return Value::default() };

        let fields = read(value);
        for (i, field) in fields.into_iter().enumerate().take(self.fields.len()) {
            <dyn ScriptContext>::set(Some(&instance), &self.fields[i].0, field);
        }

        Value::r#ref(Some(instance as Rc<dyn ScriptObject>))
    }

    /// One of the script's structs, as the host's value, or null when it was not one of these.
    pub fn to(&self, value: &Value) -> Option<HostObject> {
        let write = self.write.as_ref()?;
        let instance = value.object()?.downcast::<ScriptInstance>()?;

        let fields: Vec<Value> = self.fields.iter().map(|(name, _)| <dyn ScriptContext>::read(Some(instance), name)).collect();
        Some(write(&fields))
    }

    pub(crate) fn declare(&self, registry: &ForeignRegistry, text: &mut String) {
        // A struct, and its fields are the script's own — nothing here is extern, because the data
        // really is on this side once it has crossed.
        text.push_str("    public struct ");
        text.push_str(&self.name);
        text.push_str("\n    {\n");
        for (field, r#type) in &self.fields {
            text.push_str("        public ");
            text.push_str(&registry.spell(r#type));
            text.push(' ');
            text.push_str(field);
            text.push_str(";\n");
        }

        text.push_str("    }\n\n");
    }

    fn resolve(&self, context: &dyn ScriptContext) -> Option<TypeSymbol> {
        let mut resolved = self.resolved.borrow_mut();
        if resolved.is_none() {
            *resolved = context.find_type(&self.qualified_name());
        }

        resolved.clone()
    }
}
