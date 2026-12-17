//! `ASLType` (C#'s abstract class) is a cheap handle, an `Rc` of the immutable [`ASLTypeData`];
//! equality and hash are by identity, which is what interning in [`TypeSystem`] is for. Each C#
//! subclass is a handle of its own (`AggregateType`, `ArrayType`...) holding an `ASLType` known to be
//! that kind: it derefs to `ASLType` (so `aggregate.is_value_type()` works), converts into one with
//! `.into()`, and comes out of one with `as_aggregate()`, `as_array()`... (C#'s `type as AggregateType`).
//! See the top of `symbol.rs` for the whole scheme.

use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt;
use std::hash::{Hash, Hasher};
use std::ops::Deref;
use std::rc::{Rc, Weak};

use crate::semantics::owned::Owned;
use crate::semantics::symbol::{AggregateKind, Symbol, TypeParameterSymbol, TypeSymbol, TypeSymbolData};

/// What kind of type something is.
///
/// The primitives are contiguous so that "is this a primitive" is a range test rather than a list.
/// `Error` exists so a failed lookup produces a type rather than a null: everything
/// downstream can carry on and report its own problems instead of guarding every access, and one
/// unresolved name yields one diagnostic rather than a cascade.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum TypeKind {
    /// Something that did not resolve. Absorbs further errors silently.
    Error,

    /// No value at all.
    Void,

    /// True or false.
    Bool,

    /// An unsigned eight-bit integer.
    Byte,

    /// A signed thirty-two-bit integer.
    Int,

    /// A signed sixty-four-bit integer.
    Long,

    /// A thirty-two-bit real.
    Float,

    /// A sixty-four-bit real.
    Double,

    /// A single code point.
    Char,

    /// Text.
    String,

    /// Anything, decided at run time.
    Any,

    /// The type of the null literal, which converts to any reference type.
    Null,

    /// A class, struct, interface, enum or delegate.
    Aggregate,

    /// A generic parameter, standing for whatever it is instantiated with.
    TypeParameter,

    /// An array.
    Array,

    /// A value type that may also be null.
    Nullable,
}

impl fmt::Display for TypeKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self, f)
    }
}

/// A literal type's value (C#'s `object`: a string, a long, a double or a bool).
#[derive(Clone, Debug, PartialEq)]
pub enum LiteralValue {
    /// Text.
    String(String),

    /// A whole number.
    Long(i64),

    /// A real.
    Double(f64),

    /// True or false.
    Bool(bool),
}

/// What a type is: one variant per C# subclass of `ASLType`, with that subclass's fields.
pub enum ASLTypeData {
    /// One of the built-in types ([`PrimitiveType`]).
    Primitive {
        /// Which one.
        kind: TypeKind,
        /// What to call it.
        name: String,
    },

    /// A class, struct, interface, enum or delegate, possibly with type arguments applied ([`AggregateType`]).
    Aggregate {
        /// The declaration this is an instance of.
        definition: TypeSymbol,
        /// The type arguments applied, or empty when there are none.
        type_arguments: Vec<ASLType>,
        /// The type made for these arguments ([`AggregateType::constructed`]).
        constructed: RefCell<Option<Weak<TypeSymbolData>>>,
    },

    /// A generic parameter, standing for whatever it is instantiated with ([`TypeParameterType`]).
    TypeParameter {
        /// The parameter this stands for.
        symbol: TypeParameterSymbol,
    },

    /// An array ([`ArrayType`]).
    Array {
        /// What the array holds.
        element: ASLType,
        /// For a tuple (`[int, string]`), each item's type; null for any other array.
        items: Option<Vec<ASLType>>,
        /// How many dimensions it has.
        rank: i32,
    },

    /// A value type that may also hold null ([`NullableType`]).
    Nullable {
        /// The type that may be absent.
        element: ASLType,
    },

    /// A literal as a type ([`LiteralType`]).
    Literal {
        /// The type its value is.
        base: ASLType,
        /// The value: a string, a long, a double or a bool.
        value: LiteralValue,
        /// How it is written.
        text: String,
    },

    /// One of several types ([`UnionType`]).
    Union {
        /// Its members.
        members: Vec<ASLType>,
        /// The kind it is held as.
        held: TypeKind,
    },

    /// An object of fields named when it runs ([`RecordType`]).
    Record {
        /// What it is keyed by.
        key: ASLType,
        /// What each field holds.
        value: ASLType,
    },
}

/// A type.
#[derive(Clone)]
pub struct ASLType(pub Rc<ASLTypeData>);

impl PartialEq for ASLType {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for ASLType {}

impl Hash for ASLType {
    fn hash<H: Hasher>(&self, state: &mut H) {
        (Rc::as_ptr(&self.0) as *const () as usize).hash(state)
    }
}

impl fmt::Debug for ASLType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ASLType({self})")
    }
}

impl ASLType {
    /// Makes a type from what it is (not interned: [`TypeSystem`] is what hands out shared ones).
    pub fn from_data(data: ASLTypeData) -> ASLType {
        ASLType(Rc::new(data))
    }

    /// What it is.
    pub fn data(&self) -> &ASLTypeData {
        &self.0
    }

    /// Whether two are the same type (C#'s `ReferenceEquals`).
    pub fn ptr_eq(a: &ASLType, b: &ASLType) -> bool {
        Rc::ptr_eq(&a.0, &b.0)
    }

    /// Which kind of type this is.
    pub fn kind(&self) -> TypeKind {
        match &*self.0 {
            ASLTypeData::Primitive { kind, .. } => *kind,
            ASLTypeData::Aggregate { .. } => TypeKind::Aggregate,
            ASLTypeData::TypeParameter { .. } => TypeKind::TypeParameter,
            ASLTypeData::Array { .. } => TypeKind::Array,
            ASLTypeData::Nullable { .. } => TypeKind::Nullable,
            ASLTypeData::Literal { base, .. } => base.kind(),
            ASLTypeData::Union { held, .. } => *held,
            ASLTypeData::Record { .. } => TypeKind::Any,
        }
    }

    /// True when this stands for something that did not resolve.
    pub fn is_error(&self) -> bool {
        self.kind() == TypeKind::Error
    }

    /// True when there is no value.
    pub fn is_void(&self) -> bool {
        self.kind() == TypeKind::Void
    }

    /// True when this is one of the built-in types.
    pub fn is_primitive(&self) -> bool {
        let kind = self.kind();
        kind >= TypeKind::Void && kind <= TypeKind::Any
    }

    /// True when this is the type of the null literal.
    pub fn is_null(&self) -> bool {
        self.kind() == TypeKind::Null
    }

    /// True when arithmetic applies.
    pub fn is_numeric(&self) -> bool {
        matches!(self.kind(), TypeKind::Byte | TypeKind::Int | TypeKind::Long | TypeKind::Float | TypeKind::Double)
    }

    /// True when the value is a whole number.
    ///
    /// `char` counts, because it is a code point and the language lets it be done arithmetic
    /// on. `bool` does not, which is what stops `true + 1`.
    pub fn is_integral(&self) -> bool {
        matches!(self.kind(), TypeKind::Byte | TypeKind::Int | TypeKind::Long | TypeKind::Char)
    }

    /// True when the value has a fractional part.
    pub fn is_floating_point(&self) -> bool {
        matches!(self.kind(), TypeKind::Float | TypeKind::Double)
    }

    /// True when the value is copied rather than referenced.
    ///
    /// The machine types and nothing else. `string` and `any` are references
    /// even though they sit in the primitive range, and a nullable is one too — it holds null, which
    /// is the definition. `void` and the error type are neither, and the callers that care ask
    /// about those first.
    pub fn is_value_type(&self) -> bool {
        match &*self.0 {
            ASLTypeData::Aggregate { definition, .. } => {
                matches!(definition.aggregate_kind(), AggregateKind::Struct | AggregateKind::Enum)
            }
            ASLTypeData::TypeParameter { .. } | ASLTypeData::Array { .. } => false,
            ASLTypeData::Nullable { .. } => true,
            _ => matches!(
                self.kind(),
                TypeKind::Bool
                    | TypeKind::Byte
                    | TypeKind::Int
                    | TypeKind::Long
                    | TypeKind::Float
                    | TypeKind::Double
                    | TypeKind::Char
            ),
        }
    }

    /// True when the value is a reference, and so may be null.
    pub fn is_reference_type(&self) -> bool {
        !self.is_value_type() && !self.is_void() && !self.is_error()
    }

    /// The declaration, when this is an aggregate (C#'s `(type as AggregateType)?.Definition`).
    pub fn definition(&self) -> Option<TypeSymbol> {
        match &*self.0 {
            ASLTypeData::Aggregate { definition, .. } => Some(definition.clone()),
            _ => None,
        }
    }

    /// This as a [`PrimitiveType`], when it is one.
    pub fn as_primitive(&self) -> Option<PrimitiveType> {
        matches!(&*self.0, ASLTypeData::Primitive { .. }).then(|| PrimitiveType(self.clone()))
    }

    /// This as an [`AggregateType`], when it is one.
    pub fn as_aggregate(&self) -> Option<AggregateType> {
        matches!(&*self.0, ASLTypeData::Aggregate { .. }).then(|| AggregateType(self.clone()))
    }

    /// This as a [`TypeParameterType`], when it is one.
    pub fn as_type_parameter(&self) -> Option<TypeParameterType> {
        matches!(&*self.0, ASLTypeData::TypeParameter { .. }).then(|| TypeParameterType(self.clone()))
    }

    /// This as an [`ArrayType`], when it is one.
    pub fn as_array(&self) -> Option<ArrayType> {
        matches!(&*self.0, ASLTypeData::Array { .. }).then(|| ArrayType(self.clone()))
    }

    /// This as a [`NullableType`], when it is one.
    pub fn as_nullable(&self) -> Option<NullableType> {
        matches!(&*self.0, ASLTypeData::Nullable { .. }).then(|| NullableType(self.clone()))
    }

    /// This as a [`LiteralType`], when it is one.
    pub fn as_literal(&self) -> Option<LiteralType> {
        matches!(&*self.0, ASLTypeData::Literal { .. }).then(|| LiteralType(self.clone()))
    }

    /// This as a [`UnionType`], when it is one.
    pub fn as_union(&self) -> Option<UnionType> {
        matches!(&*self.0, ASLTypeData::Union { .. }).then(|| UnionType(self.clone()))
    }

    /// This as a [`RecordType`], when it is one.
    pub fn as_record(&self) -> Option<RecordType> {
        matches!(&*self.0, ASLTypeData::Record { .. }).then(|| RecordType(self.clone()))
    }
}

impl fmt::Display for ASLType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &*self.0 {
            ASLTypeData::Primitive { name, .. } => f.write_str(name),
            ASLTypeData::Aggregate { definition, type_arguments, .. } => {
                if type_arguments.is_empty() {
                    f.write_str(definition.name())
                } else {
                    write!(f, "{}<{}>", definition.name(), join(type_arguments, ", "))
                }
            }
            ASLTypeData::TypeParameter { symbol } => f.write_str(symbol.name()),
            ASLTypeData::Array { element, items, rank } => {
                if let Some(items) = items {
                    return write!(f, "[{}]", join(items, ", "));
                }

                if element.as_union().is_some() {
                    write!(f, "({element})")?;
                } else {
                    write!(f, "{element}")?;
                }

                write!(f, "[{}]", ",".repeat((*rank - 1).max(0) as usize))
            }
            ASLTypeData::Nullable { element } => write!(f, "{element}?"),
            ASLTypeData::Literal { text, .. } => f.write_str(text),
            ASLTypeData::Union { members, .. } => f.write_str(&join(members, " | ")),
            ASLTypeData::Record { key, value } => write!(f, "Record<{key}, {value}>"),
        }
    }
}

// The types written one after another, as `string.Join` writes them
fn join(types: &[ASLType], separator: &str) -> String {
    types.iter().map(|t| t.to_string()).collect::<Vec<_>>().join(separator)
}

macro_rules! subclass {
    ($(#[$m:meta])* $name:ident) => {
        $(#[$m])*
        #[derive(Clone, PartialEq, Eq, Hash)]
        pub struct $name(ASLType);

        impl Deref for $name {
            type Target = ASLType;
            fn deref(&self) -> &ASLType {
                &self.0
            }
        }

        impl From<$name> for ASLType {
            fn from(t: $name) -> ASLType {
                t.0
            }
        }

        impl From<&$name> for ASLType {
            fn from(t: &$name) -> ASLType {
                t.0.clone()
            }
        }

        impl $name {
            /// This as the type it is.
            pub fn as_type(&self) -> &ASLType {
                &self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                fmt::Display::fmt(&self.0, f)
            }
        }

        impl fmt::Debug for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                fmt::Debug::fmt(&self.0, f)
            }
        }
    };
}

subclass! {
    /// One of the built-in types.
    PrimitiveType
}

impl PrimitiveType {
    /// Creates a primitive.
    ///
    /// * `kind` - Which one.
    /// * `name` - What to call it.
    pub fn new(kind: TypeKind, name: impl Into<String>) -> PrimitiveType {
        PrimitiveType(ASLType::from_data(ASLTypeData::Primitive { kind, name: name.into() }))
    }
}

subclass! {
    /// A class, struct, interface, enum or delegate, possibly with type arguments applied.
    AggregateType
}

impl AggregateType {
    /// The declaration this is an instance of.
    pub fn definition(&self) -> TypeSymbol {
        match &*self.0 .0 {
            ASLTypeData::Aggregate { definition, .. } => definition.clone(),
            _ => unreachable!(),
        }
    }

    /// The type arguments applied, or empty when there are none.
    pub fn type_arguments(&self) -> &[ASLType] {
        match &*self.0 .0 {
            ASLTypeData::Aggregate { type_arguments, .. } => type_arguments,
            _ => unreachable!(),
        }
    }

    /// The type made from the definition for these arguments, once it is: what an object of it is laid out as.
    pub(crate) fn constructed(&self) -> Option<TypeSymbol> {
        match &*self.0 .0 {
            ASLTypeData::Aggregate { constructed, .. } => constructed.borrow().as_ref().and_then(Weak::upgrade).map(TypeSymbol),
            _ => None,
        }
    }

    /// Says which type was made for these arguments.
    pub(crate) fn set_constructed(&self, made: &TypeSymbol) {
        if let ASLTypeData::Aggregate { constructed, .. } = &*self.0 .0 {
            *constructed.borrow_mut() = Some(Rc::downgrade(&made.0));
        }
    }

    /// True when type arguments were applied.
    pub fn is_generic_instance(&self) -> bool {
        !self.type_arguments().is_empty()
    }

    /// Creates an aggregate type.
    ///
    /// * `definition` - The symbol it was declared as.
    /// * `type_arguments` - What its type parameters were given, or empty.
    pub fn new(definition: TypeSymbol, type_arguments: Vec<ASLType>) -> AggregateType {
        AggregateType(ASLType::from_data(ASLTypeData::Aggregate { definition, type_arguments, constructed: Default::default() }))
    }
}

subclass! {
    /// A generic parameter, standing for whatever it is instantiated with.
    ///
    /// Assumed to be a reference type unless constrained to a struct. Anything else would have the
    /// generic code generated differently depending on a fact it does not know.
    TypeParameterType
}

impl TypeParameterType {
    /// The parameter this stands for.
    pub fn symbol(&self) -> TypeParameterSymbol {
        match &*self.0 .0 {
            ASLTypeData::TypeParameter { symbol } => symbol.clone(),
            _ => unreachable!(),
        }
    }

    /// Creates a type parameter's type.
    ///
    /// * `symbol` - The parameter.
    pub fn new(symbol: TypeParameterSymbol) -> TypeParameterType {
        TypeParameterType(ASLType::from_data(ASLTypeData::TypeParameter { symbol }))
    }
}

subclass! {
    /// An array.
    ArrayType
}

impl ArrayType {
    /// What the array holds.
    pub fn element(&self) -> ASLType {
        match &*self.0 .0 {
            ASLTypeData::Array { element, .. } => element.clone(),
            _ => unreachable!(),
        }
    }

    /// For a tuple (`[int, string]`), each item's type; null for any other array.
    pub fn items(&self) -> Option<&[ASLType]> {
        match &*self.0 .0 {
            ASLTypeData::Array { items, .. } => items.as_deref(),
            _ => unreachable!(),
        }
    }

    /// How many dimensions it has.
    pub fn rank(&self) -> i32 {
        match &*self.0 .0 {
            ASLTypeData::Array { rank, .. } => *rank,
            _ => unreachable!(),
        }
    }

    /// Creates an array type.
    ///
    /// * `element` - What it holds.
    /// * `rank` - How many dimensions.
    pub fn new(element: ASLType, rank: i32) -> ArrayType {
        ArrayType(ASLType::from_data(ASLTypeData::Array { element, items: None, rank }))
    }

    /// Creates a tuple type: an array of a known length whose every item has a type of its own.
    ///
    /// * `items` - Each item's type.
    /// * `element` - What it holds as an array: the items' union.
    pub fn new_tuple(items: Vec<ASLType>, element: ASLType) -> ArrayType {
        ArrayType(ASLType::from_data(ASLTypeData::Array { element, items: Some(items), rank: 1 }))
    }
}

subclass! {
    /// A value type that may also hold null.
    NullableType
}

impl NullableType {
    /// The type that may be absent.
    pub fn element(&self) -> ASLType {
        match &*self.0 .0 {
            ASLTypeData::Nullable { element } => element.clone(),
            _ => unreachable!(),
        }
    }

    /// Creates a nullable type.
    ///
    /// * `element` - The type that may be absent.
    pub fn new(element: ASLType) -> NullableType {
        NullableType(ASLType::from_data(ASLTypeData::Nullable { element }))
    }
}

subclass! {
    /// A literal as a type: `"row"`, `12`, `true` — its value's type that holds only that value.
    /// It is held as that type (a string, an int...): nothing changes at run time, only what may be given to it.
    LiteralType
}

impl LiteralType {
    /// The type its value is.
    pub fn base(&self) -> ASLType {
        match &*self.0 .0 {
            ASLTypeData::Literal { base, .. } => base.clone(),
            _ => unreachable!(),
        }
    }

    /// The value: a string, a long, a double or a bool.
    pub fn value(&self) -> &LiteralValue {
        match &*self.0 .0 {
            ASLTypeData::Literal { value, .. } => value,
            _ => unreachable!(),
        }
    }

    /// How it is written.
    pub fn text(&self) -> &str {
        match &*self.0 .0 {
            ASLTypeData::Literal { text, .. } => text,
            _ => unreachable!(),
        }
    }

    /// Creates a literal type.
    ///
    /// * `based` - The type its value is (string, int, double, bool).
    /// * `value` - The value: a string, a long, a double or a bool.
    /// * `text` - How it is written.
    pub fn new(based: ASLType, value: LiteralValue, text: impl Into<String>) -> LiteralType {
        LiteralType(ASLType::from_data(ASLTypeData::Literal { base: based, value, text: text.into() }))
    }
}

subclass! {
    /// One of several types, a union: `"row" | "column"`, `string | int`. Held as what all of them are
    /// (a string for a union of strings) or, when they differ, as `any`; what may be given to it is any of its members,
    /// and it is used as one of them once it is known to be (`is`, `==`).
    UnionType
}

impl UnionType {
    /// Its members.
    pub fn members(&self) -> &[ASLType] {
        match &*self.0 .0 {
            ASLTypeData::Union { members, .. } => members,
            _ => unreachable!(),
        }
    }

    /// Creates a union.
    ///
    /// * `members` - Its members, none a union, none twice.
    /// * `held` - The kind it is held as.
    pub fn new(members: Vec<ASLType>, held: TypeKind) -> UnionType {
        UnionType(ASLType::from_data(ASLTypeData::Union { members, held }))
    }
}

subclass! {
    /// An object of fields named when it runs, each of one type: `Record<string, int>`, `{ [key: string]: int }`,
    /// as TypeScript's. Held as an `any` (a loose object, JSON's); read by a key it gives the value type, written it takes
    /// one.
    RecordType
}

impl RecordType {
    /// What it is keyed by.
    pub fn key(&self) -> ASLType {
        match &*self.0 .0 {
            ASLTypeData::Record { key, .. } => key.clone(),
            _ => unreachable!(),
        }
    }

    /// What each field holds.
    pub fn value(&self) -> ASLType {
        match &*self.0 .0 {
            ASLTypeData::Record { value, .. } => value.clone(),
            _ => unreachable!(),
        }
    }

    /// Creates a record type.
    ///
    /// * `key` - What it is keyed by: string, or a union of texts.
    /// * `value` - What each field holds.
    pub fn new(key: ASLType, value: ASLType) -> RecordType {
        RecordType(ASLType::from_data(ASLTypeData::Record { key, value }))
    }
}

/// Creates types, and hands back the same instance for the same type.
///
/// Interning is what lets the rest of the compiler compare types by reference. Without it every
/// comparison would be a structural walk, and `List<int>` written in two files would be
/// two types that are equal but not the same — which is exactly the bug that makes an overload
/// resolve differently depending on where it was called from.
///
/// The primitives are made once at construction, so the common case is a field read.
///
/// A handle (cloning it shares the one type system): one type system is shared by a library and every
/// script compiled over it. Its tables sit in cells, so every method takes `&self`.
#[derive(Clone)]
pub struct TypeSystem(pub Rc<TypeSystemData>);

impl Deref for TypeSystem {
    type Target = TypeSystemData;
    fn deref(&self) -> &TypeSystemData {
        &self.0
    }
}

impl PartialEq for TypeSystem {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

/// The tables behind a [`TypeSystem`].
pub struct TypeSystemData {
    aggregates: RefCell<HashMap<TypeKey, AggregateType>>,
    literals: RefCell<HashMap<String, LiteralType>>,
    // By how they are written, then by the very types: two scripts' `Circle | Square` are written alike, of different types
    unions: RefCell<HashMap<String, Vec<UnionType>>>,

    parameters: RefCell<HashMap<TypeParameterSymbol, TypeParameterType>>,
    arrays: RefCell<HashMap<(ASLType, i32), ArrayType>>,
    tuples: RefCell<Vec<ArrayType>>,
    nullables: RefCell<HashMap<ASLType, NullableType>>,
    records: RefCell<HashMap<(ASLType, ASLType), RecordType>>,
    primitives: Vec<Option<ASLType>>,

    object: ASLType,
}

impl TypeSystem {
    /// Anything, `object`: held as `any` is, but nothing of it is used until it is known what it
    /// is (`if (value is Card card)`, `(Card)value`).
    pub fn object(&self) -> ASLType {
        self.object.clone()
    }

    /// The type of something that did not resolve.
    pub fn error(&self) -> ASLType {
        self.primitive_of(TypeKind::Error)
    }

    /// The absence of a value.
    pub fn void(&self) -> ASLType {
        self.primitive_of(TypeKind::Void)
    }

    /// True or false.
    pub fn bool(&self) -> ASLType {
        self.primitive_of(TypeKind::Bool)
    }

    /// An unsigned eight-bit integer.
    pub fn byte(&self) -> ASLType {
        self.primitive_of(TypeKind::Byte)
    }

    /// A signed thirty-two-bit integer.
    pub fn int(&self) -> ASLType {
        self.primitive_of(TypeKind::Int)
    }

    /// A signed sixty-four-bit integer.
    pub fn long(&self) -> ASLType {
        self.primitive_of(TypeKind::Long)
    }

    /// A thirty-two-bit real.
    pub fn float(&self) -> ASLType {
        self.primitive_of(TypeKind::Float)
    }

    /// A sixty-four-bit real.
    pub fn double(&self) -> ASLType {
        self.primitive_of(TypeKind::Double)
    }

    /// A single code point.
    pub fn char(&self) -> ASLType {
        self.primitive_of(TypeKind::Char)
    }

    /// Text.
    pub fn string(&self) -> ASLType {
        self.primitive_of(TypeKind::String)
    }

    /// Anything, decided at run time.
    pub fn any(&self) -> ASLType {
        self.primitive_of(TypeKind::Any)
    }

    /// The type of the null literal.
    pub fn null(&self) -> ASLType {
        self.primitive_of(TypeKind::Null)
    }

    /// Creates a type system with its primitives ready.
    #[allow(clippy::new_without_default)]
    pub fn new() -> TypeSystem {
        let mut primitives: Vec<Option<ASLType>> = vec![None; TypeKind::Nullable as usize + 1];
        for (kind, name) in [
            (TypeKind::Error, "<error>"),
            (TypeKind::Void, "void"),
            (TypeKind::Bool, "bool"),
            (TypeKind::Byte, "byte"),
            (TypeKind::Int, "int"),
            (TypeKind::Long, "long"),
            (TypeKind::Float, "float"),
            (TypeKind::Double, "double"),
            (TypeKind::Char, "char"),
            (TypeKind::String, "string"),
            (TypeKind::Any, "any"),
            (TypeKind::Null, "null"),
        ] {
            primitives[kind as usize] = Some(PrimitiveType::new(kind, name).into());
        }

        TypeSystem(Rc::new(TypeSystemData {
            aggregates: RefCell::new(HashMap::new()),
            literals: RefCell::new(HashMap::new()),
            unions: RefCell::new(HashMap::new()),
            parameters: RefCell::new(HashMap::new()),
            arrays: RefCell::new(HashMap::new()),
            tuples: RefCell::new(Vec::new()),
            nullables: RefCell::new(HashMap::new()),
            records: RefCell::new(HashMap::new()),
            primitives,
            object: PrimitiveType::new(TypeKind::Any, "object").into(),
        }))
    }

    /// Forgets every interned type made of a script's classes, once the script is gone.
    ///
    /// * `owned` - The script's classes.
    pub fn forget(&self, owned: &Owned) {
        self.aggregates.borrow_mut().retain(|_, t| !owned.mentions(Some(t.as_type())));
        self.parameters.borrow_mut().retain(|_, t| !owned.mentions(Some(t.as_type())));
        self.arrays.borrow_mut().retain(|_, t| !owned.mentions(Some(t.as_type())));
        self.tuples.borrow_mut().retain(|t| !owned.mentions(Some(t.as_type())));
        self.nullables.borrow_mut().retain(|_, t| !owned.mentions(Some(t.as_type())));
        for alike in self.unions.borrow_mut().values_mut() {
            alike.retain(|t| !owned.mentions(Some(t.as_type())));
        }

        self.records.borrow_mut().retain(|_, t| !owned.mentions(Some(t.as_type())));
    }

    /// The built-in type of a kind (string, int...).
    pub fn primitive_of(&self, kind: TypeKind) -> ASLType {
        self.primitives[kind as usize].clone().expect("a primitive kind")
    }

    /// The primitive for a kind.
    ///
    /// * `kind` - Which one.
    ///
    /// Returns the type, or `error` when the kind is not a primitive.
    pub fn primitive(&self, kind: TypeKind) -> ASLType {
        match self.primitives.get(kind as usize) {
            Some(Some(r#type)) => r#type.clone(),
            _ => self.error(),
        }
    }

    /// An aggregate, with type arguments applied.
    ///
    /// * `definition` - The declaration.
    /// * `type_arguments` - The arguments, or empty.
    ///
    /// Returns the interned type.
    ///
    /// Keyed on the argument **objects**, never on what they print as. Two type parameters are
    /// both spelled `T` whenever a generic method sits inside a generic type or one generic
    /// calls another, so a key built from names silently hands back the wrong instantiation — and
    /// since every later comparison is by reference, what comes out is
    /// `cannot convert 'T' to 'T'`.
    pub fn aggregate(&self, definition: &TypeSymbol, type_arguments: &[ASLType]) -> AggregateType {
        let key = TypeKey::new(definition.clone(), type_arguments.to_vec());
        if let Some(r#type) = self.aggregates.borrow().get(&key) {
            return r#type.clone();
        }

        let r#type = AggregateType::new(definition.clone(), type_arguments.to_vec());
        self.aggregates.borrow_mut().insert(key, r#type.clone());
        r#type
    }

    /// The type a declaration is, seen from inside itself.
    ///
    /// * `definition` - The declaration.
    ///
    /// Returns the aggregate with its own parameters as its arguments.
    ///
    /// `Counter<T>` and not the bare `Counter`. Inside a generic, its own name means
    /// itself with the parameters it is being compiled for — `Context.s_next` written inside
    /// `Context<T>` reaches that T's statics — and the same is true of `self`, whose
    /// members are typed in terms of those parameters.
    pub fn self_type(&self, definition: &TypeSymbol) -> AggregateType {
        // An instantiation IS a closed type; asking for it at its own parameters would hand back the
        // open one it was made from.
        if let Some(constructed) = definition.constructed_self() {
            return constructed;
        }

        let arguments: Vec<ASLType> =
            definition.type_parameters().iter().map(|p| self.parameter(p).into()).collect();
        self.aggregate(definition, &arguments)
    }

    /// The type standing for a generic parameter.
    ///
    /// * `symbol` - The parameter.
    ///
    /// Returns the interned type.
    pub fn parameter(&self, symbol: &TypeParameterSymbol) -> TypeParameterType {
        if let Some(r#type) = self.parameters.borrow().get(symbol) {
            return r#type.clone();
        }

        let r#type = TypeParameterType::new(symbol.clone());
        self.parameters.borrow_mut().insert(symbol.clone(), r#type.clone());
        r#type
    }

    /// A tuple type (`[int, string]`), interned: an array of the items' union, each item's type known.
    pub fn tuple(&self, items: &[ASLType]) -> ArrayType {
        if let Some(known) = self.tuples.borrow().iter().find(|t| t.items() == Some(items)) {
            return known.clone();
        }

        let element = if items.is_empty() { self.any() } else { self.union(items.iter().cloned()) };
        let made = ArrayType::new_tuple(items.to_vec(), element);
        self.tuples.borrow_mut().push(made.clone());
        made
    }

    /// An array type.
    ///
    /// * `element` - What it holds.
    /// * `rank` - How many dimensions.
    ///
    /// Returns the interned type.
    pub fn array(&self, element: &ASLType, rank: i32) -> ArrayType {
        let key = (element.clone(), rank);
        if let Some(r#type) = self.arrays.borrow().get(&key) {
            return r#type.clone();
        }

        let r#type = ArrayType::new(element.clone(), rank);
        self.arrays.borrow_mut().insert(key, r#type.clone());
        r#type
    }

    /// [`TypeSystem::array`] of one dimension (C#'s default `rank = 1`).
    pub fn array_of(&self, element: &ASLType) -> ArrayType {
        self.array(element, 1)
    }

    /// A literal type, interned: one object for each literal, so they compare by reference.
    pub fn literal(&self, based: &ASLType, value: LiteralValue, text: &str) -> ASLType {
        let key = format!("{}:{}", based.kind(), text);
        if let Some(r#type) = self.literals.borrow().get(&key) {
            return r#type.clone().into();
        }

        let r#type = LiteralType::new(based.clone(), value, text);
        self.literals.borrow_mut().insert(key, r#type.clone());
        r#type.into()
    }

    /// A union of types, interned: nested unions flattened and repeats dropped; one member is that member; with
    /// `null` and one other it is that one, nullable. Held as its members' kind when they share one, else as any.
    pub fn union(&self, types: impl IntoIterator<Item = ASLType>) -> ASLType {
        let mut members: Vec<ASLType> = Vec::new();
        for r#type in types {
            let flattened: Vec<ASLType> = match r#type.as_union() {
                Some(union) => union.members().to_vec(),
                None => vec![r#type],
            };

            for member in flattened {
                if member.is_error() {
                    return member;
                }

                if !members.contains(&member) {
                    members.push(member);
                }
            }
        }

        let null = self.null();
        let has_null = match members.iter().position(|m| *m == null) {
            Some(at) => {
                members.remove(at);
                true
            }
            None => false,
        };

        if members.is_empty() {
            return null;
        }

        if members.len() == 1 {
            return if has_null { self.nullable(&members[0]) } else { members[0].clone() };
        }

        // What they all are underneath (a literal is its base): held as that, or as any
        let first = members[0].kind();
        let mut held = if members.iter().all(|m| {
            m.kind() == first && matches!(m.data(), ASLTypeData::Literal { .. } | ASLTypeData::Primitive { .. })
        }) && first != TypeKind::Any
        {
            first
        } else {
            TypeKind::Any
        };

        if has_null && members.iter().any(|m| m.is_value_type()) {
            held = TypeKind::Any;
        }

        if has_null {
            members.push(null);
        }

        let key = join(&members, " | ");
        let mut unions = self.unions.borrow_mut();
        let alike = unions.entry(key).or_default();
        if let Some(known) = alike.iter().find(|u| u.members() == members.as_slice()) {
            return known.clone().into();
        }

        let made = UnionType::new(members, held);
        alike.push(made.clone());
        made.into()
    }

    /// A record type (`Record<string, int>`), interned.
    ///
    /// * `key` - What it is keyed by.
    /// * `value` - What each field holds.
    ///
    /// Returns the interned type.
    pub fn record(&self, key: &ASLType, value: &ASLType) -> RecordType {
        let pair = (key.clone(), value.clone());
        if let Some(r#type) = self.records.borrow().get(&pair) {
            return r#type.clone();
        }

        let r#type = RecordType::new(key.clone(), value.clone());
        self.records.borrow_mut().insert(pair, r#type.clone());
        r#type
    }

    /// A nullable type, or the element itself when it is already a reference.
    ///
    /// A reference type can already be null, so wrapping one would create a second way to spell the
    /// same thing and make two types that are equal but not the same.
    ///
    /// * `element` - The type that may be absent.
    ///
    /// Returns the interned type.
    pub fn nullable(&self, element: &ASLType) -> ASLType {
        if !element.is_value_type() || element.as_nullable().is_some() {
            return element.clone();
        }

        if let Some(r#type) = self.nullables.borrow().get(element) {
            return r#type.clone().into();
        }

        let r#type = NullableType::new(element.clone());
        self.nullables.borrow_mut().insert(element.clone(), r#type.clone());
        r#type.into()
    }

    /// Replaces type parameters with the arguments a generic instance was given.
    ///
    /// Substitution walks the type rather than the declaration, so a field of type
    /// `List<T>[]` in a `Box<int>` comes out as `List<int>[]`
    /// without the field's declaration knowing anything about instantiation.
    ///
    /// * `type` - The type to substitute in.
    /// * `arguments` - The arguments, positionally.
    ///
    /// Returns the substituted type.
    pub fn substitute(&self, r#type: &ASLType, arguments: &[ASLType]) -> ASLType {
        if arguments.is_empty() {
            return r#type.clone();
        }

        match r#type.data() {
            // A parameter belonging to a METHOD is not touched. It shares the ordinal space with the
            // type's, so substituting it here would replace a method's own `T` with whatever the
            // receiver was given for its first parameter — silently, and only for generic methods on
            // generic types. Those are settled by substitute_method, keyed by symbol.
            ASLTypeData::TypeParameter { symbol } if !matches!(symbol.container(), Some(Symbol::Method(_))) => {
                let index = symbol.ordinal();
                if index >= 0 && (index as usize) < arguments.len() {
                    arguments[index as usize].clone()
                } else {
                    r#type.clone()
                }
            }

            ASLTypeData::Array { element, rank, .. } => {
                let substituted = self.substitute(element, arguments);
                if substituted == *element {
                    r#type.clone()
                } else {
                    self.array(&substituted, *rank).into()
                }
            }

            ASLTypeData::Nullable { element } => {
                let substituted = self.substitute(element, arguments);
                if substituted == *element {
                    r#type.clone()
                } else {
                    self.nullable(&substituted)
                }
            }

            ASLTypeData::Record { key, value } => {
                let k = self.substitute(key, arguments);
                let v = self.substitute(value, arguments);
                if k == *key && v == *value {
                    r#type.clone()
                } else {
                    self.record(&k, &v).into()
                }
            }

            ASLTypeData::Aggregate { definition, type_arguments, .. } if !type_arguments.is_empty() => {
                let mut changed = false;
                let substituted: Vec<ASLType> = type_arguments
                    .iter()
                    .map(|a| {
                        let s = self.substitute(a, arguments);
                        changed |= s != *a;
                        s
                    })
                    .collect();

                if changed {
                    self.aggregate(definition, &substituted).into()
                } else {
                    r#type.clone()
                }
            }

            _ => r#type.clone(),
        }
    }

    /// Replaces a method's own type parameters with what one call inferred for them.
    ///
    /// * `type` - The type to substitute in.
    /// * `bindings` - What each parameter was inferred to be.
    ///
    /// Returns the substituted type.
    ///
    /// Keyed by symbol rather than by position, because a generic method on a generic type has two
    /// parameter lists in scope at once and only the symbol tells them apart. Without this every
    /// generic method is inapplicable to every call — `T` converts from nothing.
    pub fn substitute_method(&self, r#type: &ASLType, bindings: &HashMap<TypeParameterSymbol, ASLType>) -> ASLType {
        if bindings.is_empty() {
            return r#type.clone();
        }

        match r#type.data() {
            ASLTypeData::TypeParameter { symbol } => bindings.get(symbol).cloned().unwrap_or_else(|| r#type.clone()),

            ASLTypeData::Array { element, rank, .. } => {
                let substituted = self.substitute_method(element, bindings);
                if substituted == *element {
                    r#type.clone()
                } else {
                    self.array(&substituted, *rank).into()
                }
            }

            ASLTypeData::Nullable { element } => {
                let substituted = self.substitute_method(element, bindings);
                if substituted == *element {
                    r#type.clone()
                } else {
                    self.nullable(&substituted)
                }
            }

            ASLTypeData::Record { key, value } => {
                let k = self.substitute_method(key, bindings);
                let v = self.substitute_method(value, bindings);
                if k == *key && v == *value {
                    r#type.clone()
                } else {
                    self.record(&k, &v).into()
                }
            }

            ASLTypeData::Aggregate { definition, type_arguments, .. } if !type_arguments.is_empty() => {
                let mut changed = false;
                let substituted: Vec<ASLType> = type_arguments
                    .iter()
                    .map(|a| {
                        let s = self.substitute_method(a, bindings);
                        changed |= s != *a;
                        s
                    })
                    .collect();

                if changed {
                    self.aggregate(definition, &substituted).into()
                } else {
                    r#type.clone()
                }
            }

            _ => r#type.clone(),
        }
    }
}

/// One instantiation, as a dictionary key.
///
/// Its equality is the declaration plus the identity of each argument, which is the same equality
/// every consumer of a type uses (the handles' own equality is by identity).
#[derive(Clone, PartialEq, Eq, Hash)]
struct TypeKey {
    definition: TypeSymbol,
    arguments: Vec<ASLType>,
}

impl TypeKey {
    fn new(definition: TypeSymbol, arguments: Vec<ASLType>) -> TypeKey {
        TypeKey { definition, arguments }
    }
}
