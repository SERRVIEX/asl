use std::cell::RefCell;
use std::fmt;
use std::hash::{Hash, Hasher};
use std::rc::Rc;

use super::script_object::{ScriptArray, ScriptInstance, ScriptObject};

/// What a [`Value`]'s reference points at: an object, or a location.
///
/// The C# keeps an `object?` and asks it which of the two it is; Rust says so in the type.
#[derive(Clone)]
pub enum Reference {
    /// A heap object.
    Object(Rc<dyn ScriptObject>),

    /// A location that can be written through.
    Address(Rc<Address>),
}

impl Reference {
    /// The address of what it points at, for identity.
    fn identity(&self) -> *const () {
        match self {
            Reference::Object(object) => Rc::as_ptr(object) as *const (),
            Reference::Address(address) => Rc::as_ptr(address) as *const (),
        }
    }
}

/// One runtime value: an integer, a real, a reference, or the address of a location.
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
    reference: Option<Reference>,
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

    /// What it points at, when it points at anything.
    pub fn reference(&self) -> Option<&Reference> {
        self.reference.as_ref()
    }

    /// The bits, read as a real.
    pub fn real(&self) -> f64 {
        f64::from_bits(self.bits as u64)
    }

    /// The object it names, or null.
    pub fn object(&self) -> Option<&Rc<dyn ScriptObject>> {
        match &self.reference {
            Some(Reference::Object(object)) => Some(object),
            _ => None,
        }
    }

    /// The location it names, or null.
    pub fn address(&self) -> Option<&Rc<Address>> {
        match &self.reference {
            Some(Reference::Address(address)) => Some(address),
            _ => None,
        }
    }

    /// Whether it holds nothing at all.
    pub fn is_null(&self) -> bool {
        self.reference.is_none() && self.bits == 0
    }

    fn new(bits: i64, reference: Option<Reference>) -> Value {
        Value { bits, reference }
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
        Value::new(0, value.map(Reference::Object))
    }

    /// A reference to a location that can be written through.
    pub fn of(address: Rc<Address>) -> Value {
        Value::new(0, Some(Reference::Address(address)))
    }

    /// Compares two values by identity.
    pub fn equals(&self, other: &Value) -> bool {
        self.bits == other.bits
            && match (&self.reference, &other.reference) {
                (None, None) => true,
                (Some(a), Some(b)) => a.identity() == b.identity(),
                _ => false,
            }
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
        self.reference.as_ref().map(Reference::identity).hash(state);
    }
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.reference {
            None => write!(f, "{}", self.bits),
            Some(Reference::Object(object)) => write!(f, "{}", object),
            Some(Reference::Address(_)) => write!(f, "<address>"),
        }
    }
}

impl fmt::Debug for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

/// A location a value can be read from and written to.
///
/// What `alloca`, `field.addr` and `array.addr` produce. In the C++ this is a raw byte
/// address and the instruction that reads through it carries the width — the same shape as a typed
/// byref in CIL, where the load instruction is what says how many bytes to take.
///
/// Here it is a container and an index instead, because a managed runtime has no raw addresses to
/// hand out and would not be allowed to keep one across a collection if it did. The width still
/// travels on the instruction, and narrowing still happens on the store — that part is observable, and
/// a `byte` that did not wrap would be a different language.
pub enum Address {
    /// One element of a value array: a frame slot, or an array's element.
    Slot(SlotAddress),

    /// One element of one array.
    Element(ElementAddress),

    /// One field of one object.
    Field(FieldAddress),
}

impl Address {
    /// Reads what is there.
    pub fn read(&self) -> Value {
        match self {
            Address::Slot(slot) => slot.read(),
            Address::Element(element) => element.read(),
            Address::Field(field) => field.read(),
        }
    }

    /// Writes what should be there.
    pub fn write(&self, value: Value) {
        match self {
            Address::Slot(slot) => slot.write(value),
            Address::Element(element) => element.write(value),
            Address::Field(field) => field.write(value),
        }
    }
}

/// One element of a value array: a frame slot, or an array's element.
///
/// The run of slots is shared (`Rc<RefCell<..>>`), as the C# array is a reference both the frame and
/// the address hold.
pub struct SlotAddress {
    storage: Rc<RefCell<Vec<Value>>>,
    index: i32,
}

impl SlotAddress {
    /// Which slot it names.
    pub fn index(&self) -> i32 {
        self.index
    }

    /// Names one slot.
    pub fn new(storage: Rc<RefCell<Vec<Value>>>, index: i32) -> SlotAddress {
        SlotAddress { storage, index }
    }

    /// Reads what is there.
    pub fn read(&self) -> Value {
        let storage = self.storage.borrow();
        if (self.index as u32 as usize) < storage.len() {
            storage[self.index as usize].clone()
        } else {
            Value::default()
        }
    }

    /// Writes what should be there.
    pub fn write(&self, value: Value) {
        let mut storage = self.storage.borrow_mut();
        if (self.index as u32 as usize) < storage.len() {
            storage[self.index as usize] = value;
        }
    }
}

/// One element of one array.
///
/// Distinct from [`SlotAddress`] because an array of numbers has no run of
/// [`Value`]s to point into — the element is four bytes of an `int[]`, and reaching it
/// means going through the array that knows that.
pub struct ElementAddress {
    array: Rc<dyn ScriptObject>,
    index: i32,
}

impl ElementAddress {
    /// Names one element (`array` a [`ScriptArray`]; anything else reads nothing and keeps nothing).
    pub fn new(array: Rc<dyn ScriptObject>, index: i32) -> ElementAddress {
        ElementAddress { array, index }
    }

    fn array(&self) -> Option<&ScriptArray> {
        self.array.as_any().downcast_ref::<ScriptArray>()
    }

    /// Reads what is there.
    pub fn read(&self) -> Value {
        match self.array() {
            Some(array) if (self.index as u32) < (array.length() as u32) => array.read(self.index),
            _ => Value::default(),
        }
    }

    /// Writes what should be there.
    pub fn write(&self, value: Value) {
        if let Some(array) = self.array() {
            if (self.index as u32) < (array.length() as u32) {
                array.write(self.index, value);
            }
        }
    }
}

/// One field of one object.
pub struct FieldAddress {
    instance: Rc<dyn ScriptObject>,
    index: i32,
}

impl FieldAddress {
    /// Names one field (`instance` a [`ScriptInstance`]).
    pub fn new(instance: Rc<dyn ScriptObject>, index: i32) -> FieldAddress {
        FieldAddress { instance, index }
    }

    fn instance(&self) -> Option<&ScriptInstance> {
        self.instance.as_any().downcast_ref::<ScriptInstance>()
    }

    /// Reads what is there.
    pub fn read(&self) -> Value {
        self.instance().map(|instance| instance.read(self.index)).unwrap_or_default()
    }

    /// Writes what should be there.
    pub fn write(&self, value: Value) {
        if let Some(instance) = self.instance() {
            instance.write(self.index, value);
        }
    }
}
