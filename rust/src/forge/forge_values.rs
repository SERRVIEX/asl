//! A host program's arrays cross as `Vec`s: `Vec<bool>`, `Vec<u8>`, `Vec<i32>`, `Vec<i64>`, `Vec<f32>`,
//! `Vec<f64>`, `Vec<char>` for the numbers (and the other machine integers given to the script), `Vec<Option<String>>`
//! for text (`Vec<String>` given), `Vec<Option<HostObject>>` for anything else (`Vec<HostObject>` given) — the
//! C# `Array`s.

use std::any::Any;
use std::rc::Rc;

use crate::bytecode::bytecode_type::{BytecodeType, BytecodeTypeKind};
use crate::bytecode::layout::Layout;
use crate::forge::forge_cells::ForgeCells;
use crate::forge::forge_arrays::ForgeArrays;
use crate::forge::forge_casts::ForgeCasts;
use crate::forge::forge_foreign::ForgeForeign;
use crate::forge::forge_instance::ForgeInstance;
use crate::forge::forge_roots::ForgeReference;
use crate::forge::forge_runtime::ForgeStack;
use crate::forge::forge_script::ForgeScript;
use crate::forge::forge_strings::{ForgeStrings, ForgeTemporaries};
use crate::forge::forge_structs::ForgeStructs;
use crate::forge::forge_types::ForgeTypes;
use crate::forge::sweeper::Sweeper;
use crate::runtime::foreign::{Foreign, HostObject};
use crate::runtime::runtime_layout::RuntimeLayout;
use crate::runtime::script_foreign::ScriptForeign;
use crate::runtime::script_object::{FieldShape, ScriptArray, ScriptBox, ScriptInstance, ScriptObject, ScriptString};
use crate::runtime::value::Value;
use crate::scripting::asl_instance::ASLInstance;
use crate::semantics::symbol::{AggregateKind, TypeSymbol};
use crate::semantics::r#type::{ASLType, TypeKind};

/// Forge's values as the host sees them, both ways.
///
/// Two views. A host function sees the runtime's [`Value`]s, as it does under any engine: a
/// string is a [`ScriptString`], a host object its [`ScriptForeign`], a struct a
/// [`ScriptInstance`] copied out (a struct is a value: the host gets its own), and an object
/// of the script's a [`ForgeReference`] to that same object. A host program calling a script
/// sees plain host values: numbers, `bool`, `string`, arrays, its own objects, and an
/// [`ASLInstance`] for one of the script's, converted by the types the script declares.
///
/// Anything made here is made on Sweeper from [`ForgeStack::calling`], the frame waiting on
/// the host, so a collection it starts still sees every frame of the script that is running.
pub struct ForgeValues;

// The host type an array is kept as (the C# array's element type)
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kept {
    Bool,
    Byte,
    SByte,
    Short,
    UShort,
    Int,
    UInt,
    Long,
    ULong,
    Char,
    Float,
    Double,
    String,
    Object,
}

impl ForgeValues {
    /// A block as a host function's value; false for a kind that cannot cross.
    ///
    /// `owner` the script it comes from (its module's owner): an object the host keeps is let go of with
    /// that script, as one its own call handed back is.
    pub unsafe fn try_value(block: *mut u64, value: &mut Value, owner: i32) -> bool {
        *value = Value::null();
        if block.is_null() {
            return true;
        }

        let kind = Sweeper::kind_of(*block);
        if kind == Sweeper::KIND_FOREIGN {
            // The host's own object, the wrapper the interpreter would hand it
            *value = Foreign::of(ForgeForeign::target(block).as_ref());
            return true;
        }

        if kind == Sweeper::KIND_STRING {
            *value = Value::r#ref(Some(Rc::new(ScriptString::new(String::from_utf16_lossy(ForgeStrings::span(block))))));
            return true;
        }

        if kind == Sweeper::KIND_ARRAY {
            return Self::try_array(block, value, owner);
        }

        if kind == Sweeper::KIND_BOX {
            let boxed = (*block & 0xFFFFFFFF) as i32;
            let r#type = if boxed > 0 { Some(ForgeTypes::type_of(boxed)) } else { None };
            *value = Value::r#ref(Some(Rc::new(ScriptBox::new(Value::int(*block.add(1) as i64), r#type))));
            return true;
        }

        let id = (*block & 0xFFFFFFFF) as i32;
        if kind == Sweeper::KIND_OBJECT && id > 0 {
            let struct_type = ForgeTypes::type_of(id);
            if struct_type.aggregate_kind() == AggregateKind::Struct {
                *value = Self::struct_of(block, &struct_type, owner);
                return true;
            }
        }

        *value = Value::r#ref(Some(Rc::new(ForgeReference::new(block, owner))));
        true
    }

    /// A host function's value as a block; null for null, or for something Forge cannot hold.
    pub unsafe fn made(f: *mut u64, value: &Value, r#type: Option<&ASLType>) -> *mut u64 {
        let Some(object) = value.object() else {
            return std::ptr::null_mut();
        };

        if let Some(text) = object.downcast::<ScriptString>() {
            return ForgeStrings::make(f, text.text());
        }

        if let Some(foreign) = object.downcast::<ScriptForeign>() {
            let declared = foreign.r#type().or_else(|| r#type.and_then(|t| t.as_aggregate()).map(|a| a.definition()));
            return ForgeForeign::of(f, Some(foreign.target()), declared.as_ref());
        }

        if let Some(reference) = object.downcast::<ForgeReference>() {
            return reference.block();
        }

        if let Some(array) = object.downcast::<ScriptArray>() {
            return Self::made_script_array(f, array, r#type.and_then(|t| t.as_array()).map(|a| a.element()).as_ref());
        }

        if let Some(instance) = object.downcast::<ScriptInstance>() {
            if let Some(instance_type) = instance.r#type() {
                return Self::copy_in(f, instance, &instance_type);
            }

            return std::ptr::null_mut();
        }

        if let Some(r#box) = object.downcast::<ScriptBox>() {
            let info = match r#box.r#type() {
                Some(boxed) => ForgeTypes::id(&boxed) as u64,
                None => 0,
            };
            let made = Sweeper::allocate(f, 2, Sweeper::header(Sweeper::KIND_BOX, info));
            *made.add(1) = r#box.value().bits() as u64;
            return made;
        }

        std::ptr::null_mut()
    }

    /// A host value as the word a parameter of this type holds.
    pub unsafe fn word_of(f: *mut u64, value: Option<&HostObject>, r#type: Option<&ASLType>) -> u64 {
        let kind = r#type.filter(|t| t.as_primitive().is_some()).map(|t| t.kind());
        let real = matches!(kind, Some(TypeKind::Float) | Some(TypeKind::Double));
        let single = kind == Some(TypeKind::Float);
        let Some(value) = value else {
            return 0;
        };

        let any: &dyn Any = &**value;
        if let Some(&flag) = any.downcast_ref::<bool>() {
            return if flag { 1 } else { 0 };
        }

        if let Some(&letter) = any.downcast_ref::<char>() {
            return letter as u64;
        }

        if let Some(&number) = any.downcast_ref::<f32>() {
            return Self::bits(number as f64);
        }

        if let Some(&number) = any.downcast_ref::<f64>() {
            return Self::bits(if single { number as f32 as f64 } else { number });
        }

        if let Some(number) = Self::integer(any) {
            return if real { Self::bits(if single { number as f32 as f64 } else { number as f64 }) } else { number as u64 };
        }

        if let Some(text) = any.downcast_ref::<String>() {
            return ForgeStrings::make(f, text.as_str()) as u64;
        }

        if let Some(text) = any.downcast_ref::<&'static str>() {
            return ForgeStrings::make(f, *text) as u64;
        }

        if let Some(instance) = Self::forge_instance(any) {
            return instance.block() as u64;
        }

        if let Some(script) = any.downcast_ref::<Value>() {
            return if script.object().is_none() { script.bits() as u64 } else { Self::made(f, script, None) as u64 };
        }

        if let Some((kept, items)) = Self::items_of(any) {
            return Self::made_array(f, kept, &items, r#type.and_then(|t| t.as_array()).map(|a| a.element()).as_ref()) as u64;
        }

        let declared = r#type.and_then(|t| t.as_aggregate()).map(|a| a.definition());
        ForgeForeign::of(f, Some(value), declared.as_ref()) as u64
    }

    /// A host program's argument as the word a parameter of this type holds, checked first: a value the
    /// parameter cannot hold is an argument error naming it (a panic, the C# `ArgumentException`), never a word read
    /// as something else.
    ///
    /// A number given where the script keeps any value (`any`, `object`, `int?`, a union of
    /// different types) is boxed the way the script boxes it; a list given for an array is made that array.
    pub unsafe fn argument_of(f: *mut u64, value: Option<&HostObject>, r#type: Option<&ASLType>, name: &str) -> u64 {
        let passes = value.is_some_and(|v| v.downcast_ref::<Value>().is_some() || Self::forge_instance(&**v).is_some());
        let (Some(r#type), Some(given)) = (r#type, value) else {
            if value.is_none() && r#type.is_some_and(|t| t.is_value_type() && t.as_nullable().is_none()) {
                Self::mismatch(value, r#type.unwrap(), name);
            }

            return Self::word_of(f, value, r#type);
        };

        if passes {
            // A struct's words are read as its class says: nothing else may be given for one
            let word = Self::word_of(f, value, Some(r#type));
            if Layout::struct_of(Some(r#type)).is_some_and(|given| !Self::is_of(word as *mut u64, &given)) {
                Self::mismatch(value, r#type, name);
            }

            return word;
        }

        let any: &dyn Any = &**given;
        match r#type.kind() {
            TypeKind::Bool => {
                if any.is::<bool>() {
                    Self::word_of(f, value, Some(r#type))
                } else {
                    Self::mismatch(value, r#type, name)
                }
            }
            TypeKind::Byte | TypeKind::Int | TypeKind::Long | TypeKind::Char => {
                let Some(number) = Self::whole(any) else {
                    Self::mismatch(value, r#type, name);
                };

                let (low, high) = match r#type.kind() {
                    TypeKind::Byte => (u8::MIN as i64, u8::MAX as i64),
                    TypeKind::Int => (i32::MIN as i64, i32::MAX as i64),
                    TypeKind::Char => (0, 0x10FFFF),
                    _ => (i64::MIN, i64::MAX),
                };
                if number >= low && number <= high {
                    number as u64
                } else {
                    panic!("'{}' is {}: {} does not fit (Parameter '{}')", name, r#type, Self::shown(any), name);
                }
            }
            TypeKind::Float | TypeKind::Double => {
                if Self::integer(any).is_some() || any.is::<f32>() || any.is::<f64>() {
                    Self::word_of(f, value, Some(r#type))
                } else {
                    Self::mismatch(value, r#type, name)
                }
            }
            TypeKind::String => {
                if let Some(&letter) = any.downcast_ref::<char>() {
                    let text: HostObject = Rc::new(letter.to_string());
                    Self::word_of(f, Some(&text), Some(r#type))
                } else if any.is::<String>() || any.is::<&'static str>() {
                    Self::word_of(f, value, Some(r#type))
                } else {
                    Self::mismatch(value, r#type, name)
                }
            }
            TypeKind::Any | TypeKind::Nullable => {
                if let Some(inner) = r#type.as_nullable().map(|n| n.element()) {
                    // The number checked as the type it is a nullable of, then boxed as that type
                    let word = Self::argument_of(f, value, Some(&inner), name);
                    return if inner.kind() == TypeKind::String { word } else { Self::boxed(f, word, BytecodeType::of(Some(&inner)).kind) as u64 };
                }

                match Self::box_kind(any) {
                    Some(kind) => Self::boxed(f, Self::word_of(f, value, None), kind) as u64,
                    None => Self::word_of(f, value, Some(r#type)),
                }
            }
            TypeKind::Array => {
                let element = r#type.as_array().expect("an array type").element();
                let Some((_, items)) = Self::items_of(any) else {
                    Self::mismatch(value, r#type, name);
                };

                // Each item checked as the element; numbers and bools made into the element's own host type so the
                // array is kept as the script keeps its arrays of it
                let mut list: Vec<Option<HostObject>> = Vec::with_capacity(items.len());
                for (at, item) in items.iter().enumerate() {
                    list.push(Self::element(item.as_ref(), &element, &format!("{}[{}]", name, at)));
                }

                let mut kept = match element.kind() {
                    TypeKind::Bool => Kept::Bool,
                    TypeKind::Byte => Kept::Byte,
                    TypeKind::Int => Kept::Int,
                    TypeKind::Char => Kept::Char,
                    TypeKind::Long => Kept::Long,
                    TypeKind::Float => Kept::Float,
                    TypeKind::Double => Kept::Double,
                    _ => Kept::Object,
                };
                if Self::is_enum(&element) {
                    kept = match BytecodeType::of(Some(&element)).kind {
                        BytecodeTypeKind::I8 => Kept::Byte,
                        BytecodeTypeKind::I32 => Kept::Int,
                        _ => Kept::Long,
                    };
                }

                Self::made_array(f, kept, &list, Some(&element)) as u64
            }
            TypeKind::Aggregate if Self::is_enum(r#type) => {
                let definition = r#type.definition().expect("an enum's definition");
                match definition.backing_type() {
                    Some(backing) => Self::argument_of(f, value, Some(&backing), name),
                    None => match Self::whole(any) {
                        Some(whole) => whole as u64,
                        None => Self::mismatch(value, r#type, name),
                    },
                }
            }
            TypeKind::Aggregate => {
                // A script object is given as itself; a number, bool or text is not one
                if any.is::<bool>()
                    || any.is::<char>()
                    || any.is::<String>()
                    || any.is::<&'static str>()
                    || Self::integer(any).is_some()
                    || any.is::<f32>()
                    || any.is::<f64>()
                    || Self::items_of(any).is_some()
                {
                    Self::mismatch(value, r#type, name)
                } else {
                    Self::word_of(f, value, Some(r#type))
                }
            }
            _ => Self::word_of(f, value, Some(r#type)),
        }
    }

    /// A word as a plain host value, read as the type the script declares it.
    pub unsafe fn object_of(word: u64, r#type: Option<&ASLType>, script: Option<&Rc<ForgeScript>>) -> Option<HostObject> {
        let Some(r#type) = r#type else {
            return Self::object_of_reference(word as *mut u64, script);
        };

        match r#type.kind() {
            TypeKind::Void => None,
            TypeKind::Bool => Some(Rc::new(word != 0)),
            TypeKind::Byte => Some(Rc::new(word as u8)),
            TypeKind::Int => Some(Rc::new(word as i64 as i32)),
            TypeKind::Long => Some(Rc::new(word as i64)),
            TypeKind::Float => Some(Rc::new(f64::from_bits(word) as f32)),
            TypeKind::Double => Some(Rc::new(f64::from_bits(word))),
            // A char holds every code point (the C# hands one past the first plane over as a string)
            TypeKind::Char => Some(Rc::new(char::from_u32(word as i32 as u32).unwrap_or('\u{FFFD}'))),
            _ if Self::is_enum(r#type) => Some(Rc::new(word as i64)),
            _ => match r#type.as_array() {
                Some(array) => Self::array_of(word as *mut u64, Some(&array.element()), script),
                None => Self::object_of_reference(word as *mut u64, script),
            },
        }
    }

    /// A reference as a plain host value: text, the host's object, an array, a boxed number, or one of the script's.
    pub unsafe fn object_of_reference(block: *mut u64, script: Option<&Rc<ForgeScript>>) -> Option<HostObject> {
        if block.is_null() {
            return None;
        }

        let kind = Sweeper::kind_of(*block);
        match kind {
            Sweeper::KIND_STRING => Some(Rc::new(String::from_utf16_lossy(ForgeStrings::span(block)))),
            Sweeper::KIND_FOREIGN => ForgeForeign::target(block),
            Sweeper::KIND_BOX => Some(ForgeCasts::value_of(block)),
            Sweeper::KIND_ARRAY => Self::array_of(block, None, script),
            _ => {
                let instance: Rc<dyn ASLInstance> = Rc::new(ForgeInstance::new(block, script.cloned(), 0));
                Some(Rc::new(instance))
            }
        }
    }

    /// Whether a block is an object of exactly this class (a struct made from a generic one, of that generic).
    pub(crate) unsafe fn is_of(block: *mut u64, r#type: &TypeSymbol) -> bool {
        if block.is_null() || Sweeper::kind_of(*block) != Sweeper::KIND_OBJECT || *block as i32 <= 0 {
            return false;
        }

        let made = ForgeTypes::type_of(*block as i32);
        TypeSymbol::ptr_eq(&made, r#type) || made.instantiated_from().is_some_and(|generic| TypeSymbol::ptr_eq(&generic, r#type))
    }

    // An array item checked as its element, in the host type the made array keeps it as
    unsafe fn element(item: Option<&HostObject>, element: &ASLType, name: &str) -> Option<HostObject> {
        let any: Option<&dyn Any> = item.map(|i| &**i as &dyn Any);
        match element.kind() {
            TypeKind::Bool => {
                if any.is_some_and(|a| a.is::<bool>()) {
                    item.cloned()
                } else {
                    Self::mismatch(item, element, name)
                }
            }
            TypeKind::Byte | TypeKind::Int | TypeKind::Long | TypeKind::Char => {
                let word = Self::argument_of(std::ptr::null_mut(), item, Some(element), name);
                Some(match element.kind() {
                    TypeKind::Byte => Rc::new(word as u8) as HostObject,
                    TypeKind::Int => Rc::new(word as i64 as i32),
                    TypeKind::Char => Rc::new(char::from_u32(word as u32).unwrap_or('\u{FFFD}')),
                    _ => Rc::new(word as i64),
                })
            }
            TypeKind::Float | TypeKind::Double => {
                let Some(number) = any.and_then(Self::real_of) else {
                    Self::mismatch(item, element, name);
                };

                Some(if element.kind() == TypeKind::Float { Rc::new(number as f32) as HostObject } else { Rc::new(number) })
            }
            TypeKind::Aggregate if Self::is_enum(element) => match any.and_then(Self::whole) {
                Some(whole) => Some(Rc::new(whole)),
                None => Self::mismatch(item, element, name),
            },
            TypeKind::String => match any {
                None => None,
                Some(a) if a.is::<String>() => item.cloned(),
                Some(a) if a.is::<&'static str>() => Some(Rc::new(a.downcast_ref::<&'static str>().unwrap().to_string())),
                Some(a) if a.is::<char>() => Some(Rc::new(a.downcast_ref::<char>().unwrap().to_string())),
                _ => Self::mismatch(item, element, name),
            },
            _ => item.cloned(),
        }
    }

    // A whole number as a long; null when it is not one (a real with a fraction, text, anything else)
    fn whole(value: &dyn Any) -> Option<i64> {
        if let Some(number) = Self::integer(value) {
            return Some(number);
        }

        if let Some(&number) = value.downcast_ref::<u64>() {
            return if number <= i64::MAX as u64 { Some(number as i64) } else { None };
        }

        if let Some(&letter) = value.downcast_ref::<char>() {
            return Some(letter as i64);
        }

        let real = value.downcast_ref::<f64>().copied().or_else(|| value.downcast_ref::<f32>().map(|&r| r as f64))?;
        if real == real.trunc() && real >= i64::MIN as f64 && real <= i64::MAX as f64 {
            Some(real as i64)
        } else {
            None
        }
    }

    // The kind a host number or bool is boxed as when the script keeps it as any value; null for what is not boxed
    fn box_kind(value: &dyn Any) -> Option<BytecodeTypeKind> {
        if value.is::<bool>() {
            Some(BytecodeTypeKind::I1)
        } else if value.is::<u8>() || value.is::<i8>() {
            Some(BytecodeTypeKind::I8)
        } else if value.is::<i16>() || value.is::<u16>() || value.is::<i32>() || value.is::<char>() {
            Some(BytecodeTypeKind::I32)
        } else if value.is::<u32>() || value.is::<i64>() || value.is::<u64>() {
            Some(BytecodeTypeKind::I64)
        } else if value.is::<f32>() {
            Some(BytecodeTypeKind::F32)
        } else if value.is::<f64>() {
            Some(BytecodeTypeKind::F64)
        } else {
            None
        }
    }

    // A number's box, as the script makes one
    unsafe fn boxed(f: *mut u64, word: u64, kind: BytecodeTypeKind) -> *mut u64 {
        let r#box = Sweeper::allocate(f, 2, Sweeper::header(Sweeper::KIND_BOX, ForgeCasts::tag(kind) as u32 as u64));
        *r#box.add(1) = word;
        r#box
    }

    // The C# `ArgumentException` a mismatched argument is: a panic, as the host's mistake
    fn mismatch(value: Option<&HostObject>, r#type: &ASLType, name: &str) -> ! {
        let shown = match value {
            None => "null".to_string(),
            Some(v) => format!("a {} ({})", Self::type_name(&**v), Self::shown(&**v)),
        };
        panic!("'{}' is {}: {} cannot be given to it (Parameter '{}')", name, r#type, shown, name);
    }

    fn bits(value: f64) -> u64 {
        value.to_bits()
    }

    // A Forge array as a host array: by the element type the script declares, else by how it is kept
    unsafe fn array_of(block: *mut u64, element: Option<&ASLType>, script: Option<&Rc<ForgeScript>>) -> Option<HostObject> {
        if block.is_null() {
            return None;
        }

        let length = *block.add(1) as usize;
        if *block & Sweeper::ARRAY_OF_STRUCTS != 0 {
            // Each a copy of its own, the array held by the host's call meanwhile
            ForgeTemporaries::hold(block);
            let structs: Vec<Option<HostObject>> = (0..length as i64)
                .map(|i| Self::object_of_reference(ForgeStructs::read_element(ForgeStack::calling(), block, i), script))
                .collect();
            ForgeTemporaries::release(1);
            return Some(Rc::new(structs));
        }

        let size = (*block & 0xFF) as i32;
        let references = (*block & Sweeper::ARRAY_OF_REFERENCES) != 0;
        if references {
            if element.is_some_and(|e| e.kind() == TypeKind::String) {
                let mut texts: Vec<Option<String>> = Vec::with_capacity(length);
                for i in 0..length {
                    let text = Self::object_of_reference(*block.add(2 + i) as *mut u64, script);
                    texts.push(text.and_then(|t| t.downcast_ref::<String>().cloned()));
                }

                return Some(Rc::new(texts));
            }

            let mut items: Vec<Option<HostObject>> = Vec::with_capacity(length);
            for i in 0..length {
                items.push(Self::object_of(*block.add(2 + i), element, script));
            }

            return Some(Rc::new(items));
        }

        let data = block.add(2) as *const u8;
        Some(match element.map(|e| e.kind()) {
            Some(TypeKind::Bool) => Rc::new(Self::fill(length, |i| *data.add(i) != 0)),
            Some(TypeKind::Byte) => Rc::new(std::slice::from_raw_parts(data, length).to_vec()),
            Some(TypeKind::Int) => Rc::new(std::slice::from_raw_parts(data as *const i32, length).to_vec()),
            Some(TypeKind::Char) => {
                Rc::new(Self::fill(length, |i| char::from_u32(*(data as *const i32).add(i) as u32).unwrap_or('\u{FFFD}')))
            }
            Some(TypeKind::Float) => Rc::new(std::slice::from_raw_parts(data as *const f32, length).to_vec()),
            Some(TypeKind::Double) => Rc::new(std::slice::from_raw_parts(data as *const f64, length).to_vec()),
            _ => match size {
                1 => Rc::new(std::slice::from_raw_parts(data, length).to_vec()) as HostObject,
                4 => Rc::new(std::slice::from_raw_parts(data as *const i32, length).to_vec()),
                _ => Rc::new(std::slice::from_raw_parts(data as *const i64, length).to_vec()),
            },
        })
    }

    fn fill<T>(length: usize, at: impl Fn(usize) -> T) -> Vec<T> {
        let mut made = Vec::with_capacity(length);
        for i in 0..length {
            made.push(at(i));
        }

        made
    }

    // A host array as a Forge array, kept as the script's arrays of that element are
    unsafe fn made_array(f: *mut u64, kept: Kept, items: &[Option<HostObject>], element: Option<&ASLType>) -> *mut u64 {
        let mut size = match kept {
            Kept::Bool | Kept::Byte | Kept::SByte => 1,
            Kept::Int | Kept::Char | Kept::Float | Kept::UInt => 4,
            _ => 8,
        };
        let references = matches!(kept, Kept::String | Kept::Object);
        if references {
            size = 8;
        }

        let actual = match element {
            Some(e) if e.kind() != TypeKind::Any => e.clone(),
            _ => ForgeArrays::primitive(match kept {
                Kept::Bool => TypeKind::Bool,
                Kept::Byte | Kept::SByte => TypeKind::Byte,
                Kept::Char => TypeKind::Char,
                Kept::Float => TypeKind::Float,
                Kept::Double => TypeKind::Double,
                Kept::Int | Kept::UInt => TypeKind::Int,
                Kept::Long | Kept::ULong => TypeKind::Long,
                Kept::String => TypeKind::String,
                _ if !references => TypeKind::Long,
                _ => TypeKind::Any,
            }),
        };
        let info = ForgeArrays::info(&actual);
        let length = items.len() as i64;
        let struct_element = if references { Layout::struct_of(Some(&actual)) } else { None };
        let made = match &struct_element {
            None => Sweeper::allocate(f, 2 + ((length * size as i64) + 7) / 8, Sweeper::header(Sweeper::KIND_ARRAY, info)),
            Some(struct_element) => ForgeStructs::make_array(f, length, info, ForgeTypes::id(struct_element)),
        };
        *made.add(1) = length as u64;
        let data = made.add(2) as *mut u8;
        if !references {
            for (i, item) in items.iter().enumerate() {
                let any: Option<&dyn Any> = item.as_ref().map(|v| &**v as &dyn Any);
                if let Some(&flag) = any.and_then(|a| a.downcast_ref::<bool>()) {
                    *data.add(i) = flag as u8;
                } else if let Some(&number) = any.and_then(|a| a.downcast_ref::<f32>()) {
                    *(data as *mut f32).add(i) = number;
                } else if let Some(&number) = any.and_then(|a| a.downcast_ref::<f64>()) {
                    *(data as *mut f64).add(i) = number;
                } else if let Some(&letter) = any.and_then(|a| a.downcast_ref::<char>()) {
                    *(data as *mut i32).add(i) = letter as i32;
                } else {
                    let value = any.and_then(Self::whole).unwrap_or(0);
                    match size {
                        1 => *data.add(i) = value as u8,
                        4 => *(data as *mut i32).add(i) = value as i32,
                        _ => *(data as *mut i64).add(i) = value,
                    }
                }
            }

            return made;
        }

        ForgeTemporaries::hold(made);
        for (i, item) in items.iter().enumerate() {
            let word = Self::word_of(f, item.as_ref(), element);
            let Some(struct_element) = &struct_element else {
                *made.add(2 + i) = word;
                continue;
            };

            if word != 0 {
                if !Self::is_of(word as *mut u64, struct_element) {
                    ForgeTemporaries::release(1);
                    Self::mismatch(item.as_ref(), &actual, &format!("[{i}]"));
                }

                ForgeStructs::write_element(f, made, i as i64, word as *mut u64);
            }
        }

        ForgeTemporaries::release(1);
        made
    }

    // A Forge array as a host function's value
    unsafe fn try_array(block: *mut u64, value: &mut Value, owner: i32) -> bool {
        *value = Value::null();
        let length = *block.add(1) as i32;
        if *block & Sweeper::ARRAY_OF_STRUCTS != 0 {
            let held = ForgeTypes::type_of(ForgeArrays::struct_of(*block));
            let structs = ScriptArray::new(length, FieldShape::full());
            for i in 0..length {
                structs.write(i, Self::struct_of(ForgeArrays::place(block, i as i64), &held, owner));
            }

            *value = Value::r#ref(Some(Rc::new(structs)));
            return true;
        }

        let references = (*block & Sweeper::ARRAY_OF_REFERENCES) != 0;
        let size = (*block & 0xFF) as i32;
        let array = ScriptArray::new(length, if references { FieldShape::full() } else { FieldShape::new(size, false).with_is_number(true) });
        for i in 0..length as usize {
            if references {
                let mut element = Value::null();
                if !Self::try_value(*block.add(2 + i) as *mut u64, &mut element, owner) {
                    return false;
                }

                array.write(i as i32, element);
            } else {
                let data = block.add(2);
                array.write(
                    i as i32,
                    Value::int(match size {
                        1 => *(data as *const u8).add(i) as i64,
                        2 => *(data as *const u16).add(i) as i64,
                        4 => *(data as *const i32).add(i) as i64,
                        _ => *data.add(i) as i64,
                    }),
                );
            }
        }

        *value = Value::r#ref(Some(Rc::new(array)));
        true
    }

    // A host function's array as a Forge array, of structs when it is declared to give those
    unsafe fn made_script_array(f: *mut u64, array: &ScriptArray, declared: Option<&ASLType>) -> *mut u64 {
        if let Some(held) = Layout::struct_of(declared) {
            let structs = ForgeStructs::make_array(f, array.length() as i64, ForgeArrays::info(declared.unwrap()), ForgeTypes::id(&held));
            ForgeTemporaries::hold(structs);
            for i in 0..array.length() {
                let one = Self::made(f, &array.read(i), None);
                if Self::is_of(one, &held) {
                    ForgeStructs::write_element(f, structs, i as i64, one);
                }
            }

            ForgeTemporaries::release(1);
            return structs;
        }

        let references = array.holds_references();
        let size = if references { 8 } else { array.shape().width };
        let info = ForgeArrays::info(if references {
            TypeKind::Any
        } else if size == 1 {
            TypeKind::Byte
        } else if size == 4 {
            TypeKind::Int
        } else {
            TypeKind::Long
        });
        let length = array.length() as i64;
        let made = Sweeper::allocate(f, 2 + ((length * size as i64) + 7) / 8, Sweeper::header(Sweeper::KIND_ARRAY, info));
        *made.add(1) = length as u64;
        if !references {
            let data = made.add(2);
            for i in 0..length as usize {
                let bits = array.read(i as i32).bits();
                match size {
                    1 => *(data as *mut u8).add(i) = bits as u8,
                    2 => *(data as *mut u16).add(i) = bits as u16,
                    4 => *(data as *mut i32).add(i) = bits as i32,
                    _ => *data.add(i) = bits as u64,
                }
            }

            return made;
        }

        for i in 0..length as usize {
            *made.add(2 + i) = 0;
        }

        ForgeTemporaries::hold(made);
        for i in 0..length as usize {
            let element = array.read(i as i32);
            let held = Self::made(f, &element, None);
            if held.is_null() && !element.is_null() {
                ForgeTemporaries::release(1);
                return std::ptr::null_mut();
            }

            *made.add(2 + i) = held as u64;
        }

        ForgeTemporaries::release(1);
        made
    }

    /// A struct as a host function's value: a copy.
    pub(crate) unsafe fn struct_of(block: *mut u64, r#type: &TypeSymbol, owner: i32) -> Value {
        Value::r#ref(Some(Rc::new(Self::copy_out(block, r#type, owner))))
    }

    // A struct copied out to the host: its fields, a nested struct copied with it
    unsafe fn copy_out(block: *mut u64, r#type: &TypeSymbol, owner: i32) -> ScriptInstance {
        let layout = RuntimeLayout::of(r#type);
        let instance = ScriptInstance::new(Some(r#type.clone()), layout.shapes().clone());
        for i in 0..layout.shapes().len() {
            let place = layout.places()[i];
            if layout.inline()[i] {
                let nested = layout.struct_fields()[i].as_ref().expect("an inline struct's class");
                instance.write(i as i32, Self::struct_of(ForgeCells::inside(block, place), nested, owner));
                continue;
            }

            let word = ForgeCells::read(block, place);
            if layout.references()[i] || layout.struct_fields()[i].is_some() {
                let mut field = Value::null();
                Self::try_value(word as *mut u64, &mut field, owner);
                instance.write(i as i32, field);
            } else {
                instance.write(i as i32, Value::int(word as i64));
            }
        }

        instance
    }

    // A struct (or object) the host made, copied in as one of the script's
    unsafe fn copy_in(f: *mut u64, instance: &ScriptInstance, r#type: &TypeSymbol) -> *mut u64 {
        let made = ForgeStructs::make(f, r#type);
        ForgeTemporaries::hold(made);
        Self::copy_in_fields(f, made, instance, r#type);
        ForgeTemporaries::release(1);
        made
    }

    // The owner is held by CopyIn while any reference fields are copied in and can collect.
    unsafe fn copy_in_fields(f: *mut u64, made: *mut u64, instance: &ScriptInstance, r#type: &TypeSymbol) {
        let layout = RuntimeLayout::of(r#type);
        let count = layout.shapes().len();
        for i in 0..count.min(instance.field_count() as usize) {
            let field = instance.read(i as i32);
            let place = layout.places()[i];
            if let Some(nested) = &layout.struct_fields()[i] {
                if let Some(child) = field.object().and_then(|o| o.downcast::<ScriptInstance>()) {
                    let inside = if layout.inline()[i] { ForgeCells::inside(made, place) } else { ForgeCells::read(made, place) as *mut u64 };
                    Self::copy_in_fields(f, inside, child, nested);
                }

                continue;
            }

            let word = if layout.references()[i] { Self::made(f, &field, None) as u64 } else { field.bits() as u64 };
            ForgeCells::write(made, place, word);
        }
    }

    // What the C#'s type tests on a host value ask, which Rust asks of `dyn Any`:

    // A machine integer (but a u64, which may not fit): `sbyte or byte or short or ushort or int or uint or long`
    fn integer(value: &dyn Any) -> Option<i64> {
        macro_rules! whole {
            ($($t:ty),*) => {
                $(if let Some(&n) = value.downcast_ref::<$t>() {
                    return Some(n as i64);
                })*
            };
        }

        whole!(i8, u8, i16, u16, i32, u32, i64, isize, usize);
        if let Some(&n) = value.downcast_ref::<u64>() {
            return Some(n as i64);
        }

        None
    }

    // A number as a real (`Convert.ToDouble`); null for what is no number
    fn real_of(value: &dyn Any) -> Option<f64> {
        if let Some(&n) = value.downcast_ref::<f64>() {
            return Some(n);
        }

        if let Some(&n) = value.downcast_ref::<f32>() {
            return Some(n as f64);
        }

        if let Some(&n) = value.downcast_ref::<u64>() {
            return Some(n as f64);
        }

        Self::integer(value).map(|n| n as f64)
    }

    // One of a Forge script's objects, the host holding it as an `Rc<dyn ASLInstance>`
    fn forge_instance(value: &dyn Any) -> Option<&ForgeInstance> {
        value.downcast_ref::<Rc<dyn ASLInstance>>().and_then(|i| i.as_any().downcast_ref::<ForgeInstance>())
    }

    // A host array's items and the type it keeps them as (the C# `Array` and its element type)
    fn items_of(value: &dyn Any) -> Option<(Kept, Vec<Option<HostObject>>)> {
        macro_rules! numbers {
            ($($t:ty => $kept:expr),*) => {
                $(if let Some(items) = value.downcast_ref::<Vec<$t>>() {
                    return Some(($kept, items.iter().map(|&n| Some(Rc::new(n) as HostObject)).collect()));
                })*
            };
        }

        numbers!(bool => Kept::Bool, u8 => Kept::Byte, i8 => Kept::SByte, i16 => Kept::Short, u16 => Kept::UShort, i32 => Kept::Int,
            u32 => Kept::UInt, i64 => Kept::Long, u64 => Kept::ULong, char => Kept::Char, f32 => Kept::Float, f64 => Kept::Double);
        if let Some(items) = value.downcast_ref::<Vec<String>>() {
            return Some((Kept::String, items.iter().map(|t| Some(Rc::new(t.clone()) as HostObject)).collect()));
        }

        if let Some(items) = value.downcast_ref::<Vec<Option<String>>>() {
            return Some((Kept::String, items.iter().map(|t| t.as_ref().map(|t| Rc::new(t.clone()) as HostObject)).collect()));
        }

        if let Some(items) = value.downcast_ref::<Vec<&'static str>>() {
            return Some((Kept::String, items.iter().map(|t| Some(Rc::new(t.to_string()) as HostObject)).collect()));
        }

        if let Some(items) = value.downcast_ref::<Vec<Option<HostObject>>>() {
            return Some((Kept::Object, items.clone()));
        }

        if let Some(items) = value.downcast_ref::<Vec<HostObject>>() {
            return Some((Kept::Object, items.iter().cloned().map(Some).collect()));
        }

        None
    }

    // Whether a type is an enum
    fn is_enum(r#type: &ASLType) -> bool {
        r#type.as_aggregate().is_some_and(|a| a.definition().aggregate_kind() == AggregateKind::Enum)
    }

    // A host value's type, as .NET names it, for a message
    fn type_name(value: &dyn Any) -> &'static str {
        macro_rules! named {
            ($($t:ty => $name:expr),*) => {
                $(if value.is::<$t>() {
                    return $name;
                })*
            };
        }

        named!(bool => "Boolean", u8 => "Byte", i8 => "SByte", i16 => "Int16", u16 => "UInt16", i32 => "Int32", u32 => "UInt32",
            i64 => "Int64", u64 => "UInt64", f32 => "Single", f64 => "Double", char => "Char", String => "String", &'static str => "String");
        if Self::items_of(value).is_some() {
            return "Array";
        }

        "Object"
    }

    // A host value as text, for a message
    fn shown(value: &dyn Any) -> String {
        if let Some(n) = Self::integer(value) {
            return n.to_string();
        }

        if let Some(&n) = value.downcast_ref::<u64>() {
            return n.to_string();
        }

        if let Some(n) = value.downcast_ref::<f64>() {
            return n.to_string();
        }

        if let Some(n) = value.downcast_ref::<f32>() {
            return n.to_string();
        }

        if let Some(b) = value.downcast_ref::<bool>() {
            return if *b { "True".to_string() } else { "False".to_string() };
        }

        if let Some(c) = value.downcast_ref::<char>() {
            return c.to_string();
        }

        if let Some(t) = value.downcast_ref::<String>() {
            return t.clone();
        }

        if let Some(t) = value.downcast_ref::<&'static str>() {
            return t.to_string();
        }

        Self::type_name(value).to_string()
    }
}
