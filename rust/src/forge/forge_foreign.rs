// The statics live behind raw pointers, as the C#'s static fields; read and written in place
#![allow(dangerous_implicit_autorefs)]

use std::collections::HashMap;
use std::rc::Rc;

use crate::forge::forge_module::ForgeModule;
use crate::forge::forge_runtime::{ForgeCallee, ForgeGlobal, ForgeStack};
use crate::forge::forge_types::ForgeTypes;
use crate::forge::sweeper::Sweeper;
use crate::runtime::foreign::HostObject;
use crate::semantics::symbol::TypeSymbol;

/// Host objects on Forge: a host's object a script holds, calls and hands back.
///
/// A host object is a block of its own kind on Sweeper, `[header][slot]`, its slot an entry in a
/// table of the objects scripts hold. The same object always gets the same block, so two handed over
/// compare equal as references, and a script that changes it through its members changes the host's
/// object: nothing is copied.
///
/// The table holds an object for as long as its block lives: when Sweeper frees the block, the slot is
/// let go, and the host's collector is free to take the object when nothing else holds it.
pub struct ForgeForeign;

struct ForgeForeignStatics {
    objects: Vec<Option<HostObject>>,
    free_slots: Vec<i32>,

    // By the object's identity (C#'s ReferenceEqualityComparer): its address
    blocks: HashMap<usize, usize>,
}

static STATICS: ForgeGlobal<ForgeForeignStatics> =
    ForgeGlobal::new(|| ForgeForeignStatics { objects: vec![None], free_slots: Vec::new(), blocks: HashMap::new() });

// A host object's identity, as a reference-equality dictionary keys it
fn identity(target: &HostObject) -> usize {
    Rc::as_ptr(target) as *const () as usize
}

impl ForgeForeign {
    /// How many host objects scripts hold.
    pub fn held() -> i32 {
        unsafe { (*STATICS.get()).blocks.len() as i32 }
    }

    /// The block standing for a host object (the one it already has, or a new one); null for null.
    pub unsafe fn of(f: *mut u64, target: Option<&HostObject>, r#type: Option<&TypeSymbol>) -> *mut u64 {
        let Some(target) = target else {
            return std::ptr::null_mut();
        };

        let type_id: u32 = match r#type {
            None => 0,
            Some(r#type) => {
                let module = if f.is_null() { None } else { ForgeModule::of((*(*f.add(ForgeStack::CALLEE_WORD) as *mut ForgeCallee)).module) };
                match module {
                    Some(module) => module.type_id(r#type) as u32,
                    None => ForgeTypes::id(r#type) as u32,
                }
            }
        };

        let s = STATICS.get();
        if let Some(&existing) = (*s).blocks.get(&identity(target)) {
            let known = existing as *mut u64;
            if type_id != 0 && *known as u32 == 0 {
                *known |= type_id as u64;
            }

            return known;
        }

        let block = Sweeper::allocate(f, 2, Sweeper::header(Sweeper::KIND_FOREIGN, type_id as u64));
        let s = STATICS.get();
        let slot = if let Some(slot) = (*s).free_slots.pop() {
            (*s).objects[slot as usize] = Some(target.clone());
            slot
        } else {
            (*s).objects.push(Some(target.clone()));
            (*s).objects.len() as i32 - 1
        };

        *block.add(1) = slot as u64;
        (*s).blocks.insert(identity(target), block as usize);
        block
    }

    /// The host object a block stands for.
    pub unsafe fn target(block: *mut u64) -> Option<HostObject> {
        (*STATICS.get()).objects[*block.add(1) as usize].clone()
    }

    /// A collection's marking is over: every block it did not reach lets its object go (the
    /// cell itself is freed when its page is swept, later).
    pub fn release_unmarked() {
        unsafe {
            let dead: Vec<usize> =
                (*STATICS.get()).blocks.values().copied().filter(|&block| (*(block as *mut u64) & Sweeper::MARK_BIT) == 0).collect();
            if dead.is_empty() {
                return;
            }

            for block in dead {
                Self::release(block as *mut u64);

                // Slot 0 is no object's: nothing to let go again
                *(block as *mut u64).add(1) = 0;
            }
        }
    }

    /// A block Sweeper frees: its object let go.
    pub unsafe fn release(block: *mut u64) {
        let s = STATICS.get();
        let slot = *block.add(1) as usize;
        if let Some(target) = (*s).objects[slot].take() {
            (*s).blocks.remove(&identity(&target));
            (*s).free_slots.push(slot as i32);
        }
    }
}
