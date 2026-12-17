use std::collections::HashMap;
use std::rc::Rc;

use crate::bytecode::bytecode_type::BytecodeTypeKind;
use crate::forge::forge_casts::ForgeCasts;
use crate::forge::forge_exceptions::ForgeExceptions;
use crate::forge::forge_instruction::ForgeInstruction;
use crate::forge::forge_json_objects::ForgeJSONObjects;
use crate::forge::forge_runtime::{ForgeCallee, ForgeGlobal, ForgeStack};
use crate::forge::forge_strings::{ForgeStrings, ForgeText};
use crate::forge::forge_types::ForgeTypes;
use crate::forge::sweeper::Sweeper;
use crate::runtime::runtime_layout::RuntimeLayout;
use crate::semantics::r#type::ASLType;
use crate::semantics::symbol::TypeSymbol;

// The C# class's static field: each class's shape, made the first time it is asked for
static SHAPES: ForgeGlobal<HashMap<TypeSymbol, Rc<Shape>>> = ForgeGlobal::new(HashMap::new);

/// The objects of the library's data classes (`TomlTable`, `TomlArray`, `XmlElement`) as native code makes and reads
/// them: a class found by its name, its fields by theirs, its arrays grown in place.
pub(crate) struct ForgeData;

/// A class's fields: where each is, and what its arrays hold.
pub(crate) struct Shape {
    fields: HashMap<String, usize>,
    elements: HashMap<String, ASLType>,
    pub r#type: TypeSymbol,
    pub words: i64,
}

impl Shape {
    fn new(r#type: TypeSymbol) -> Shape {
        let layout = RuntimeLayout::of(&r#type);
        let mut fields = HashMap::new();
        let mut elements = HashMap::new();
        for (field, index) in layout.indices() {
            fields.insert(field.name().to_string(), layout.words()[*index as usize] as usize);
            if let Some(array) = field.r#type().as_array() {
                elements.insert(field.name().to_string(), array.element());
            }
        }

        Shape { fields, elements, words: layout.size() as i64 - 1, r#type }
    }

    /// The word a field is at in an object (its header the first).
    pub fn at(&self, field: &str) -> usize {
        self.fields[field]
    }

    /// What an array field holds.
    pub fn element(&self, field: &str) -> &ASLType {
        &self.elements[field]
    }

    /// Whether a value is an object of this class.
    pub unsafe fn holds(&self, value: *mut u64) -> bool {
        !value.is_null() && Sweeper::kind_of(*value) == Sweeper::KIND_OBJECT && (*value & 0xFFFF_FFFF) as i32 == ForgeTypes::id(&self.r#type)
    }

    /// A new object of it, its fields zero.
    pub unsafe fn new_object(&self, f: *mut u64) -> *mut u64 {
        Sweeper::allocate(f, 1 + self.words, Sweeper::header(Sweeper::KIND_OBJECT, ForgeTypes::id(&self.r#type) as u64))
    }

    /// A field's word of an object.
    pub unsafe fn get(&self, object: *mut u64, field: &str) -> u64 {
        *object.add(self.at(field))
    }

    /// Sets a field's word of an object.
    pub unsafe fn set(&self, object: *mut u64, field: &str, value: u64) {
        *object.add(self.at(field)) = value;
    }

    /// An int field of an object.
    pub unsafe fn count(&self, object: *mut u64, field: &str) -> i64 {
        self.get(object, field) as i32 as i64
    }

    /// Sets an int field.
    pub unsafe fn set_count(&self, object: *mut u64, field: &str, value: i64) {
        self.set(object, field, value as i32 as i64 as u64);
    }
}

impl ForgeData {
    /// A library class by its qualified name (`System.TomlTable`), as the running code knows it.
    pub unsafe fn shape_of(f: *mut u64, name: &str) -> Rc<Shape> {
        let module = (*(*f.add(ForgeStack::CALLEE_WORD) as *mut ForgeCallee)).module;
        let r#type = ForgeExceptions::class(module, name).unwrap_or_else(|| panic!("the library's {name} is not loaded"));
        let shapes = &mut *SHAPES.get();
        shapes.entry(r#type.clone()).or_insert_with(|| Rc::new(Shape::new(r#type))).clone()
    }

    /// An array of a field's element type, as `new T[length]` makes it.
    pub unsafe fn new_array(f: *mut u64, shape: &Shape, field: &str, length: i64) -> *mut u64 {
        ForgeJSONObjects::new_array(f, shape.element(field), length)
    }

    /// An array of references' length.
    pub unsafe fn length(array: *mut u64) -> i64 {
        if array.is_null() { 0 } else { *array.add(1) as i64 }
    }

    /// An array of references' item.
    pub unsafe fn item(array: *mut u64, index: i64) -> u64 {
        *array.add(2 + index as usize)
    }

    /// Sets an array of references' item.
    pub unsafe fn set_item(array: *mut u64, index: i64, value: u64) {
        *array.add(2 + index as usize) = value;
    }

    /// Room for one more in an object's array field counted by an int field: the array copied into one twice as long when
    /// it is full. The object must be held (or reachable) across the call.
    pub unsafe fn room(f: *mut u64, owner: *mut u64, shape: &Shape, field: &str, count: &str) -> *mut u64 {
        let array = shape.get(owner, field) as *mut u64;
        let used = shape.count(owner, count);
        if !array.is_null() && used < Self::length(array) {
            return array;
        }

        let grown = Self::new_array(f, shape, field, 4.max(used * 2));
        let array = shape.get(owner, field) as *mut u64;
        for i in 0..used {
            Self::set_item(grown, i, Self::item(array, i));
        }

        shape.set(owner, field, grown as u64);
        grown
    }

    /// Takes an item out of an object's array field counted by an int field, closing the gap.
    pub unsafe fn cut(owner: *mut u64, shape: &Shape, field: &str, count: &str, index: i64) {
        let array = shape.get(owner, field) as *mut u64;
        let used = shape.count(owner, count);
        for i in index..used - 1 {
            Self::set_item(array, i, Self::item(array, i + 1));
        }

        Self::set_item(array, used - 1, 0);
        shape.set_count(owner, count, used - 1);
    }

    /// Sets an int field.
    pub unsafe fn set_int(owner: *mut u64, word: usize, value: i64) {
        *owner.add(word) = value as i32 as i64 as u64;
    }

    /// A text (the script's own UTF-16), null kept null.
    pub unsafe fn text(value: *mut u64) -> Option<Vec<u16>> {
        if ForgeStrings::is_string(value) { Some(ForgeStrings::span(value).to_vec()) } else { None }
    }

    /// Whether a string holds exactly this text.
    pub unsafe fn same(value: *mut u64, text: &[u16]) -> bool {
        ForgeStrings::is_string(value) && ForgeStrings::span(value) == text
    }

    /// What a box holds; `Void` when it is not one of a number or a bool.
    pub unsafe fn boxed(value: *mut u64) -> BytecodeTypeKind {
        if value.is_null() || Sweeper::kind_of(*value) != Sweeper::KIND_BOX {
            return BytecodeTypeKind::Void;
        }

        let info = (*value & 0xFFFF_FFFF) as u32;
        if info == ForgeCasts::CHAR_TAG as u32 || (info & ForgeCasts::BOX_TAG) != ForgeCasts::BOX_TAG {
            return BytecodeTypeKind::Void;
        }

        ForgeCasts::kind_of_tag(info).unwrap_or(BytecodeTypeKind::Void)
    }

    /// A boxed number read as a double.
    pub unsafe fn real(r#box: *mut u64, kind: BytecodeTypeKind) -> f64 {
        let word = *r#box.add(1);
        match kind {
            BytecodeTypeKind::F64 => f64::from_bits(word),
            BytecodeTypeKind::F32 => f32::from_bits(word as u32) as f64,
            BytecodeTypeKind::I32 => word as i32 as f64,
            BytecodeTypeKind::I8 => word as u8 as f64,
            _ => word as i64 as f64,
        }
    }

    /// Whether a box holds a whole number (an int, a long, a byte).
    pub fn whole(kind: BytecodeTypeKind) -> bool {
        matches!(kind, BytecodeTypeKind::I32 | BytecodeTypeKind::I64 | BytecodeTypeKind::I8)
    }

    /// A boxed whole number.
    pub unsafe fn integer(r#box: *mut u64, kind: BytecodeTypeKind) -> i64 {
        let word = *r#box.add(1);
        match kind {
            BytecodeTypeKind::I32 => word as i32 as i64,
            BytecodeTypeKind::I8 => word as u8 as i64,
            _ => word as i64,
        }
    }

    /// Answers an instruction.
    pub unsafe fn answer(ip: *mut ForgeInstruction, f: *mut u64, value: u64) -> *mut ForgeInstruction {
        *f.offset((*ip).a as isize) = value;
        ip.add(1)
    }

    /// A string answer.
    pub unsafe fn answer_text(ip: *mut ForgeInstruction, f: *mut u64, value: impl ForgeText) -> *mut ForgeInstruction {
        let made = ForgeStrings::make(f, value);
        Self::answer(ip, f, made as u64)
    }

    /// The null-receiver fault.
    pub unsafe fn no_object(ip: *mut ForgeInstruction, f: *mut u64, what: &str) -> *mut ForgeInstruction {
        ForgeExceptions::raise(ip, f, "System.NullReferenceException", &format!("{what} was null"))
    }
}
