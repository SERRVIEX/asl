//! The abstract `Expression` is the enum [`Expression`], one variant per class holding `Rc<Class>`;
//! the nodes that are no expression ([`ArgumentSyntax`], [`SwitchArm`], [`ObjectMemberSyntax`]) are
//! held as `Rc<..>` where they are used. See the top of `node.rs` for the whole scheme.

use std::rc::Rc;

use crate::lexing::token_kind::TokenKind;
use crate::source::Span;
use crate::syntax::declarations::ParameterSyntax;
use crate::syntax::node::{ArgumentPlacement, ParameterMode, TypeSyntax};
use crate::syntax::statements::BlockStatement;

crate::asl_syntax_enum! {
    /// Anything that produces a value.
    pub enum Expression {
        /// A literal.
        LiteralExpression,

        /// A bare name.
        NameExpression,

        /// The instance a method was called on.
        SelfExpression,

        /// The base type's version of a member.
        SuperExpression,

        /// An expression in parentheses.
        ParenthesizedExpression,

        /// Reaching a member of something.
        MemberAccessExpression,

        /// Indexing something.
        ElementAccessExpression,

        /// Calling something.
        InvocationExpression,

        /// Making an instance of a type.
        ObjectCreationExpression,

        /// `value switch { ... }`.
        SwitchExpression,

        /// Making an array, either sized or listed.
        ArrayCreationExpression,

        /// A parenthesised cast.
        CastExpression,

        /// An operator before its operand.
        UnaryExpression,

        /// An operator after its operand.
        PostfixExpression,

        /// An operator between two operands.
        BinaryExpression,

        /// A choice between two values.
        ConditionalExpression,

        /// Storing a value.
        AssignmentExpression,

        /// Waiting for something to finish.
        AwaitExpression,

        /// The runtime handle for a type.
        TypeofExpression,

        /// Asking whether a value is of a type.
        TypeTestExpression,

        /// Converting a value to a type, or null.
        TypeCastExpression,

        /// A function written where a value is expected.
        AnonymousMethodExpression,

        /// `target?.rest`.
        ConditionalAccessExpression,

        /// The target of a conditional access, inside its access.
        ConditionalReceiverExpression,

        /// A `case` label that is a pattern.
        PatternLabelExpression,

        /// One name of a destructuring declaration.
        DestructuredExpression,

        /// A JSON object written inline.
        ObjectLiteralExpression,

        /// A JSON array written inline.
        ArrayLiteralExpression,
    }
}

/// A literal, kept as its source text until the binder gives it a type.
///
/// The text rather than a parsed value, because what `1` means depends on where it lands: an
/// `int`, a `long`, a `float` in a context expecting one. Parsing it here would fix
/// the answer before anything knew the question.
#[derive(Clone, Debug)]
pub struct LiteralExpression {
    /// Where this node's text sits in the file.
    pub span: Span,

    /// Which kind of literal.
    pub literal: TokenKind,

    /// Its source text, quotes and suffix included.
    pub text: String,
}

impl Default for LiteralExpression {
    fn default() -> LiteralExpression {
        LiteralExpression { span: Span::default(), literal: TokenKind::IntLiteral, text: String::new() }
    }
}

/// A bare name, possibly with type arguments.
#[derive(Clone, Debug, Default)]
pub struct NameExpression {
    /// Where this node's text sits in the file.
    pub span: Span,

    /// The identifier.
    pub name: String,

    /// Its type arguments, if any.
    pub type_arguments: Vec<TypeSyntax>,
}

/// The instance a method was called on.
#[derive(Clone, Debug, Default)]
pub struct SelfExpression {
    /// Where this node's text sits in the file.
    pub span: Span,
}

/// The base type's version of a member.
#[derive(Clone, Debug, Default)]
pub struct SuperExpression {
    /// Where this node's text sits in the file.
    pub span: Span,
}

/// An expression in parentheses.
///
/// Kept rather than folded away. It carries no meaning for evaluation, but it does for anything that
/// reads the source back — a formatter, or a diagnostic quoting what was written.
#[derive(Clone, Debug, Default)]
pub struct ParenthesizedExpression {
    /// Where this node's text sits in the file.
    pub span: Span,

    /// What was in the parentheses.
    pub inner: Option<Expression>,
}

/// Reaching a member of something.
#[derive(Clone, Debug, Default)]
pub struct MemberAccessExpression {
    /// Where this node's text sits in the file.
    pub span: Span,

    /// What the member is on.
    pub target: Option<Expression>,

    /// The member's name.
    pub name: String,

    /// Where the name sits, for a diagnostic that should point at it alone.
    pub name_span: Span,

    /// Type arguments on the member.
    pub type_arguments: Vec<TypeSyntax>,
}

/// Indexing something.
#[derive(Clone, Debug, Default)]
pub struct ElementAccessExpression {
    /// Where this node's text sits in the file.
    pub span: Span,

    /// What is being indexed.
    pub target: Option<Expression>,

    /// The indices; more than one for a multidimensional array.
    pub indices: Vec<Expression>,
}

/// One argument in a call, or one attribute on an element.
#[derive(Clone, Debug, Default)]
pub struct ArgumentSyntax {
    /// Where this node's text sits in the file.
    pub span: Span,

    /// How it is passed.
    pub mode: ParameterMode,

    /// The parameter it names, when it is named.
    pub name: String,

    /// The group label it belongs to.
    pub label: String,

    /// Where the name sits.
    pub name_span: Span,

    /// Whether it is positional, part of a group, or an element attribute.
    pub placement: ArgumentPlacement,

    /// The value.
    pub value: Option<Expression>,

    /// A markup spread, `<View {...rest} />`: every field of [`ArgumentSyntax::value`] given as a prop.
    pub is_spread: bool,
}

/// Calling something.
#[derive(Clone, Debug, Default)]
pub struct InvocationExpression {
    /// Where this node's text sits in the file.
    pub span: Span,

    /// What is being called.
    pub target: Option<Expression>,

    /// The arguments.
    pub arguments: Vec<Rc<ArgumentSyntax>>,

    /// For a capitalized tag (a component, made by the reconciler): the same tag as a plain call,
    /// its key an argument - what the binder uses instead when the name is one of the host's own
    /// components (`React.Native`: `View`, `Text`, `Pressable`...), which draw
    /// a native control and have no hooks to keep.
    pub native: Option<Rc<InvocationExpression>>,
}

/// Making an instance of a type.
#[derive(Clone, Debug, Default)]
pub struct ObjectCreationExpression {
    /// Where this node's text sits in the file.
    pub span: Span,

    /// What to make.
    pub r#type: Option<TypeSyntax>,

    /// The constructor arguments.
    pub arguments: Vec<Rc<ArgumentSyntax>>,

    /// `{ Name = "rex", Age = 3 }` or `{ 1, 2, 3 }` after it: assignments and
    /// `Add` calls on the new object (a [`ConditionalReceiverExpression`]).
    pub initializers: Vec<Expression>,
}

/// `value switch { 1 => "one", < 0 => "negative", _ => "other" }`.
#[derive(Clone, Debug, Default)]
pub struct SwitchExpression {
    /// Where this node's text sits in the file.
    pub span: Span,

    /// What is matched, evaluated once.
    pub value: Option<Expression>,

    /// The arms, in order: the first that matches gives the value.
    pub arms: Vec<Rc<SwitchArm>>,
}

/// One arm: when it matches (a condition on a [`ConditionalReceiverExpression`],
/// null for `_`), and what it gives.
#[derive(Clone, Debug, Default)]
pub struct SwitchArm {
    /// Where this node's text sits in the file.
    pub span: Span,

    /// The test, or null when the arm matches anything.
    pub condition: Option<Expression>,

    /// The value.
    pub result: Option<Expression>,
}

/// Making an array, either sized or listed.
#[derive(Clone, Debug, Default)]
pub struct ArrayCreationExpression {
    /// Where this node's text sits in the file.
    pub span: Span,

    /// What the array holds.
    pub element_type: Option<TypeSyntax>,

    /// How long it is, or null when the elements say.
    pub length: Option<Expression>,

    /// The elements, when they were listed.
    pub elements: Vec<Expression>,

    /// Whether elements were written at all.
    ///
    /// Separate from the list being empty, because `new int[0]` and `new int[] { }` are
    /// both empty and only one of them was given a length.
    pub has_elements: bool,
}

/// A parenthesised cast.
#[derive(Clone, Debug, Default)]
pub struct CastExpression {
    /// Where this node's text sits in the file.
    pub span: Span,

    /// The type to cast to.
    pub r#type: Option<TypeSyntax>,

    /// What is being cast.
    pub operand: Option<Expression>,
}

/// An operator before its operand.
#[derive(Clone, Debug)]
pub struct UnaryExpression {
    /// Where this node's text sits in the file.
    pub span: Span,

    /// Which operator.
    pub operator: TokenKind,

    /// What it applies to.
    pub operand: Option<Expression>,
}

impl Default for UnaryExpression {
    fn default() -> UnaryExpression {
        UnaryExpression { span: Span::default(), operator: TokenKind::Minus, operand: None }
    }
}

/// An operator after its operand.
#[derive(Clone, Debug)]
pub struct PostfixExpression {
    /// Where this node's text sits in the file.
    pub span: Span,

    /// Which operator.
    pub operator: TokenKind,

    /// What it applies to.
    pub operand: Option<Expression>,
}

impl Default for PostfixExpression {
    fn default() -> PostfixExpression {
        PostfixExpression { span: Span::default(), operator: TokenKind::PlusPlus, operand: None }
    }
}

/// An operator between two operands.
#[derive(Clone, Debug)]
pub struct BinaryExpression {
    /// Where this node's text sits in the file.
    pub span: Span,

    /// Which operator.
    pub operator: TokenKind,

    /// The left operand.
    pub left: Option<Expression>,

    /// The right operand.
    pub right: Option<Expression>,
}

impl Default for BinaryExpression {
    fn default() -> BinaryExpression {
        BinaryExpression { span: Span::default(), operator: TokenKind::Plus, left: None, right: None }
    }
}

/// A choice between two values.
#[derive(Clone, Debug, Default)]
pub struct ConditionalExpression {
    /// Where this node's text sits in the file.
    pub span: Span,

    /// What decides.
    pub condition: Option<Expression>,

    /// The value when it holds.
    pub when_true: Option<Expression>,

    /// The value when it does not.
    pub when_false: Option<Expression>,
}

/// Storing a value, possibly combining it with what is there.
#[derive(Clone, Debug)]
pub struct AssignmentExpression {
    /// Where this node's text sits in the file.
    pub span: Span,

    /// A script's `const` given its value where its line stands: the one write a read-only variable has.
    pub initializes: bool,

    /// Which assignment: plain, or one of the compound forms.
    pub operator: TokenKind,

    /// What is assigned to.
    pub target: Option<Expression>,

    /// What is assigned.
    pub value: Option<Expression>,
}

impl Default for AssignmentExpression {
    fn default() -> AssignmentExpression {
        AssignmentExpression { span: Span::default(), initializes: false, operator: TokenKind::Equal, target: None, value: None }
    }
}

/// Waiting for something to finish.
#[derive(Clone, Debug, Default)]
pub struct AwaitExpression {
    /// Where this node's text sits in the file.
    pub span: Span,

    /// What to wait for.
    pub operand: Option<Expression>,
}

/// The runtime handle for a type.
#[derive(Clone, Debug, Default)]
pub struct TypeofExpression {
    /// Where this node's text sits in the file.
    pub span: Span,

    /// The type.
    pub r#type: Option<TypeSyntax>,
}

/// Asking whether a value is of a type.
#[derive(Clone, Debug, Default)]
pub struct TypeTestExpression {
    /// Where this node's text sits in the file.
    pub span: Span,

    /// The value.
    pub operand: Option<Expression>,

    /// The type to test against.
    pub r#type: Option<TypeSyntax>,

    /// `x is Dog d`: the variable that holds it as one, or null.
    pub designation: Option<String>,

    /// Where the variable's name sits.
    pub designation_span: Span,
}

/// Converting a value to a type, yielding null when it is not one.
#[derive(Clone, Debug, Default)]
pub struct TypeCastExpression {
    /// Where this node's text sits in the file.
    pub span: Span,

    /// The value.
    pub operand: Option<Expression>,

    /// The type to convert to.
    pub r#type: Option<TypeSyntax>,
}

/// A function written where a value is expected.
#[derive(Clone, Debug, Default)]
pub struct AnonymousMethodExpression {
    /// Where this node's text sits in the file.
    pub span: Span,

    /// Its parameters.
    pub parameters: Vec<Rc<ParameterSyntax>>,

    /// Its body.
    pub body: Option<Rc<BlockStatement>>,

    /// Whether it was written `=> value`: its body one return, which a delegate that
    /// returns nothing takes as a statement.
    pub is_arrow: bool,

    /// Whether it was written `async`: it may await, and gives back a promise.
    pub is_async: bool,

    /// The return type written after its parameters (`(x: int): string => ...`), or null.
    pub return_type: Option<TypeSyntax>,
}

/// `target?.rest`: the rest only when the target is not null, and null when it is.
#[derive(Clone, Debug, Default)]
pub struct ConditionalAccessExpression {
    /// Where this node's text sits in the file.
    pub span: Span,

    /// What may be null.
    pub target: Option<Expression>,

    /// What is done with it, built on a [`ConditionalReceiverExpression`].
    pub access: Option<Expression>,
}

/// The target of a [`ConditionalAccessExpression`], inside its access: already
/// evaluated, and not null.
#[derive(Clone, Debug, Default)]
pub struct ConditionalReceiverExpression {
    /// Where this node's text sits in the file.
    pub span: Span,
}

/// A `case` label that is a pattern and not a constant (`case int n when n < 0:`,
/// `case > 10:`): a test on the switched value, read through a [`ConditionalReceiverExpression`].
#[derive(Clone, Debug, Default)]
pub struct PatternLabelExpression {
    /// Where this node's text sits in the file.
    pub span: Span,

    /// The test, guard included; null for one that matches anything (`case _:`).
    pub condition: Option<Expression>,
}

/// One key and value in a JSON object.
#[derive(Clone, Debug, Default)]
pub struct ObjectMemberSyntax {
    /// Where this node's text sits in the file.
    pub span: Span,

    /// The key.
    pub key: String,

    /// Where the key sits.
    pub key_span: Span,

    /// The value.
    pub value: Option<Expression>,

    /// Whether it is `...value`: another object's fields spread in.
    pub spread: bool,

    /// `[key]: value`: the key worked out when it runs, or null for one written.
    pub computed_key: Option<Expression>,
}

/// A JSON object written inline.
#[derive(Clone, Debug, Default)]
pub struct ObjectLiteralExpression {
    /// Where this node's text sits in the file.
    pub span: Span,

    /// Its members, in source order.
    pub members: Vec<Rc<ObjectMemberSyntax>>,
}

/// One name of a destructuring declaration (`const { a, b = 1, ...rest } = o;`, `const [x, , ...more] = xs;`), read
/// from the value the declaration holds: a field of it, an item of it, or the rest of it. The parser writes the pattern
/// as one declaration of a name for the value and one for each name it takes.
#[derive(Clone, Debug, Default)]
pub struct DestructuredExpression {
    /// Where this node's text sits in the file.
    pub span: Span,

    /// What it is read from: the name the value is held by.
    pub source: Option<Expression>,

    /// The field it is (an object pattern), or null for an item.
    pub key: Option<String>,

    /// The item it is (an array pattern): its index, or the first the rest takes.
    pub index: i32,

    /// Whether it was written in an array pattern: an item, or the rest of the items.
    pub is_item: bool,

    /// Whether it is the rest: the items from [`DestructuredExpression::index`] on, or the fields not in [`DestructuredExpression::taken`].
    pub is_rest: bool,

    /// The fields the others take, which the rest of an object leaves out.
    pub taken: Vec<String>,

    /// Its value when the field or the item is null or not there, or null.
    pub default: Option<Expression>,

    /// For the whole value, held under a name of its own, the type written after the pattern
    /// (`const { a }: Props = o;`): the source is that value, made that type as a declaration's would be.
    pub whole_as: Option<TypeSyntax>,
}

/// A JSON array written inline.
#[derive(Clone, Debug, Default)]
pub struct ArrayLiteralExpression {
    /// Where this node's text sits in the file.
    pub span: Span,

    /// Its elements.
    pub elements: Vec<Expression>,

    /// Whether any element that is an array is spread into this one (an element's children: what takes them
    /// spreads them).
    pub splices_arrays: bool,

    /// Which elements were written spread (`[a, ...more]`): their items are this array's, in their place.
    pub spreads: Vec<bool>,
}

crate::asl_node!(
    LiteralExpression,
    NameExpression,
    SelfExpression,
    SuperExpression,
    ParenthesizedExpression,
    MemberAccessExpression,
    ElementAccessExpression,
    ArgumentSyntax,
    InvocationExpression,
    ObjectCreationExpression,
    SwitchExpression,
    SwitchArm,
    ArrayCreationExpression,
    CastExpression,
    UnaryExpression,
    PostfixExpression,
    BinaryExpression,
    ConditionalExpression,
    AssignmentExpression,
    AwaitExpression,
    TypeofExpression,
    TypeTestExpression,
    TypeCastExpression,
    AnonymousMethodExpression,
    ConditionalAccessExpression,
    ConditionalReceiverExpression,
    PatternLabelExpression,
    ObjectMemberSyntax,
    ObjectLiteralExpression,
    DestructuredExpression,
    ArrayLiteralExpression,
);
