use std::any::Any;
use std::fmt;

use super::foreign::HostObject;
use super::script_object::{ObjectKind, ScriptObject};
use crate::semantics::symbol::TypeSymbol;

/// An object belonging to the host, held by a script that cannot see inside it.
///
/// A script says `GameObject thing = Scene.Find("Player")` and then reads `thing.Name`, and
/// nothing in the language knows what a `GameObject` is. It does not have to: the type is
/// declared in ASL with every member `extern`, so the compiler type-checks the script against a
/// shape, and at run time each of those members is a host function that takes this object as its
/// receiver and does the real work in the host.
///
/// **Why not reflection.** Asking a type for a property at run time is the obvious way and
/// it cannot be shipped: a phone forbids it, and a trimmer removes the member nobody appears to call.
/// So every member is a closure somebody registered, which is a little more to write and works
/// everywhere. Writing them is a job for a generator, not a person.
pub struct ScriptForeign {
    target: HostObject,
    r#type: Option<TypeSymbol>,
}

impl ScriptForeign {
    /// What it is.
    pub fn target(&self) -> &HostObject {
        &self.target
    }

    /// Wraps one host object: `type` the ASL type standing for it, when one was declared.
    pub fn new(target: HostObject, r#type: Option<TypeSymbol>) -> ScriptForeign {
        ScriptForeign { target, r#type }
    }
}

impl ScriptObject for ScriptForeign {
    fn kind(&self) -> ObjectKind {
        ObjectKind::Foreign
    }

    fn r#type(&self) -> Option<TypeSymbol> {
        self.r#type.clone()
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl fmt::Display for ScriptForeign {
    /// The host object's text when it is one ([`String`]), else the ASL type's name, else `foreign`: a
    /// `dyn Any` has no `ToString` to ask.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(text) = self.target.downcast_ref::<String>() {
            return f.write_str(text);
        }

        match &self.r#type {
            Some(r#type) => write!(f, "{}", r#type.name()),
            None => f.write_str("foreign"),
        }
    }
}
