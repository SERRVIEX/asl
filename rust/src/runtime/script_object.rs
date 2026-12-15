use std::any::Any;
use std::cell::RefCell;
use std::fmt;
use std::rc::Rc;

use super::value::Value;
use crate::bytecode::bytecode_type::{BytecodeType, BytecodeTypeKind};
use crate::semantics::symbol::{MethodSymbol, TypeSymbol};

/// What a heap object is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ObjectKind {
    /// An instance of a class or a struct.
    Instance,

    /// An array.
    Array,

    /// A string.
    String,

    /// A method with a receiver.
    Delegate,

    /// A value type in a reference.
    Boxed,

    /// An object belonging to the host.
    Foreign,
}

/// Anything a reference can point at.
///
/// Separate classes rather than one fat header with a payload the kind reinterprets. The C++ has one
/// because the collector owns every object and wants them all the same shape; here the collector is
/// the CLR's, and giving a string a `char[]` and an array a `Value[]` costs nothing and
/// means neither can be read as the other.
///
/// That is the one structural decision in this runtime worth stating. The C++ hand-rolls a
/// generational mark-sweep heap because C++ has no collector. Building a second collector into a
/// runtime that already has one would be strictly worse: two collectors, one of which the platform
/// cannot see, and manual byte packing where real references are available. What is kept exactly is
/// everything *observable* — field widths still narrow on store, a struct is still copied at
/// every value boundary, and identity still means identity.
///
/// In Rust the abstract class is a trait, held as `Rc<dyn ScriptObject>` (identity is the `Rc`'s
/// address), so an engine can add kinds of its own (Forge's `ForgeReference`). `is T` is
/// [`as_any`](ScriptObject::as_any) and a downcast, or [`downcast`](<dyn ScriptObject>::downcast).
pub trait ScriptObject: fmt::Display + 'static {
    /// What sort of object it is.
    fn kind(&self) -> ObjectKind;

    /// The type it is an instance of, when it has one.
    fn r#type(&self) -> Option<TypeSymbol>;

    /// Itself, to downcast to what it really is.
    fn as_any(&self) -> &dyn Any;
}

impl dyn ScriptObject {
    /// It as one of the kinds of object, or null when it is another.
    pub fn downcast<T: ScriptObject>(&self) -> Option<&T> {
        self.as_any().downcast_ref::<T>()
    }
}

/// An instance of a class or a struct.
///
/// Fields sit in one run, indexed by the layout rather than addressed by byte offset — the packing
/// exists to save memory in a runtime that lays bytes out itself, and the platform does that here.
/// What the packing decided that **is** kept is the width: a field narrows on the way in and
/// widens on the way out, so a `byte` holding 300 is 44 exactly as it was.
pub struct ScriptInstance {
    fields: RefCell<Vec<Value>>,
    shapes: Rc<[FieldShape]>,
    r#type: Option<TypeSymbol>,
}

impl ScriptInstance {
    /// How many fields it has.
    pub fn field_count(&self) -> i32 {
        self.fields.borrow().len() as i32
    }

    /// Creates an instance: `type` its type, `shapes` how wide each field is, in layout order.
    pub fn new(r#type: Option<TypeSymbol>, shapes: Rc<[FieldShape]>) -> ScriptInstance {
        let fields = RefCell::new(vec![Value::default(); shapes.len()]);
        ScriptInstance { fields, shapes, r#type }
    }

    /// Reads one field.
    pub fn read(&self, index: i32) -> Value {
        let fields = self.fields.borrow();
        if (index as u32 as usize) < fields.len() {
            fields[index as usize].clone()
        } else {
            Value::default()
        }
    }

    /// Writes one field, narrowed to its declared width.
    pub fn write(&self, index: i32, value: Value) {
        let mut fields = self.fields.borrow_mut();
        if (index as u32 as usize) < fields.len() {
            fields[index as usize] = Widths::narrow(value, self.shapes[index as usize]);
        }
    }

    /// Copies another instance's fields into this one.
    ///
    /// What assigning a struct means: the bytes move, not a pointer. Everything else about value
    /// semantics follows from this one operation happening at every value boundary.
    pub fn copy_from(&self, source: &ScriptInstance) {
        if std::ptr::eq(self, source) {
            return;
        }

        let from = source.fields.borrow();
        let mut to = self.fields.borrow_mut();
        let count = to.len().min(from.len());
        to[..count].clone_from_slice(&from[..count]);
    }
}

impl ScriptObject for ScriptInstance {
    fn kind(&self) -> ObjectKind {
        ObjectKind::Instance
    }

    fn r#type(&self) -> Option<TypeSymbol> {
        self.r#type.clone()
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl fmt::Display for ScriptInstance {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.r#type {
            Some(r#type) => write!(f, "{}", r#type.name()),
            None => write!(f, "object"),
        }
    }
}

/// How wide a field or slot is, and whether its bytes are a float.
///
/// `width`: one, four or eight bytes. `is_float`: whether four bytes there are a `float` rather than an
/// `int`. The bits do not say which, and reading one as the other is a number that means nothing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct FieldShape {
    /// One, four or eight bytes.
    pub width: i32,

    /// Whether four bytes there are a `float` rather than an `int`.
    pub is_float: bool,

    /// Whether the bytes are the whole of the value, with no reference beside them.
    ///
    /// Only an array asks. Knowing it lets a hundred million `int`s be a hundred million
    /// four-byte cells rather than a hundred million sixteen-byte values, which is the difference
    /// between four hundred megabytes and one and a half gigabytes. It defaults to false so that a
    /// shape nobody thought about holds references and merely wastes room, rather than holding
    /// numbers and losing them.
    pub is_number: bool,
}

impl FieldShape {
    /// A shape of a width (`is_number` false, as the C# init leaves it).
    pub fn new(width: i32, is_float: bool) -> FieldShape {
        FieldShape { width, is_float, is_number: false }
    }

    /// The same shape, saying whether it is a number (the C# `{ IsNumber = .. }`).
    pub fn with_is_number(mut self, is_number: bool) -> FieldShape {
        self.is_number = is_number;
        self
    }

    /// A full-width slot with no narrowing.
    pub fn full() -> FieldShape {
        FieldShape::new(8, false)
    }
}

/// Narrowing a value to the width the thing it is stored in holds.
pub struct Widths;

impl Widths {
    /// Narrows a value on its way into storage.
    ///
    /// A one-byte field is unsigned, because `byte` is 0..255 and `bool` is 0 or 1 — neither
    /// has a sign to extend. A four-byte one is signed, because that width is `int` and
    /// `char`, and a code point never sets the top bit, so one rule covers both.
    pub fn narrow(value: Value, shape: FieldShape) -> Value {
        if value.reference().is_some() {
            return value;
        }

        if shape.is_float && shape.width == 4 {
            return Value::real2(value.real() as f32 as f64);
        }

        match shape.width {
            1 => Value::int(value.bits() as u8 as i64),
            4 => Value::int(value.bits() as i32 as i64),
            _ => value,
        }
    }

    /// The shape a bytecode type is stored at: its width and whether it is a float.
    pub fn shape_of(r#type: &BytecodeType) -> FieldShape {
        let width = r#type.width();
        FieldShape::new(if width == 0 { 8 } else { width }, r#type.kind == BytecodeTypeKind::F32).with_is_number(!matches!(
            r#type.kind,
            BytecodeTypeKind::Ptr | BytecodeTypeKind::Struct | BytecodeTypeKind::Void
        ))
    }
}

/// An array.
///
/// The elements are kept in whatever holds them exactly: a `byte[]` for one-byte elements, an
/// `int[]` or `float[]` for four, a `long[]` for eight, and only where an element can
/// be a reference does it cost a whole [`Value`]. A [`Value`] is sixteen bytes,
/// because a managed reference cannot share room with a number — paying that for an array of
/// integers, which cannot hold a reference at all, would be paying four times over for the storage
/// that is the whole point of the array.
///
/// The widths are the ones the language declares, so narrowing on store falls out of the storage
/// rather than being applied to it: writing 300 into an element of a `byte[]` keeps 44, because
/// that is what a byte is, and no separate rule exists that could disagree with the one for fields.
pub struct ScriptArray {
    values: Option<RefCell<Vec<Value>>>,
    longs: Option<RefCell<Vec<i64>>>,
    ints: Option<RefCell<Vec<i32>>>,
    floats: Option<RefCell<Vec<f32>>>,
    bytes: Option<RefCell<Vec<u8>>>,
    shape: FieldShape,
    length: i32,
    r#type: Option<TypeSymbol>,
}

impl ScriptArray {
    /// How wide each element is.
    pub fn shape(&self) -> FieldShape {
        self.shape
    }

    /// How many elements it holds.
    pub fn length(&self) -> i32 {
        self.length
    }

    /// Whether an element of it can be a reference.
    pub fn holds_references(&self) -> bool {
        self.values.is_some()
    }

    /// The elements, when they are values rather than numbers.
    ///
    /// Empty for an array of numbers, which has no [`Value`]s to hand out. Anything that
    /// walks an array of either goes through [`read`](ScriptArray::read). A copy: the C# hands out
    /// the array itself, which a `RefCell` cannot lend past this call.
    pub fn elements(&self) -> Vec<Value> {
        self.values.as_ref().map(|values| values.borrow().clone()).unwrap_or_default()
    }

    /// Creates an array: `length` elements, each `shape` wide (and whether it is a number at all).
    pub fn new(length: i32, shape: FieldShape) -> ScriptArray {
        let count = length.max(0) as usize;
        let mut array = ScriptArray {
            values: None,
            longs: None,
            ints: None,
            floats: None,
            bytes: None,
            shape,
            length,
            r#type: None,
        };

        if !shape.is_number {
            array.values = Some(RefCell::new(vec![Value::default(); count]));
        } else if shape.width == 1 {
            array.bytes = Some(RefCell::new(vec![0; count]));
        } else if shape.width == 4 && shape.is_float {
            array.floats = Some(RefCell::new(vec![0.0; count]));
        } else if shape.width == 4 {
            array.ints = Some(RefCell::new(vec![0; count]));
        } else {
            array.longs = Some(RefCell::new(vec![0; count]));
        }

        array
    }

    /// The same array, of a type (the C# `{ Type = .. }`).
    pub fn with_type(mut self, r#type: Option<TypeSymbol>) -> ScriptArray {
        self.r#type = r#type;
        self
    }

    /// Reads one element (outside the array: a panic, the C# IndexOutOfRangeException).
    pub fn read(&self, index: i32) -> Value {
        let at = index as usize;
        if let Some(values) = &self.values {
            return values.borrow()[at].clone();
        }

        if let Some(ints) = &self.ints {
            return Value::int(ints.borrow()[at] as i64);
        }

        if let Some(longs) = &self.longs {
            return Value::int(longs.borrow()[at]);
        }

        match &self.bytes {
            Some(bytes) => Value::int(bytes.borrow()[at] as i64),
            None => Value::real2(self.floats.as_ref().expect("an array holds something").borrow()[at] as f64),
        }
    }

    /// Writes one element, narrowed to what the element is.
    pub fn write(&self, index: i32, value: Value) {
        let at = index as usize;
        if let Some(values) = &self.values {
            values.borrow_mut()[at] = Widths::narrow(value, self.shape);
        } else if let Some(ints) = &self.ints {
            ints.borrow_mut()[at] = value.bits() as i32;
        } else if let Some(longs) = &self.longs {
            longs.borrow_mut()[at] = value.bits();
        } else if let Some(bytes) = &self.bytes {
            bytes.borrow_mut()[at] = value.bits() as u8;
        } else {
            self.floats.as_ref().expect("an array holds something").borrow_mut()[at] = value.real() as f32;
        }
    }
}

impl ScriptObject for ScriptArray {
    fn kind(&self) -> ObjectKind {
        ObjectKind::Array
    }

    fn r#type(&self) -> Option<TypeSymbol> {
        self.r#type.clone()
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl fmt::Display for ScriptArray {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}]", self.length)
    }
}

/// A string.
///
/// Its own object rather than a bare `String`, because a reference in this language points
/// at something with identity and a kind — and because the language's `char` is a code point,
/// which a string's bytes are not indexed by.
pub struct ScriptString {
    text: String,
    r#type: Option<TypeSymbol>,
}

impl ScriptString {
    /// What it holds.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// How many code points it holds.
    ///
    /// Code points, not UTF-16 units: a character in this language is twenty-one bits, so a string
    /// holding one emoji has a length of one.
    pub fn length(&self) -> i32 {
        self.text.chars().count() as i32
    }

    /// Creates a string.
    pub fn new(text: impl Into<String>) -> ScriptString {
        ScriptString { text: text.into(), r#type: None }
    }

    /// The same string, of a type (the C# `{ Type = .. }`).
    pub fn with_type(mut self, r#type: Option<TypeSymbol>) -> ScriptString {
        self.r#type = r#type;
        self
    }

    /// The code point at one position (counted in code points), or 0 when the index is outside the string.
    pub fn char_at(&self, index: i32) -> i32 {
        if index < 0 {
            return 0;
        }

        self.text.chars().nth(index as usize).map(|c| c as i32).unwrap_or(0)
    }
}

impl ScriptObject for ScriptString {
    fn kind(&self) -> ObjectKind {
        ObjectKind::String
    }

    fn r#type(&self) -> Option<TypeSymbol> {
        self.r#type.clone()
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl fmt::Display for ScriptString {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text)
    }
}

/// A method with a receiver.
pub struct ScriptDelegate {
    method: MethodSymbol,
    target: Option<Rc<dyn ScriptObject>>,
    r#type: Option<TypeSymbol>,
}

impl ScriptDelegate {
    /// What it calls.
    pub fn method(&self) -> &MethodSymbol {
        &self.method
    }

    /// What it calls it on.
    pub fn target(&self) -> Option<&Rc<dyn ScriptObject>> {
        self.target.as_ref()
    }

    /// Creates a delegate: `method` what it calls, `target` what it calls it on (null for a static method).
    pub fn new(method: MethodSymbol, target: Option<Rc<dyn ScriptObject>>) -> ScriptDelegate {
        ScriptDelegate { method, target, r#type: None }
    }

    /// The same delegate, of a type (the C# `{ Type = .. }`).
    pub fn with_type(mut self, r#type: Option<TypeSymbol>) -> ScriptDelegate {
        self.r#type = r#type;
        self
    }
}

impl ScriptObject for ScriptDelegate {
    fn kind(&self) -> ObjectKind {
        ObjectKind::Delegate
    }

    fn r#type(&self) -> Option<TypeSymbol> {
        self.r#type.clone()
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl fmt::Display for ScriptDelegate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.method.qualified_name())
    }
}

/// A value type in a reference.
pub struct ScriptBox {
    value: Value,
    r#type: Option<TypeSymbol>,
}

impl ScriptBox {
    /// What is inside.
    pub fn value(&self) -> &Value {
        &self.value
    }

    /// Creates a box: `value` what is inside, `type` what it was.
    pub fn new(value: Value, r#type: Option<TypeSymbol>) -> ScriptBox {
        ScriptBox { value, r#type }
    }
}

impl ScriptObject for ScriptBox {
    fn kind(&self) -> ObjectKind {
        ObjectKind::Boxed
    }

    fn r#type(&self) -> Option<TypeSymbol> {
        self.r#type.clone()
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl fmt::Display for ScriptBox {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.value)
    }
}
