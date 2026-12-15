//! Every node is a handle (`BoundCall` over `Rc<BoundCallData>`), made by `new()` with every property at
//! its default (C#'s `new BoundCall { ... }` is `BoundCall::new()` and then its setters), and the
//! abstract `BoundExpression`/`BoundStatement`/`BoundNode` are enums of them: the variant is the class
//! name without `Bound` (`BoundExpression::Call(BoundCall)`, `BoundStatement::Return(BoundReturn)`),
//! except `BoundSelf`, which is `BoundExpression::Self_`. `BoundCall::new().into()` makes the enum.
//! The common properties (`span`, `type`, `category`) are on the base the data derefs to, and on the
//! enums. See the top of `symbol.rs` for the whole scheme.

use std::rc::Rc;

use crate::lexing::token_kind::TokenKind;
use crate::semantics::r#type::ASLType;
use crate::semantics::symbol::{
    asl_object, AggregateKind, EnumMemberSymbol, FieldSymbol, LocalSymbol, MethodSymbol, ParameterSymbol, Symbol, TypeSymbol,
};
use crate::source::Span;
use crate::syntax::expressions::AnonymousMethodExpression;
use crate::syntax::node::ParameterMode;
use crate::syntax::statements::BlockStatement;

/// Whether an expression names storage or only produces a value.
///
/// The whole of what makes something assignable. A field access is a variable, a call's result is
/// not, and `f() = 1` is rejected by asking this rather than by a list of node kinds that
/// happens to be right.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ValueCategory {
    /// A value; it can be read and nothing more.
    Value,

    /// Storage; it can be read, assigned and have its address taken.
    Variable,

    /// Storage that may be read and reached through, and not assigned.
    ///
    /// `self` in a class, `super`, and a `final` field once it is settled. Distinct
    /// from `Value` because `self.count = 1` has to work while `self = other`
    /// must not — treating `self` as a plain value would forbid both.
    ReadOnly,
}

asl_object! {
    /// A node of the tree the binder produces.
    ///
    /// The bound tree is the syntax tree with every question answered: which symbol a name meant, what
    /// type an expression has, which overload a call chose, where a conversion has to happen. The
    /// generator reads it and never has to look anything up, which is what keeps code generation a
    /// walk rather than a second analysis.
    pub struct BoundNodeBase {
        /// Where the syntax it came from sits.
        span / set_span: Span = Span::default();
    }
}

impl BoundNodeBase {
    /// A node at no place yet.
    #[allow(clippy::new_without_default)]
    pub fn new() -> BoundNodeBase {
        BoundNodeBase::blank()
    }
}

asl_object! {
    /// An expression, with its type settled.
    pub struct BoundExpressionBase : BoundNodeBase {
        /// What it produces.
        r#type / set_type: ASLType;

        /// Whether it names storage.
        category / set_category: ValueCategory = ValueCategory::Value;
    }
}

impl BoundExpressionBase {
    /// An expression of no type yet.
    #[allow(clippy::new_without_default)]
    pub fn new() -> BoundExpressionBase {
        BoundExpressionBase::blank(BoundNodeBase::new())
    }

    /// Its type, or null while it has none.
    pub fn type_or_none(&self) -> Option<ASLType> {
        self.r#type.borrow().clone()
    }

    /// True when it can be assigned to.
    pub fn is_variable(&self) -> bool {
        self.category() == ValueCategory::Variable
    }

    /// True when a member of it can be assigned, whether or not it can be itself.
    pub fn is_storage(&self) -> bool {
        matches!(self.category(), ValueCategory::Variable | ValueCategory::ReadOnly)
    }
}

/// `new()` for expression handles.
macro_rules! expression_new {
    ($($handle:ident($data:ident)),* $(,)?) => {
        $(
            impl $handle {
                /// Creates the node with every property at its default.
                #[allow(clippy::new_without_default)]
                pub fn new() -> $handle {
                    $handle::from_data($data::blank(BoundExpressionBase::new()))
                }
            }
        )*
    };
}

/// `new()` for statement handles.
macro_rules! statement_new {
    ($($handle:ident($data:ident)),* $(,)?) => {
        $(
            impl $handle {
                /// Creates the node with every property at its default.
                #[allow(clippy::new_without_default)]
                pub fn new() -> $handle {
                    $handle::from_data($data::blank(BoundNodeBase::new()))
                }
            }
        )*
    };
}

asl_object! {
    /// Something that did not bind. Carries the error type so it absorbs further reports.
    pub struct BoundErrorData as BoundError : BoundExpressionBase {}
}

asl_object! {
    /// A constant.
    pub struct BoundLiteralData as BoundLiteral : BoundExpressionBase {
        /// Its value when it is integral.
        int_value / set_int_value: i64 = 0;

        /// Its value when it is real.
        real_value / set_real_value: f64 = 0.0;

        /// Its value when it is text.
        text_value / set_text_value: String = String::new();

        /// Its value when it is boolean.
        bool_value / set_bool_value: bool = false;

        /// Whether it is the null literal.
        is_null / set_is_null: bool = false;

        /// Whether it was written in hexadecimal or binary and fills all thirty-two bits.
        ///
        /// `0xFFFFFFFF` is an `int` holding those bits, which is −1, because a hexadecimal
        /// literal is a bit pattern and every language in this family reads it as one. Widening that to a
        /// `long` sign-extends it, so `n & 0xFFFFFFFF` masks nothing and
        /// `let k: long = 0xFFFFFFFF` is −1: the number on the page is not the number in the variable.
        /// Recorded here so the conversion can say so instead of doing it silently.
        is_wide_bit_pattern / set_is_wide_bit_pattern: bool = false;
    }
}

asl_object! {
    /// Reading a local.
    pub struct BoundLocalData as BoundLocal : BoundExpressionBase {
        /// Which local.
        local / set_local: LocalSymbol;
    }
}

asl_object! {
    /// Reading a parameter.
    pub struct BoundParameterData as BoundParameter : BoundExpressionBase {
        /// Which parameter.
        parameter / set_parameter: ParameterSymbol;
    }
}

asl_object! {
    /// The instance the method was called on.
    pub struct BoundSelfData as BoundSelf : BoundExpressionBase {}
}

asl_object! {
    /// The base type's view of the instance.
    pub struct BoundSuperData as BoundSuper : BoundExpressionBase {}
}

asl_object! {
    /// A type used where a value would be, as the left of a static access.
    pub struct BoundTypeExpressionData as BoundTypeExpression : BoundExpressionBase {
        /// Which type.
        referenced / set_referenced: TypeSymbol;
    }
}

asl_object! {
    /// Reading a field.
    pub struct BoundFieldAccessData as BoundFieldAccess : BoundExpressionBase {
        /// The instance, or null for a static field.
        target / set_target: Option<BoundExpression> = None;

        /// The type holding it, for a static field.
        static_owner / set_static_owner: Option<ASLType> = None;

        /// Which field.
        field / set_field: FieldSymbol;
    }
}

asl_object! {
    /// Reading one name of an enumeration.
    pub struct BoundEnumMemberAccessData as BoundEnumMemberAccess : BoundExpressionBase {
        /// Which member.
        member / set_member: EnumMemberSymbol;
    }
}

/// One argument, with how it is passed.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct BoundArgument {
    /// The value.
    pub value: BoundExpression,

    /// How it is passed.
    pub mode: ParameterMode,
}

impl BoundArgument {
    /// One argument.
    ///
    /// * `value` - The value.
    /// * `mode` - How it is passed.
    pub fn new(value: BoundExpression, mode: ParameterMode) -> BoundArgument {
        BoundArgument { value, mode }
    }
}

asl_object! {
    /// Calling a method.
    pub struct BoundCallData as BoundCall : BoundExpressionBase {
        /// The instance, or null for a static call.
        target / set_target: Option<BoundExpression> = None;

        /// Which method was chosen.
        method / set_method: MethodSymbol;

        /// The arguments, already in parameter order with defaults filled in.
        ///
        /// Reordered here rather than at run time, so a call written with named arguments in any order
        /// costs the same as one written positionally.
        arguments / set_arguments: Vec<BoundArgument> = Vec::new();

        /// The type arguments the method was instantiated with.
        method_type_arguments / set_method_type_arguments: Vec<ASLType> = Vec::new();

        /// The type holding it, for a static call.
        static_owner / set_static_owner: Option<ASLType> = None;
    }
}

asl_object! {
    /// Making an instance.
    pub struct BoundObjectCreationData as BoundObjectCreation : BoundExpressionBase {
        /// The constructor, or null for a struct's implicit default.
        constructor / set_constructor: Option<MethodSymbol> = None;

        /// The arguments.
        arguments / set_arguments: Vec<BoundArgument> = Vec::new();
    }
}

asl_object! {
    /// Making an array.
    pub struct BoundArrayCreationData as BoundArrayCreation : BoundExpressionBase {
        /// What it holds.
        element_type / set_element_type: ASLType;

        /// How long, when it was given a length.
        length / set_length: Option<BoundExpression> = None;

        /// Its elements, when they were listed.
        elements / set_elements: Vec<BoundExpression> = Vec::new();
    }
}

asl_object! {
    /// An array's length.
    pub struct BoundArrayLengthData as BoundArrayLength : BoundExpressionBase {
        /// The array.
        target / set_target: BoundExpression;
    }
}

asl_object! {
    /// A member of an `any`, found by its name when it runs.
    pub struct BoundDynamicMemberData as BoundDynamicMember : BoundExpressionBase {
        /// The value.
        target / set_target: BoundExpression;

        /// The member's name.
        name / set_name: String = String::new();
    }
}

asl_object! {
    /// An operator on an `any`: `+ - * / %` and the comparisons, worked out on what the
    /// values are when it runs.
    pub struct BoundDynamicBinaryData as BoundDynamicBinary : BoundExpressionBase {
        /// Which operator.
        operator / set_operator: TokenKind = TokenKind::EndOfFile;

        /// The left operand, as an `any`.
        left / set_left: BoundExpression;

        /// The right operand, as an `any`.
        right / set_right: BoundExpression;
    }
}

asl_object! {
    /// A method of an `any` called by its name: found on what it holds when it runs (a field holding a function,
    /// when no method has the name).
    pub struct BoundDynamicMethodCallData as BoundDynamicMethodCall : BoundExpressionBase {
        /// The value called on, as an `any`.
        target / set_target: BoundExpression;

        /// The method's name.
        name / set_name: String = String::new();

        /// The arguments, as an `any[]`.
        arguments / set_arguments: BoundExpression;
    }
}

asl_object! {
    /// The function an `any` holds, called.
    pub struct BoundDynamicInvokeData as BoundDynamicInvoke : BoundExpressionBase {
        /// The function, as an `any`.
        callee / set_callee: BoundExpression;

        /// What it was called by, for what goes wrong.
        name / set_name: String = String::new();

        /// The arguments, as an `any[]`.
        arguments / set_arguments: BoundExpression;
    }
}

asl_object! {
    /// An item of an `any` by its position (an array's).
    pub struct BoundDynamicIndexData as BoundDynamicIndex : BoundExpressionBase {
        /// The value.
        target / set_target: BoundExpression;

        /// The positions, as an `any[]`.
        index / set_index: BoundExpression;
    }
}

asl_object! {
    /// `{ ...a, k: v, ...b }`: the parts' fields made one new object when it runs.
    pub struct BoundObjectSpreadData as BoundObjectSpread : BoundExpressionBase {
        /// The objects, in order (the fields written made one of their own), as an `any[]`.
        parts / set_parts: BoundExpression;
    }
}

asl_object! {
    /// An `any` as a condition: truthiness.
    pub struct BoundDynamicTruthyData as BoundDynamicTruthy : BoundExpressionBase {
        /// The value.
        value / set_value: BoundExpression;
    }
}

asl_object! {
    /// A string's length.
    pub struct BoundStringLengthData as BoundStringLength : BoundExpressionBase {
        /// The string.
        target / set_target: BoundExpression;
    }
}

asl_object! {
    /// One character of a string.
    pub struct BoundStringIndexData as BoundStringIndex : BoundExpressionBase {
        /// The string.
        target / set_target: BoundExpression;

        /// Which character.
        index / set_index: BoundExpression;
    }
}

asl_object! {
    /// Indexing an array.
    pub struct BoundElementAccessData as BoundElementAccess : BoundExpressionBase {
        /// The array.
        target / set_target: BoundExpression;

        /// The indices.
        indices / set_indices: Vec<BoundExpression> = Vec::new();

        /// The `operator []` that reads, for a type that declares one.
        indexer / set_indexer: Option<MethodSymbol> = None;

        /// The `operator []` that writes.
        ///
        /// Looked up when the access is bound rather than at the assignment, because whether an
        /// expression can be written to is a property of the expression. Absent — including when it is
        /// out of reach from here — makes the access read-only, so a `private set` with a
        /// `public get` reports at the assignment and says the right thing.
        indexer_set / set_indexer_set: Option<MethodSymbol> = None;
    }
}

asl_object! {
    /// Changing a value's type.
    ///
    /// Every conversion is explicit in the bound tree, including the ones written nowhere in the source.
    /// The generator then emits exactly what the node says instead of deciding for itself whether an
    /// int needs widening — which is how a conversion the binder allowed and the generator forgot stops
    /// being possible.
    pub struct BoundConversionData as BoundConversion : BoundExpressionBase {
        /// What is being converted.
        operand / set_operand: BoundExpression;

        /// The user-defined conversion chosen, if any.
        method / set_method: Option<MethodSymbol> = None;

        /// Whether the source asked for it.
        is_explicit / set_is_explicit: bool = false;

        /// Whether a value type is being put in a reference.
        is_boxing / set_is_boxing: bool = false;

        /// Whether a reference is being taken back out as a value type.
        is_unboxing / set_is_unboxing: bool = false;

        /// Whether a string is being copied out into a character array.
        is_string_to_chars / set_is_string_to_chars: bool = false;

        /// Whether a character array is being copied into a string.
        is_chars_to_string / set_is_chars_to_string: bool = false;
    }
}

asl_object! {
    /// An operator with one operand.
    pub struct BoundUnaryData as BoundUnary : BoundExpressionBase {
        /// Which operator.
        operator / set_operator: TokenKind = TokenKind::Minus;

        /// Whether it was written before its operand.
        is_prefix / set_is_prefix: bool = true;

        /// The operand.
        operand / set_operand: BoundExpression;

        /// The user-defined operator chosen, if any.
        method / set_method: Option<MethodSymbol> = None;
    }
}

asl_object! {
    /// An operator with two operands.
    pub struct BoundBinaryData as BoundBinary : BoundExpressionBase {
        /// Which operator.
        operator / set_operator: TokenKind = TokenKind::Plus;

        /// The left operand.
        left / set_left: BoundExpression;

        /// The right operand.
        right / set_right: BoundExpression;

        /// The user-defined operator chosen, if any.
        method / set_method: Option<MethodSymbol> = None;
    }
}

asl_object! {
    /// Storing a value.
    pub struct BoundAssignmentData as BoundAssignment : BoundExpressionBase {
        /// Where it goes.
        target / set_target: BoundExpression;

        /// What is stored.
        value / set_value: BoundExpression;

        /// The in-place operator chosen for a compound assignment, if any.
        compound_method / set_compound_method: Option<MethodSymbol> = None;
    }
}

asl_object! {
    /// Choosing between two values.
    pub struct BoundConditionalData as BoundConditional : BoundExpressionBase {
        /// What decides.
        condition / set_condition: BoundExpression;

        /// The value when it holds.
        when_true / set_when_true: BoundExpression;

        /// The value when it does not.
        when_false / set_when_false: BoundExpression;
    }
}

asl_object! {
    /// `target?.access`: the access only when the target is not null.
    pub struct BoundConditionalAccessData as BoundConditionalAccess : BoundExpressionBase {
        /// What may be null, evaluated once.
        target / set_target: BoundExpression;

        /// The access, its target the `receiver`.
        access / set_access: BoundExpression;

        /// The target's value inside the access.
        receiver / set_receiver: BoundConditionalReceiver;
    }
}

asl_object! {
    /// `new T(...) { ... }`: the object made, then each assignment or `Add` on it.
    pub struct BoundInitializedCreationData as BoundInitializedCreation : BoundExpressionBase {
        /// The creation.
        creation / set_creation: BoundExpression;

        /// The new object inside the actions.
        receiver / set_receiver: BoundConditionalReceiver;

        /// What is done to it, in order.
        actions / set_actions: Vec<BoundExpression> = Vec::new();
    }
}

asl_object! {
    /// A switch expression: the value once, then the first arm whose test holds.
    pub struct BoundSwitchExpressionData as BoundSwitchExpression : BoundExpressionBase {
        /// What is matched.
        value / set_value: BoundExpression;

        /// The value inside the tests.
        receiver / set_receiver: BoundConditionalReceiver;

        /// The arms: a test (null matches anything) and a result.
        arms / set_arms: Vec<(Option<BoundExpression>, BoundExpression)> = Vec::new();

        /// What runs when no arm matches, when no arm is `_`.
        unmatched / set_unmatched: Option<BoundStatement> = None;
    }
}

asl_object! {
    /// The target of a `BoundConditionalAccess`, known not to be null.
    pub struct BoundConditionalReceiverData as BoundConditionalReceiver : BoundExpressionBase {}
}

asl_object! {
    /// Evaluates the setup in order, then produces a value.
    pub struct BoundSequenceData as BoundSequence : BoundExpressionBase {
        /// The locals the setup declares.
        locals / set_locals: Vec<LocalSymbol> = Vec::new();

        /// The setup, in order.
        before / set_before: Vec<BoundExpression> = Vec::new();

        /// What it produces.
        value / set_value: BoundExpression;
    }
}

asl_object! {
    /// A `case` label that is a pattern: a test of the switched value, true where the section runs.
    pub struct BoundPatternLabelData as BoundPatternLabel : BoundExpressionBase {
        /// The test; null for one that matches anything.
        condition / set_condition: Option<BoundExpression> = None;
    }
}

asl_object! {
    /// An arrow function with untyped parameters, waiting for the delegate that types them.
    pub struct BoundUntypedLambdaData as BoundUntypedLambda : BoundExpressionBase {
        /// What was written.
        syntax / set_syntax: Rc<AnonymousMethodExpression>;
    }
}

asl_object! {
    /// `await`: the async function stops until the promise settles, and goes on with its value
    /// (an `any`, converted outside this node), or with its rejection thrown here.
    pub struct BoundAwaitData as BoundAwait : BoundExpressionBase {
        /// The promise, as the library's `PromiseLike`.
        promise / set_promise: BoundExpression;
    }
}

asl_object! {
    /// A type's runtime handle.
    pub struct BoundTypeofData as BoundTypeof : BoundExpressionBase {
        /// The type.
        referenced / set_referenced: ASLType;
    }
}

asl_object! {
    /// Asking whether a value is of a type.
    pub struct BoundTypeTestData as BoundTypeTest : BoundExpressionBase {
        /// The value.
        operand / set_operand: BoundExpression;

        /// The type tested against.
        target_type / set_target_type: ASLType;

        /// `x is Dog d`'s `d`: the value as the type when it is one, else its zero.
        declared / set_declared: Option<LocalSymbol> = None;
    }
}

asl_object! {
    /// Converting a value, yielding null when it is not of the type.
    pub struct BoundTypeCastData as BoundTypeCast : BoundExpressionBase {
        /// The value.
        operand / set_operand: BoundExpression;

        /// The type converted to.
        target_type / set_target_type: ASLType;
    }
}

asl_object! {
    /// Reading or writing through a property's accessors.
    pub struct BoundPropertyAccessData as BoundPropertyAccess : BoundExpressionBase {
        /// The instance, or null for a static property.
        target / set_target: Option<BoundExpression> = None;

        /// The type holding it, for a static property.
        static_owner / set_static_owner: Option<ASLType> = None;

        /// The getter, when one exists.
        getter / set_getter: Option<MethodSymbol> = None;

        /// The setter, when one exists.
        setter / set_setter: Option<MethodSymbol> = None;

        /// The indices, for an indexer.
        indices / set_indices: Vec<BoundExpression> = Vec::new();
    }
}

asl_object! {
    /// A default value for a type, used where one is needed and none was written.
    pub struct BoundDefaultValueData as BoundDefaultValue : BoundExpressionBase {}
}

asl_object! {
    /// An object written inline (`{ title: "Wheat", price: 3 }`).
    pub struct BoundObjectLiteralData as BoundObjectLiteral : BoundExpressionBase {
        /// Its members, in source order.
        members / set_members: Vec<(String, BoundExpression)> = Vec::new();

        /// What it is made as standing alone (an object of its own type), when nothing converts it.
        natural / set_natural: Option<BoundExpression> = None;
    }
}

asl_object! {
    /// An array written inline (`[1, 2, 3]`).
    pub struct BoundArrayLiteralData as BoundArrayLiteral : BoundExpressionBase {
        /// What it is made as standing alone (an array of what its items are), when nothing converts it.
        natural / set_natural: Option<BoundExpression> = None;

        /// Its elements.
        elements / set_elements: Vec<BoundExpression> = Vec::new();

        /// Whether an element that is itself an array spreads into this one.
        ///
        /// What makes an element's children mean what they look like: a list of elements written beside a
        /// literal child is that many children, not one child that happens to be a list.
        splices_arrays / set_splices_arrays: bool = false;

        /// Which elements are spread (`[a, ...more]`): each an array, its items this one's in its place.
        spreads / set_spreads: Vec<bool> = Vec::new();
    }
}

asl_object! {
    /// Naming a method without calling it.
    ///
    /// It carries the whole overload set rather than one method, because a name denoting several has no
    /// single type to bind it to. Which one is meant — and whether naming one means anything here at all
    /// — is decided where the value lands: a delegate answers both, and anything else reports.
    pub struct BoundMethodReferenceData as BoundMethodReference : BoundExpressionBase {
        /// The instance, or null for a static method.
        receiver / set_receiver: Option<BoundExpression> = None;

        /// The name as written.
        name / set_name: String = String::new();

        /// Every method it could mean.
        candidates / set_candidates: Vec<Symbol> = Vec::new();

        /// Which method, once a delegate has settled it.
        method / set_method: Option<MethodSymbol> = None;
    }
}

asl_object! {
    /// Making a delegate from a named method.
    pub struct BoundDelegateCreationData as BoundDelegateCreation : BoundExpressionBase {
        /// The overloads of a method group taken as an any, selected by its runtime arguments.
        candidates / set_candidates: Vec<MethodSymbol> = Vec::new();

        /// Which method it will call.
        method / set_method: MethodSymbol;

        /// The instance to call it on, or null for a static method.
        ///
        /// Null for a static method even when one was written: holding a receiver would keep an object
        /// alive for a call that never looks at it.
        receiver / set_receiver: Option<BoundExpression> = None;
    }
}

asl_object! {
    /// Calling through a delegate.
    pub struct BoundDelegateCallData as BoundDelegateCall : BoundExpressionBase {
        /// The delegate.
        target / set_target: BoundExpression;

        /// The signature it is called through.
        invoke / set_invoke: MethodSymbol;

        /// The arguments.
        arguments / set_arguments: Vec<BoundArgument> = Vec::new();
    }
}

/// One thing an anonymous method reads from the scope around it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct BoundCapture {
    /// The symbol being captured.
    pub captured: Symbol,

    /// The field on the closure object holding the copy.
    pub field: FieldSymbol,
}

impl BoundCapture {
    /// One capture.
    ///
    /// * `captured` - The symbol being captured.
    /// * `field` - The field on the closure object holding the copy.
    pub fn new(captured: Symbol, field: FieldSymbol) -> BoundCapture {
        BoundCapture { captured, field }
    }
}

asl_object! {
    /// `f(...items)`: an argument whose items go into a `...rest` parameter, one by one. Never generated:
    /// the call puts it in the array its rest is made of.
    pub struct BoundSpreadArgumentData as BoundSpreadArgument : BoundExpressionBase {
        /// The items: an array, or an `any` holding one.
        operand / set_operand: BoundExpression;
    }
}

asl_object! {
    /// A function written where a value was expected.
    pub struct BoundAnonymousMethodData as BoundAnonymousMethod : BoundExpressionBase {
        /// The method it became, on the closure type.
        invoke / set_invoke: MethodSymbol;

        /// Every `return` in its body, checked once a delegate settles the return type.
        returns & returns_mut: Vec<BoundReturn> = Vec::new();

        /// What it reads from the scope around it.
        ///
        /// Captured by value. Each closure gets its own copy at the moment it is made, which is what
        /// makes a closure created in a loop remember that pass rather than whatever the loop variable
        /// ended on.
        captures / set_captures: Vec<BoundCapture> = Vec::new();

        /// The parameters it was written with.
        parameters / set_parameters: Vec<ParameterSymbol> = Vec::new();

        /// The locals the body binds those parameters to.
        ///
        /// One variable with two symbols: a parameter on the generated method, because that is how it
        /// arrives, and a local because that is how the body names it. Both have to end up naming the
        /// same slot, or a closure reads its own arguments as nothing.
        parameter_locals / set_parameter_locals: Vec<LocalSymbol> = Vec::new();

        /// The field holding the enclosing instance, when it captured one.
        self_field / set_self_field: Option<FieldSymbol> = None;

        /// Its body, once a delegate has given it a signature to bind against.
        body / set_body: Option<BoundBlock> = None;

        /// The syntax of its body, kept until then.
        syntax / set_syntax: Option<Rc<BlockStatement>> = None;

        /// Whether it was written `async`: its invoke makes a machine (`AsyncInfo`) as an async function does.
        is_async / set_is_async: bool = false;

        /// An async one's locals, its parameters' among them: each a field of its machine.
        locals & locals_mut: Vec<LocalSymbol> = Vec::new();

        /// The return type written after its parameters, or null: its own type's (a promise, for an async one).
        written_return / set_written_return: Option<ASLType> = None;

        /// An async one's machine, once a delegate has said what its promise holds.
        machine / set_machine: Option<TypeSymbol> = None;

        /// Whether it reads `self` from the method that wrote it.
        captures_self / set_captures_self: bool = false;

        /// The type standing in for the closure object, holding one field per capture.
        closure_type / set_closure_type: Option<TypeSymbol> = None;
    }
}

asl_object! {
    /// The state machine an iterator method becomes.
    ///
    /// A method with a `yield` is not one function but four: the factory the caller gets, which
    /// makes the machine and copies the arguments in; `Next`, which is the original body chopped at
    /// its yields; `Current`, which hands back what the last yield wrote; and `GetIterator`,
    /// which returns the machine itself — one object is both the sequence and the cursor over it, so
    /// iterating what an iterator returned allocates nothing more.
    ///
    /// Every parameter and local becomes a field, because the body stops between statements and comes
    /// back, and a frame does not survive that.
    pub struct IteratorInfoData as IteratorInfo {
        /// What the sequence yields.
        element_type / set_element_type: ASLType;

        /// The generated type.
        machine / set_machine: TypeSymbol;

        /// Where execution resumes: 0 at the start, -1 once finished.
        state_field / set_state_field: FieldSymbol;

        /// Whether the suspended body is being returned from.
        closing_field / set_closing_field: FieldSymbol;

        /// What the last yield wrote.
        current_field / set_current_field: FieldSymbol;

        /// The enclosing instance, when the body reads it.
        self_field / set_self_field: Option<FieldSymbol> = None;

        /// Every parameter and local, and the field each became.
        slots & slots_mut: Vec<BoundCapture> = Vec::new();

        /// Advances the sequence.
        next / set_next: MethodSymbol;

        /// Reads what it is on.
        current / set_current: MethodSymbol;

        /// Hands back the machine itself.
        get_iterator / set_get_iterator: MethodSymbol;

        /// Returns from the suspended body, running its cleanup.
        close / set_close: MethodSymbol;
    }
}

impl IteratorInfo {
    /// Creates the information with every property unset (C#'s `new IteratorInfo { ... }` is this and its setters).
    #[allow(clippy::new_without_default)]
    pub fn new() -> IteratorInfo {
        IteratorInfo::from_data(IteratorInfoData::blank())
    }
}

asl_object! {
    /// Statements in a scope.
    pub struct BoundBlockData as BoundBlock : BoundNodeBase {
        /// The statements, in order.
        statements / set_statements: Vec<BoundStatement> = Vec::new();
    }
}

/// One name introduced by a declaration, and what it starts as.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct BoundDeclarator {
    /// The local.
    pub local: LocalSymbol,

    /// Its initial value, if it was given one.
    pub initializer: Option<BoundExpression>,
}

impl BoundDeclarator {
    /// One declarator.
    ///
    /// * `local` - The local.
    /// * `initializer` - Its initial value, if it was given one.
    pub fn new(local: LocalSymbol, initializer: Option<BoundExpression>) -> BoundDeclarator {
        BoundDeclarator { local, initializer }
    }
}

asl_object! {
    /// Introducing one or more locals.
    ///
    /// A list, because `let a = 1, b = 2;` is one statement: splitting it here would give the two
    /// halves separate spans and make a diagnostic point at half a line.
    pub struct BoundLocalDeclarationData as BoundLocalDeclaration : BoundNodeBase {
        /// The names it introduces, in order.
        declarations & declarations_mut: Vec<BoundDeclarator> = Vec::new();
    }
}

asl_object! {
    /// An expression evaluated for its effect.
    pub struct BoundExpressionStatementData as BoundExpressionStatement : BoundNodeBase {
        /// The expression.
        expression / set_expression: BoundExpression;
    }
}

asl_object! {
    /// A branch.
    pub struct BoundIfData as BoundIf : BoundNodeBase {
        /// What decides.
        condition / set_condition: BoundExpression;

        /// What runs when it holds.
        then_branch / set_then_branch: BoundStatement;

        /// What runs when it does not.
        else_branch / set_else_branch: Option<BoundStatement> = None;
    }
}

asl_object! {
    /// A loop that tests before each pass.
    pub struct BoundWhileData as BoundWhile : BoundNodeBase {
        /// Whether the body runs before the condition is first tested.
        ///
        /// The difference matters to reachability, not only to code generation: a `do` body runs at
        /// least once, so it decides for the loop, and a `while` may run zero times.
        is_do_while / set_is_do_while: bool = false;

        /// What decides.
        condition / set_condition: BoundExpression;

        /// What repeats.
        body / set_body: BoundStatement;
    }
}

asl_object! {
    /// A loop that tests after each pass.
    pub struct BoundDoWhileData as BoundDoWhile : BoundNodeBase {
        /// What repeats.
        body / set_body: BoundStatement;

        /// What decides.
        condition / set_condition: BoundExpression;
    }
}

asl_object! {
    /// A counted loop.
    pub struct BoundForData as BoundFor : BoundNodeBase {
        /// What runs once before it.
        initializer / set_initializer: Option<BoundStatement> = None;

        /// What decides, or null for a loop with no test.
        condition / set_condition: Option<BoundExpression> = None;

        /// What runs after each pass.
        increments / set_increments: Vec<BoundExpression> = Vec::new();

        /// What runs after each pass before the increments: each loop variable an anonymous function shares put in a new
        /// box holding its value, so a function made in a pass keeps that pass's value rather than the one the loop ends with.
        renewals / set_renewals: Vec<BoundExpression> = Vec::new();

        /// What repeats.
        body / set_body: BoundStatement;
    }
}

asl_object! {
    /// A loop over a collection.
    pub struct BoundForeachData as BoundForeach : BoundNodeBase {
        /// The locals each element is bound to.
        locals / set_locals: Vec<LocalSymbol> = Vec::new();

        /// What is iterated.
        collection / set_collection: BoundExpression;

        /// What repeats.
        body / set_body: BoundStatement;

        /// The iterator the collection hands out, for anything that is not an array.
        get_iterator / set_get_iterator: Option<MethodSymbol> = None;

        /// What `get_iterator` returns.
        iterator_type / set_iterator_type: Option<ASLType> = None;

        /// The iterator's `Current`.
        current / set_current: Option<MethodSymbol> = None;

        /// The iterator's `Next`.
        next / set_next: Option<MethodSymbol> = None;

        /// For a destructuring loop, which field each name reads.
        ///
        /// `foreach (const [key, value] in map)` takes the element apart by its public instance
        /// fields in declaration order, which is what makes a two-field entry type work without the
        /// language knowing anything about maps. Empty for an ordinary loop.
        destructured_fields / set_destructured_fields: Vec<Option<FieldSymbol>> = Vec::new();

        /// In an async function, the locals holding what is iterated and where the loop is (its
        /// index, or its iterator): fields of the machine, so an await in the body does not lose them.
        kept_collection / set_kept_collection: Option<LocalSymbol> = None;

        /// See `kept_collection`.
        kept_cursor / set_kept_cursor: Option<LocalSymbol> = None;
    }
}

/// One arm of a switch.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct BoundSwitchSection {
    /// The values it matches.
    pub labels: Vec<BoundExpression>,

    /// Whether it is the default arm.
    pub has_default: bool,

    /// What runs.
    pub statements: Vec<BoundStatement>,
}

impl BoundSwitchSection {
    /// One arm.
    ///
    /// * `labels` - The values it matches.
    /// * `has_default` - Whether it is the default arm.
    /// * `statements` - What runs.
    pub fn new(labels: Vec<BoundExpression>, has_default: bool, statements: Vec<BoundStatement>) -> BoundSwitchSection {
        BoundSwitchSection { labels, has_default, statements }
    }
}

asl_object! {
    /// A multi-way branch.
    pub struct BoundSwitchData as BoundSwitch : BoundNodeBase {
        /// What is matched.
        value / set_value: BoundExpression;

        /// The value as a pattern label reads it (`case int n when n < 0:`).
        receiver / set_receiver: Option<BoundConditionalReceiver> = None;

        /// The arms.
        sections / set_sections: Vec<BoundSwitchSection> = Vec::new();
    }
}

asl_object! {
    /// Leaving the method.
    pub struct BoundReturnData as BoundReturn : BoundNodeBase {
        /// The value, or null.
        value / set_value: Option<BoundExpression> = None;
    }
}

asl_object! {
    /// Producing one value from an iterator.
    pub struct BoundYieldReturnData as BoundYieldReturn : BoundNodeBase {
        /// The value.
        value / set_value: BoundExpression;
    }
}

asl_object! {
    /// Ending an iterator.
    pub struct BoundYieldBreakData as BoundYieldBreak : BoundNodeBase {}
}

asl_object! {
    /// Leaving the nearest loop or switch.
    pub struct BoundBreakData as BoundBreak : BoundNodeBase {}
}

asl_object! {
    /// Starting the nearest loop's next pass.
    pub struct BoundContinueData as BoundContinue : BoundNodeBase {}
}

asl_object! {
    /// Raising an exception.
    pub struct BoundThrowData as BoundThrow : BoundNodeBase {
        /// What to raise, or null to re-raise.
        value / set_value: Option<BoundExpression> = None;
    }
}

/// One handler.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct BoundCatch {
    /// What it catches, or null for a bare catch.
    pub exception_type: Option<ASLType>,

    /// The local bound to the exception, or null.
    pub local: Option<LocalSymbol>,

    /// What runs.
    pub body: BoundBlock,
}

impl BoundCatch {
    /// One handler.
    ///
    /// * `exception_type` - What it catches, or null for a bare catch.
    /// * `local` - The local bound to the exception, or null.
    /// * `body` - What runs.
    pub fn new(exception_type: Option<ASLType>, local: Option<LocalSymbol>, body: BoundBlock) -> BoundCatch {
        BoundCatch { exception_type, local, body }
    }
}

asl_object! {
    /// Guarded code.
    pub struct BoundTryData as BoundTry : BoundNodeBase {
        /// The guarded block.
        body / set_body: BoundBlock;

        /// The handlers.
        catches / set_catches: Vec<BoundCatch> = Vec::new();

        /// What runs however the block was left.
        finally_block / set_finally_block: Option<BoundBlock> = None;
    }
}

asl_object! {
    /// Nothing.
    pub struct BoundNoOpData as BoundNoOp : BoundNodeBase {}
}

asl_object! {
    /// The state machine an async function becomes.
    ///
    /// Two functions: the function the caller sees, which makes the machine, copies the arguments in and
    /// hands it to `AsyncRun.start` (the promise it returns is the function's), and `step`, the
    /// body cut at its awaits, which the run calls with itself each time the body goes on. Every parameter
    /// and local is a field, because the body stops at each await and the frame does not survive it.
    pub struct AsyncInfoData as AsyncInfo {
        /// The generated type.
        machine / set_machine: TypeSymbol;

        /// Where the body goes on from: 0 at the start, then one more for each await.
        state_field / set_state_field: FieldSymbol;

        /// The enclosing instance, when the body reads it.
        self_field / set_self_field: Option<FieldSymbol> = None;

        /// An async closure's: what its closure holds (its captures, the enclosing instance), each copied
        /// into a field of the machine when the machine is made.
        copies & copies_mut: Vec<(FieldSymbol, FieldSymbol)> = Vec::new();

        /// Whether it is a closure's invoke: the receiver is the closure, read through `copies`.
        is_closure / set_is_closure: bool = false;

        /// Every parameter and local, and the field each became.
        slots & slots_mut: Vec<BoundCapture> = Vec::new();

        /// The body, taking the run that steps it.
        step / set_step: MethodSymbol;

        /// What the promise holds: `T`, or void.
        result / set_result: ASLType;

        /// The library's `AsyncBody`, which the machine is.
        body_type / set_body_type: ASLType;

        /// `AsyncRun.start<T>`, or `startVoid`.
        start / set_start: MethodSymbol;

        /// `AsyncRun.suspend`: an await stops on a promise.
        suspend / set_suspend: MethodSymbol;

        /// `AsyncRun.resumed`: what the await went on with.
        resumed / set_resumed: MethodSymbol;

        /// `AsyncRun.finish`: a return settles the promise.
        finish / set_finish: MethodSymbol;
    }
}

impl AsyncInfo {
    /// Creates the information with every property unset (C#'s `new AsyncInfo { ... }` is this and its setters).
    #[allow(clippy::new_without_default)]
    pub fn new() -> AsyncInfo {
        AsyncInfo::from_data(AsyncInfoData::blank())
    }
}

expression_new! {
    BoundError(BoundErrorData),
    BoundLiteral(BoundLiteralData),
    BoundLocal(BoundLocalData),
    BoundParameter(BoundParameterData),
    BoundSelf(BoundSelfData),
    BoundSuper(BoundSuperData),
    BoundTypeExpression(BoundTypeExpressionData),
    BoundFieldAccess(BoundFieldAccessData),
    BoundEnumMemberAccess(BoundEnumMemberAccessData),
    BoundCall(BoundCallData),
    BoundObjectCreation(BoundObjectCreationData),
    BoundArrayCreation(BoundArrayCreationData),
    BoundArrayLength(BoundArrayLengthData),
    BoundDynamicMember(BoundDynamicMemberData),
    BoundDynamicBinary(BoundDynamicBinaryData),
    BoundDynamicMethodCall(BoundDynamicMethodCallData),
    BoundDynamicInvoke(BoundDynamicInvokeData),
    BoundDynamicIndex(BoundDynamicIndexData),
    BoundObjectSpread(BoundObjectSpreadData),
    BoundDynamicTruthy(BoundDynamicTruthyData),
    BoundStringLength(BoundStringLengthData),
    BoundStringIndex(BoundStringIndexData),
    BoundElementAccess(BoundElementAccessData),
    BoundConversion(BoundConversionData),
    BoundUnary(BoundUnaryData),
    BoundBinary(BoundBinaryData),
    BoundAssignment(BoundAssignmentData),
    BoundConditional(BoundConditionalData),
    BoundConditionalAccess(BoundConditionalAccessData),
    BoundInitializedCreation(BoundInitializedCreationData),
    BoundSwitchExpression(BoundSwitchExpressionData),
    BoundConditionalReceiver(BoundConditionalReceiverData),
    BoundSequence(BoundSequenceData),
    BoundPatternLabel(BoundPatternLabelData),
    BoundUntypedLambda(BoundUntypedLambdaData),
    BoundAwait(BoundAwaitData),
    BoundTypeof(BoundTypeofData),
    BoundTypeTest(BoundTypeTestData),
    BoundTypeCast(BoundTypeCastData),
    BoundPropertyAccess(BoundPropertyAccessData),
    BoundDefaultValue(BoundDefaultValueData),
    BoundObjectLiteral(BoundObjectLiteralData),
    BoundArrayLiteral(BoundArrayLiteralData),
    BoundMethodReference(BoundMethodReferenceData),
    BoundDelegateCreation(BoundDelegateCreationData),
    BoundDelegateCall(BoundDelegateCallData),
    BoundSpreadArgument(BoundSpreadArgumentData),
    BoundAnonymousMethod(BoundAnonymousMethodData),
}

statement_new! {
    BoundBlock(BoundBlockData),
    BoundLocalDeclaration(BoundLocalDeclarationData),
    BoundExpressionStatement(BoundExpressionStatementData),
    BoundIf(BoundIfData),
    BoundWhile(BoundWhileData),
    BoundDoWhile(BoundDoWhileData),
    BoundFor(BoundForData),
    BoundForeach(BoundForeachData),
    BoundSwitch(BoundSwitchData),
    BoundReturn(BoundReturnData),
    BoundYieldReturn(BoundYieldReturnData),
    BoundYieldBreak(BoundYieldBreakData),
    BoundBreak(BoundBreakData),
    BoundContinue(BoundContinueData),
    BoundThrow(BoundThrowData),
    BoundTry(BoundTryData),
    BoundNoOp(BoundNoOpData),
}

macro_rules! node_enum {
    (
        $(#[$m:meta])*
        $name:ident : $base:ident { $( $variant:ident($handle:ident) => $as:ident ),* $(,)? }
    ) => {
        $(#[$m])*
        #[derive(Clone, PartialEq, Eq, Hash, Debug)]
        pub enum $name {
            $(
                #[doc = concat!("A [`", stringify!($handle), "`].")]
                $variant($handle),
            )*
        }

        impl $name {
            /// What every node of this kind has.
            pub fn base(&self) -> &$base {
                match self {
                    $( $name::$variant(node) => &node.base, )*
                }
            }

            $(
                #[doc = concat!("The [`", stringify!($handle), "`], when it is one.")]
                pub fn $as(&self) -> Option<&$handle> {
                    match self {
                        $name::$variant(node) => Some(node),
                        _ => None,
                    }
                }
            )*
        }

        impl std::ops::Deref for $name {
            type Target = $base;
            fn deref(&self) -> &$base {
                self.base()
            }
        }

        $(
            impl From<$handle> for $name {
                fn from(node: $handle) -> $name {
                    $name::$variant(node)
                }
            }

            impl From<&$handle> for $name {
                fn from(node: &$handle) -> $name {
                    $name::$variant(node.clone())
                }
            }
        )*
    };
}

node_enum! {
    /// An expression, with its type settled (C#'s abstract `BoundExpression`).
    BoundExpression : BoundExpressionBase {
        Error(BoundError) => as_error,
        Literal(BoundLiteral) => as_literal,
        Local(BoundLocal) => as_local,
        Parameter(BoundParameter) => as_parameter,
        Self_(BoundSelf) => as_self,
        Super(BoundSuper) => as_super,
        TypeExpression(BoundTypeExpression) => as_type_expression,
        FieldAccess(BoundFieldAccess) => as_field_access,
        EnumMemberAccess(BoundEnumMemberAccess) => as_enum_member_access,
        Call(BoundCall) => as_call,
        ObjectCreation(BoundObjectCreation) => as_object_creation,
        ArrayCreation(BoundArrayCreation) => as_array_creation,
        ArrayLength(BoundArrayLength) => as_array_length,
        DynamicMember(BoundDynamicMember) => as_dynamic_member,
        DynamicBinary(BoundDynamicBinary) => as_dynamic_binary,
        DynamicMethodCall(BoundDynamicMethodCall) => as_dynamic_method_call,
        DynamicInvoke(BoundDynamicInvoke) => as_dynamic_invoke,
        DynamicIndex(BoundDynamicIndex) => as_dynamic_index,
        ObjectSpread(BoundObjectSpread) => as_object_spread,
        DynamicTruthy(BoundDynamicTruthy) => as_dynamic_truthy,
        StringLength(BoundStringLength) => as_string_length,
        StringIndex(BoundStringIndex) => as_string_index,
        ElementAccess(BoundElementAccess) => as_element_access,
        Conversion(BoundConversion) => as_conversion,
        Unary(BoundUnary) => as_unary,
        Binary(BoundBinary) => as_binary,
        Assignment(BoundAssignment) => as_assignment,
        Conditional(BoundConditional) => as_conditional,
        ConditionalAccess(BoundConditionalAccess) => as_conditional_access,
        InitializedCreation(BoundInitializedCreation) => as_initialized_creation,
        SwitchExpression(BoundSwitchExpression) => as_switch_expression,
        ConditionalReceiver(BoundConditionalReceiver) => as_conditional_receiver,
        Sequence(BoundSequence) => as_sequence,
        PatternLabel(BoundPatternLabel) => as_pattern_label,
        UntypedLambda(BoundUntypedLambda) => as_untyped_lambda,
        Await(BoundAwait) => as_await,
        Typeof(BoundTypeof) => as_typeof,
        TypeTest(BoundTypeTest) => as_type_test,
        TypeCast(BoundTypeCast) => as_type_cast,
        PropertyAccess(BoundPropertyAccess) => as_property_access,
        DefaultValue(BoundDefaultValue) => as_default_value,
        ObjectLiteral(BoundObjectLiteral) => as_object_literal,
        ArrayLiteral(BoundArrayLiteral) => as_array_literal,
        MethodReference(BoundMethodReference) => as_method_reference,
        DelegateCreation(BoundDelegateCreation) => as_delegate_creation,
        DelegateCall(BoundDelegateCall) => as_delegate_call,
        SpreadArgument(BoundSpreadArgument) => as_spread_argument,
        AnonymousMethod(BoundAnonymousMethod) => as_anonymous_method,
    }
}

impl BoundExpression {
    /// True when this or its type failed to bind.
    ///
    /// Checked before reporting anything about an expression, so one unresolved name produces one
    /// diagnostic instead of one per operation performed on it.
    pub fn is_error(&self) -> bool {
        matches!(self, BoundExpression::Error(_)) || self.type_or_none().is_some_and(|t| t.is_error())
    }

    /// True when it reads through a read-only reference: an `in` parameter, a `ref final` local, or a field of a
    /// struct reached through one. Neither it nor a field of it is written, and a method called on it runs on a copy.
    pub fn is_read_only_reference(&self) -> bool {
        match self {
            BoundExpression::Parameter(parameter) => parameter.parameter().mode() == ParameterMode::In,
            BoundExpression::Local(local) => local.local().is_ref_final(),
            BoundExpression::FieldAccess(access) => {
                access.target().is_some_and(|inner| inner.is_struct() && inner.is_read_only_reference())
            }
            _ => false,
        }
    }

    /// True when its type is a struct.
    pub fn is_struct(&self) -> bool {
        self.type_or_none().and_then(|t| t.as_aggregate()).is_some_and(|a| a.definition().aggregate_kind() == AggregateKind::Struct)
    }
}

node_enum! {
    /// A statement (C#'s abstract `BoundStatement`).
    BoundStatement : BoundNodeBase {
        Block(BoundBlock) => as_block,
        LocalDeclaration(BoundLocalDeclaration) => as_local_declaration,
        ExpressionStatement(BoundExpressionStatement) => as_expression_statement,
        If(BoundIf) => as_if,
        While(BoundWhile) => as_while,
        DoWhile(BoundDoWhile) => as_do_while,
        For(BoundFor) => as_for,
        Foreach(BoundForeach) => as_foreach,
        Switch(BoundSwitch) => as_switch,
        Return(BoundReturn) => as_return,
        YieldReturn(BoundYieldReturn) => as_yield_return,
        YieldBreak(BoundYieldBreak) => as_yield_break,
        Break(BoundBreak) => as_break,
        Continue(BoundContinue) => as_continue,
        Throw(BoundThrow) => as_throw,
        Try(BoundTry) => as_try,
        NoOp(BoundNoOp) => as_no_op,
    }
}

/// A node of the tree the binder produces (C#'s abstract `BoundNode`): an expression or a statement.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum BoundNode {
    /// An expression.
    Expression(BoundExpression),

    /// A statement.
    Statement(BoundStatement),
}

impl BoundNode {
    /// Where the syntax it came from sits.
    pub fn span(&self) -> Span {
        match self {
            BoundNode::Expression(expression) => expression.span(),
            BoundNode::Statement(statement) => statement.span(),
        }
    }

    /// Sets `span`.
    pub fn set_span(&self, value: Span) {
        match self {
            BoundNode::Expression(expression) => expression.set_span(value),
            BoundNode::Statement(statement) => statement.set_span(value),
        }
    }
}

impl From<BoundExpression> for BoundNode {
    fn from(expression: BoundExpression) -> BoundNode {
        BoundNode::Expression(expression)
    }
}

impl From<BoundStatement> for BoundNode {
    fn from(statement: BoundStatement) -> BoundNode {
        BoundNode::Statement(statement)
    }
}
