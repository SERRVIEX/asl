//! # How symbols, types and the bound tree are held (read this first)
//!
//! The C# compiler is a graph of mutable objects compared by reference: a `TypeSymbol` holds its
//! members, each member points back at its container, an `AggregateType` names its `TypeSymbol`,
//! a bound node names symbols and types, and the binder sets properties long after an object was
//! made. The Rust keeps that shape rather than inventing a new one:
//!
//! * **Every C# class is a cheap handle**: `TypeSymbol`, `MethodSymbol`, `ASLType`, `BoundCall`,
//!   `IteratorInfo`... are `#[derive(Clone)]` newtypes over an `Rc<...Data>`. Cloning one is cloning
//!   the reference, as passing an object is in C#. `==` and `Hash` are **by identity**
//!   (`Rc::ptr_eq`), which is C#'s `ReferenceEquals` and default `Equals`, so a handle is a
//!   dictionary key exactly as the C# object is (`HashMap<MethodSymbol, BoundBlock>`).
//! * **The data behind a handle** is `<Name>Data` (`TypeSymbolData`, `BoundCallData`) and the handle
//!   derefs to it. Each C# property is a pair of methods, `name()` (a clone of the value: cheap, the
//!   values are handles, numbers or small lists) and `set_name(value)`, taking `&self`: every field
//!   sits in its own `RefCell`, so setting one property never conflicts with reading another, as in C#.
//!   A list the C# exposes as `List<T> { get; }` and adds to also has `name_mut()` (a `RefMut` of the
//!   `Vec`). The raw cells are `pub(crate)` fields of the data, for a read without a clone
//!   (`type_symbol.members.borrow()`).
//! * **A C# property that is `= null!`** (set right after construction, never read before) is stored
//!   as `Option` and its getter panics when it is still unset, as the C# would throw.
//! * **Base classes** are a `...Base` struct the data embeds as `base` and derefs to: `SymbolBase`
//!   (C#'s abstract `Symbol`'s properties), `BoundNodeBase`, `BoundExpressionBase`. So
//!   `method.name()`, `call.span()`, `call.r#type()` work on the concrete handle.
//! * **Abstract classes** are enums of the handles, variant named after the class: [`Symbol`]
//!   (`Symbol::Type(TypeSymbol)`, `Symbol::Method(MethodSymbol)`...), `BoundExpression`
//!   (`BoundExpression::Call(BoundCall)`: the class name without `Bound`; `BoundSelf` is `Self_`),
//!   `BoundStatement`, and `ASLType`'s subclasses are reached by `as_aggregate()`, `as_array()`...
//!   C#'s `x is TypeSymbol t` is `if let Symbol::Type(t) = &x` or `x.as_type()`.
//! * **Types are immutable and interned** (`TypeSystem`), so `ASLType` is an `Rc` of a plain enum,
//!   [`crate::semantics::r#type::ASLTypeData`], with no cells. A subclass handle (`AggregateType`,
//!   `ArrayType`...) is an `ASLType` known to be that kind; it derefs to `ASLType` and converts into
//!   one with `.into()`.
//! * **Syntax kept by a symbol** (`Body`, `Initializer`, `Declaration`...) is the syntax handle itself
//!   (`Rc<BlockStatement>`, `Expression`, `MemberDeclaration`): syntax nodes are shared by `Rc` (see `syntax/node.rs`).
//! * **Cycles** (a member's container is the type that lists it) are strong references: what the
//!   C# leaves to its collector is leaked here. A compilation lives as long as its program, and
//!   `Compilation::release` cuts the large part (the syntax) loose.
//! * C# `int` is `i32`, `long` `i64`, `string` `String` (or `&str` where only read).

use std::cell::{Ref, RefCell};
use std::collections::HashMap;
use std::fmt;
use std::rc::Rc;

use crate::lexing::token_kind::TokenKind;
use crate::semantics::bound_tree::{BoundExpression, BoundLiteral};
use crate::semantics::builtins::Intrinsic;
use crate::semantics::r#type::{ASLType, AggregateType};
use crate::source::{SourceFile, Span};
use crate::syntax::declarations::{AttributeSyntax, MemberDeclaration, TypeDeclaration};
use crate::syntax::expressions::Expression;
use crate::syntax::node::{Modifier, ParameterMode, TypeSyntax};
use crate::syntax::statements::BlockStatement;

/// One property with a value from the start: a cell, read by a clone.
pub struct Prop<T>(pub RefCell<T>);

impl<T: Clone> Prop<T> {
    /// A property starting at a value.
    pub fn new(value: T) -> Prop<T> {
        Prop(RefCell::new(value))
    }

    /// Its value.
    pub fn get(&self, _name: &'static str) -> T {
        self.0.borrow().clone()
    }

    /// Sets it.
    pub fn set(&self, value: T) {
        *self.0.borrow_mut() = value;
    }
}

impl<T> std::ops::Deref for Prop<T> {
    type Target = RefCell<T>;
    fn deref(&self) -> &RefCell<T> {
        &self.0
    }
}

/// One property C# declares `= null!`: set right after the object is made, and read before that only by
/// mistake, which panics as the C# would throw.
pub struct Req<T>(pub RefCell<Option<T>>);

impl<T: Clone> Req<T> {
    /// A property not yet set.
    #[allow(clippy::new_without_default)]
    pub fn new() -> Req<T> {
        Req(RefCell::new(None))
    }

    /// Its value.
    pub fn get(&self, name: &'static str) -> T {
        match &*self.0.borrow() {
            Some(value) => value.clone(),
            None => panic!("'{name}' was read before it was set"),
        }
    }

    /// Sets it.
    pub fn set(&self, value: T) {
        *self.0.borrow_mut() = Some(value);
    }

    /// Whether it has been set.
    pub fn is_set(&self) -> bool {
        self.0.borrow().is_some()
    }
}

impl<T> std::ops::Deref for Req<T> {
    type Target = RefCell<Option<T>>;
    fn deref(&self) -> &RefCell<Option<T>> {
        &self.0
    }
}

/// Storage for one property: a [`Prop`] when it has a default, a [`Req`] when it is C#'s `= null!`.
#[doc(hidden)]
#[macro_export]
macro_rules! __asl_storage {
    ($t:ty) => { $crate::semantics::symbol::Req<$t> };
    ($t:ty, $d:expr) => { $crate::semantics::symbol::Prop<$t> };
}

/// A property's first value.
#[doc(hidden)]
#[macro_export]
macro_rules! __asl_init {
    () => { $crate::semantics::symbol::Req::new() };
    ($d:expr) => { $crate::semantics::symbol::Prop::new($d) };
}

/// Declares the data of a C# class (one `RefCell` per property, getters and setters) and, with
/// `as Handle`, the `Rc` handle that stands for the object (identity equality and hash, `Deref`).
///
/// ```ignore
/// asl_object! {
///     /// Docs of the class.
///     pub struct FooData as Foo : SymbolBase [ hidden: Vec<i32> = Vec::new() ] {
///         /// A property with a default and a setter.
///         count / set_count: i32 = 0;
///         /// A list added to: also `items_mut()`.
///         items / set_items & items_mut: Vec<i32> = Vec::new();
///         /// C#'s `= null!`: read before set panics.
///         owner / set_owner: TypeSymbol;
///         /// Get-only.
///         ordinal: i32 = 0;
///     }
/// }
/// ```
///
/// The `[ ... ]` fields are the C# private fields: stored as written, no accessors. `blank(base)`
/// makes the data with every property at its default; the handwritten `new(...)` is the C# constructor.
#[macro_export]
macro_rules! asl_object {
    (
        $(#[$sm:meta])*
        pub struct $Data:ident as $Handle:ident $($rest:tt)*
    ) => {
        $crate::asl_object! {
            $(#[$sm])*
            pub struct $Data $($rest)*
        }

        $(#[$sm])*
        #[derive(Clone)]
        pub struct $Handle(pub ::std::rc::Rc<$Data>);

        impl $Handle {
            /// Makes the object from its data.
            pub fn from_data(data: $Data) -> Self {
                $Handle(::std::rc::Rc::new(data))
            }

            /// Whether two handles are the same object (C#'s `ReferenceEquals`).
            pub fn ptr_eq(a: &Self, b: &Self) -> bool {
                ::std::rc::Rc::ptr_eq(&a.0, &b.0)
            }
        }

        impl ::std::ops::Deref for $Handle {
            type Target = $Data;
            fn deref(&self) -> &$Data {
                &self.0
            }
        }

        impl ::std::cmp::PartialEq for $Handle {
            fn eq(&self, other: &Self) -> bool {
                ::std::rc::Rc::ptr_eq(&self.0, &other.0)
            }
        }

        impl ::std::cmp::Eq for $Handle {}

        impl ::std::hash::Hash for $Handle {
            fn hash<H: ::std::hash::Hasher>(&self, state: &mut H) {
                (::std::rc::Rc::as_ptr(&self.0) as *const () as usize).hash(state)
            }
        }

        impl ::std::fmt::Debug for $Handle {
            fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
                write!(f, concat!(stringify!($Handle), "@{:p}"), ::std::rc::Rc::as_ptr(&self.0))
            }
        }
    };
    (
        $(#[$sm:meta])*
        pub struct $Data:ident $(: $Base:ident)?
        $([ $( $(#[$pm:meta])* $pf:ident : $pt:ty = $pd:expr ),* $(,)? ])?
        {
            $( $(#[$m:meta])* $name:ident $(/ $set:ident)? $(& $muta:ident)? : $t:ty $(= $d:expr)? ; )*
        }
    ) => {
        $(#[$sm])*
        pub struct $Data {
            $( #[doc = "What the base class holds."] pub base: $Base, )?
            $($( $(#[$pm])* pub(crate) $pf: $pt, )*)?
            $( #[doc = concat!("The cell behind `", stringify!($name), "()`.")] pub(crate) $name: $crate::__asl_storage!($t $(, $d)?), )*
        }

        impl $Data {
            /// The data with every property at its default.
            #[allow(clippy::new_without_default)]
            pub fn blank($(base: $Base)?) -> Self {
                Self {
                    $( base: { let b: $Base = base; b }, )?
                    $($( $pf: $pd, )*)?
                    $( $name: $crate::__asl_init!($($d)?), )*
                }
            }

            $(
                $(#[$m])*
                pub fn $name(&self) -> $t {
                    self.$name.get(stringify!($name))
                }

                $(
                    #[doc = concat!("Sets `", stringify!($name), "`.")]
                    pub fn $set(&self, value: $t) {
                        self.$name.set(value)
                    }
                )?

                $(
                    #[doc = concat!("`", stringify!($name), "`, to add to or change in place.")]
                    pub fn $muta(&self) -> ::std::cell::RefMut<'_, $t> {
                        self.$name.borrow_mut()
                    }
                )?
            )*
        }

        $(
            impl ::std::ops::Deref for $Data {
                type Target = $Base;
                fn deref(&self) -> &$Base {
                    &self.base
                }
            }
        )?

    };
}

pub use crate::asl_object;

/// What a symbol declares.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum SymbolKind {
    /// A module.
    Module,

    /// A class, struct, interface, enum or delegate.
    Type,

    /// A generic parameter.
    TypeParameter,

    /// A field.
    Field,

    /// A method.
    Method,

    /// A constructor.
    Constructor,

    /// An operator overload.
    Operator,

    /// A user-defined conversion.
    Conversion,

    /// One name in an enumeration. (8 is no kind: ASLX stores the kinds by number, and it was a signal's, which the
    /// language no longer has.)
    EnumMember = 9,

    /// A parameter.
    Parameter,

    /// A local variable.
    Local,
}

impl fmt::Display for SymbolKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self, f)
    }
}

/// Which sort of aggregate a type symbol is.
///
/// Five sorts, one symbol class. They differ in semantics and share almost everything structural — a
/// name, a scope, type parameters, members, an access, a base and an interface list — so five
/// parallel classes would be five copies of the same lookup and the same generic machinery.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum AggregateKind {
    /// A reference type.
    Class,

    /// A value type.
    Struct,

    /// A contract.
    Interface,

    /// An enumeration.
    Enum,

    /// A named function type.
    Delegate,
}

impl fmt::Display for AggregateKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self, f)
    }
}

// Whether a set of modifiers has any of these
fn has(modifiers: Modifier, flags: Modifier) -> bool {
    (modifiers & flags) != Modifier::None
}

/// Anything with a name that something else can refer to (C#'s abstract `Symbol`'s own properties).
///
/// Embedded as `base` by every symbol's data, which derefs to it.
pub struct SymbolBase {
    /// The cell behind `kind()`.
    pub(crate) kind: SymbolKind,

    /// The cell behind `name()`.
    pub(crate) name: String,

    /// The cell behind `container()`.
    pub(crate) container: RefCell<Option<Symbol>>,

    /// The cell behind `span()`.
    pub(crate) span: RefCell<Span>,

    /// The cell behind `file()`.
    pub(crate) file: RefCell<Option<Rc<SourceFile>>>,

    /// The cell behind `modifiers()`.
    pub(crate) modifiers: RefCell<Modifier>,

    /// The cell behind `attributes()`.
    pub(crate) attributes: RefCell<Vec<Rc<AttributeSyntax>>>,
}

impl SymbolBase {
    /// What this declares.
    pub fn kind(&self) -> SymbolKind {
        self.kind
    }

    /// Its name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// What contains it.
    pub fn container(&self) -> Option<Symbol> {
        self.container.borrow().clone()
    }

    /// Sets `container`.
    pub fn set_container(&self, value: Option<Symbol>) {
        *self.container.borrow_mut() = value;
    }

    /// Where it was declared.
    pub fn span(&self) -> Span {
        *self.span.borrow()
    }

    /// Sets `span`.
    pub fn set_span(&self, value: Span) {
        *self.span.borrow_mut() = value;
    }

    /// The file it was declared in, so a note can point at it from another one.
    pub fn file(&self) -> Option<Rc<SourceFile>> {
        self.file.borrow().clone()
    }

    /// Sets `file`.
    pub fn set_file(&self, value: Option<Rc<SourceFile>>) {
        *self.file.borrow_mut() = value;
    }

    /// Its modifiers.
    pub fn modifiers(&self) -> Modifier {
        *self.modifiers.borrow()
    }

    /// Sets `modifiers`.
    pub fn set_modifiers(&self, value: Modifier) {
        *self.modifiers.borrow_mut() = value;
    }

    /// The attributes written above it, as syntax.
    ///
    /// Kept as written rather than folded into values, because most of them are read by a tool in
    /// another process: what an attribute means is the reader's question, and the compiler's job is
    /// only to carry it. The handful the compiler itself acts on — `Sequential`, `Obsolete`
    /// — ask by name.
    pub fn attributes(&self) -> Vec<Rc<AttributeSyntax>> {
        self.attributes.borrow().clone()
    }

    /// Sets `attributes`.
    pub fn set_attributes(&self, value: Vec<Rc<AttributeSyntax>>) {
        *self.attributes.borrow_mut() = value;
    }

    /// True when it belongs to the type rather than to an instance.
    pub fn is_static(&self) -> bool {
        has(self.modifiers(), Modifier::Static)
    }

    /// Its name qualified by everything containing it.
    ///
    /// What a diagnostic prints and what metadata records, so a name is unambiguous across modules.
    pub fn qualified_name(&self) -> String {
        match self.container() {
            None => self.name.clone(),
            Some(Symbol::Module(module)) if module.name().is_empty() => self.name.clone(),
            Some(container) => container.qualified_name() + "." + &self.name,
        }
    }

    /// Creates a symbol.
    ///
    /// * `kind` - What it declares.
    /// * `name` - Its name.
    pub fn new(kind: SymbolKind, name: impl Into<String>) -> SymbolBase {
        SymbolBase {
            kind,
            name: name.into(),
            container: RefCell::new(None),
            span: RefCell::new(Span::default()),
            file: RefCell::new(None),
            modifiers: RefCell::new(Modifier::None),
            attributes: RefCell::new(Vec::new()),
        }
    }

    /// Whether an attribute of this name was written.
    ///
    /// * `name` - The attribute's name, without the `@`.
    ///
    /// Returns whether it is there.
    pub fn has_attribute(&self, name: &str) -> bool {
        self.attributes.borrow().iter().any(|a| {
            matches!(&a.r#type, Some(TypeSyntax::NamedTypeSyntax(named))
                if named.segments.last().is_some_and(|last| last.name == name))
        })
    }
}

/// Anything with a name that something else can refer to.
///
/// C#'s abstract class: one variant per kind of symbol, each the handle of that symbol.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Symbol {
    /// A [`ModuleSymbol`].
    Module(ModuleSymbol),

    /// A [`TypeParameterSymbol`].
    TypeParameter(TypeParameterSymbol),

    /// A [`TypeSymbol`].
    Type(TypeSymbol),

    /// A [`FieldSymbol`].
    Field(FieldSymbol),

    /// An [`EnumMemberSymbol`].
    EnumMember(EnumMemberSymbol),

    /// A [`ParameterSymbol`].
    Parameter(ParameterSymbol),

    /// A [`LocalSymbol`].
    Local(LocalSymbol),

    /// A [`MethodSymbol`].
    Method(MethodSymbol),
}

macro_rules! symbol_variants {
    ($( $variant:ident($handle:ident) => $as:ident ),* $(,)?) => {
        impl Symbol {
            /// The properties every symbol has.
            pub fn base(&self) -> &SymbolBase {
                match self {
                    $( Symbol::$variant(symbol) => &symbol.base, )*
                }
            }

            $(
                #[doc = concat!("The [`", stringify!($handle), "`], when it is one.")]
                pub fn $as(&self) -> Option<&$handle> {
                    match self {
                        Symbol::$variant(symbol) => Some(symbol),
                        _ => None,
                    }
                }
            )*
        }

        $(
            impl From<$handle> for Symbol {
                fn from(symbol: $handle) -> Symbol {
                    Symbol::$variant(symbol)
                }
            }

            impl From<&$handle> for Symbol {
                fn from(symbol: &$handle) -> Symbol {
                    Symbol::$variant(symbol.clone())
                }
            }
        )*
    };
}

symbol_variants! {
    Module(ModuleSymbol) => as_module,
    TypeParameter(TypeParameterSymbol) => as_type_parameter,
    Type(TypeSymbol) => as_type,
    Field(FieldSymbol) => as_field,
    EnumMember(EnumMemberSymbol) => as_enum_member,
    Parameter(ParameterSymbol) => as_parameter,
    Local(LocalSymbol) => as_local,
    Method(MethodSymbol) => as_method,
}

impl std::ops::Deref for Symbol {
    type Target = SymbolBase;
    fn deref(&self) -> &SymbolBase {
        self.base()
    }
}

impl fmt::Display for Symbol {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.kind(), self.qualified_name())
    }
}

asl_object! {
    /// A module: a named scope holding types.
    pub struct ModuleSymbolData as ModuleSymbol : SymbolBase [
        // By name, each name's types in declaration order; the names in the order they were first declared
        types: RefCell<Vec<(String, Vec<TypeSymbol>)>> = RefCell::new(Vec::new()),
        types_index: RefCell<HashMap<String, usize>> = RefCell::new(HashMap::new()),
    ] {
    }
}

impl ModuleSymbol {
    /// Every type it declares, in declaration order within each name.
    pub fn types(&self) -> Vec<TypeSymbol> {
        self.types.borrow().iter().flat_map(|(_, t)| t.iter().cloned()).collect()
    }

    /// How many types it declares.
    pub fn type_count(&self) -> i32 {
        self.types.borrow().iter().map(|(_, t)| t.len() as i32).sum()
    }

    /// Creates a module.
    ///
    /// * `name` - Its dotted name.
    pub fn new(name: impl Into<String>) -> ModuleSymbol {
        ModuleSymbol::from_data(ModuleSymbolData::blank(SymbolBase::new(SymbolKind::Module, name)))
    }

    /// Declares a type in this module.
    ///
    /// * `type` - The type.
    ///
    /// Returns whether it was added; false when one of the same name and arity is already here.
    ///
    /// A name may be declared more than once, at different arities: `Task` and
    /// `Task<T>` are two types with one name, and the standard library depends on it —
    /// a task is a task whether or not its body brought something back. A table keyed by name alone
    /// makes the second one a duplicate.
    pub fn declare(&self, r#type: &TypeSymbol) -> bool {
        let at = self.types_index.borrow().get(r#type.name()).copied();
        let Some(at) = at else {
            let mut types = self.types.borrow_mut();
            self.types_index.borrow_mut().insert(r#type.name().to_string(), types.len());
            types.push((r#type.name().to_string(), vec![r#type.clone()]));
            return true;
        };

        let mut types = self.types.borrow_mut();
        let overloads = &mut types[at].1;
        if overloads.iter().any(|t| t.own_arity() == r#type.own_arity()) {
            return false;
        }

        overloads.push(r#type.clone());
        true
    }

    /// Finds a type by name, and optionally by how many arguments were written.
    ///
    /// * `name` - The simple name.
    /// * `arity` - How many type arguments; -1 to take whichever is declared.
    ///
    /// Returns the type, or null.
    ///
    /// An arity of -1 prefers the non-generic one, because that is what a bare name most often means
    /// and because an arity mismatch is reported where the arguments were written rather than here.
    pub fn find(&self, name: &str, arity: i32) -> Option<TypeSymbol> {
        let at = *self.types_index.borrow().get(name)?;
        let types = self.types.borrow();
        let overloads = &types[at].1;

        if arity >= 0 {
            // What the writer counted is only what the type declares for itself: a nested type's
            // first parameters come from its enclosing type and are never written.
            return overloads.iter().find(|t| t.own_arity() == arity).or(overloads.first()).cloned();
        }

        overloads.iter().find(|t| t.own_arity() == 0).or(overloads.first()).cloned()
    }

    /// [`ModuleSymbol::find`] at any arity (C#'s default `arity = -1`).
    pub fn find_any(&self, name: &str) -> Option<TypeSymbol> {
        self.find(name, -1)
    }
}

asl_object! {
    /// A generic parameter.
    pub struct TypeParameterSymbolData as TypeParameterSymbol : SymbolBase {
        /// Its position in its owner's list.
        ordinal: i32 = 0;

        /// What it must extend, if anything.
        base_constraint / set_base_constraint: Option<ASLType> = None;

        /// What it must implement.
        interface_constraints / set_interface_constraints: Vec<ASLType> = Vec::new();
    }
}

impl TypeParameterSymbol {
    /// Creates a type parameter.
    ///
    /// * `name` - Its name.
    /// * `ordinal` - Its position in the list, which is how substitution finds it.
    pub fn new(name: impl Into<String>, ordinal: i32) -> TypeParameterSymbol {
        let data = TypeParameterSymbolData::blank(SymbolBase::new(SymbolKind::TypeParameter, name));
        *data.ordinal.borrow_mut() = ordinal;
        TypeParameterSymbol::from_data(data)
    }
}

asl_object! {
    /// A class, struct, interface, enum or delegate.
    pub struct TypeSymbolData as TypeSymbol : SymbolBase {
        /// Which sort of aggregate it is.
        aggregate_kind: AggregateKind = AggregateKind::Class;

        /// Its generic parameters.
        ///
        /// A nested type's begin with its enclosing type's — see `inherited_type_parameters`.
        type_parameters / set_type_parameters: Vec<TypeParameterSymbol> = Vec::new();

        /// How many of `type_parameters` came from the enclosing type.
        ///
        /// `class Pair` inside `class Box<T>` is not one type — it is one per `T`,
        /// because its members can say `T`. So `Box<int>.Pair` and
        /// `Box<string>.Pair` are different types, and the only way to say that is for
        /// `Pair` to have a `T` of its own that the enclosing type supplies.
        ///
        /// Nobody ever writes them: inside `Box<T>`, `Pair` already means
        /// `Box<T>.Pair`, and from outside `Box<int>.Pair` says it once at the
        /// front. They are supplied where a name is resolved, which is why this count has to survive.
        inherited_type_parameters / set_inherited_type_parameters: i32 = 0;

        /// The generic this is one instantiation of, when it is one.
        ///
        /// `Map<int, string>` is a type of its own, not the generic seen through a lens. An
        /// object records the type it was made from, and one `Map` for every set of arguments means
        /// a field declared `TKey` is read as whatever the generic said rather than as what it
        /// holds — and means a type test cannot tell one instantiation from another, because there is
        /// only one.
        instantiated_from / set_instantiated_from: Option<TypeSymbol> = None;

        /// What its parameters were given, when it is an instantiation.
        type_arguments / set_type_arguments: Vec<ASLType> = Vec::new();

        /// The type it is, when that is not simply itself at its own parameters.
        ///
        /// Set only on an instantiation, where the answer is the closed aggregate it was made for.
        constructed_self / set_constructed_self: Option<AggregateType> = None;

        /// How many type parameters it declares for itself, as written.
        ///
        /// Read off the syntax, before any of them exist as symbols, because two things need it before
        /// then: telling `Task` from `Task<T>` when they are declared, and finding which
        /// of the two a name means. It is also what a use site counts, since the inherited ones are
        /// never written.
        own_arity / set_own_arity: i32 = 0;

        /// Whether the language declared it rather than a source file.
        ///
        /// It has no syntax, so every pass that walks a declaration must skip it — and a diagnostic
        /// pointing at it has nowhere to point.
        is_built_in / set_is_built_in: bool = false;

        /// What it extends, if anything.
        base_type / set_base_type: Option<ASLType> = None;

        /// What it implements.
        interfaces / set_interfaces: Vec<ASLType> = Vec::new();

        /// What an enum stores its values as.
        backing_type / set_backing_type: Option<ASLType> = None;

        /// Whether it is a `flags` enum: its members are bits, combined with `|`, `&`, `^` and `~`.
        is_flags / set_is_flags: bool = false;

        /// Its members, in declaration order.
        members & members_mut: Vec<Symbol> = Vec::new();

        /// The syntax it was declared by, kept so bodies can be bound after every name is known.
        declaration / set_declaration: Option<Rc<TypeDeclaration>> = None;

        /// Whether it is an object type: a shape declared (`type Card = { ... };`) or an object
        /// literal's own (`let a = { d: 23 };`).
        is_shape / set_is_shape: bool = false;

        /// The declaration in whatever form it took, including the ones that are not class bodies.
        ///
        /// A generic delegate has type parameters and no member list, so a field typed only for class
        /// declarations skips it — and its parameters are then never declared, which shows up much later
        /// as `T does not name a type`.
        syntax / set_syntax: Option<MemberDeclaration> = None;
    }
}

impl TypeSymbol {
    /// How many type arguments it takes in total.
    pub fn arity(&self) -> i32 {
        self.type_parameters.borrow().len() as i32
    }

    /// The symbol this extends, when it extends an aggregate.
    pub fn base_symbol(&self) -> Option<TypeSymbol> {
        self.base_type.borrow().as_ref().and_then(|t| t.definition())
    }

    /// Creates a type.
    ///
    /// * `name` - Its name.
    /// * `aggregate_kind` - Which sort it is.
    pub fn new(name: impl Into<String>, aggregate_kind: AggregateKind) -> TypeSymbol {
        let data = TypeSymbolData::blank(SymbolBase::new(SymbolKind::Type, name));
        *data.aggregate_kind.borrow_mut() = aggregate_kind;
        TypeSymbol::from_data(data)
    }

    /// Indexes a member that belongs to another type.
    ///
    /// * `member` - The member.
    ///
    /// An instantiation shares the generic's members: a field is the same field, and only what it
    /// MEANS differs — its meaning being the arguments this type records, which the layout reads.
    /// Shared rather than copied, because the bound body names those symbols and a clone would leave
    /// every reference in it pointing at something nothing runs.
    pub fn share_member(&self, member: Symbol) {
        self.members.borrow_mut().push(member);
    }

    /// The members of one name, including the ones inherited.
    ///
    /// Walks the base chain and stops at the first type that declares the name, rather than
    /// gathering every match. A derived member hides a base one of the same name, and returning both
    /// would make overload resolution consider a member the language says is not visible.
    ///
    /// * `name` - The name to look for.
    ///
    /// Returns the matching members, or empty.
    pub fn lookup(&self, name: &str) -> Vec<Symbol> {
        let mut at = Some(self.clone());
        while let Some(r#type) = at {
            let found: Vec<Symbol> = r#type.members.borrow().iter().filter(|m| m.name() == name).cloned().collect();
            if !found.is_empty() {
                return found;
            }

            at = r#type.base_symbol();
        }

        Vec::new()
    }

    /// Whether this type is, or descends from, another.
    ///
    /// * `other` - The type to test against.
    ///
    /// Returns whether it is assignable to it by inheritance.
    pub fn derives_from(&self, other: &TypeSymbol) -> bool {
        let mut at = Some(self.clone());
        while let Some(r#type) = at {
            if r#type == *other {
                return true;
            }

            if r#type
                .interfaces
                .borrow()
                .iter()
                .filter_map(|i| i.definition())
                .any(|i| i.derives_from(other))
            {
                return true;
            }

            at = r#type.base_symbol();
        }

        false
    }

    /// The members, borrowed rather than copied (a read of `members` that keeps no list of its own).
    pub fn members_ref(&self) -> Ref<'_, Vec<Symbol>> {
        self.members.borrow()
    }
}

asl_object! {
    /// A field.
    pub struct FieldSymbolData as FieldSymbol : SymbolBase {
        /// Its type.
        r#type / set_type: ASLType;

        /// Its initial value, if it was given one.
        initializer / set_initializer: Option<Expression> = None;

        /// A shape's field an object literal may leave out (`price?: int`): its default then.
        is_optional / set_is_optional: bool = false;

        /// Whether its type is its initializer's (none was written), worked out before the bodies are bound.
        is_inferred / set_is_inferred: bool = false;

        /// A script's own `let`: set where its line stands in the script, its initializer only its type.
        set_by_script / set_set_by_script: bool = false;

        /// An inferred field's initializer, bound once to find the type and kept for the initializer itself.
        inferred_initializer / set_inferred_initializer: Option<BoundExpression> = None;

        /// What a `const` comes to, worked out once and written into every place that reads it.
        ///
        /// Its storage still exists, so a library compiled against it and anything reflecting on it still
        /// find it — what changes is that no expression in this compilation loads it. A const in a loop
        /// is then an operand rather than a static slot resolved and read once per iteration.
        constant / set_constant: Option<BoundLiteral> = None;

        /// Where its storage sits in an instance, or among the statics.
        slot_index / set_slot_index: i32 = -1;
    }
}

impl FieldSymbol {
    /// Whether it was declared `const`.
    pub fn is_constant(&self) -> bool {
        has(self.modifiers(), Modifier::Const)
    }

    /// Creates a field.
    ///
    /// * `name` - Its name.
    /// * `type` - Its type.
    pub fn new(name: impl Into<String>, r#type: ASLType) -> FieldSymbol {
        let data = FieldSymbolData::blank(SymbolBase::new(SymbolKind::Field, name));
        data.set_type(r#type);
        FieldSymbol::from_data(data)
    }
}

asl_object! {
    /// One name in an enumeration.
    pub struct EnumMemberSymbolData as EnumMemberSymbol : SymbolBase {
        /// Its value.
        value / set_value: i64 = 0;
    }
}

impl EnumMemberSymbol {
    /// Creates an enum member.
    ///
    /// * `name` - Its name.
    /// * `value` - Its value.
    pub fn new(name: impl Into<String>, value: i64) -> EnumMemberSymbol {
        let data = EnumMemberSymbolData::blank(SymbolBase::new(SymbolKind::EnumMember, name));
        data.set_value(value);
        EnumMemberSymbol::from_data(data)
    }
}

asl_object! {
    /// A parameter.
    pub struct ParameterSymbolData as ParameterSymbol : SymbolBase {
        /// Its type.
        r#type / set_type: ASLType;

        /// Its position in the list.
        ordinal: i32 = 0;

        /// How it is passed.
        mode / set_mode: ParameterMode = ParameterMode::Value;

        /// Whether it takes the rest of the arguments.
        is_varargs / set_is_varargs: bool = false;

        /// Whether it must be given by name.
        is_named / set_is_named: bool = false;

        /// Which `{ }` group it belongs to, counted from one; zero is positional.
        group / set_group: u8 = 0;

        /// The labelled group it belongs to.
        group_label / set_group_label: String = String::new();

        /// Its value when the caller gives none.
        default_value / set_default_value: Option<Expression> = None;

        /// The name its body knows it by: a destructured field's own (`{ "aria-label": ariaLabel }`), or its name.
        local_name / set_local_name: String = String::new();

        /// The rest of destructured props (`{ style, ...rest }: ViewProps`): an object of the fields given that no other
        /// member of its group takes, the others not there (null).
        is_props_rest / set_is_props_rest: bool = false;

        /// The object type a destructured parameter's group is (`ViewProps` of `{ style }: ViewProps`): a field of
        /// it no member of the group takes may still be given, as TypeScript lets a function take only some of its props.
        group_props / set_group_props: Option<ASLType> = None;
    }
}

impl ParameterSymbol {
    /// The name in scope in its body.
    pub fn scope_name(&self) -> String {
        let local = self.local_name.borrow();
        if local.is_empty() {
            self.name().to_string()
        } else {
            local.clone()
        }
    }

    /// Creates a parameter.
    ///
    /// * `name` - Its name.
    /// * `type` - Its type.
    /// * `ordinal` - Its position.
    pub fn new(name: impl Into<String>, r#type: ASLType, ordinal: i32) -> ParameterSymbol {
        let data = ParameterSymbolData::blank(SymbolBase::new(SymbolKind::Parameter, name));
        data.set_type(r#type);
        *data.ordinal.borrow_mut() = ordinal;
        ParameterSymbol::from_data(data)
    }
}

asl_object! {
    /// A local variable.
    pub struct LocalSymbolData as LocalSymbol : SymbolBase {
        /// Its type.
        r#type / set_type: ASLType;

        /// Whether its value is folded into every use.
        is_const / set_is_const: bool = false;

        /// Whether it has been given a value.
        is_assigned / set_is_assigned: bool = false;

        /// How many times the body writes to it.
        ///
        /// Counted so a closure can refuse to capture something that is assigned afterwards: a capture is
        /// by value, so a later write would not be seen inside and an earlier one would change what was
        /// captured depending on where the closure sits.
        write_count / set_write_count: i32 = 0;

        /// Which slot holds it in the frame.
        slot_index / set_slot_index: i32 = -1;

        /// For a variable an anonymous function shares: the `Value` field of the
        /// `Captured<T>` it lives in (its `type`); every use reads or writes that.
        shared_value / set_shared_value: Option<FieldSymbol> = None;

        /// For a shared variable, the type it holds.
        shared_type / set_shared_type: Option<ASLType> = None;

        /// Whether it is a ref local (`ref p = ref items[i];`): another name for a variable, not one of its own.
        is_ref / set_is_ref: bool = false;

        /// Whether it is a `ref final` local: it reads through and is never written.
        is_ref_final / set_is_ref_final: bool = false;
    }
}

impl LocalSymbol {
    /// Creates a local.
    ///
    /// * `name` - Its name.
    /// * `type` - Its type.
    pub fn new(name: impl Into<String>, r#type: ASLType) -> LocalSymbol {
        let data = LocalSymbolData::blank(SymbolBase::new(SymbolKind::Local, name));
        data.set_type(r#type);
        LocalSymbol::from_data(data)
    }
}

/// What works out a method's return type when it was not written (C#'s `Func<ASLType>`).
pub type InferReturnFn = Rc<dyn Fn() -> ASLType>;

asl_object! {
    /// A method, constructor, operator or conversion.
    ///
    /// One class for all four, because all four overload and so all four are compared by signature
    /// rather than by name.
    pub struct MethodSymbolData as MethodSymbol : SymbolBase [
        return_type_value: RefCell<Option<ASLType>> = RefCell::new(None),
    ] {
        /// Whether this is the generated body of a file's top-level statements.
        is_script_body / set_is_script_body: bool = false;

        /// What it says of one of its parameters when it returns true (`x is Card`): which one, and what it
        /// is then; null for most.
        predicate / set_predicate: Option<(i32, ASLType)> = None;

        /// What works out the return type when it was not written; null once it has been.
        infer_return / set_infer_return: Option<InferReturnFn> = None;

        /// The operation the runtime performs for it, if it is not written in ASL.
        intrinsic / set_intrinsic: Intrinsic = Intrinsic::None;

        /// Whether it was made by monomorphisation rather than written.
        ///
        /// It is a member of its type so a library can carry it, and it must never be a candidate for
        /// anything the source names — which its name, carrying angle brackets, already guarantees.
        is_instantiation / set_is_instantiation: bool = false;

        /// The generic this was made from, so dispatch can go the other way.
        instantiated_from / set_instantiated_from: Option<MethodSymbol> = None;

        /// The method's own concrete type arguments at a generic call site.
        type_arguments / set_type_arguments: Vec<ASLType> = Vec::new();

        /// Which operator this overloads, for `SymbolKind::Operator`.
        operator / set_operator: TokenKind = TokenKind::EndOfFile;

        /// Whether it is the indexer, `self[i]`.
        is_indexer / set_is_indexer: bool = false;

        /// Whether it is the indexer's setter.
        is_indexer_set / set_is_indexer_set: bool = false;

        /// Whether it is the in-place form of an operator, such as `+=`.
        is_compound_operator / set_is_compound_operator: bool = false;

        /// Whether a conversion applies without being asked for.
        ///
        /// Only ever true for `SymbolKind::Conversion`. An explicit one exists but is found
        /// only by a cast, which is what keeps a lossy conversion out of the middle of an expression.
        is_implicit_conversion / set_is_implicit_conversion: bool = false;

        /// Its generic parameters.
        type_parameters / set_type_parameters: Vec<TypeParameterSymbol> = Vec::new();

        /// Its parameters.
        parameters / set_parameters: Vec<ParameterSymbol> = Vec::new();

        /// Whether it is a property's getter.
        is_property_get / set_is_property_get: bool = false;

        /// Whether it is a property's setter.
        is_property_set / set_is_property_set: bool = false;

        /// The syntax of its body, bound after every name is known.
        body / set_body: Option<Rc<BlockStatement>> = None;

        /// Where its code sits once generated.
        method_index / set_method_index: i32 = -1;
    }
}

impl MethodSymbol {
    /// The classes an extern may make and answer with no `new` anywhere (`TOML.parse`'s `TomlTable`): those its answer
    /// is, holds as an array's items or names in a union. None for a method with a body.
    pub fn made_by_extern(&self) -> Vec<TypeSymbol> {
        let mut made = Vec::new();
        if (self.modifiers() & Modifier::Extern) == Modifier::None {
            return made;
        }

        let mut pending = vec![self.return_type()];
        while let Some(r#type) = pending.pop() {
            if let Some(aggregate) = r#type.as_aggregate() {
                let definition = aggregate.definition();
                if definition.aggregate_kind() == AggregateKind::Class && !definition.is_shape() {
                    made.push(definition);
                }
            } else if let Some(array) = r#type.as_array() {
                pending.push(array.element());
            } else if let Some(nullable) = r#type.as_nullable() {
                pending.push(nullable.element());
            } else if let Some(union) = r#type.as_union() {
                pending.extend(union.members().iter().cloned());
            }
        }

        made
    }

    /// What it returns: for a function written without it, worked out from its returns the first
    /// time it is asked.
    pub fn return_type(&self) -> ASLType {
        // Taken out before it runs: asked again while working it out (it calls itself), it reads as
        // what it was before, the error type
        let infer = self.infer_return.borrow_mut().take();
        if let Some(infer) = infer {
            let inferred = infer();
            *self.return_type_value.borrow_mut() = Some(inferred);
        }

        match &*self.return_type_value.borrow() {
            Some(r#type) => r#type.clone(),
            None => panic!("'return_type' was read before it was set"),
        }
    }

    /// Sets `return_type`, and forgets any way of inferring it.
    pub fn set_return_type(&self, value: ASLType) {
        *self.infer_return.borrow_mut() = None;
        *self.return_type_value.borrow_mut() = Some(value);
    }

    /// The signature that decides whether two members are the same one.
    ///
    /// Name and parameter types, not the return type. Two methods differing only in what they return
    /// cannot both be called from the same expression, so the language does not let them coexist —
    /// and a signature that included the return type would let them.
    pub fn signature(&self) -> String {
        let parameters: Vec<String> = self.parameters.borrow().iter().map(|p| p.r#type().to_string()).collect();
        format!("{}({})", self.name(), parameters.join(", "))
    }

    /// Creates a method-like symbol.
    ///
    /// * `kind` - Which of the four it is.
    /// * `name` - Its name.
    pub fn new(kind: SymbolKind, name: impl Into<String>) -> MethodSymbol {
        MethodSymbol::from_data(MethodSymbolData::blank(SymbolBase::new(kind, name)))
    }

    /// The parameters, borrowed rather than copied.
    pub fn parameters_ref(&self) -> Ref<'_, Vec<ParameterSymbol>> {
        self.parameters.borrow()
    }
}
