// The statics live behind raw pointers, as the C#'s static fields; read and written in place
#![allow(dangerous_implicit_autorefs)]

use std::any::Any;
use std::fmt;
use std::sync::Mutex;

use crate::forge::forge_runtime::ForgeGlobal;
use crate::forge::forge_types::ForgeTypes;
use crate::forge::sweeper::Sweeper;
use crate::runtime::script_object::{ObjectKind, ScriptObject};
use crate::semantics::symbol::TypeSymbol;

/// Forge objects the host holds: roots Sweeper keeps alive for as long as the host has them.
///
/// The host holds a [`ForgeReference`], which holds a slot here; the collector marks every slot in
/// use. The reference gives its slot back when the host lets go of it (its drop, on whatever thread
/// the host drops it), and the slot is reused at the next collection.
pub struct ForgeRoots;

struct ForgeRootsStatics {
    held: Vec<usize>,
    owners: Vec<i32>,
    free_slots: Vec<i32>,
}

static STATICS: ForgeGlobal<ForgeRootsStatics> =
    ForgeGlobal::new(|| ForgeRootsStatics { held: Vec::new(), owners: Vec::new(), free_slots: Vec::new() });

// The slots let go of, from any thread (the C# ConcurrentQueue)
static LET: Mutex<Vec<i32>> = Mutex::new(Vec::new());

impl ForgeRoots {
    /// Keeps a block alive; its slot.
    ///
    /// `owner`: the script it came from (its module's owner), or 0: what [`drop`](ForgeRoots::drop) lets go of.
    pub fn hold(block: *mut u64, owner: i32) -> i32 {
        ForgeRoots::drain();
        unsafe {
            let s = STATICS.get();
            if let Some(slot) = (*s).free_slots.pop() {
                (*s).held[slot as usize] = block as usize;
                (*s).owners[slot as usize] = owner;
                return slot;
            }

            (*s).held.push(block as usize);
            (*s).owners.push(owner);
            (*s).held.len() as i32 - 1
        }
    }

    /// Lets go of every block a script handed the host, when the script is gone: its classes are forgotten, and
    /// nothing may mark an object of one. The slots stay taken until their references give them back.
    pub fn drop(owner: i32) {
        if owner == 0 {
            return;
        }

        unsafe {
            let s = STATICS.get();
            for slot in 0..(*s).held.len() {
                if (*s).owners[slot] == owner {
                    (*s).held[slot] = 0;
                    (*s).owners[slot] = 0;
                }
            }
        }
    }

    /// The block a slot keeps.
    pub fn at(slot: i32) -> *mut u64 {
        unsafe { (*STATICS.get()).held[slot as usize] as *mut u64 }
    }

    /// Lets a slot go; safe from any thread.
    pub fn release(slot: i32) {
        LET.lock().unwrap_or_else(|e| e.into_inner()).push(slot);
    }

    /// Every block held, for the collector to mark.
    pub fn all() -> Vec<usize> {
        ForgeRoots::drain();
        unsafe { (*STATICS.get()).held.clone() }
    }

    fn drain() {
        let let_go: Vec<i32> = std::mem::take(&mut *LET.lock().unwrap_or_else(|e| e.into_inner()));
        unsafe {
            let s = STATICS.get();
            for slot in let_go {
                (*s).held[slot as usize] = 0;
                (*s).owners[slot as usize] = 0;
                (*s).free_slots.push(slot);
            }
        }
    }
}

/// One of a Forge script's objects (or delegates), held by the host.
///
/// What a host function is handed for an object of the script's (a struct is copied instead), and what
/// it hands back to give the same object again. Kept alive on Sweeper for as long as the host holds this.
pub struct ForgeReference {
    slot: i32,
    kind: ObjectKind,

    /// The class of the object (the C# `ScriptObject.Type` it sets), or None for an array or a delegate.
    r#type: Option<TypeSymbol>,
}

impl ForgeReference {
    /// The block.
    pub fn block(&self) -> *mut u64 {
        ForgeRoots::at(self.slot)
    }

    pub fn new(block: *mut u64, owner: i32) -> ForgeReference {
        let slot = ForgeRoots::hold(block, owner);
        unsafe {
            let kind = Sweeper::kind_of(*block);
            let object_kind = if kind == Sweeper::KIND_DELEGATE {
                ObjectKind::Delegate
            } else if kind == Sweeper::KIND_ARRAY {
                ObjectKind::Array
            } else {
                ObjectKind::Instance
            };
            let id = (*block & 0xFFFFFFFF) as i32;
            let r#type = if kind == Sweeper::KIND_OBJECT && id > 0 { Some(ForgeTypes::type_of(id)) } else { None };
            ForgeReference { slot, kind: object_kind, r#type }
        }
    }

    /// The class of the object, as a symbol handle.
    pub fn class(&self) -> Option<TypeSymbol> {
        self.r#type.clone()
    }
}

impl ScriptObject for ForgeReference {
    fn kind(&self) -> ObjectKind {
        self.kind
    }

    fn r#type(&self) -> Option<TypeSymbol> {
        self.r#type.clone()
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl fmt::Display for ForgeReference {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // The C# object's own ToString: its class's name
        write!(f, "ASL.Forge.ForgeReference")
    }
}

impl Drop for ForgeReference {
    fn drop(&mut self) {
        ForgeRoots::release(self.slot);
    }
}
