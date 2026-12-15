//! A class shared by a library and every script over it, so a handle (`Rc` of [`InstantiationsData`]),
//! its three tables in cells (`methods_mut()`...).

use std::collections::HashMap;

use crate::semantics::net_map::NetMap;
use crate::semantics::owned::Owned;
use crate::semantics::r#type::ASLType;
use crate::semantics::symbol::{asl_object, FieldSymbol, MethodSymbol, Symbol, TypeParameterSymbol, TypeSymbol};

/// One instantiated method: the method made, the generic it was made from, and what its parameters stand for.
pub type InstantiatedMethod = (MethodSymbol, MethodSymbol, HashMap<TypeParameterSymbol, ASLType>);

asl_object! {
    /// Every generic instantiation made so far, shared by everything compiled over one library.
    ///
    /// `List<int>` is one type however many scripts use it: made once, its methods added to the
    /// generic's members once. Kept per generator, every script compiled over a shared library would add
    /// its own copy to the library's symbols, and they would pile up for as long as the library lives.
    pub struct InstantiationsData as Instantiations {
        /// The instantiated methods, by key: each with the generic it was made from and what its
        /// parameters stand for, which is what a script generating its body needs.
        methods & methods_mut: NetMap<String, InstantiatedMethod> = NetMap::new();

        /// The instantiated types, by key.
        types & types_mut: NetMap<String, TypeSymbol> = NetMap::new();

        /// The instantiated static fields, by key.
        statics & statics_mut: NetMap<String, FieldSymbol> = NetMap::new();
    }
}

impl Instantiations {
    /// No instantiation made yet.
    #[allow(clippy::new_without_default)]
    pub fn new() -> Instantiations {
        Instantiations::from_data(InstantiationsData::blank())
    }

    /// Forgets every instantiation made of a script's classes, once the script is gone.
    ///
    /// * `owned` - The script's classes.
    pub fn forget(&self, owned: &Owned) {
        self.methods.borrow_mut().retain(|_, (instantiated, generic, substitution)| {
            let gone = matches!(generic.container(), Some(Symbol::Type(owner)) if owned.owns(&owner))
                || matches!(instantiated.container(), Some(Symbol::Type(closed)) if owned.owns(&closed))
                || substitution.values().any(|t| owned.mentions(Some(t)));
            !gone
        });

        self.types.borrow_mut().retain(|_, t| !owned.owns(t));

        self.statics.borrow_mut().retain(|_, field| {
            let gone = matches!(field.container(), Some(Symbol::Type(owner)) if owned.owns(&owner))
                || owned.mentions(Some(&field.r#type()));
            if gone {
                // Off the generic's members too: a library generic would otherwise keep every gone script's storage
                if let Some(Symbol::Type(generic)) = field.container() {
                    let member = Symbol::Field(field.clone());
                    generic.members_mut().retain(|m| *m != member);
                }
            }

            !gone
        });
    }
}
