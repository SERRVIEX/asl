use std::fmt;

use crate::semantics::r#type::{ASLType, TypeKind};
use crate::semantics::symbol::{AggregateKind, TypeSymbol};

/// The shapes a value can have once the language's types are behind it.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum BytecodeTypeKind {
    /// No value.
    #[default]
    Void,

    /// One bit, stored in a byte: a `bool`.
    I1,

    /// Eight bits.
    I8,

    /// Thirty-two bits.
    I32,

    /// Sixty-four bits.
    I64,

    /// Thirty-two-bit floating point.
    F32,

    /// Sixty-four-bit floating point.
    F64,

    /// A reference the collector follows.
    Ptr,

    /// A value type laid out from an aggregate.
    Struct,
}

/// The bytecode's own type lattice.
///
/// No user types reach here: generics are made concrete, an enum is its backing integer, and every
/// reference is one pointer shape. A backend that had to ask the language's type system what
/// something was would be two systems that can disagree — and the one that is wrong is always the
/// one the machine believes.
///
/// * `kind`: The shape.
/// * `aggregate`: What it points at or is laid out from, for printing and for the collector's map.
#[derive(Clone, PartialEq, Eq, Hash, Default)]
pub struct BytecodeType {
    /// The shape.
    pub kind: BytecodeTypeKind,

    /// What it points at or is laid out from, for printing and for the collector's map.
    pub aggregate: Option<TypeSymbol>,
}

impl fmt::Debug for BytecodeType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

impl BytecodeType {
    /// No value.
    #[allow(non_upper_case_globals)]
    pub const Void: BytecodeType = BytecodeType { kind: BytecodeTypeKind::Void, aggregate: None };

    /// A `bool`.
    #[allow(non_upper_case_globals)]
    pub const Bool: BytecodeType = BytecodeType { kind: BytecodeTypeKind::I1, aggregate: None };

    /// A thirty-two-bit integer.
    #[allow(non_upper_case_globals)]
    pub const Int: BytecodeType = BytecodeType { kind: BytecodeTypeKind::I32, aggregate: None };

    /// A sixty-four-bit integer.
    #[allow(non_upper_case_globals)]
    pub const Long: BytecodeType = BytecodeType { kind: BytecodeTypeKind::I64, aggregate: None };

    /// A sixty-four-bit float.
    #[allow(non_upper_case_globals)]
    pub const Double: BytecodeType = BytecodeType { kind: BytecodeTypeKind::F64, aggregate: None };

    /// An untyped reference.
    #[allow(non_upper_case_globals)]
    pub const Pointer: BytecodeType = BytecodeType { kind: BytecodeTypeKind::Ptr, aggregate: None };

    /// Whether there is no value.
    pub fn is_void(&self) -> bool {
        self.kind == BytecodeTypeKind::Void
    }

    /// Whether it is an integer of any width.
    pub fn is_integer(&self) -> bool {
        matches!(
            self.kind,
            BytecodeTypeKind::I1 | BytecodeTypeKind::I8 | BytecodeTypeKind::I32 | BytecodeTypeKind::I64
        )
    }

    /// Whether it has a fractional part.
    pub fn is_float(&self) -> bool {
        matches!(self.kind, BytecodeTypeKind::F32 | BytecodeTypeKind::F64)
    }

    /// Whether arithmetic applies.
    pub fn is_numeric(&self) -> bool {
        self.is_integer() || self.is_float()
    }

    /// Whether it is a reference.
    pub fn is_managed_pointer(&self) -> bool {
        self.kind == BytecodeTypeKind::Ptr
    }

    /// Whether the collector has to follow it.
    ///
    /// A struct counts, and that is a consequence of how this runtime represents one: a value is
    /// eight bytes, a struct is not, so a struct is held as a pointer to an object and copied at
    /// every value boundary. It is a value to the *language* and an object to the
    /// *collector*, and a collector that believed the language would free a live struct the
    /// first time one sat in a local. A backend that laid structs out inline would answer this
    /// differently, which is why it is a question about the representation and not about the type.
    pub fn is_traced(&self) -> bool {
        matches!(self.kind, BytecodeTypeKind::Ptr | BytecodeTypeKind::Struct)
    }

    /// How many bytes a value of this type occupies in a frame slot.
    ///
    /// A slot is a byte address, so this is what says how much of it a load or a store touches. Get
    /// it wrong on a narrow store and the top half of a negative integer survives from whatever was
    /// there before.
    pub fn width(&self) -> i32 {
        match self.kind {
            BytecodeTypeKind::Void => 0,
            BytecodeTypeKind::I1 | BytecodeTypeKind::I8 => 1,
            BytecodeTypeKind::I32 | BytecodeTypeKind::F32 => 4,
            _ => 8,
        }
    }

    /// A type of this shape, laid out from or pointing at an aggregate.
    pub fn new(kind: BytecodeTypeKind, aggregate: Option<TypeSymbol>) -> BytecodeType {
        BytecodeType { kind, aggregate }
    }

    /// A type of this shape alone.
    pub fn of_kind(kind: BytecodeTypeKind) -> BytecodeType {
        BytecodeType { kind, aggregate: None }
    }

    /// The shape one language type takes.
    ///
    /// An enum arrives as its backing integer and a type parameter as a reference: by the time this
    /// runs, a generic has been made concrete, and anything still standing for a parameter is one the
    /// generator was told to treat as an object.
    pub fn of(r#type: Option<&ASLType>) -> BytecodeType {
        let Some(r#type) = r#type else {
            return BytecodeType::Void;
        };

        match r#type.kind() {
            TypeKind::Void | TypeKind::Error => return BytecodeType::Void,
            TypeKind::Bool => return BytecodeType::of_kind(BytecodeTypeKind::I1),
            TypeKind::Byte => return BytecodeType::of_kind(BytecodeTypeKind::I8),
            TypeKind::Int | TypeKind::Char => return BytecodeType::of_kind(BytecodeTypeKind::I32),
            TypeKind::Long => return BytecodeType::of_kind(BytecodeTypeKind::I64),
            TypeKind::Float => return BytecodeType::of_kind(BytecodeTypeKind::F32),
            TypeKind::Double => return BytecodeType::of_kind(BytecodeTypeKind::F64),
            _ => {}
        }

        if let Some(aggregate) = r#type.as_aggregate() {
            let definition = aggregate.definition();
            return match definition.aggregate_kind() {
                AggregateKind::Enum => BytecodeType::of(definition.backing_type().as_ref()),
                AggregateKind::Struct => BytecodeType::new(BytecodeTypeKind::Struct, Some(definition)),
                _ => BytecodeType::new(BytecodeTypeKind::Ptr, Some(definition)),
            };
        }

        BytecodeType::Pointer
    }
}

impl fmt::Display for BytecodeType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.kind {
            BytecodeTypeKind::Void => f.write_str("void"),
            BytecodeTypeKind::I1 => f.write_str("i1"),
            BytecodeTypeKind::I8 => f.write_str("i8"),
            BytecodeTypeKind::I32 => f.write_str("i32"),
            BytecodeTypeKind::I64 => f.write_str("i64"),
            BytecodeTypeKind::F32 => f.write_str("f32"),
            BytecodeTypeKind::F64 => f.write_str("f64"),
            BytecodeTypeKind::Struct => {
                write!(f, "struct {}", self.aggregate.as_ref().map(|a| a.name().to_string()).unwrap_or_default())
            }
            _ => match &self.aggregate {
                None => f.write_str("ptr"),
                Some(aggregate) => write!(f, "ptr {}", aggregate.name()),
            },
        }
    }
}
