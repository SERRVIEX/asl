use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use crate::forge::forge_cells::ForgeCells;
use crate::forge::forge_runtime::{bridge, ForgeGlobal};
use crate::forge::forge_types::ForgeTypes;
use crate::forge::sweeper::Sweeper;
use crate::runtime::runtime_layout::RuntimeLayout;
use crate::semantics::owned::Owned;
use crate::semantics::symbol::TypeSymbol;

/// A struct behind a field's word rather than in its object's own words: that word, where the struct is and its header,
/// all from the start of the object it is in.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct ForgeNestedStruct {
    pub field: i64,
    pub offset: i64,
    pub header: u64,

    /// The words the struct has when it is a plain one, its pointer good for code that knows it as that; 0 when it is not.
    pub plain: i64,
}

/// An object's storage as code reads it: this, then each struct behind a field ([`ForgeNestedStruct`]).
#[repr(C)]
pub struct ForgeStructPlan {
    /// The words it takes, the header's among them.
    pub words: i64,
    pub nested_count: i64,
}

impl ForgeStructPlan {
    #[inline(always)]
    pub unsafe fn nested<'a>(plan: *const ForgeStructPlan) -> &'a [ForgeNestedStruct] {
        std::slice::from_raw_parts(plan.add(1) as *const ForgeNestedStruct, (*plan).nested_count as usize)
    }

    // Eight-byte words all of it
    unsafe fn size(plan: *const ForgeStructPlan) -> usize {
        2 + (4 * (*plan).nested_count as usize)
    }

    pub unsafe fn free(plan: *mut ForgeStructPlan) {
        if !plan.is_null() {
            let size = Self::size(plan);
            drop(Box::from_raw(std::ptr::slice_from_raw_parts_mut(plan as *mut u64, size)));
        }
    }
}

/// A class or struct and the structs it holds, allocated together.
///
/// A plain struct ([`RuntimeLayout::is_plain`]) is its values and nothing else, wherever it is: in an object's own
/// words, in an array's, in the statics', in a frame. What code holds of one is a pointer to the word before its first
/// value, so a field of it is as many bytes on as it would be from an object's header; that word is whatever comes
/// before it and is never read. Only one allocated on its own (a copy put in an `any`, one given back by a function)
/// has a header there.
///
/// Any other struct is an object inside its owner's allocation: the field's word points at it, and it has a header of
/// its own, with a pointer to the owner before that. Which is what a generic struct needs, whose arguments its field
/// does not say until the first is put there, and a field declared a type parameter, which is one word in every class
/// made from the generic one.
pub struct ForgeStructStorage {
    /// Every struct behind a field, at any depth.
    pub nested: Vec<ForgeNestedStruct>,

    /// The words that hold references, those of the plain structs inside and those that point at the others.
    pub references: Vec<i32>,

    /// The same of a plain struct whose values are each a word of a frame.
    pub frame_references: Vec<i32>,

    /// Words occupied by the header, the fields and the structs behind them.
    pub words: i32,
}

static LAYOUTS: ForgeGlobal<HashMap<TypeSymbol, Rc<ForgeStructStorage>>> = ForgeGlobal::new(HashMap::new);

impl ForgeStructStorage {
    fn new(r#type: &TypeSymbol, path: &mut HashSet<TypeSymbol>) -> ForgeStructStorage {
        if !path.insert(r#type.clone()) {
            panic!("struct '{}' contains itself by value", r#type.qualified_name());
        }

        let fields = bridge::layout(r#type);
        let mut nested = Vec::new();
        let mut references = Vec::new();
        let mut frame_references = Vec::new();
        let mut words = 1 + ForgeCells::words_of(fields.bytes());
        for (i, child) in fields.struct_fields().iter().enumerate() {
            let at = ForgeCells::offset_of(fields.places()[i]) / 8;
            let Some(child) = child else {
                if fields.references()[i] {
                    references.push(at);
                    frame_references.push(fields.words()[i]);
                }
                continue;
            };

            let layout = Self::get(child, path);
            if fields.inline()[i] {
                references.extend(layout.references.iter().map(|r| at + r - 1));
                frame_references.extend(layout.frame_references.iter().map(|r| fields.words()[i] + r - 1));
                continue;
            }

            // One owner pointer immediately before each embedded header.
            let start = words + 1;
            references.push(at);
            let header = Sweeper::header(Sweeper::KIND_OBJECT, ForgeTypes::id(child) as u32 as u64) | Sweeper::EMBEDDED_BIT;
            let plain = if RuntimeLayout::is_plain(child) { layout.words as i64 } else { 0 };
            nested.push(ForgeNestedStruct { field: at as i64, offset: start as i64, header, plain });
            nested.extend(layout.nested.iter().map(|n| ForgeNestedStruct { field: start as i64 + n.field, offset: start as i64 + n.offset, ..*n }));
            words = words.checked_add(1 + layout.words).expect("a struct too large");
        }

        path.remove(r#type);
        ForgeStructStorage { nested, references, frame_references, words }
    }

    pub fn of(r#type: &TypeSymbol) -> Rc<ForgeStructStorage> {
        if let Some(layout) = unsafe { (*LAYOUTS.get()).get(r#type) } {
            return layout.clone();
        }

        Self::get(r#type, &mut HashSet::new())
    }

    fn get(r#type: &TypeSymbol, path: &mut HashSet<TypeSymbol>) -> Rc<ForgeStructStorage> {
        if let Some(layout) = unsafe { (*LAYOUTS.get()).get(r#type) } {
            return layout.clone();
        }

        let layout = Rc::new(ForgeStructStorage::new(r#type, path));
        unsafe { (*LAYOUTS.get()).insert(r#type.clone(), layout.clone()) };
        layout
    }

    pub fn forget(owned: &Owned) {
        unsafe { (*LAYOUTS.get()).retain(|r#type, _| !owned.owns(r#type)) };
    }

    /// What running code reads of it, in memory of its own ([`ForgeStructPlan::free`]).
    pub fn plan(&self) -> *mut ForgeStructPlan {
        let mut words = vec![self.words as u64, self.nested.len() as u64];
        words.extend(self.nested.iter().flat_map(|n| [n.field as u64, n.offset as u64, n.header, n.plain as u64]));
        Box::into_raw(words.into_boxed_slice()) as *mut ForgeStructPlan
    }
}
