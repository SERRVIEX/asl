use std::fmt;
use std::hash::{Hash, Hasher};
use std::rc::Rc;

use super::script_object::ScriptObject;

/// One runtime value: an integer, a real or a reference.
///
/// Untagged on purpose. Every register in the bytecode has a static type the generator already
/// decided, so a tag would be a byte per value that nothing ever reads — the bytecode knows what it
/// is holding, and the interpreter reads the bytecode.
///
/// **Two fields rather than a union.** A C++ value is eight bytes because a pointer and an integer
/// can share them; a managed reference cannot overlap a number, because the collector has to be able
/// to tell which one it is looking at. So the number and the reference sit side by side and the
/// bytecode says which is live. Sixteen bytes instead of eight is the price of a collector that is
/// exact without being told anything.
#[derive(Clone, Default)]
pub struct Value {
    bits: i64,
    object: Option<Rc<dyn ScriptObject>>,
}

impl Value {
    /// Nothing: a zero integer and a null reference.
    pub fn null() -> Value {
        Value::default()
    }

    /// The bits, read as an integer.
    pub fn bits(&self) -> i64 {
        self.bits
    }

    /// The bits, read as a real.
    pub fn real(&self) -> f64 {
        f64::from_bits(self.bits as u64)
    }

    /// The object it names, or null.
    pub fn object(&self) -> Option<&Rc<dyn ScriptObject>> {
        self.object.as_ref()
    }

    /// Whether it holds nothing at all.
    pub fn is_null(&self) -> bool {
        self.object.is_none() && self.bits == 0
    }

    fn new(bits: i64, object: Option<Rc<dyn ScriptObject>>) -> Value {
        Value { bits, object }
    }

    /// An integer.
    pub fn int(value: i64) -> Value {
        Value::new(value, None)
    }

    /// A boolean, as the integer the bytecode reads it as.
    pub fn bool(value: bool) -> Value {
        Value::new(if value { 1 } else { 0 }, None)
    }

    /// A real.
    pub fn real2(value: f64) -> Value {
        Value::new(value.to_bits() as i64, None)
    }

    /// A reference to a heap object.
    pub fn r#ref(value: Option<Rc<dyn ScriptObject>>) -> Value {
        Value::new(0, value)
    }

    /// Compares two values by identity.
    pub fn equals(&self, other: &Value) -> bool {
        self.bits == other.bits && self.identity() == other.identity()
    }

    // Which object it names, for identity
    fn identity(&self) -> Option<*const ()> {
        self.object.as_ref().map(|object| Rc::as_ptr(object) as *const ())
    }
}

impl PartialEq for Value {
    fn eq(&self, other: &Value) -> bool {
        self.equals(other)
    }
}

impl Eq for Value {}

impl Hash for Value {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.bits.hash(state);
        self.identity().hash(state);
    }
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.object {
            None => write!(f, "{}", self.bits),
            Some(object) => write!(f, "{}", object),
        }
    }
}

impl fmt::Debug for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}
