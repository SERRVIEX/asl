// The statics live behind raw pointers, as the C#'s static fields; read and written in place
#![allow(dangerous_implicit_autorefs)]

use std::collections::HashMap;

use crate::bytecode::bytecode_type::BytecodeType;
use crate::forge::forge_runtime::{bridge, ForgeGlobal};
use crate::forge::sweeper::Sweeper;
use crate::semantics::owned::Owned;
use crate::semantics::r#type::{ASLType, TypeKind, TypeSystem};
use crate::semantics::symbol::TypeSymbol;

/// An array's element type, kept with its width and reference bit in the heap header.
pub struct ForgeArrays;

struct ForgeArraysStatics {
    types: TypeSystem,
    ids: HashMap<ASLType, i32>,
    elements: Vec<Option<ASLType>>,
    free: Vec<i32>,
}

static STATICS: ForgeGlobal<ForgeArraysStatics> = ForgeGlobal::new(|| ForgeArraysStatics {
    types: TypeSystem::new(),
    ids: HashMap::new(),
    elements: vec![None],
    free: Vec::new(),
});

const TYPE_SHIFT: u32 = 9;

/// What [`ForgeArrays::info`] takes: an element type, or a primitive's kind.
pub trait ArrayElement {
    fn element_type(self) -> ASLType;
}

impl ArrayElement for TypeKind {
    fn element_type(self) -> ASLType {
        ForgeArrays::primitive(self)
    }
}

impl ArrayElement for &ASLType {
    fn element_type(self) -> ASLType {
        self.clone()
    }
}

impl ArrayElement for ASLType {
    fn element_type(self) -> ASLType {
        self
    }
}

impl ArrayElement for &TypeSymbol {
    fn element_type(self) -> ASLType {
        unsafe { (*STATICS.get()).types.aggregate(self, &[]).into() }
    }
}

impl ForgeArrays {
    pub unsafe fn element(array: *mut u64) -> ASLType {
        (*STATICS.get()).elements[((*array as u32) >> TYPE_SHIFT) as usize].clone().expect("an array of an element type forgotten")
    }

    // A raw array used as storage can trace references without declaring an element class.
    pub(crate) unsafe fn declared_element(header: u64) -> Option<ASLType> {
        (*STATICS.get()).elements.get(((header as u32) >> TYPE_SHIFT) as usize).cloned().flatten()
    }

    pub fn primitive(kind: TypeKind) -> ASLType {
        unsafe { (*STATICS.get()).types.primitive_of(kind) }
    }

    /// The header info of an array of this element: a type, or the kind of a primitive one (the C#
    /// overloads `Info(ASLType)` and `Info(TypeKind)`).
    pub fn info(element: impl ArrayElement) -> u64 {
        let element = ForgeArrays::canonical(&element.element_type());
        let id = unsafe {
            let s = STATICS.get();
            match (*s).ids.get(&element) {
                Some(&id) => id,
                None => {
                    let id = if let Some(id) = (*s).free.pop() {
                        (*s).elements[id as usize] = Some(element.clone());
                        id
                    } else {
                        (*s).elements.push(Some(element.clone()));
                        (*s).elements.len() as i32 - 1
                    };
                    (*s).ids.insert(element.clone(), id);
                    id
                }
            }
        };

        let storage = BytecodeType::of(Some(&element));
        ((id as u64) << TYPE_SHIFT) | (storage.width() as u32 as u64) | if storage.is_traced() { Sweeper::ARRAY_OF_REFERENCES } else { 0 }
    }

    pub fn forget(owned: &Owned) {
        unsafe {
            let s = STATICS.get();
            let gone: Vec<(ASLType, i32)> = (*s)
                .ids
                .iter()
                .filter(|(_, &id)| (*s).elements[id as usize].as_ref().is_some_and(|e| owned.mentions(Some(e))))
                .map(|(k, &id)| (k.clone(), id))
                .collect();
            for (key, id) in gone {
                (*s).ids.remove(&key);
                (*s).elements[id as usize] = None;
                (*s).free.push(id);
            }

            (*s).types.forget(owned);
        }
    }

    pub(crate) fn canonical(type_: &ASLType) -> ASLType {
        unsafe {
            let types = &(*STATICS.get()).types;
            if bridge::primitive(type_).is_some() {
                return if type_.to_string() == "object" { types.object() } else { types.primitive_of(type_.kind()) };
            }

            if let Some(literal) = bridge::literal(type_) {
                let base = ForgeArrays::canonical(&literal.base());
                return (*STATICS.get()).types.literal(&base, literal.value().clone(), literal.text());
            }

            if let Some(array) = bridge::array(type_) {
                let element = ForgeArrays::canonical(&array.element());
                return (*STATICS.get()).types.array(&element, array.rank()).as_type().clone();
            }

            if let Some(nullable) = bridge::nullable(type_) {
                let element = ForgeArrays::canonical(&nullable.element());
                return (*STATICS.get()).types.nullable(&element);
            }

            if let Some(union) = bridge::union(type_) {
                let members: Vec<ASLType> = union.members().iter().map(ForgeArrays::canonical).collect();
                return (*STATICS.get()).types.union(members);
            }

            if let Some(aggregate) = bridge::aggregate(type_) {
                let arguments: Vec<ASLType> = aggregate.type_arguments().iter().map(ForgeArrays::canonical).collect();
                return (*STATICS.get()).types.aggregate(&aggregate.definition(), &arguments).as_type().clone();
            }

            type_.clone()
        }
    }
}
