// The statics live behind raw pointers, as the C#'s static fields; read and written in place
#![allow(dangerous_implicit_autorefs)]

use std::collections::HashMap;
use std::rc::Rc;

use crate::bytecode::layout::Layout;
use crate::runtime::runtime_layout::RuntimeLayout;
use crate::forge::forge_arrays::ForgeArrays;
use crate::bytecode::bytecode_type::{BytecodeType, BytecodeTypeKind};
use crate::forge::forge_dynamic::ForgeDynamic;
use crate::forge::forge_exceptions::ForgeExceptions;
use crate::forge::forge_instruction::ForgeInstruction;
use crate::forge::forge_json_objects::ForgeJSONObjects;
use crate::forge::forge_module::ForgeModule;
use crate::forge::forge_ops::IFitInt;
use crate::forge::forge_runtime::{ForgeCallee, ForgeGlobal, ForgeStack};
use crate::forge::forge_types::ForgeTypes;
use crate::forge::sweeper::Sweeper;
use crate::runtime::foreign::HostObject;
use crate::runtime::runtime_rules::RuntimeRules;
use crate::semantics::r#type::{ASLType, TypeKind};
use crate::semantics::symbol::{AggregateKind, TypeSymbol};

/// Type tests (`is`, `as`, a cast) and boxes, as the interpreter has them.
///
/// A test site has a table: [how many class ids it covers][a flag per id], each flag the interpreter's
/// own answer (Interpreter.Derives) for that class, worked out when the site is lowered. A class
/// numbered later is asked about when first met. A string passes only a test for `String`, an array
/// none, a null none (though a cast lets a null through).
///
/// A box is a heap block of its own kind: its header carries the boxed type's id, its second word the
/// value.
pub struct ForgeCasts;

struct ForgeCastsStatics {
    targets: Vec<Option<TypeSymbol>>,

    // Each module's sites, freed with it, and the slots free to be used again
    sites_of: HashMap<i32, Vec<i32>>,
    free_sites: Vec<i32>,
}

static STATICS: ForgeGlobal<ForgeCastsStatics> =
    ForgeGlobal::new(|| ForgeCastsStatics { targets: Vec::new(), sites_of: HashMap::new(), free_sites: Vec::new() });

impl ForgeCasts {
    /// The mark: a box whose info has it holds a number of the kind in its low byte.
    pub const BOX_TAG: u32 = 0xFF000000;

    pub const CHAR_TAG: i32 = Self::tag(BytecodeTypeKind::I32) | 0x100;

    /// Forgets a module's sites (it is gone): their slots are used again.
    pub fn forget(module: i32) {
        unsafe {
            let s = STATICS.get();
            if let Some(sites) = (*s).sites_of.remove(&module) {
                for site in sites {
                    (*s).targets[site as usize] = None;
                    (*s).free_sites.push(site);
                }
            }
        }
    }

    /// A site's table, for this target type.
    pub unsafe fn table(module: &ForgeModule, target: &TypeSymbol, site: &mut i32) -> *mut i64 {
        let s = STATICS.get();
        if let Some(free) = (*s).free_sites.pop() {
            *site = free;
            (*s).targets[free as usize] = Some(target.clone());
        } else {
            *site = (*s).targets.len() as i32;
            (*s).targets.push(Some(target.clone()));
        }

        (*s).sites_of.entry(module.id()).or_default().push(*site);
        let count = ForgeTypes::count();
        let table = module.allocate((count + 1) * 8) as *mut i64;
        *table = count as i64;
        let flags = table.add(1) as *mut u8;
        for id in 1..count {
            *flags.add(id as usize) = if RuntimeRules::derives(ForgeTypes::find(id).as_ref(), target) { 1 } else { 0 };
        }

        table
    }

    /// What a test against a type with no class behind it looks for: 0 for a type that has one.
    pub fn primitive_code(r#type: &ASLType) -> i32 {
        match r#type.kind() {
            TypeKind::String => 1,
            TypeKind::Bool => 3,
            TypeKind::Int => 4,
            TypeKind::Long => 5,
            TypeKind::Double => 6,
            TypeKind::Float => 7,
            TypeKind::Byte => 8,
            TypeKind::Char => 9,
            _ => match r#type.as_array() {
                // `any[]`: an array of references, whatever they are
                Some(array) if array.element().kind() == TypeKind::Any => 10,
                Some(_) => 11,
                None => 0,
            },
        }
    }

    #[inline(never)]
    pub unsafe fn is_primitive(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        *f.offset((*ip).a as isize) = if Self::is_of_primitive(*f.offset((*ip).b as isize) as *mut u64, (*ip).d) { 1 } else { 0 };
        ForgeInstruction::next(ip.add(1), f)
    }

    #[inline(never)]
    pub unsafe fn cast_array(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let value = *f.offset((*ip).b as isize) as *mut u64;
        let module = ForgeModule::of((*(*f.add(ForgeStack::CALLEE_WORD) as *mut ForgeCallee)).module).expect("a module that is gone");
        let r#type = module.array_casts()[(*ip).d as usize].clone();
        if !Self::fits_reference(value, r#type.as_type()) {
            return ForgeExceptions::raise(
                ip,
                f,
                "System.InvalidCastException",
                &format!("{} is not a '{}'", ForgeDynamic::describe(value), r#type),
            );
        }

        *f.offset((*ip).a as isize) = value as u64;
        ForgeInstruction::next(ip.add(1), f)
    }

    #[inline(never)]
    pub unsafe fn cast_primitive(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let value = *f.offset((*ip).b as isize) as *mut u64;
        if !value.is_null() && !Self::is_of_primitive(value, (*ip).d) {
            return ForgeExceptions::raise(
                ip,
                f,
                "System.InvalidCastException",
                &format!("{} is not {}", ForgeDynamic::describe(value), if (*ip).d == 1 { "a string" } else { "an array" }),
            );
        }

        *f.offset((*ip).a as isize) = value as u64;
        ForgeInstruction::next(ip.add(1), f)
    }

    // `as string`: the string, or null
    #[inline(never)]
    pub unsafe fn as_primitive(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let block = *f.offset((*ip).b as isize) as *mut u64;
        *f.offset((*ip).a as isize) = if Self::is_of_primitive(block, (*ip).d) { block as u64 } else { 0 };
        ForgeInstruction::next(ip.add(1), f)
    }

    // Is: a flag. D is the site.
    #[inline(never)]
    pub unsafe fn is(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        *f.offset((*ip).a as isize) = if Self::passes(*f.offset((*ip).b as isize) as *mut u64, (*ip).table, (*ip).d) { 1 } else { 0 };
        ForgeInstruction::next(ip.add(1), f)
    }

    // As: the object, or null
    #[inline(never)]
    pub unsafe fn r#as(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let block = *f.offset((*ip).b as isize) as *mut u64;
        *f.offset((*ip).a as isize) = if Self::passes(block, (*ip).table, (*ip).d) { block as u64 } else { 0 };
        ForgeInstruction::next(ip.add(1), f)
    }

    // A cast: null passes, anything else must pass or it is a fault
    #[inline(never)]
    pub unsafe fn cast(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let block = *f.offset((*ip).b as isize) as *mut u64;
        if !block.is_null() && !Self::passes(block, (*ip).table, (*ip).d) {
            // An object of another object type is made this one, field by field
            let target = (*STATICS.get()).targets[(*ip).d as usize].clone().expect("a cast site forgotten");
            let id = (*block & 0xFFFFFFFF) as i64;
            if target.is_shape() && Sweeper::kind_of(*block) == Sweeper::KIND_OBJECT && id > 0 && ForgeTypes::type_of(id as i32).is_shape() {
                let mut fault: Option<String> = None;
                let made = ForgeJSONObjects::reshape(f, block, &target, &mut fault);
                if made.is_null() {
                    return ForgeExceptions::raise(ip, f, "System.InvalidCastException", &fault.unwrap_or_default());
                }

                *f.offset((*ip).a as isize) = made as u64;
                return ip.add(1);
            }

            return ForgeExceptions::raise(
                ip,
                f,
                "System.InvalidCastException",
                &format!("'{}' is not a '{}'", Self::class_name(block), target.name()),
            );
        }

        *f.offset((*ip).a as isize) = block as u64;
        ForgeInstruction::next(ip.add(1), f)
    }

    /// What a number's box carries instead of a class id: the kind of number, under a mark no id
    /// reaches.
    pub const fn tag(kind: BytecodeTypeKind) -> i32 {
        (Self::BOX_TAG | kind as u32) as i32
    }

    /// The kind of number a box's tag names (the C# cast `(BytecodeTypeKind)(info & 0xFF)`), when it names one.
    pub fn kind_of_tag(info: u32) -> Option<BytecodeTypeKind> {
        Some(match info & 0xFF {
            x if x == BytecodeTypeKind::Void as u32 => BytecodeTypeKind::Void,
            x if x == BytecodeTypeKind::I1 as u32 => BytecodeTypeKind::I1,
            x if x == BytecodeTypeKind::I8 as u32 => BytecodeTypeKind::I8,
            x if x == BytecodeTypeKind::I32 as u32 => BytecodeTypeKind::I32,
            x if x == BytecodeTypeKind::I64 as u32 => BytecodeTypeKind::I64,
            x if x == BytecodeTypeKind::F32 as u32 => BytecodeTypeKind::F32,
            x if x == BytecodeTypeKind::F64 as u32 => BytecodeTypeKind::F64,
            x if x == BytecodeTypeKind::Ptr as u32 => BytecodeTypeKind::Ptr,
            x if x == BytecodeTypeKind::Struct as u32 => BytecodeTypeKind::Struct,
            _ => return None,
        })
    }

    /// A box's value as a host value: by the kind its tag names, else as a long.
    pub unsafe fn value_of(r#box: *mut u64) -> HostObject {
        let info = (*r#box & 0xFFFFFFFF) as u32;
        let word = *r#box.add(1);
        if (info & Self::BOX_TAG) != Self::BOX_TAG {
            return Rc::new(word as i64);
        }

        if info == Self::CHAR_TAG as u32 {
            return Rc::new(Self::char_text(word));
        }

        match Self::kind_of_tag(info) {
            Some(BytecodeTypeKind::I1) => Rc::new(word != 0),
            Some(BytecodeTypeKind::I8) => Rc::new(word as u8),
            Some(BytecodeTypeKind::I32) => Rc::new(word as i64 as i32),
            Some(BytecodeTypeKind::F32) => Rc::new(f64::from_bits(word) as f32),
            Some(BytecodeTypeKind::F64) => Rc::new(f64::from_bits(word)),
            _ => Rc::new(word as i64),
        }
    }

    // A box: C is the boxed type's id
    #[inline(never)]
    pub unsafe fn r#box(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let block = Sweeper::allocate(f, 2, Sweeper::header(Sweeper::KIND_BOX, (*ip).c as u32 as u64));
        *block.add(1) = *f.offset((*ip).b as isize);
        *f.offset((*ip).a as isize) = block as u64;
        ForgeInstruction::next(ip.add(1), f)
    }

    // An unbox: of a box, its value, fitted to the local it lands in; of a null or anything else, a fault
    #[inline(never)]
    pub unsafe fn unbox<TFit: IFitInt>(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let block = *f.offset((*ip).b as isize) as *mut u64;

        // A number or a flag read out of an `any` that holds nothing (a member not there, JSON's null) is 0 or false,
        // and a `T?`'s value (C) taken when it has none is an exception
        if block.is_null() && (*ip).c != 0 {
            return ForgeExceptions::raise(ip, f, "System.NullReferenceException", "the value of a null was read (it holds none)");
        }

        if block.is_null() && (*ip).d != 0 {
            *f.offset((*ip).a as isize) = 0;
            return ip.add(1);
        }

        if block.is_null() || Sweeper::kind_of(*block) != Sweeper::KIND_BOX {
            return if block.is_null() {
                ForgeExceptions::raise(ip, f, "System.NullReferenceException", "unboxed a null")
            } else {
                ForgeExceptions::raise(ip, f, "System.InvalidCastException", "the value was not boxed")
            };
        }

        // A number's box gives its number as the kind wanted (D): an int read as a double is that number, not its bits
        let info = (*block & 0xFFFFFFFF) as u32;
        if (info & Self::BOX_TAG) == Self::BOX_TAG && (*ip).d != 0 {
            let wanted = Self::kind_of_tag((*ip).d as u32).unwrap_or(BytecodeTypeKind::Void);
            let fitted = ForgeDynamic::fit_number(block, wanted, (*ip).d == Self::CHAR_TAG);
            let Some(fitted) = fitted else {
                let what = match Self::kind_of_tag((*ip).d as u32) {
                    Some(BytecodeTypeKind::I1) => "a bool",
                    Some(BytecodeTypeKind::I8) => "a byte",
                    Some(BytecodeTypeKind::I32) => "an int",
                    Some(BytecodeTypeKind::I64) => "a long",
                    Some(BytecodeTypeKind::F32) => "a float",
                    _ => "a double",
                };
                return ForgeExceptions::raise(ip, f, "System.InvalidCastException", &format!("{} is not {}", ForgeDynamic::describe(block), what));
            };

            *f.offset((*ip).a as isize) = TFit::fit(fitted as i64);
            return ip.add(1);
        }

        *f.offset((*ip).a as isize) = TFit::fit(*block.add(1) as i64);
        ForgeInstruction::next(ip.add(1), f)
    }

    pub unsafe fn fits_reference(value: *mut u64, r#type: &ASLType) -> bool {
        if value.is_null() || r#type.kind() == TypeKind::Any {
            return true;
        }

        let kind = Sweeper::kind_of(*value);
        if r#type.kind() == TypeKind::String {
            return kind == Sweeper::KIND_STRING;
        }

        if let Some(nullable) = r#type.as_nullable() {
            let held = nullable.element();
            if Layout::struct_of(Some(&held)).is_some() {
                return Self::fits_reference(value, &held);
            }

            return ForgeDynamic::fit_number(value, BytecodeType::of(Some(&nullable.element())).kind, false).is_some();
        }

        if let Some(array) = r#type.as_array() {
            if kind != Sweeper::KIND_ARRAY {
                return false;
            }

            if RuntimeLayout::plain_struct(Some(&array.element())).is_some() {
                return *value as u32 == ForgeArrays::info(array.element()) as u32;
            }

            let mut wanted = BytecodeType::of(Some(&array.element())).kind;
            if wanted == BytecodeTypeKind::Struct {
                wanted = BytecodeTypeKind::Ptr;
            }

            if ForgeDynamic::item_kind(value) != wanted {
                return false;
            }

            if wanted == BytecodeTypeKind::Ptr {
                let element = array.element();
                for i in 0..*value.add(1) as usize {
                    if !Self::fits_reference(*value.add(2 + i) as *mut u64, &element) {
                        return false;
                    }
                }
            }

            return true;
        }

        if let Some(aggregate) = r#type.as_aggregate() {
            let id = *value as u32;
            if !(kind == Sweeper::KIND_OBJECT || kind == Sweeper::KIND_FOREIGN || kind == Sweeper::KIND_DELEGATE)
                || id == 0
                || id >= Self::BOX_TAG
            {
                return false;
            }

            let held = ForgeTypes::type_of(id as i32);
            let definition = aggregate.definition();
            return RuntimeRules::derives(Some(&held), &definition)
                || held.instantiated_from().as_ref() == Some(&definition) && held.type_arguments()[..] == aggregate.type_arguments()[..];
        }

        false
    }

    pub fn char_text(word: u64) -> String {
        match char::from_u32(word as i32 as u32) {
            Some(rune) => rune.to_string(),
            None => "\u{FFFD}".to_string(),
        }
    }

    /// The tag of a value of this type in a box (the C# overload `Tag(ASLType)`).
    pub fn tag_of(r#type: &ASLType) -> i32 {
        if r#type.kind() == TypeKind::Char {
            return Self::CHAR_TAG;
        }

        if let Some(enumeration) = r#type.as_aggregate().filter(|a| a.definition().aggregate_kind() == AggregateKind::Enum) {
            return ForgeTypes::id(&enumeration.definition());
        }

        Self::tag(BytecodeType::of(Some(r#type)).kind)
    }

    unsafe fn passes(block: *mut u64, table: *mut i64, site: i32) -> bool {
        if block.is_null() {
            return false;
        }

        let kind = Sweeper::kind_of(*block);
        let target = (*STATICS.get()).targets[site as usize].clone().expect("a cast site forgotten");
        if kind == Sweeper::KIND_STRING {
            return target.name() == "String";
        }

        if kind != Sweeper::KIND_OBJECT && kind != Sweeper::KIND_BOX && kind != Sweeper::KIND_DELEGATE && kind != Sweeper::KIND_FOREIGN {
            return false;
        }

        let id = (*block & 0xFFFFFFFF) as i64;
        if id == 0 {
            // A delegate made without its type
            return false;
        }

        if (id as u32 & Self::BOX_TAG) == Self::BOX_TAG {
            // A boxed number is no class's object
            return false;
        }

        if kind == Sweeper::KIND_FOREIGN {
            return RuntimeRules::derives(Some(&ForgeTypes::type_of(id as i32)), &target);
        }

        if id < *table {
            *(table.add(1) as *mut u8).add(id as usize) != 0
        } else {
            RuntimeRules::derives(Some(&ForgeTypes::type_of(id as i32)), &target)
        }
    }

    // What the interpreter names an object's class in a message: its class's name, nothing for a string
    // or an array (they have none)
    unsafe fn class_name(block: *mut u64) -> String {
        let kind = Sweeper::kind_of(*block);
        let id = (*block & 0xFFFFFFFF) as i32;
        if (kind == Sweeper::KIND_OBJECT || kind == Sweeper::KIND_BOX) && id > 0 {
            ForgeTypes::type_of(id).name().to_string()
        } else {
            String::new()
        }
    }

    // Whether a value is of a type with no class: a string, a boxed number of that kind
    unsafe fn is_of_primitive(block: *mut u64, code: i32) -> bool {
        if block.is_null() {
            return false;
        }

        let kind = Sweeper::kind_of(*block);
        if code == 11 {
            return kind == Sweeper::KIND_ARRAY;
        }

        if code == 10 {
            return kind == Sweeper::KIND_ARRAY && (*block & Sweeper::ARRAY_OF_REFERENCES) != 0;
        }

        if code == 1 {
            return kind == Sweeper::KIND_STRING;
        }

        if kind != Sweeper::KIND_BOX {
            return false;
        }

        let info = (*block & 0xFFFFFFFF) as u32;
        if (info & Self::BOX_TAG) != Self::BOX_TAG {
            return false;
        }

        let boxed = Self::kind_of_tag(info);
        match code {
            3 => boxed == Some(BytecodeTypeKind::I1),
            4 => boxed == Some(BytecodeTypeKind::I32) && info != Self::CHAR_TAG as u32,
            9 => info == Self::CHAR_TAG as u32,
            5 => boxed == Some(BytecodeTypeKind::I64),
            6 => boxed == Some(BytecodeTypeKind::F64),
            7 => boxed == Some(BytecodeTypeKind::F32),
            8 => boxed == Some(BytecodeTypeKind::I8),
            _ => false,
        }
    }
}
