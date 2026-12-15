use std::cell::RefCell;
use std::rc::Rc;

use super::host_functions::HostFunctions;
use super::runtime_layout::RuntimeLayout;
use super::script_object::{FieldShape, ScriptArray, ScriptInstance, ScriptObject, ScriptString};
use super::value::Value;
use crate::scripting::asl_exception::ASLException;
use crate::semantics::compilation::Compilation;
use crate::semantics::symbol::{FieldSymbol, Symbol, TypeSymbol};

/// Where a script prints: the Rust stand-in for `TextWriter`, shared by whoever set it and the context writing to it.
pub type TextWriter = Rc<RefCell<dyn std::io::Write>>;

/// The console: where a script prints when nothing else was said (`Console.Out`).
pub fn console() -> TextWriter {
    Rc::new(RefCell::new(std::io::stdout()))
}

/// What a script runs in, whichever engine runs it: what it was compiled from, where it
/// prints, and the host functions its `extern` methods call.
///
/// A host function is handed this, not the engine: what it needs from a run is the same on all of
/// them — the output to write to, the types to make objects of — and none of it is how the engine
/// executes.
///
/// The abstract class is a trait an engine's context implements (Forge's `ForgeScriptContext`); the
/// state the C# base class keeps is [`ScriptContextBase`], which the implementor holds and lends out
/// through [`compilation`](ScriptContext::compilation), [`output`](ScriptContext::output) and
/// [`host`](ScriptContext::host). The C# statics are on `dyn ScriptContext` (`<dyn ScriptContext>::read(..)`).
pub trait ScriptContext {
    /// What the script was compiled from.
    fn compilation(&self) -> &Compilation;

    /// Where what a script prints is written.
    fn output(&self) -> TextWriter;

    /// Says where what a script prints is written.
    fn set_output(&self, value: TextWriter);

    /// What the host implements for the methods a script declares `extern`.
    fn host(&self) -> &HostFunctions;

    /// Calls something callable the script made — a delegate or closure handed to the host.
    ///
    /// Re-entrant: a host function can call script the same way script calls script. What the script
    /// throws and does not catch is the error (a host function hands it on with `?`, as itself).
    fn invoke(&self, callable: Option<&Rc<dyn ScriptObject>>, arguments: &[Value]) -> Result<Value, ASLException>;

    /// A new object of a type the script declared, or null when nothing declares that name.
    fn new(&self, qualified_name: &str) -> Option<Rc<ScriptInstance>> {
        <dyn ScriptContext>::new_instance(self.compilation().find_type(qualified_name, -1))
    }

    /// Finds a type the compilation declares.
    fn find_type(&self, qualified_name: &str) -> Option<TypeSymbol> {
        self.compilation().find_type(qualified_name, -1)
    }
}

/// The state of the C# abstract class: what an engine's [`ScriptContext`] holds.
pub struct ScriptContextBase {
    /// What the script was compiled from.
    pub compilation: Compilation,

    /// Where what a script prints is written (the console until set).
    pub output: RefCell<TextWriter>,

    /// What the host implements for the methods a script declares `extern`.
    pub host: HostFunctions,
}

impl ScriptContextBase {
    /// Starts a context over a compilation (the C# protected constructor).
    pub fn new(compilation: Compilation) -> ScriptContextBase {
        ScriptContextBase { compilation, output: RefCell::new(console()), host: HostFunctions::new() }
    }
}

impl dyn ScriptContext {
    /// Reads one field of an object by name: its value, or nothing when the type has no such field.
    pub fn read(instance: Option<&ScriptInstance>, field: &str) -> Value {
        let Some(instance) = instance else { return Value::default() };
        let Some(r#type) = instance.r#type() else { return Value::default() };
        let Some(declared) = <dyn ScriptContext>::field_of(Some(&r#type), field) else { return Value::default() };
        instance.read(RuntimeLayout::index_of(Some(&r#type), &declared))
    }

    /// Writes one field of an object by name: whether the type has a field of that name.
    pub fn set(instance: Option<&ScriptInstance>, field: &str, value: Value) -> bool {
        let Some(instance) = instance else { return false };
        let Some(r#type) = instance.r#type() else { return false };
        let Some(declared) = <dyn ScriptContext>::field_of(Some(&r#type), field) else { return false };
        instance.write(RuntimeLayout::index_of(Some(&r#type), &declared), value);
        true
    }

    /// A string, as a value.
    pub fn text(text: &str) -> Value {
        Value::r#ref(Some(Rc::new(ScriptString::new(text))))
    }

    /// An array of references, as a value.
    pub fn array(elements: &[Value]) -> Value {
        let array = ScriptArray::new(elements.len() as i32, FieldShape::full());
        for (i, element) in elements.iter().enumerate() {
            array.write(i as i32, element.clone());
        }

        Value::r#ref(Some(Rc::new(array)))
    }

    /// A new instance, its struct fields already the zeroed structs they must be.
    ///
    /// A struct field holds a struct from the moment the object exists — that is what a value type
    /// means, and it is why nothing ever has to check for one before reaching through it. Recursive,
    /// because a struct holding a struct is the same question one level down.
    pub(crate) fn new_instance(r#type: Option<TypeSymbol>) -> Option<Rc<ScriptInstance>> {
        let r#type = r#type?;
        let layout = RuntimeLayout::of(&r#type);
        Some(<dyn ScriptContext>::new_instance_in(r#type, &layout))
    }

    /// The same, when the layout is already to hand.
    pub(crate) fn new_instance_in(r#type: TypeSymbol, layout: &RuntimeLayout) -> Rc<ScriptInstance> {
        let instance = Rc::new(ScriptInstance::new(Some(r#type), layout.shapes().clone()));

        // Asked once rather than per field. Most types have no struct field, and for those this walk
        // was a loop over every field of the type, on every allocation, to do nothing at all.
        if !layout.has_struct_fields() {
            return instance;
        }

        for (i, nested) in layout.struct_fields().iter().enumerate() {
            if let Some(nested) = nested {
                let made = <dyn ScriptContext>::new_instance(Some(nested.clone())).map(|made| made as Rc<dyn ScriptObject>);
                instance.write(i as i32, Value::r#ref(made));
            }
        }

        instance
    }

    /// Finds a field by name, anywhere in the chain.
    ///
    /// Up the chain and not only on the type itself: a message on Exception is a field an
    /// OutOfRangeException has, and looking only at what the derived type declares finds nothing
    /// and writes nowhere.
    pub(crate) fn field_of(r#type: Option<&TypeSymbol>, field: &str) -> Option<FieldSymbol> {
        let mut at = r#type.cloned();
        while let Some(current) = at {
            let members = current.members_ref();
            for member in members.iter() {
                if let Symbol::Field(declared) = member {
                    if declared.name() == field {
                        return Some(declared.clone());
                    }
                }
            }

            at = current.base_symbol();
        }

        None
    }
}
