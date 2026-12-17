// The statics live behind raw pointers, as the C#'s static fields; read and written in place
#![allow(dangerous_implicit_autorefs)]

use std::collections::HashMap;

use crate::forge::forge_arrays::ForgeArrays;
use crate::forge::forge_runtime::{bridge, ForgeGlobal};
use crate::forge::forge_struct_storage::{ForgeStructPlan, ForgeStructStorage};
use crate::scripting::standard_library::StandardLibrary;
use crate::semantics::compilation::Compilation;
use crate::semantics::owned::Owned;
use crate::semantics::r#type::ASLType;
use crate::semantics::symbol::TypeSymbol;

/// What the collector knows about a class: which words of its objects hold references.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct ForgeTypeInfo {
    pub reference_count: i32,
    pub reference_words: *mut i32,

    /// How many bytes its objects' fields take, those of the plain structs among them.
    pub bytes: i32,

    /// How many words its objects take, and the structs behind their fields.
    pub plan: *mut ForgeStructPlan,
}

impl ForgeTypeInfo {
    const NONE: ForgeTypeInfo =
        ForgeTypeInfo { reference_count: 0, reference_words: std::ptr::null_mut(), bytes: 0, plan: std::ptr::null_mut() };

    unsafe fn free(count: i32, words: *mut i32) {
        if !words.is_null() {
            drop(Box::from_raw(std::ptr::slice_from_raw_parts_mut(words, count as usize)));
        }
    }
}

/// Every class Forge makes objects of, numbered once for the process: an object's header
/// carries its number, which is what dispatch tables are indexed by and what the collector reads to
/// find the object's references.
pub struct ForgeTypes;

struct ForgeTypesStatics {
    ids: HashMap<TypeSymbol, i32>,
    types: Vec<Option<TypeSymbol>>,

    // Ids a gone script's classes had, numbered again before any new one
    free: Vec<i32>,
    infos: Vec<ForgeTypeInfo>,
}

static STATICS: ForgeGlobal<ForgeTypesStatics> = ForgeGlobal::new(|| ForgeTypesStatics {
    ids: HashMap::new(),
    types: vec![None],
    free: Vec::new(),
    infos: vec![ForgeTypeInfo::NONE; 64],
});

impl ForgeTypes {
    /// How many ids there are (0 is no type).
    pub fn count() -> i32 {
        unsafe { (*STATICS.get()).types.len() as i32 }
    }

    /// The table the collector reads, indexed by id.
    pub fn infos() -> *mut ForgeTypeInfo {
        unsafe { (*STATICS.get()).infos.as_mut_ptr() }
    }

    /// A class by its id; None for an id freed when its script went (the C#'s null slot).
    pub fn find(id: i32) -> Option<TypeSymbol> {
        unsafe { (*STATICS.get()).types.get(id as usize).cloned().flatten() }
    }

    /// A class by its id.
    pub fn type_of(id: i32) -> TypeSymbol {
        unsafe { (*STATICS.get()).types[id as usize].clone().expect("a class id no class has") }
    }

    /// The class a generic is made with these arguments (`Box<int>`), when it is known; None when not.
    pub fn instantiation(generic: &TypeSymbol, arguments: &[ASLType]) -> Option<TypeSymbol> {
        fn same(type_: &TypeSymbol, generic: &TypeSymbol, arguments: &[ASLType]) -> bool {
            type_.instantiated_from().is_some_and(|from| &from == generic)
                && type_.type_arguments().len() == arguments.len()
                && type_.type_arguments().iter().zip(arguments).all(|(a, b)| a == b)
        }

        unsafe {
            let s = STATICS.get();
            if let Some(numbered) = (*s).types.iter().flatten().find(|t| same(t, generic, arguments)) {
                return Some(numbered.clone());
            }
        }

        // Direct bytecode consumers may use compiler symbols, while images use the runtime catalog.
        // Match identities in either existing catalog without initializing the other one.
        let find = |library: Option<Compilation>| -> Option<TypeSymbol> {
            let library = library?;
            let found = library.instantiations().types.borrow().values().find(|t| same(t, generic, arguments)).cloned();
            found
        };
        find(StandardLibrary::runtime_if_loaded()).or_else(|| find(StandardLibrary::compiler_if_loaded()))
    }

    /// Forgets the classes of a script that is gone: their ids are free to number new ones.
    ///
    /// Nothing of the script is left on the heap by then, and no other script ever made one of
    /// its classes, so no object and no dispatch table still reads these ids.
    pub fn forget(owned: &Owned) {
        ForgeStructStorage::forget(owned);
        ForgeArrays::forget(owned);
        unsafe {
            let s = STATICS.get();
            let gone: Vec<(TypeSymbol, i32)> = (*s)
                .ids
                .iter()
                .filter(|(_, &id)| (*s).types[id as usize].as_ref().is_some_and(|t| owned.owns(t)))
                .map(|(k, &id)| (k.clone(), id))
                .collect();
            for (key, id) in gone {
                (*s).ids.remove(&key);
                (*s).types[id as usize] = None;
                let info = &mut (*s).infos[id as usize];
                ForgeTypeInfo::free(info.reference_count, info.reference_words);
                ForgeStructPlan::free(info.plan);
                *info = ForgeTypeInfo::NONE;
                (*s).free.push(id);
            }
        }
    }

    /// A class's id, numbering it (and recording its references) the first time.
    pub fn id(type_: &TypeSymbol) -> i32 {
        unsafe {
            if let Some(&id) = (*STATICS.get()).ids.get(type_) {
                return id;
            }
        }

        ForgeTypes::number(type_)
    }

    // The first time a class is asked for: kept apart from Id
    fn number(type_: &TypeSymbol) -> i32 {
        unsafe {
            let s = STATICS.get();
            let id = if let Some(id) = (*s).free.pop() {
                (*s).types[id as usize] = Some(type_.clone());
                id
            } else {
                (*s).types.push(Some(type_.clone()));
                (*s).types.len() as i32 - 1
            };

            (*s).ids.insert(type_.clone(), id);
            if id as usize >= (*s).infos.len() {
                let capacity = (*s).infos.len() * 2;
                (*s).infos.resize(capacity, ForgeTypeInfo::NONE);
            }

            // Numbers the structs inside, which may move the table
            let storage = ForgeStructStorage::of(type_);
            let bytes = bridge::layout(type_).bytes();
            let info = &mut (*s).infos[id as usize];
            info.bytes = bytes;
            info.reference_count = storage.references.len() as i32;
            info.reference_words = Box::into_raw(storage.references.clone().into_boxed_slice()) as *mut i32;
            info.plan = storage.plan();
            id
        }
    }
}
