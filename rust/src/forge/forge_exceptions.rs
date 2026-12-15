// The statics live behind raw pointers, as the C#'s static fields; read and written in place
#![allow(dangerous_implicit_autorefs)]

use std::collections::HashMap;

use crate::forge::forge_instruction::ForgeInstruction;
use crate::forge::forge_runtime::{bridge, ForgeCallee, ForgeGlobal, ForgeStack};
use crate::forge::forge_strings::{ForgeStrings, ForgeTemporaries};
use crate::forge::forge_types::ForgeTypes;
use crate::forge::sweeper::Sweeper;
use crate::semantics::symbol::TypeSymbol;

/// Exceptions in Forge: thrown objects on ASL's heap, caught where the interpreter catches them.
///
/// An instruction that can throw carries where its `try` catches, in its `not_taken` (no branch
/// can throw, so the field is free on everything that can): a fault, or a throw inside a `try`, goes
/// there with the exception in the frame's caught word ([`ForgeStack::EXCEPTION_WORD`]), which is
/// what a landing pad reads. With nowhere to go in the frame, the exception leaves it in word 1, and the
/// call that made the frame throws it on in its own — the interpreter's unwinding, one frame at a time.
///
/// A fault the runtime raises itself (a null, an index outside an array, a division by zero) is an
/// object of the library's class for it, its `_message` the interpreter's own words, so a handler
/// that prints `e.Message` prints the same text either way.
pub struct ForgeExceptions;

struct ForgeExceptionsStatics {
    // Each module's classes by name: two compilations each have their own System.Exception, and a fault
    // must be of the one the code catching it was compiled against
    classes: HashMap<i32, HashMap<String, TypeSymbol>>,
    names: Vec<String>,
    name_ids: HashMap<String, i32>,
}

static STATICS: ForgeGlobal<ForgeExceptionsStatics> = ForgeGlobal::new(|| ForgeExceptionsStatics {
    classes: HashMap::new(),
    names: Vec::new(),
    name_ids: HashMap::new(),
});

impl ForgeExceptions {
    /// The message an exception carries when Forge met something it does not run yet.
    pub const UNSUPPORTED: &'static str = "Forge does not run this yet: ";

    /// Makes a module's classes known by name, for the faults that name one.
    pub fn register(module: i32, type_: &TypeSymbol) {
        unsafe {
            let classes = (*STATICS.get()).classes.entry(module).or_default();
            classes.entry(type_.qualified_name().to_string()).or_insert_with(|| type_.clone());
        }
    }

    /// A module's class by its qualified name, or None.
    pub fn class(module: i32, name: &str) -> Option<TypeSymbol> {
        unsafe { (*STATICS.get()).classes.get(&module).and_then(|c| c.get(name)).cloned() }
    }

    /// Forgets a module's classes (it is gone).
    pub fn forget(module: i32) {
        unsafe { (*STATICS.get()).classes.remove(&module) };
    }

    /// A name kept for messages (a field's, a method's), by number.
    pub fn name(name: &str) -> i32 {
        unsafe {
            let s = STATICS.get();
            if let Some(&id) = (*s).name_ids.get(name) {
                return id;
            }

            let id = (*s).names.len() as i32;
            (*s).names.push(name.to_string());
            (*s).name_ids.insert(name.to_string(), id);
            id
        }
    }

    /// A name by its number.
    pub fn name_of(id: i32) -> String {
        unsafe {
            let s = STATICS.get();
            if id >= 0 && (id as usize) < (*s).names.len() {
                (*s).names[id as usize].clone()
            } else {
                String::new()
            }
        }
    }

    /// A name by its number, without copying it (as the C#'s string is): a name is never removed or
    /// changed, and its text stays where it is when the list grows.
    pub fn name_ref(id: i32) -> &'static str {
        unsafe {
            let s = STATICS.get();
            if id >= 0 && (id as usize) < (*s).names.len() {
                &*((*s).names[id as usize].as_str() as *const str)
            } else {
                ""
            }
        }
    }

    /// Raises a fault: an object of the named class, its message set, thrown from this instruction.
    pub unsafe fn raise(ip: *mut ForgeInstruction, f: *mut u64, type_: &str, message: &str) -> *mut ForgeInstruction {
        ForgeExceptions::throw(ip, f, ForgeExceptions::make(f, type_, message))
    }

    /// Throws an exception from an instruction: to its catch in this frame, or out of the frame.
    pub unsafe fn throw(ip: *mut ForgeInstruction, f: *mut u64, exception: *mut u64) -> *mut ForgeInstruction {
        if !(*ip).not_taken.is_null() {
            *f.add(ForgeStack::EXCEPTION_WORD) = exception as u64;
            return (*ip).not_taken;
        }

        *f.add(1) = exception as u64;
        std::ptr::null_mut()
    }

    /// An exception object of the named class with this message (the class's own fields at their
    /// zero, as the interpreter's NewFault leaves them).
    pub unsafe fn make(f: *mut u64, type_: &str, message: &str) -> *mut u64 {
        let module = (*(*f.add(ForgeStack::CALLEE_WORD) as *mut ForgeCallee)).module;
        let symbol = {
            let s = STATICS.get();
            match (*s).classes.get(&module) {
                Some(classes) => classes.get(type_).or_else(|| classes.get("System.Exception")).cloned(),
                None => None,
            }
        };
        let Some(symbol) = symbol else {
            // No library: a bare object, its message lost, still something a handler can catch
            return Sweeper::allocate(f, 2, Sweeper::header(Sweeper::KIND_OBJECT, 0));
        };

        let layout = bridge::layout(&symbol);
        let made = Sweeper::allocate(
            f,
            1 + layout.shapes().len() as i64,
            Sweeper::header(Sweeper::KIND_OBJECT, ForgeTypes::id(&symbol) as u64),
        );
        let at = ForgeExceptions::message_index(&symbol);
        if at >= 0 {
            ForgeTemporaries::hold(made);
            *made.add(1 + at as usize) = ForgeStrings::make_text(f, message) as u64;
            ForgeTemporaries::release(1);
        }

        made
    }

    /// What an uncaught exception says: its class, and its message.
    pub unsafe fn describe(exception: *mut u64) -> (String, String) {
        if exception.is_null() || Sweeper::kind_of(*exception) != Sweeper::KIND_OBJECT {
            return ("System.Exception".to_string(), String::new());
        }

        let id = (*exception & 0xFFFFFFFF) as i32;
        if id == 0 {
            return ("System.Exception".to_string(), String::new());
        }

        let type_ = ForgeTypes::type_of(id);
        let at = ForgeExceptions::message_index(&type_);
        let message = if at >= 0 && ForgeStrings::is_string(*exception.add(1 + at as usize) as *mut u64) {
            ForgeStrings::text(*exception.add(1 + at as usize) as *mut u64)
        } else {
            String::new()
        };
        (type_.qualified_name().to_string(), message)
    }

    /// The words "index 7 is outside an array of 3" are made from.
    pub fn outside(index: i64, length: i64, what: &str) -> String {
        format!("index {} is outside {} of {}", index, what, length)
    }

    fn message_index(type_: &TypeSymbol) -> i32 {
        match bridge::field_named(type_, "_message") {
            Some(field) => bridge::field_index(type_, &field),
            None => -1,
        }
    }
}
