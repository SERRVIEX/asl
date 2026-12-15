use std::collections::HashMap;
use std::rc::{Rc, Weak};

use crate::bytecode::bytecode_type::BytecodeTypeKind;
use crate::forge::forge_arrays::ForgeArrays;
use crate::forge::forge_casts::ForgeCasts;
use crate::forge::forge_instruction::ForgeInstruction;
use crate::forge::forge_module::ForgeModule;
use crate::forge::forge_properties::ForgeProperties;
use crate::forge::forge_runtime::{bridge, ForgeCallee, ForgeGlobal, ForgeStack};
use crate::forge::forge_strings::ForgeStrings;
use crate::forge::forge_types::ForgeTypes;
use crate::forge::sweeper::Sweeper;
use crate::semantics::builtins::Builtins;
use crate::semantics::r#type::ArrayType;
use crate::semantics::symbol::{AggregateKind, TypeSymbol};

/// Type handles in Forge: what `typeof` and `GetType` give.
///
/// One handle per type and module, kept as long as the module (the interpreter interns them too, so two
/// handles of a type compare equal as references): an object of the built-in `Type` class, its
/// `name` and `qualifiedName` set, in the module's own memory and never collected.
pub struct ForgeHandles;

// A module's handles: the module (weakly: it lets them go when it is disposed), the class they are objects of, and
// those made, by qualified name
struct Known {
    module: Weak<ForgeModule>,
    handle: TypeSymbol,
    made: HashMap<String, usize>,
}

static MODULES: ForgeGlobal<HashMap<i32, Known>> = ForgeGlobal::new(HashMap::new);

impl ForgeHandles {
    /// Makes a module's handles possible: the built-in class they are objects of.
    pub fn register(module: &Rc<ForgeModule>, handle: TypeSymbol) {
        unsafe {
            (*MODULES.get()).insert(module.id(), Known { module: Rc::downgrade(module), handle, made: HashMap::new() });
        }
    }

    /// Forgets a module's handles (it is gone, and its memory with them).
    pub fn forget(module: i32) {
        unsafe {
            if let Some(known) = (*MODULES.get()).remove(&module) {
                for &handle in known.made.values() {
                    ForgeProperties::forget(handle as *mut u64);
                }
            }
        }
    }

    /// A type's handle in a module; null when the module has no `Type` class.
    pub unsafe fn r#for(module: i32, qualified_name: &str) -> *mut u64 {
        let modules = MODULES.get();
        let Some(known) = (*modules).get(&module) else {
            return std::ptr::null_mut();
        };

        if let Some(&existing) = known.made.get(qualified_name) {
            return existing as *mut u64;
        }

        let Some(owner) = known.module.upgrade() else {
            return std::ptr::null_mut();
        };

        let handle = known.handle.clone();
        let layout = bridge::layout(&handle);
        let made = owner.allocate((1 + layout.shapes().len() as i32) * 8) as *mut u64;
        *made = Sweeper::IMMORTAL_BIT | Sweeper::header(Sweeper::KIND_OBJECT, owner.type_id(&handle) as u64);
        let units: Vec<char> = qualified_name.chars().collect();
        let mut prefix = 0usize;
        while prefix < units.len() && (units[prefix].is_alphanumeric() || units[prefix] == '_' || units[prefix] == '.') {
            prefix += 1;
        }

        let dot = if prefix == 0 { None } else { units[..prefix].iter().rposition(|&c| c == '.') };
        let name: String = match dot {
            None => qualified_name.to_string(),
            Some(dot) => units[dot + 1..].iter().collect(),
        };
        Self::write(made, &owner, &handle, "name", &name);
        Self::write(made, &owner, &handle, "qualifiedName", qualified_name);
        Self::write_kind(made, &owner, &handle, qualified_name);
        if let Some(known) = (*modules).get_mut(&module) {
            known.made.insert(qualified_name.to_string(), made as usize);
        }

        made
    }

    // x.getType(): the handle of the object's class, of what a box holds (a number boxed where it went into an `any` is
    // tagged with its kind, not a class), "string" for text, "any" for anything else
    pub unsafe fn of_object(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let block = *f.offset((*ip).b as isize) as *mut u64;
        let id: u32 = if block.is_null() { 0 } else { (*block & 0xFFFFFFFF) as u32 };
        let kind = if block.is_null() { 0 } else { Sweeper::kind_of(*block) };
        let name: String = if kind == Sweeper::KIND_STRING {
            "string".to_string()
        } else if kind == Sweeper::KIND_ARRAY {
            ArrayType::new(ForgeArrays::element(block), 1).to_string()
        } else if kind == Sweeper::KIND_BOX && id == ForgeCasts::CHAR_TAG as u32 {
            "char".to_string()
        } else if kind == Sweeper::KIND_BOX && (id & ForgeCasts::BOX_TAG) == ForgeCasts::BOX_TAG {
            match ForgeCasts::kind_of_tag(id) {
                Some(BytecodeTypeKind::I1) => "bool",
                Some(BytecodeTypeKind::I8) => "byte",
                Some(BytecodeTypeKind::I32) => "int",
                Some(BytecodeTypeKind::I64) => "long",
                Some(BytecodeTypeKind::F32) => "float",
                Some(BytecodeTypeKind::F64) => "double",
                _ => "any",
            }
            .to_string()
        } else if (kind == Sweeper::KIND_OBJECT || kind == Sweeper::KIND_BOX) && id > 0 {
            ForgeTypes::type_of(id as i32).qualified_name()
        } else {
            "any".to_string()
        };

        *f.offset((*ip).a as isize) = Self::r#for((*(*f.add(ForgeStack::CALLEE_WORD) as *mut ForgeCallee)).module, &name) as u64;
        ip.add(1)
    }

    /// The built-in `Type` class of a module's handles; None when it has none.
    pub fn handle_type(module: i32) -> Option<TypeSymbol> {
        unsafe { (*MODULES.get()).get(&module).map(|known| known.handle.clone()) }
    }

    /// A handle's `qualifiedName`; None when the value is no handle.
    pub unsafe fn qualified_name_of(value: *mut u64) -> Option<String> {
        Self::field_of(value, "qualifiedName")
    }

    pub unsafe fn name_of(value: *mut u64) -> Option<String> {
        Self::field_of(value, "name")
    }

    // One of a handle's text fields
    unsafe fn field_of(value: *mut u64, field: &str) -> Option<String> {
        if value.is_null() {
            return None;
        }

        let id = *value as u32;
        if Sweeper::kind_of(*value) != Sweeper::KIND_OBJECT || id == 0 || id >= ForgeCasts::BOX_TAG {
            return None;
        }

        let r#type = ForgeTypes::type_of(id as i32);
        if !r#type.is_built_in() || r#type.name() != Builtins::TYPE_HANDLE_NAME {
            return None;
        }

        let symbol = bridge::fields(&r#type).into_iter().find(|f| f.name() == field)?;
        Some(ForgeStrings::text(*value.add(1 + bridge::field_index(&r#type, &symbol) as usize) as *mut u64))
    }

    // Its kind, as flags: a declared type's from its declaration, the primitives' and arrays' from their names
    unsafe fn write_kind(made: *mut u64, module: &ForgeModule, handle: &TypeSymbol, qualified_name: &str) {
        let is_array = qualified_name.ends_with(']');
        let is_primitive = matches!(qualified_name, "bool" | "byte" | "char" | "int" | "long" | "float" | "double");
        let declared = if is_array || is_primitive { None } else { module.type_named(qualified_name) };
        let kind = declared.as_ref().map(|d| d.aggregate_kind());
        Self::flag(made, handle, "isClass", kind == Some(AggregateKind::Class));
        Self::flag(made, handle, "isStruct", kind == Some(AggregateKind::Struct));
        Self::flag(made, handle, "isEnum", kind == Some(AggregateKind::Enum));
        Self::flag(made, handle, "isInterface", kind == Some(AggregateKind::Interface));
        Self::flag(made, handle, "isArray", is_array);
        Self::flag(made, handle, "isPrimitive", is_primitive);
        Self::flag(made, handle, "isValueType", is_primitive || matches!(kind, Some(AggregateKind::Struct | AggregateKind::Enum)));
        Self::flag(made, handle, "isGeneric", declared.is_some_and(|d| !d.type_parameters().is_empty()));
    }

    unsafe fn flag(made: *mut u64, handle: &TypeSymbol, field: &str, value: bool) {
        if let Some(index) = Self::field_index(handle, field) {
            *made.add(1 + index) = value as u64;
        }
    }

    fn field_index(handle: &TypeSymbol, field: &str) -> Option<usize> {
        bridge::fields(handle).into_iter().find(|f| f.name() == field).map(|symbol| bridge::field_index(handle, &symbol) as usize)
    }

    unsafe fn write(made: *mut u64, module: &ForgeModule, handle: &TypeSymbol, field: &str, text: &str) {
        if let Some(index) = Self::field_index(handle, field) {
            *made.add(1 + index) = ForgeStrings::constant(module, text) as u64;
        }
    }
}
