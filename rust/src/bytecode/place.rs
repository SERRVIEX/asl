use super::bytecode_instruction::BytecodeOperand;

use crate::semantics::symbol::{FieldSymbol, MethodSymbol};

/// What sort of location an expression denotes.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum PlaceKind {
    /// Not a location — a call's result, a literal, an arithmetic result.
    #[default]
    None,

    /// A frame slot: a local, a parameter, or a captured variable's field address.
    Slot,

    /// An instance field, reached through a receiver.
    Field,

    /// A static field, which has no receiver at all.
    Static,

    /// An array element.
    Element,

    /// A user-defined indexer, where the store is a call.
    Indexer,

    /// A property, where the read and the write are each a call.
    Property,
}

/// A location an expression denotes, with everything needed to reach it **already evaluated**.
///
/// That last part is the point. A generator that re-walks an assignment's target to work out where to
/// store evaluates the receiver a second time: `items[Next()] = v` calls `Next()` twice, and
/// a compound assignment through a property does the same. Here the receiver and the index are
/// registers computed once, when the target expression was read, and the store just uses them.
///
/// A field and an array element keep their own store opcodes rather than an address plus a generic
/// store, because the collector's write barrier attaches to those two and to nothing else.
#[derive(Clone, Default)]
pub struct Place {
    kind: PlaceKind,
    base: BytecodeOperand,
    index: BytecodeOperand,
    field: Option<FieldSymbol>,
    getter: Option<MethodSymbol>,
    setter: Option<MethodSymbol>,
    has_base: bool,
    more_indices: Vec<BytecodeOperand>,
}

impl Place {
    /// What sort of location it is.
    pub fn kind(&self) -> PlaceKind {
        self.kind
    }

    /// The receiver, the array or the slot address.
    pub fn base(&self) -> &BytecodeOperand {
        &self.base
    }

    /// The subscript, for an element or an indexer.
    pub fn index(&self) -> &BytecodeOperand {
        &self.index
    }

    /// The field, for a field or a static.
    pub fn field(&self) -> Option<&FieldSymbol> {
        self.field.as_ref()
    }

    /// The method that reads, for an indexer or a property.
    pub fn getter(&self) -> Option<&MethodSymbol> {
        self.getter.as_ref()
    }

    /// The method that writes.
    ///
    /// Kept beside the getter because a read and a write of `g[i]` call *different*
    /// methods, and the place is built before anyone knows which it will be.
    pub fn setter(&self) -> Option<&MethodSymbol> {
        self.setter.as_ref()
    }

    /// Whether the expression had a receiver at all.
    ///
    /// Not the same as whether it produced a register: a static reached through a type name has a
    /// target expression that generates nothing.
    pub fn has_base(&self) -> bool {
        self.has_base
    }

    /// Whether it denotes no location.
    pub fn is_none(&self) -> bool {
        self.kind == PlaceKind::None
    }

    /// An indexer's indices after the first (`g[r, c]`'s `c`), passed after it.
    pub fn more_indices(&self) -> &[BytecodeOperand] {
        &self.more_indices
    }

    fn new(
        kind: PlaceKind,
        base_operand: BytecodeOperand,
        index: BytecodeOperand,
        field: Option<FieldSymbol>,
        getter: Option<MethodSymbol>,
        setter: Option<MethodSymbol>,
        has_base: bool,
    ) -> Place {
        Place { kind, base: base_operand, index, field, getter, setter, has_base, more_indices: Vec::new() }
    }

    /// A frame slot: where the value lives.
    pub fn of_slot(address: BytecodeOperand) -> Place {
        Place::new(PlaceKind::Slot, address, BytecodeOperand::default(), None, None, None, true)
    }

    /// An instance field of the receiver.
    pub fn of_field(receiver: BytecodeOperand, field: FieldSymbol) -> Place {
        Place::new(PlaceKind::Field, receiver, BytecodeOperand::default(), Some(field), None, None, true)
    }

    /// A static field.
    ///
    /// No receiver, by construction. A static reached through a type name has a target expression
    /// that generates nothing, so deciding from the register whether there was a receiver gets it
    /// wrong exactly there; the field's own modifiers are the reliable answer.
    pub fn of_static(field: FieldSymbol) -> Place {
        Place::new(PlaceKind::Static, BytecodeOperand::default(), BytecodeOperand::default(), Some(field), None, None, false)
    }

    /// An array element: the array and the subscript.
    pub fn of_element(array: BytecodeOperand, index: BytecodeOperand) -> Place {
        Place::new(PlaceKind::Element, array, index, None, None, None, true)
    }

    /// A user-defined indexer: the instance, the subscript, the operators that read and write, and
    /// the indices after the first (none by default).
    pub fn of_indexer(
        receiver: BytecodeOperand,
        index: BytecodeOperand,
        getter: Option<MethodSymbol>,
        setter: Option<MethodSymbol>,
        more: Option<Vec<BytecodeOperand>>,
    ) -> Place {
        let mut place = Place::new(PlaceKind::Indexer, receiver, index, None, getter, setter, true);
        place.more_indices = more.unwrap_or_default();
        place
    }

    /// A property: the instance if there is one, the accessors that read and write, and whether it
    /// was reached through an instance.
    pub fn of_property(
        receiver: BytecodeOperand,
        getter: Option<MethodSymbol>,
        setter: Option<MethodSymbol>,
        has_receiver: bool,
    ) -> Place {
        Place::new(PlaceKind::Property, receiver, BytecodeOperand::default(), None, getter, setter, has_receiver)
    }
}
