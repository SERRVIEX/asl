//! How the C# class hierarchy is held here (one rule for every syntax file):
//!
//! * Every concrete node class is a struct of the same name with `pub` fields, the inherited ones
//!   first (`span` from `Node`, then `MemberDeclaration`'s), then its own in the C#'s order. A C#
//!   `{ get; set; }` property is a field; its initializer is the struct's `Default`, and `new()`
//!   makes that (the C#'s parameterless constructor and object initializer).
//! * A node is held by `Rc`: syntax is shared (a symbol keeps its declaration, the binder builds
//!   new syntax around parts of the old), and it is immutable once shared. Build it as a plain
//!   struct, set what you will, then wrap it (`Expression::from(node)` or `Rc::new(node)`).
//! * Each abstract class is an enum with one variant per concrete class, named as the class and
//!   holding `Rc<Class>`: [`TypeSyntax`] here, `Expression`, `Statement`, `MemberDeclaration`; and
//!   [`Node`] for any node at all. They are cheap to clone (a reference count), give the base
//!   class's properties as methods (`span()`), and match as the C#'s `switch` on type does:
//!   `Expression::BinaryExpression(b) => ...`. `ptr_eq`/`id` are the C#'s reference identity.
//! * `set_span` on an enum (the parser's `Finish`) works while the node is not yet shared, and
//!   panics after. `MemberDeclaration::modifiers` is a `Cell`, because the compilation rewrites a
//!   loose function's modifiers after it has been parsed and shared.
//! * A C# reference that is `null!` (always set by the parser) is an `Option` like any nullable
//!   one: a node is made empty and filled in, as the C# does.
//! * A field called `Type` is `r#type`.

use std::ops::{BitAnd, BitAndAssign, BitOr, BitOrAssign, Not};
use std::rc::Rc;

use crate::lexing::token_kind::TokenKind;
use crate::source::Span;
use crate::syntax::declarations::{
    AttributeArgumentSyntax, AttributeSyntax, CompilationUnitSyntax, EnumMemberSyntax, ImportSyntax, MemberDeclaration, ParameterSyntax,
    TypeParameterSyntax,
};
use crate::syntax::expressions::{ArgumentSyntax, Expression, ObjectMemberSyntax, SwitchArm};
use crate::syntax::statements::{CatchClause, Statement, SwitchSection};

/// Defines one of the enums an abstract syntax class becomes (see the top of `node.rs`).
#[macro_export]
#[doc(hidden)]
macro_rules! asl_syntax_enum {
    (
        $(#[$meta:meta])*
        $vis:vis enum $name:ident {
            $( $(#[$vmeta:meta])* $variant:ident ),* $(,)?
        }
    ) => {
        $(#[$meta])*
        #[derive(Clone, Debug)]
        $vis enum $name {
            $( $(#[$vmeta])* $variant(::std::rc::Rc<$variant>), )*
        }

        impl $name {
            /// Where this node's text sits in the file.
            pub fn span(&self) -> $crate::source::Span {
                match self {
                    $( $name::$variant(node) => node.span, )*
                }
            }

            /// Sets where this node's text sits (the parser's `Finish`), while it is not yet shared.
            pub fn set_span(&mut self, span: $crate::source::Span) {
                match self {
                    $( $name::$variant(node) => {
                        ::std::rc::Rc::get_mut(node).expect("a node's span is set before the node is shared").span = span
                    } )*
                }
            }

            /// The name of the node's class, as the C#'s `GetType().Name`.
            pub fn type_name(&self) -> &'static str {
                match self {
                    $( $name::$variant(_) => stringify!($variant), )*
                }
            }

            /// Which node this is, as an address: equal for two handles on the same node.
            pub fn id(&self) -> usize {
                match self {
                    $( $name::$variant(node) => ::std::rc::Rc::as_ptr(node) as *const () as usize, )*
                }
            }

            /// Whether two handles are on the same node (the C#'s `ReferenceEquals`).
            pub fn ptr_eq(&self, other: &$name) -> bool {
                self.id() == other.id()
            }
        }

        impl $crate::syntax::node::HasSpan for $name {
            fn span(&self) -> $crate::source::Span {
                $name::span(self)
            }

            fn set_span(&mut self, span: $crate::source::Span) {
                $name::set_span(self, span)
            }
        }

        $(
            impl From<$variant> for $name {
                fn from(node: $variant) -> $name {
                    $name::$variant(::std::rc::Rc::new(node))
                }
            }

            impl From<::std::rc::Rc<$variant>> for $name {
                fn from(node: ::std::rc::Rc<$variant>) -> $name {
                    $name::$variant(node)
                }
            }
        )*
    };
}

/// Gives concrete node structs their `span` as [`HasSpan`], and `new()` as the C#'s parameterless
/// constructor.
#[macro_export]
#[doc(hidden)]
macro_rules! asl_node {
    ($($name:ident),* $(,)?) => {
        $(
            impl $name {
                /// Makes one as the C#'s `new()` does: every property at its initial value.
                pub fn new() -> $name {
                    <$name as ::std::default::Default>::default()
                }
            }

            impl $crate::syntax::node::HasSpan for $name {
                fn span(&self) -> $crate::source::Span {
                    self.span
                }

                fn set_span(&mut self, span: $crate::source::Span) {
                    self.span = span;
                }
            }
        )*
    };
}

/// `Node.Span`, for code that works on any node (the parser's `Finish<T>(T node) where T : Node`).
pub trait HasSpan {
    /// Where this node's text sits in the file.
    fn span(&self) -> Span;

    /// Sets where this node's text sits.
    fn set_span(&mut self, span: Span);
}

crate::asl_named_enum! {
    /// How a parameter is passed.
    pub enum ParameterMode: u8 {
        /// Passed by value.
        Value,

        /// Passed by reference.
        Ref,

        /// Passed by reference and assigned by the callee.
        Out,

        /// Passed by reference and only read (C#'s `in`): no copy of a struct, and no write to it.
        In,
    }
}

crate::asl_named_enum! {
    /// Where an argument sits in a call.
    pub enum ArgumentPlacement: u8 {
        /// An ordinary argument, matched by position.
        Positional,

        /// Part of a labelled group.
        Group,

        /// An element attribute, matched by name.
        Attribute,
    }
}

/// The modifiers on a declaration, as a set.
///
/// One value rather than a boolean each, because they are asked about as a group — "is any access
/// modifier present", "is this both abstract and final" — far more often than one at a time.
///
/// A C# `[Flags] enum : ushort`: a set of bits, its members constants (`Modifier::Public`), combined
/// with `|`, `&` and `!` (C#'s `~`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default, Debug)]
pub struct Modifier(pub u16);

#[allow(non_upper_case_globals)]
impl Modifier {
    /// None.
    pub const None: Modifier = Modifier(0);

    /// Visible everywhere.
    pub const Public: Modifier = Modifier(1 << 0);

    /// Visible only inside the declaring type.
    pub const Private: Modifier = Modifier(1 << 1);

    /// Visible to the declaring type and to what extends it.
    pub const Protected: Modifier = Modifier(1 << 2);

    /// Visible inside the module.
    pub const Internal: Modifier = Modifier(1 << 3);

    /// Belongs to the type rather than to an instance.
    pub const Static: Modifier = Modifier(1 << 4);

    /// Has no body and must be overridden.
    pub const Abstract: Modifier = Modifier(1 << 5);

    /// May be overridden.
    pub const Virtual: Modifier = Modifier(1 << 6);

    /// Replaces an inherited member.
    pub const Override: Modifier = Modifier(1 << 7);

    /// Cannot be overridden, extended, or assigned again after it is settled.
    pub const Final: Modifier = Modifier(1 << 8);

    /// A folded constant, so its value must be a literal.
    pub const Const: Modifier = Modifier(1 << 9);

    /// Implemented outside the language.
    pub const Extern: Modifier = Modifier(1 << 11);

    /// May suspend and resume.
    pub const Async: Modifier = Modifier(1 << 12);

    /// Every named member, in declaration order, with its name.
    pub const NAMED: &'static [(Modifier, &'static str)] = &[
        (Modifier::Public, "Public"),
        (Modifier::Private, "Private"),
        (Modifier::Protected, "Protected"),
        (Modifier::Internal, "Internal"),
        (Modifier::Static, "Static"),
        (Modifier::Abstract, "Abstract"),
        (Modifier::Virtual, "Virtual"),
        (Modifier::Override, "Override"),
        (Modifier::Final, "Final"),
        (Modifier::Const, "Const"),
        (Modifier::Extern, "Extern"),
        (Modifier::Async, "Async"),
    ];

    /// Whether every bit of `flag` is set (C#'s `HasFlag`).
    pub const fn has_flag(self, flag: Modifier) -> bool {
        self.0 & flag.0 == flag.0
    }

    /// Whether no bit is set.
    pub const fn is_none(self) -> bool {
        self.0 == 0
    }

    /// The set as the C#'s `ToString` writes a flags enum: `"Public, Static"`, `"None"`, or the
    /// number when a bit has no name.
    pub fn name(self) -> String {
        if self.0 == 0 {
            return "None".to_string();
        }

        let mut rest = self.0;
        let mut names = Vec::new();
        for &(flag, name) in Modifier::NAMED {
            if rest & flag.0 != 0 {
                names.push(name);
                rest &= !flag.0;
            }
        }

        if rest != 0 {
            return self.0.to_string();
        }

        names.join(", ")
    }
}

impl std::fmt::Display for Modifier {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.name())
    }
}

impl BitOr for Modifier {
    type Output = Modifier;

    fn bitor(self, other: Modifier) -> Modifier {
        Modifier(self.0 | other.0)
    }
}

impl BitAnd for Modifier {
    type Output = Modifier;

    fn bitand(self, other: Modifier) -> Modifier {
        Modifier(self.0 & other.0)
    }
}

impl Not for Modifier {
    type Output = Modifier;

    fn not(self) -> Modifier {
        Modifier(!self.0)
    }
}

impl BitOrAssign for Modifier {
    fn bitor_assign(&mut self, other: Modifier) {
        self.0 |= other.0;
    }
}

impl BitAndAssign for Modifier {
    fn bitand_assign(&mut self, other: Modifier) {
        self.0 &= other.0;
    }
}

/// The modifiers that decide visibility.
pub struct Modifiers;

#[allow(non_upper_case_globals)]
impl Modifiers {
    /// Every access modifier, so "was one given" is one test.
    pub const Access: Modifier = Modifier(Modifier::Public.0 | Modifier::Private.0 | Modifier::Protected.0 | Modifier::Internal.0);
}

/// Anything that came from a range of source.
///
/// A class hierarchy with pattern matching rather than a tag plus a cast. The C++ carries a
/// `NodeKind` because it has to switch on something; here the type is the tag, and the compiler
/// checks that every case is handled.
///
/// Every node: one of the four kinds, or one of the nodes that belongs to no kind (an argument, a
/// switch arm, a parameter...).
#[derive(Clone, Debug)]
pub enum Node {
    /// A type as it was written.
    TypeSyntax(TypeSyntax),

    /// Anything that produces a value.
    Expression(Expression),

    /// Anything that is executed for its effect.
    Statement(Statement),

    /// Anything declared inside a module or a type.
    MemberDeclaration(MemberDeclaration),

    /// One argument in a call, or one attribute on an element.
    ArgumentSyntax(Rc<ArgumentSyntax>),

    /// One arm of a switch expression.
    SwitchArm(Rc<SwitchArm>),

    /// One key and value in a JSON object.
    ObjectMemberSyntax(Rc<ObjectMemberSyntax>),

    /// One arm of a switch statement.
    SwitchSection(Rc<SwitchSection>),

    /// One handler on a try.
    CatchClause(Rc<CatchClause>),

    /// One argument to an attribute.
    AttributeArgumentSyntax(Rc<AttributeArgumentSyntax>),

    /// An attribute on a declaration.
    AttributeSyntax(Rc<AttributeSyntax>),

    /// One parameter.
    ParameterSyntax(Rc<ParameterSyntax>),

    /// One type parameter.
    TypeParameterSyntax(Rc<TypeParameterSyntax>),

    /// One name in an enumeration.
    EnumMemberSyntax(Rc<EnumMemberSyntax>),

    /// Bringing another module's names into scope.
    ImportSyntax(Rc<ImportSyntax>),

    /// One source file, parsed.
    CompilationUnitSyntax(Rc<CompilationUnitSyntax>),
}

impl Node {
    /// Where this node's text sits in the file.
    pub fn span(&self) -> Span {
        match self {
            Node::TypeSyntax(node) => node.span(),
            Node::Expression(node) => node.span(),
            Node::Statement(node) => node.span(),
            Node::MemberDeclaration(node) => node.span(),
            Node::ArgumentSyntax(node) => node.span,
            Node::SwitchArm(node) => node.span,
            Node::ObjectMemberSyntax(node) => node.span,
            Node::SwitchSection(node) => node.span,
            Node::CatchClause(node) => node.span,
            Node::AttributeArgumentSyntax(node) => node.span,
            Node::AttributeSyntax(node) => node.span,
            Node::ParameterSyntax(node) => node.span,
            Node::TypeParameterSyntax(node) => node.span,
            Node::EnumMemberSyntax(node) => node.span,
            Node::ImportSyntax(node) => node.span,
            Node::CompilationUnitSyntax(node) => node.span,
        }
    }

    /// Which node this is, as an address: equal for two handles on the same node.
    pub fn id(&self) -> usize {
        fn address<T>(node: &Rc<T>) -> usize {
            Rc::as_ptr(node) as *const () as usize
        }

        match self {
            Node::TypeSyntax(node) => node.id(),
            Node::Expression(node) => node.id(),
            Node::Statement(node) => node.id(),
            Node::MemberDeclaration(node) => node.id(),
            Node::ArgumentSyntax(node) => address(node),
            Node::SwitchArm(node) => address(node),
            Node::ObjectMemberSyntax(node) => address(node),
            Node::SwitchSection(node) => address(node),
            Node::CatchClause(node) => address(node),
            Node::AttributeArgumentSyntax(node) => address(node),
            Node::AttributeSyntax(node) => address(node),
            Node::ParameterSyntax(node) => address(node),
            Node::TypeParameterSyntax(node) => address(node),
            Node::EnumMemberSyntax(node) => address(node),
            Node::ImportSyntax(node) => address(node),
            Node::CompilationUnitSyntax(node) => address(node),
        }
    }

    /// Whether two handles are on the same node (the C#'s `ReferenceEquals`).
    pub fn ptr_eq(&self, other: &Node) -> bool {
        self.id() == other.id()
    }
}

impl From<TypeSyntax> for Node {
    fn from(node: TypeSyntax) -> Node {
        Node::TypeSyntax(node)
    }
}

impl From<Expression> for Node {
    fn from(node: Expression) -> Node {
        Node::Expression(node)
    }
}

impl From<Statement> for Node {
    fn from(node: Statement) -> Node {
        Node::Statement(node)
    }
}

impl From<MemberDeclaration> for Node {
    fn from(node: MemberDeclaration) -> Node {
        Node::MemberDeclaration(node)
    }
}

crate::asl_syntax_enum! {
    /// A type as it was written.
    ///
    /// Syntax, not a resolved type. `Foo` here is a name and two angle brackets; what it refers to
    /// is the binder's answer, and keeping the two apart is what lets a name be reported as unresolved
    /// rather than silently becoming something else.
    pub enum TypeSyntax {
        /// A named type, possibly dotted and possibly generic.
        NamedTypeSyntax,

        /// One of the built-in types, named by its keyword.
        PredefinedTypeSyntax,

        /// A tuple type: each item's type, in order.
        TupleTypeSyntax,

        /// An array type: `int[]`.
        ArrayTypeSyntax,

        /// A literal as a type.
        LiteralTypeSyntax,

        /// An object type written where it is used.
        ObjectTypeSyntax,

        /// What a function says of a parameter when it returns true.
        PredicateTypeSyntax,

        /// `keyof Card`.
        KeyofTypeSyntax,

        /// One of several types.
        UnionTypeSyntax,

        /// All of several object types at once.
        IntersectionTypeSyntax,

        /// A type that may also be null.
        NullableTypeSyntax,
    }
}

/// One part of a dotted type name, with any type arguments attached to it.
#[derive(Clone, Debug, Default)]
pub struct NameSegment {
    /// The identifier.
    pub name: String,

    /// Where it sits.
    pub name_span: Span,

    /// Its type arguments, if any.
    pub type_arguments: Vec<TypeSyntax>,
}

impl NameSegment {
    /// Creates a segment.
    pub fn new(name: impl Into<String>, name_span: Span, type_arguments: Vec<TypeSyntax>) -> NameSegment {
        NameSegment { name: name.into(), name_span, type_arguments }
    }
}

/// A named type, possibly dotted and possibly generic.
#[derive(Clone, Debug, Default)]
pub struct NamedTypeSyntax {
    /// Where this node's text sits in the file.
    pub span: Span,

    /// The dotted parts, outermost first.
    pub segments: Vec<NameSegment>,
}

/// One of the built-in types, named by its keyword.
#[derive(Clone, Debug)]
pub struct PredefinedTypeSyntax {
    /// Where this node's text sits in the file.
    pub span: Span,

    /// Which keyword.
    pub keyword: TokenKind,
}

impl Default for PredefinedTypeSyntax {
    fn default() -> PredefinedTypeSyntax {
        PredefinedTypeSyntax { span: Span::default(), keyword: TokenKind::Void }
    }
}

/// An array of something.
#[derive(Clone, Debug, Default)]
pub struct TupleTypeSyntax {
    /// Where this node's text sits in the file.
    pub span: Span,

    /// Each item's type, in order.
    pub items: Vec<TypeSyntax>,
}

/// An array type: `int[]`.
#[derive(Clone, Debug)]
pub struct ArrayTypeSyntax {
    /// Where this node's text sits in the file.
    pub span: Span,

    /// What the array holds.
    pub element: Option<TypeSyntax>,

    /// How many dimensions; `T[,]` is two.
    pub rank: i32,
}

impl Default for ArrayTypeSyntax {
    fn default() -> ArrayTypeSyntax {
        ArrayTypeSyntax { span: Span::default(), element: None, rank: 1 }
    }
}

/// A literal as a type: `"row"`, `12`, `true`, `null`.
#[derive(Clone, Debug, Default)]
pub struct LiteralTypeSyntax {
    /// Where this node's text sits in the file.
    pub span: Span,

    /// The literal's token kind.
    pub literal: TokenKind,

    /// How it is written.
    pub text: String,
}

/// An object type written where it is used: `{ x: int, label?: string }`, `{}`.
#[derive(Clone, Debug, Default)]
pub struct ObjectTypeSyntax {
    /// Where this node's text sits in the file.
    pub span: Span,

    /// Its fields, as written: each one's name, whether it may be left out, its type.
    pub fields: Vec<(String, bool, TypeSyntax)>,
}

/// What a function says of a parameter when it returns true, written as its return type:
/// `function isCard(x: any): x is Card`. It returns a bool; where it returned true, the argument is a Card.
#[derive(Clone, Debug, Default)]
pub struct PredicateTypeSyntax {
    /// Where this node's text sits in the file.
    pub span: Span,

    /// The parameter it is about.
    pub parameter: String,

    /// Where the parameter is named.
    pub parameter_span: Span,

    /// What the parameter is where it returned true.
    pub r#type: Option<TypeSyntax>,
}

/// `keyof Card`: the names of a type's fields, as a union of texts (`"title" | "price"`).
#[derive(Clone, Debug, Default)]
pub struct KeyofTypeSyntax {
    /// Where this node's text sits in the file.
    pub span: Span,

    /// The type whose fields are named.
    pub r#type: Option<TypeSyntax>,
}

/// One of several types: `"row" | "column"`.
#[derive(Clone, Debug, Default)]
pub struct UnionTypeSyntax {
    /// Where this node's text sits in the file.
    pub span: Span,

    /// Its members, as written.
    pub members: Vec<TypeSyntax>,
}

/// All of several object types at once, their fields together: `ViewProps & { onPress?: Handler }`.
#[derive(Clone, Debug, Default)]
pub struct IntersectionTypeSyntax {
    /// Where this node's text sits in the file.
    pub span: Span,

    /// Its members, as written.
    pub members: Vec<TypeSyntax>,
}

/// A type that may also be null.
#[derive(Clone, Debug, Default)]
pub struct NullableTypeSyntax {
    /// Where this node's text sits in the file.
    pub span: Span,

    /// The type that may be null.
    pub element: Option<TypeSyntax>,
}

crate::asl_node!(
    NamedTypeSyntax,
    PredefinedTypeSyntax,
    TupleTypeSyntax,
    ArrayTypeSyntax,
    LiteralTypeSyntax,
    ObjectTypeSyntax,
    PredicateTypeSyntax,
    KeyofTypeSyntax,
    UnionTypeSyntax,
    IntersectionTypeSyntax,
    NullableTypeSyntax,
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modifiers_combine_as_a_set_and_print_as_the_csharp_does() {
        let both = Modifier::Public | Modifier::Static;
        assert!(both.has_flag(Modifier::Static));
        assert!(!(both & Modifiers::Access).is_none());
        assert_eq!(both & !Modifier::Public, Modifier::Static);
        assert_eq!(both.to_string(), "Public, Static");
        assert_eq!(Modifier::None.to_string(), "None");
        assert_eq!((Modifier::Abstract | Modifier::Final).to_string().to_lowercase().replace(',', ""), "abstract final");
    }

    #[test]
    fn a_type_is_shared_and_its_span_set_before() {
        let mut named = TypeSyntax::from(NamedTypeSyntax {
            span: Span::default(),
            segments: vec![NameSegment::new("List", Span::new(0, 4), vec![PredefinedTypeSyntax { span: Span::new(5, 8), keyword: TokenKind::Int }.into()])],
        });
        named.set_span(Span::new(0, 9));
        let shared = named.clone();
        assert!(shared.ptr_eq(&named));
        assert_eq!(shared.span(), Span::new(0, 9));
        assert_eq!(shared.type_name(), "NamedTypeSyntax");
        match &shared {
            TypeSyntax::NamedTypeSyntax(n) => assert_eq!(n.segments[0].name, "List"),
            _ => panic!("not a named type"),
        }

        assert_eq!(ArrayTypeSyntax::new().rank, 1);
        assert_eq!(PredefinedTypeSyntax::new().keyword, TokenKind::Void);
    }
}
