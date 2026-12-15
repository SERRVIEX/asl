//! The abstract `Statement` is the enum [`Statement`], one variant per class holding `Rc<Class>`;
//! [`SwitchSection`] and [`CatchClause`] are held as `Rc<..>` where they are used, and the record
//! struct [`VariableDeclarator`] is a plain value. See the top of `node.rs` for the whole scheme.

use std::rc::Rc;

use crate::source::Span;
use crate::syntax::expressions::Expression;
use crate::syntax::node::TypeSyntax;

crate::asl_syntax_enum! {
    /// Anything that is executed for its effect.
    pub enum Statement {
        /// Statements in braces.
        BlockStatement,

        /// Declaring one or more locals.
        LocalDeclarationStatement,

        /// An expression evaluated for its effect.
        ExpressionStatement,

        /// A branch.
        IfStatement,

        /// A loop that tests before each pass.
        WhileStatement,

        /// A loop that tests after each pass.
        DoWhileStatement,

        /// A counted loop.
        ForStatement,

        /// A loop over a collection.
        ForeachStatement,

        /// A multi-way branch.
        SwitchStatement,

        /// Leaving the nearest loop or switch.
        BreakStatement,

        /// Starting the nearest loop's next pass.
        ContinueStatement,

        /// Leaving the method, with a value or without one.
        ReturnStatement,

        /// Producing one value from an iterator.
        YieldReturnStatement,

        /// Ending an iterator.
        YieldBreakStatement,

        /// Raising an exception.
        ThrowStatement,

        /// Guarded code, with handlers and a block that always runs.
        TryStatement,

        /// Owning a resource for the length of a block.
        UsingStatement,

        /// A lone semicolon.
        EmptyStatement,
    }
}

/// Statements in braces.
#[derive(Clone, Debug, Default)]
pub struct BlockStatement {
    /// Where this node's text sits in the file.
    pub span: Span,

    /// The statements, in order.
    pub statements: Vec<Statement>,
}

/// One name and its initialiser in a declaration.
#[derive(Clone, Debug, Default)]
pub struct VariableDeclarator {
    /// The name.
    pub name: String,

    /// Where it sits.
    pub name_span: Span,

    /// Its initial value, or null.
    pub initializer: Option<Expression>,
}

impl VariableDeclarator {
    /// Creates a declarator.
    pub fn new(name: impl Into<String>, name_span: Span, initializer: Option<Expression>) -> VariableDeclarator {
        VariableDeclarator { name: name.into(), name_span, initializer }
    }
}

/// Declaring one or more locals.
#[derive(Clone, Debug, Default)]
pub struct LocalDeclarationStatement {
    /// Where this node's text sits in the file.
    pub span: Span,

    /// Whether no type was written (`let`, `const`): it is the value's.
    ///
    /// Static inference, never dynamic: the type is whatever the initialiser produced, decided at
    /// compile time. A variable that could hold anything is `any`, and it is a different thing.
    pub is_auto: bool,

    /// Whether the value is folded into every use.
    pub is_const: bool,

    /// Written with `let` or `const`: a `const` is a binding never written again, not a
    /// value worked out when compiling, so at a module's top it is a read-only field whatever its value.
    pub is_let_or_const: bool,

    /// The declared type, or null when it was inferred.
    pub r#type: Option<TypeSyntax>,

    /// A ref local (`ref p = ref items[i];`): another name for the variable its initialiser names.
    pub is_ref: bool,

    /// A final ref local (`ref final p = ref items[i];`): it reads through and is never written.
    pub is_ref_final: bool,

    /// The names being declared.
    pub declarators: Vec<VariableDeclarator>,
}

/// An expression evaluated for its effect.
#[derive(Clone, Debug, Default)]
pub struct ExpressionStatement {
    /// Where this node's text sits in the file.
    pub span: Span,

    /// The expression.
    pub expression: Option<Expression>,
}

/// A branch.
#[derive(Clone, Debug, Default)]
pub struct IfStatement {
    /// Where this node's text sits in the file.
    pub span: Span,

    /// What decides.
    pub condition: Option<Expression>,

    /// What runs when it holds.
    pub then_branch: Option<Statement>,

    /// What runs when it does not, or null.
    pub else_branch: Option<Statement>,
}

/// A loop that tests before each pass.
#[derive(Clone, Debug, Default)]
pub struct WhileStatement {
    /// Where this node's text sits in the file.
    pub span: Span,

    /// What decides.
    pub condition: Option<Expression>,

    /// What repeats.
    pub body: Option<Statement>,
}

/// A loop that tests after each pass.
#[derive(Clone, Debug, Default)]
pub struct DoWhileStatement {
    /// Where this node's text sits in the file.
    pub span: Span,

    /// What repeats.
    pub body: Option<Statement>,

    /// What decides.
    pub condition: Option<Expression>,
}

/// A counted loop.
#[derive(Clone, Debug, Default)]
pub struct ForStatement {
    /// Where this node's text sits in the file.
    pub span: Span,

    /// What runs once before the loop; a declaration or an expression.
    pub initializer: Option<Statement>,

    /// What decides, or null for a loop with no test.
    pub condition: Option<Expression>,

    /// What runs after each pass.
    pub increments: Vec<Expression>,

    /// What repeats.
    pub body: Option<Statement>,
}

/// A loop over a collection.
#[derive(Clone, Debug, Default)]
pub struct ForeachStatement {
    /// Where this node's text sits in the file.
    pub span: Span,

    /// Whether each element is unpacked into several names.
    pub is_destructuring: bool,

    /// The names bound to each element.
    pub names: Vec<VariableDeclarator>,

    /// What is iterated.
    pub collection: Option<Expression>,

    /// What repeats.
    pub body: Option<Statement>,
}

/// One arm of a switch.
#[derive(Clone, Debug, Default)]
pub struct SwitchSection {
    /// Where this node's text sits in the file.
    pub span: Span,

    /// The values this arm matches.
    pub labels: Vec<Expression>,

    /// Whether this arm is the default.
    pub has_default: bool,

    /// What runs.
    pub statements: Vec<Statement>,
}

/// A multi-way branch.
#[derive(Clone, Debug, Default)]
pub struct SwitchStatement {
    /// Where this node's text sits in the file.
    pub span: Span,

    /// What is matched.
    pub value: Option<Expression>,

    /// The arms, in source order.
    pub sections: Vec<Rc<SwitchSection>>,
}

/// Leaving the nearest loop or switch.
#[derive(Clone, Debug, Default)]
pub struct BreakStatement {
    /// Where this node's text sits in the file.
    pub span: Span,
}

/// Starting the nearest loop's next pass.
#[derive(Clone, Debug, Default)]
pub struct ContinueStatement {
    /// Where this node's text sits in the file.
    pub span: Span,
}

/// Leaving the method, with a value or without one.
#[derive(Clone, Debug, Default)]
pub struct ReturnStatement {
    /// Where this node's text sits in the file.
    pub span: Span,

    /// The value, or null.
    pub value: Option<Expression>,
}

/// Producing one value from an iterator.
#[derive(Clone, Debug, Default)]
pub struct YieldReturnStatement {
    /// Where this node's text sits in the file.
    pub span: Span,

    /// The value.
    pub value: Option<Expression>,
}

/// Ending an iterator.
#[derive(Clone, Debug, Default)]
pub struct YieldBreakStatement {
    /// Where this node's text sits in the file.
    pub span: Span,
}

/// Raising an exception.
#[derive(Clone, Debug, Default)]
pub struct ThrowStatement {
    /// Where this node's text sits in the file.
    pub span: Span,

    /// What to raise, or null to re-raise inside a catch.
    pub value: Option<Expression>,
}

/// One handler on a try.
#[derive(Clone, Debug, Default)]
pub struct CatchClause {
    /// Where this node's text sits in the file.
    pub span: Span,

    /// What it catches, or null for a bare catch.
    pub exception_type: Option<TypeSyntax>,

    /// The name bound to the exception.
    pub name: String,

    /// Where the name sits.
    pub name_span: Span,

    /// What runs.
    pub body: Option<Rc<BlockStatement>>,
}

/// Guarded code, with handlers and a block that always runs.
#[derive(Clone, Debug, Default)]
pub struct TryStatement {
    /// Where this node's text sits in the file.
    pub span: Span,

    /// The guarded block.
    pub body: Option<Rc<BlockStatement>>,

    /// The handlers, in source order.
    pub catches: Vec<Rc<CatchClause>>,

    /// What runs however the block was left, or null.
    pub finally_block: Option<Rc<BlockStatement>>,
}

/// Owning a resource for the length of a block.
#[derive(Clone, Debug, Default)]
pub struct UsingStatement {
    /// Where this node's text sits in the file.
    pub span: Span,

    /// Whether it declares a name rather than only naming a value.
    pub declares: bool,

    /// The declared type, or null when inferred or when nothing is declared.
    pub r#type: Option<TypeSyntax>,

    /// The declared name.
    pub name: String,

    /// Where the name sits.
    pub name_span: Span,

    /// The resource.
    pub resource: Option<Expression>,

    /// What runs while it is owned.
    pub body: Option<Statement>,
}

/// A lone semicolon.
#[derive(Clone, Debug, Default)]
pub struct EmptyStatement {
    /// Where this node's text sits in the file.
    pub span: Span,
}

crate::asl_node!(
    BlockStatement,
    LocalDeclarationStatement,
    ExpressionStatement,
    IfStatement,
    WhileStatement,
    DoWhileStatement,
    ForStatement,
    ForeachStatement,
    SwitchSection,
    SwitchStatement,
    BreakStatement,
    ContinueStatement,
    ReturnStatement,
    YieldReturnStatement,
    YieldBreakStatement,
    ThrowStatement,
    CatchClause,
    TryStatement,
    UsingStatement,
    EmptyStatement,
);
