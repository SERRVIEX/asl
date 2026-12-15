use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use crate::forge::forge_runtime::{bridge, ForgeGlobal};
use crate::forge::forge_types::ForgeTypes;
use crate::forge::sweeper::Sweeper;
use crate::semantics::owned::Owned;
use crate::semantics::symbol::TypeSymbol;

/// A class or struct and its nested value fields, allocated together.
///
/// Field words and struct pointers keep their existing ABI. Each nested struct has its ordinary header
/// and fields inside the owner's allocation, preceded by a pointer to that allocation. This is contiguous
/// storage without changing ref/out, host marshalling or portable bytecode. Numeric fields still occupy
/// eight-byte words; the pointer slots and embedded headers are retained.
pub struct ForgeStructStorage {
    nested: Vec<(i32, i64, Rc<ForgeStructStorage>)>,
    r#type: i32,

    /// Words occupied by the header, fields and embedded nested structs.
    pub words: i64,
}

static LAYOUTS: ForgeGlobal<HashMap<TypeSymbol, Rc<ForgeStructStorage>>> = ForgeGlobal::new(HashMap::new);

impl ForgeStructStorage {
    fn new(r#type: &TypeSymbol, path: &mut HashSet<TypeSymbol>) -> ForgeStructStorage {
        if !path.insert(r#type.clone()) {
            panic!("struct '{}' contains itself by value", r#type.qualified_name());
        }

        let id = ForgeTypes::id(r#type);
        let fields = bridge::layout(r#type);
        let mut nested = Vec::new();
        let mut words = 1 + fields.shapes().len() as i64;
        for (i, child) in fields.struct_fields().iter().enumerate() {
            let Some(child) = child else {
                continue;
            };

            let layout = Self::get(child, path);
            // One owner pointer immediately before each embedded header.
            nested.push((1 + i as i32, words + 1, layout.clone()));
            words = words.checked_add(1 + layout.words).expect("a struct too large");
        }

        path.remove(r#type);
        ForgeStructStorage { nested, r#type: id, words }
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

    /// Initializes a zeroed allocation; it performs no script allocations or collection.
    pub unsafe fn initialize(&self, block: *mut u64, owner: *mut u64, embedded: bool) {
        if embedded {
            *block.sub(1) = owner as u64;
            *block = Sweeper::header(Sweeper::KIND_OBJECT, self.r#type as u32 as u64) | Sweeper::EMBEDDED_BIT;
        }

        for (field, offset, layout) in self.nested.iter() {
            let child = block.offset(*offset as isize);
            *block.add(*field as usize) = child as u64;
            layout.initialize(child, owner, true);
        }
    }
}
