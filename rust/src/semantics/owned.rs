use std::collections::HashSet;

use crate::semantics::r#type::{ASLType, ASLTypeData};
use crate::semantics::symbol::{Symbol, TypeSymbol};

/// The classes one script declared, and whether a type is made of any of them.
///
/// Compiled over a shared library, a script leaves its classes in tables that outlive it: the type
/// system's interned `List<Item>`, the instantiations made for it, the runtime's type ids.
/// When it is gone, everything that mentions one of its classes is forgotten, so reloading a script
/// again and again does not keep every earlier copy of it.
#[derive(Clone, Default)]
pub struct Owned {
    types: HashSet<TypeSymbol>,
}

impl Owned {
    /// Whether nothing was declared.
    pub fn is_empty(&self) -> bool {
        self.types.is_empty()
    }

    /// The classes one script declared.
    pub fn new(types: impl IntoIterator<Item = TypeSymbol>) -> Owned {
        Owned { types: types.into_iter().collect() }
    }

    /// The classes, in no order.
    pub fn types(&self) -> impl Iterator<Item = &TypeSymbol> {
        self.types.iter()
    }

    /// Whether a class is one of these, or an instantiation of one, or made with one.
    pub fn owns(&self, r#type: &TypeSymbol) -> bool {
        let from = r#type.instantiated_from().unwrap_or_else(|| r#type.clone());
        self.types.contains(&from) || r#type.type_arguments().iter().any(|a| self.mentions(Some(a)))
    }

    /// Whether a type is, or is made of, one of these classes.
    pub fn mentions(&self, r#type: Option<&ASLType>) -> bool {
        let Some(r#type) = r#type else { return false };
        match r#type.data() {
            ASLTypeData::Aggregate { definition, type_arguments, .. } => {
                self.owns(definition) || type_arguments.iter().any(|a| self.mentions(Some(a)))
            }
            ASLTypeData::Array { element, items, .. } => {
                self.mentions(Some(element)) || items.as_ref().is_some_and(|i| i.iter().any(|a| self.mentions(Some(a))))
            }
            ASLTypeData::Nullable { element } => self.mentions(Some(element)),
            ASLTypeData::Union { members, .. } => members.iter().any(|m| self.mentions(Some(m))),
            ASLTypeData::Record { key, value } => self.mentions(Some(key)) || self.mentions(Some(value)),
            ASLTypeData::TypeParameter { symbol } => match symbol.container() {
                Some(Symbol::Type(owner)) => self.owns(&owner),
                Some(Symbol::Method(method)) => match method.container() {
                    Some(Symbol::Type(owner)) => self.owns(&owner),
                    _ => false,
                },
                _ => false,
            },
            _ => false,
        }
    }
}
