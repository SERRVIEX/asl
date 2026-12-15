use std::any::{Any, TypeId};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::{Rc, Weak};

use super::foreign::{Foreign, HostObject, HostType, HostTypeCode, HostTyped};
use super::foreign_entry::ForeignEntry;
use super::foreign_value::ForeignValue;
use super::script_context::ScriptContext;
use super::script_object::{ScriptArray, ScriptObject};
use super::value::Value;

/// The host types a script may see, and what they are called there.
///
/// One place to say `this host type is that ASL type`. The name is separate from the type on
/// purpose: `Game.Object` cannot be `Object` in a language that already has one, and
/// a host should be able to say so without renaming its own class.
///
/// **It writes the declaration as well as the binding.** A registration knows the member's name,
/// what it returns and what it takes, which is everything the ASL declaration needs — so the
/// declaration is generated from it rather than written beside it. Two hand-written descriptions of
/// one API disagree eventually, and the disagreement shows up as a script that compiles and then
/// calls something that is not there.
///
/// [`HostType`] is used for identity and for naming types in signatures. Nothing ever asks a type
/// what its members are — that is reflection, which a phone forbids and a trimmer removes. The members
/// are the closures registered here, and for the host's own types a generator will write them.
///
/// Made shared (`Rc`), since its entries and mirrors name types through it; the tables are `RefCell`s,
/// so registering takes `&self`.
pub struct ForeignRegistry {
    entries: RefCell<HashMap<TypeId, Rc<RefCell<ForeignEntry>>>>,
    order: RefCell<Vec<Rc<RefCell<ForeignEntry>>>>,
    values: RefCell<HashMap<TypeId, Rc<RefCell<ForeignValue>>>>,
    // The C# dictionary's insertion order, which `declare` writes the mirrors in (a HashMap keeps none)
    value_order: RefCell<Vec<Rc<RefCell<ForeignValue>>>>,
    bound: RefCell<Option<Weak<dyn ScriptContext>>>,
    module: String,
    this: Weak<ForeignRegistry>,
}

impl ForeignRegistry {
    /// Which ASL module the declarations go in.
    pub fn module(&self) -> &str {
        &self.module
    }

    /// The runtime this was bound to, or null before it has been (or once it is gone).
    ///
    /// **So a host function can call back into script.** A handler written in a script arrives here
    /// as a delegate and has to be run when the thing it was given to happens, which means reaching the
    /// runtime from inside a registration. [`ScriptContext::invoke`] is re-entrant, so calling in
    /// from a host function is the same arrangement as script calling script. Held weakly: the
    /// context's host functions hold this registry's closures, and a strong reference back would keep
    /// both for ever.
    pub fn bound(&self) -> Option<Rc<dyn ScriptContext>> {
        self.bound.borrow().as_ref().and_then(Weak::upgrade)
    }

    /// Creates a registry for one module: the ASL module the types are declared in (the C# default is `"Host"`).
    pub fn new(module: &str) -> Rc<ForeignRegistry> {
        Rc::new_cyclic(|this| ForeignRegistry {
            entries: RefCell::new(HashMap::new()),
            order: RefCell::new(Vec::new()),
            values: RefCell::new(HashMap::new()),
            value_order: RefCell::new(Vec::new()),
            bound: RefCell::new(None),
            module: module.to_string(),
            this: this.clone(),
        })
    }

    /// Registers a host type: `name` what a script calls it, or null for the host's name; `module`
    /// which ASL module it goes in, or null for its host namespace. Somewhere to declare its members.
    pub fn add<T: HostTyped + ?Sized>(&self, name: Option<&str>, module: Option<&str>) -> Rc<RefCell<ForeignEntry>> {
        self.add_type(T::host_type(), name, module)
    }

    /// Registers a host type.
    ///
    /// The namespace comes across by default, which is usually the answer to a name that collides:
    /// `Game.Object` becomes `Game.Object` and never meets the language's own
    /// `Object` at all. Renaming stays available for when two namespaces are not enough.
    ///
    /// A value type is refused (a panic, the C# ArgumentException). Not because it could not be
    /// supported, but because the way everything else here works — hold the object, reach members
    /// through closures — is wrong for one: mutating a copied struct through a closure changes the
    /// copy, so a setter would appear to work and do nothing. Registering one needs marshalling by
    /// value ([`add_value`](ForeignRegistry::add_value)), and the honest answer is to say so here
    /// rather than at three in the morning.
    pub fn add_type(&self, r#type: HostType, name: Option<&str>, module: Option<&str>) -> Rc<RefCell<ForeignEntry>> {
        if let Some(already) = self.entries.borrow().get(&r#type.id()) {
            return already.clone();
        }

        if self.values.borrow().contains_key(&r#type.id()) {
            panic!(
                "'{}' is already registered as a value type, which is copied across rather than held. It cannot also be held by reference.",
                r#type.name()
            );
        }

        if r#type.is_value_type() {
            panic!(
                "'{}' is a value type. Holding one by reference would make its setters silently write to a copy - register it with \
                 add_value, which mirrors it as a struct of the language's own and copies it across.",
                r#type.name()
            );
        }

        let name = name.unwrap_or(r#type.name()).to_string();
        let module = module.or(r#type.namespace()).unwrap_or(&self.module).to_string();
        let id = r#type.id();
        let entry = Rc::new(RefCell::new(ForeignEntry::new(self.this.clone(), r#type, name, module)));
        self.entries.borrow_mut().insert(id, entry.clone());
        self.order.borrow_mut().push(entry.clone());
        entry
    }

    /// Registers a host value type, mirrored as a struct on the script side: somewhere to declare its
    /// fields and say how it is copied.
    pub fn add_value_type(&self, r#type: HostType, name: Option<&str>, module: Option<&str>) -> Rc<RefCell<ForeignValue>> {
        if let Some(already) = self.values.borrow().get(&r#type.id()) {
            return already.clone();
        }

        let name = name.unwrap_or(r#type.name()).to_string();
        let module = module.or(r#type.namespace()).unwrap_or(&self.module).to_string();
        let id = r#type.id();
        let mirror = Rc::new(RefCell::new(ForeignValue::new(self.this.clone(), r#type, name, module)));
        self.values.borrow_mut().insert(id, mirror.clone());
        self.value_order.borrow_mut().push(mirror.clone());
        mirror
    }

    /// Registers a host value type, mirrored as a struct on the script side.
    pub fn add_value<T: HostTyped>(&self, name: Option<&str>, module: Option<&str>) -> Rc<RefCell<ForeignValue>> {
        self.add_value_type(T::host_type(), name, module)
    }

    /// A host value, as a script value, copying it if it is a mirrored struct.
    pub fn from(&self, value: Option<&HostObject>) -> Value {
        let Some(value) = value else { return Value::null() };
        let any: &dyn Any = &**value;

        if let Some(bound) = self.bound() {
            let mirror = self.values.borrow().get(&any.type_id()).cloned();
            if let Some(mirror) = mirror {
                return mirror.borrow().from(&*bound, value);
            }
        }

        // An array crosses as an array. Held as a handle it would be something a script can carry
        // and not index, which is the one thing anybody wants an array for. (A `dyn Any` cannot be
        // asked its element type: the arrays a host hands over are `Vec`s of these.)
        macro_rules! arrays {
            ($($t:ty),*) => {
                $(if let Some(items) = any.downcast_ref::<Vec<$t>>() {
                    let copy = ScriptArray::new(items.len() as i32, Foreign::shape_of(&HostType::of::<$t>()));
                    for (i, item) in items.iter().enumerate() {
                        copy.write(i as i32, self.from(Some(&(Rc::new(item.clone()) as HostObject))));
                    }

                    return Value::r#ref(Some(Rc::new(copy) as Rc<dyn ScriptObject>));
                })*
            };
        }

        arrays!(bool, u8, i8, i16, u16, i32, u32, i64, u64, f32, f64, char, String);
        if let Some(items) = any.downcast_ref::<Vec<HostObject>>() {
            let copy = ScriptArray::new(items.len() as i32, Foreign::shape_of(&HostType::of::<dyn Any>()));
            for (i, item) in items.iter().enumerate() {
                copy.write(i as i32, self.from(Some(item)));
            }

            return Value::r#ref(Some(Rc::new(copy) as Rc<dyn ScriptObject>));
        }

        if let Some(items) = any.downcast_ref::<Vec<Option<HostObject>>>() {
            let copy = ScriptArray::new(items.len() as i32, Foreign::shape_of(&HostType::of::<dyn Any>()));
            for (i, item) in items.iter().enumerate() {
                copy.write(i as i32, self.from(item.as_ref()));
            }

            return Value::r#ref(Some(Rc::new(copy) as Rc<dyn ScriptObject>));
        }

        Foreign::from(Some(value))
    }

    /// A script value as the host type wanted, copying it if it is a mirrored struct.
    ///
    /// An array of a machine type or of strings comes back as a `Vec` of it; an array of anything else
    /// as a `Vec<Option<HostObject>>` (a `Vec` of the host's own type cannot be made from `dyn Any`s).
    pub fn to(&self, value: &Value, wanted: &HostType) -> Option<HostObject> {
        let mirror = self.values.borrow().get(&wanted.id()).cloned();
        if let Some(mirror) = mirror {
            return mirror.borrow().to(value);
        }

        if let Some(element) = wanted.element_type() {
            let given = value.object()?.downcast::<ScriptArray>()?;
            let count = given.length();

            macro_rules! made {
                ($t:ty) => {{
                    let mut made: Vec<$t> = Vec::with_capacity(count as usize);
                    for i in 0..count {
                        let item = self.to(&given.read(i), element);
                        made.push(item.and_then(|item| item.downcast_ref::<$t>().cloned()).unwrap_or_default());
                    }

                    Rc::new(made) as HostObject
                }};
            }

            if element.is_enum() || element.id() == TypeId::of::<dyn Any>() {
                let made: Vec<Option<HostObject>> = (0..count).map(|i| self.to(&given.read(i), element)).collect();
                return Some(Rc::new(made));
            }

            return Some(match element.code() {
                HostTypeCode::Boolean => made!(bool),
                HostTypeCode::Byte => made!(u8),
                HostTypeCode::SByte => made!(i8),
                HostTypeCode::Int16 => made!(i16),
                HostTypeCode::UInt16 => made!(u16),
                HostTypeCode::Int32 => made!(i32),
                HostTypeCode::UInt32 => made!(u32),
                HostTypeCode::Int64 => made!(i64),
                HostTypeCode::UInt64 => made!(u64),
                HostTypeCode::Single => made!(f32),
                HostTypeCode::Double => made!(f64),
                HostTypeCode::Char => made!(char),
                HostTypeCode::String => made!(String),
                _ => {
                    let made: Vec<Option<HostObject>> = (0..count).map(|i| self.to(&given.read(i), element)).collect();
                    Rc::new(made)
                }
            });
        }

        Foreign::to(value, wanted)
    }

    /// Whether this type crosses as a copy rather than as a handle.
    pub fn mirrors(&self, r#type: &HostType) -> bool {
        self.values.borrow().contains_key(&r#type.id())
    }

    /// What a script calls this type, or null when it was never registered.
    ///
    /// The difference from [`spell`](ForeignRegistry::spell) is that this says "not registered" rather than
    /// answering `any`. Walking a base chain needs to tell those apart.
    pub fn names(&self, r#type: &HostType) -> Option<String> {
        if let Some(entry) = self.entries.borrow().get(&r#type.id()) {
            return Some(entry.borrow().name().to_string());
        }

        self.values.borrow().get(&r#type.id()).map(|mirror| mirror.borrow().name().to_string())
    }

    /// What a script calls this type: its ASL spelling.
    ///
    /// The machine types map to the language's own; anything registered maps to the name it was given;
    /// anything else is `any`, which is honest — a script can hold it and hand it back, and that
    /// is all it can do until somebody registers it.
    pub fn spell(&self, r#type: &HostType) -> String {
        if let Some(named) = self.names(r#type) {
            return named;
        }

        if let Some(element) = r#type.element_type() {
            return self.spell(element) + "[]";
        }

        match r#type.code() {
            HostTypeCode::Boolean => "bool",
            HostTypeCode::Byte | HostTypeCode::SByte => "byte",
            HostTypeCode::Int16 | HostTypeCode::UInt16 | HostTypeCode::Int32 | HostTypeCode::UInt32 => "int",
            HostTypeCode::Int64 | HostTypeCode::UInt64 => "long",
            HostTypeCode::Single => "float",
            HostTypeCode::Double => "double",
            HostTypeCode::String => "string",
            HostTypeCode::Empty => "void",
            _ if r#type.is_void() => "void",
            _ => "any",
        }
        .to_string()
    }

    /// Binds every member into what a script runs in (a Forge script, or an interpreter).
    ///
    /// The context is kept, not just its host table: copying a mirrored struct across means making
    /// one of the script's objects, and only the context knows the types those are made of.
    pub fn bind_to(&self, context: &Rc<dyn ScriptContext>) {
        *self.bound.borrow_mut() = Some(Rc::downgrade(context));
        for entry in self.order.borrow().iter() {
            entry.borrow().bind_to(context.host());
        }
    }

    /// The ASL that declares what was registered: source a compilation can be given like any other.
    pub fn declare(&self) -> String {
        let mut text = String::new();
        text.push_str("// Generated from the host's registrations. Do not edit: what a script may reach\n");
        text.push_str("// is decided in the host, and this is that decision written where a script can read it.\n");

        // Grouped, because a module is written once however many of its types were registered, and
        // in the order they were registered so the file is stable between runs.
        let order = self.order.borrow();
        let values = self.value_order.borrow();
        let mut modules: Vec<String> = Vec::new();
        for module in order.iter().map(|e| e.borrow().module().to_string()).chain(values.iter().map(|v| v.borrow().module().to_string())) {
            if !modules.contains(&module) {
                modules.push(module);
            }
        }

        for module in &modules {
            text.push_str("\nmodule ");
            text.push_str(module);
            text.push_str("\n{\n");

            // Structs first: a class declaring a field of one reads better when the struct is above
            // it, and the compiler does not care either way.
            for mirror in values.iter().filter(|v| v.borrow().module() == module) {
                mirror.borrow().declare(self, &mut text);
            }

            for entry in order.iter().filter(|e| e.borrow().module() == module) {
                entry.borrow().declare(self, &mut text);
            }

            text.push_str("}\n");
        }

        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::foreign::HostTyped;

    struct Widget;
    struct Label;

    impl HostTyped for Widget {
        fn host_type() -> HostType {
            HostType::class::<Widget>("Widget", Some("Game"))
        }
    }

    impl HostTyped for Label {
        fn host_type() -> HostType {
            HostType::class::<Label>("Label", Some("Game")).with_base(Widget::host_type())
        }
    }

    #[test]
    fn declares_what_was_registered() {
        let registry = ForeignRegistry::new("Host");
        registry.add::<Widget>(None, None);
        registry
            .add::<Label>(None, None)
            .borrow_mut()
            .get("text", HostType::of::<String>(), |_| Ok(Value::null()))
            .set("text", HostType::of::<String>(), |_, _| Ok(()))
            .method("show", HostType::of::<()>(), vec![HostType::of::<i32>()], |_, _| Ok(Value::null()), &["times"]);
        let text = registry.declare();
        assert!(text.contains("module Game\n{\n    public class Widget\n    {\n    }\n"), "{}", text);
        assert!(text.contains("    public class Label extends Widget\n"), "{}", text);
        assert!(text.contains("        public extern text: string { public get; public set; }\n"), "{}", text);
        assert!(text.contains("        public extern function show(times: int): void;\n"), "{}", text);
        assert_eq!(registry.spell(&HostType::of::<Vec<f64>>()), "double[]");
    }

    #[test]
    fn arrays_cross_both_ways() {
        let registry = ForeignRegistry::new("Host");
        let value = registry.from(Some(&(Rc::new(vec![1i32, 2, 3]) as HostObject)));
        let back = registry.to(&value, &HostType::of::<Vec<i32>>()).unwrap();
        assert_eq!(back.downcast_ref::<Vec<i32>>().unwrap(), &vec![1, 2, 3]);
    }
}
