//! Choices: a diagnostic's file is an `Option<Rc<SourceFile>>`, compared by identity as the C#
//! does. [`DiagnosticBag::report`] and [`DiagnosticBag::error`] hand back `&mut Vec<Note>` (the C#
//! returns the diagnostic's own notes list, a reference); a silenced or repeated report hands back
//! a scratch list the bag clears each time (`discarded`, the one field the C# has no need of).
//! Overloads take distinct names: `report_with_fix` (Report with a fix), `silence_category`
//! (Silence of a category). `Environment.NewLine` is [`NEW_LINE`]. `DiagTable.TryParse`'s out
//! parameter is its `Option` result.

use std::collections::HashSet;
use std::fmt;
use std::rc::Rc;
use std::sync::OnceLock;

use crate::source::{LineColumn, SourceFile, Span};

/// What `Environment.NewLine` is where this runs.
pub const NEW_LINE: &str = if cfg!(windows) { "\r\n" } else { "\n" };

/// An enum that knows its members and their names (`ToString`), as a C# enum does.
///
/// Every member is listed in `ALL` in declaration order, so `ALL[i]` is the member whose value is
/// `i` (the C# casts an index to the enum); `name()` is the member's name, or the text given with
/// `as "..."` where the name is not a Rust identifier (`TokenKind::Self_`). The default is the first
/// member, C#'s `default` of an enum whose first member is zero.
#[macro_export]
#[doc(hidden)]
macro_rules! asl_named_enum {
    (@text $variant:ident $text:literal) => { $text };
    (@text $variant:ident) => { stringify!($variant) };
    (
        $(#[$meta:meta])*
        $vis:vis enum $name:ident : $repr:ident {
            $( $(#[$vmeta:meta])* $variant:ident $(as $text:literal)? ),* $(,)?
        }
    ) => {
        $(#[$meta])*
        #[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
        #[repr($repr)]
        $vis enum $name {
            $( $(#[$vmeta])* $variant, )*
        }

        impl $name {
            /// Every member, in declaration order: `ALL[i]` is the member whose value is `i`.
            pub const ALL: &'static [$name] = &[$($name::$variant,)*];

            /// The member's name, as the C#'s `ToString` gives it.
            pub fn name(self) -> &'static str {
                match self {
                    $( $name::$variant => $crate::asl_named_enum!(@text $variant $($text)?), )*
                }
            }

            /// The member whose value is `index`, if there is one.
            pub fn from_index(index: usize) -> Option<$name> {
                Self::ALL.get(index).copied()
            }
        }

        impl Default for $name {
            fn default() -> $name {
                Self::ALL[0]
            }
        }

        impl ::std::fmt::Display for $name {
            fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
                f.write_str(self.name())
            }
        }
    };
}

crate::asl_named_enum! {
    /// How bad a diagnostic is.
    pub enum Severity: i32 {
        /// Worth saying; compilation continues and succeeds.
        Warning,

        /// Compilation continues so more can be reported, but it will not succeed.
        Error,

        /// Nothing further can be attempted.
        Fatal,
    }
}

crate::asl_named_enum! {
    /// Which phase a diagnostic belongs to.
    ///
    /// The first half of the code a reader sees, and the unit a whole class of warnings is silenced by.
    pub enum DiagCategory: i32 {

        /// Turning characters into tokens.
        Lex,

        /// Turning tokens into syntax.
        Parse,

        /// Deciding what a name refers to.
        Name,

        /// Deciding what an expression means once names are known.
        Type,

        /// Generating and verifying bytecode.
        Il,

        /// Instantiating a generic.
        Generic,

        /// What control reaches, and in what order.
        Flow,

        /// Reading files and running the compilation.
        Build,

        /// A fault in the compiler itself.
        Internal,

        /// Code that runs but is bad: what a linter says (`Semantics.Linter`).
        Lint,
    }
}

crate::asl_named_enum! {
    /// What went wrong, as a code rather than a string.
    ///
    /// A stable identifier per problem, so a test can assert which diagnostic came out without matching
    /// prose, and so wording can be improved without breaking anything. The name is never reused for a
    /// different meaning: a suppression written against one release must not quietly start silencing
    /// something else in the next.
    pub enum DiagId: i32 {

        /// No diagnostic.
        None,

        /// A character that begins no token.
        UnexpectedCharacter,



        /// A block comment with no closing delimiter.
        UnterminatedComment,



        /// A backslash sequence the language does not define.
        InvalidEscape,

        /// A numeric literal that does not parse.
        MalformedNumber,

        /// A number too large for any integer type.
        NumberOutOfRange,









        /// The same modifier written twice.
        DuplicateModifier,



        /// Two access modifiers on one declaration.
        ConflictingAccess,



        /// One accessor with a body and one without.
        MixedAutoAccessor,

        /// An automatic property that can be written and not read.
        WriteOnlyAuto,







        /// A static type used as a value.
        StaticTypeUsed,


        /// A member that needs a body and has none.
        MissingBody,



        /// A varargs parameter that is not the last one.
        VarargsNotLast,



        /// Two members of the same signature in one type.
        DuplicateMember,

        /// Two parameters of the same name.
        DuplicateParameter,



        /// `await` outside an `async` function.
        AwaitOutsideAsync,


        /// A hexadecimal constant that no longer fits its apparent width.
        BitPatternWidened,

        /// An `async` function that does not return a `Promise`.
        AsyncNotPromise,


        /// `await` where the state machine cannot stop (inside `?.`, a `do` test...).
        AwaitNotHere,


        /// An import of a module nothing declares.
        UnknownModule,

        /// A name that resolves to nothing.
        UnknownName,

        /// A member the type does not have.
        UnknownMember,

        /// A member that exists and may not be named from here.
        Inaccessible,



        /// Two locals of the same name in one scope.
        DuplicateLocal,

        /// A base that is not a class.
        BaseNotClass,

        /// A type that reaches itself through its base list.
        CyclicBase,

        /// Extending a type marked `final`.
        ExtendsFinal,

        /// An interface list naming something else.
        NotAnInterface,

        /// A struct with a base type.
        StructHasBase,

        /// An abstract member in a type that is not abstract.
        AbstractInConcrete,

        /// An inherited abstract member left unimplemented.
        NotImplemented,

        /// Creating an instance of an abstract type.
        NewAbstract,

        /// A virtual member nothing outside the type could override.
        PrivateVirtual,

        /// An override less visible than what it replaces.
        OverrideAccess,

        /// A type argument that does not satisfy its constraint.
        ConstraintNotMet,

        /// Throwing or catching something that is not an exception.
        NotAnException,


        /// A static member on an interface.
        StaticOnInterface,
        BodyInInterface,


        /// `void` where a real type is required.
        VoidNotAllowed,

        /// An enum backed by something that is not an integer.
        BadEnumBacking,

        /// No conversion exists between two types.
        CannotConvert,

        /// A conversion that exists but has to be asked for.
        NeedsCast,

        /// Assigning to something that is not storage.
        NotAssignable,

        /// A condition that is not a `bool`.
        ConditionNotBool,

        /// An operator the operand types do not define.
        NoSuchOperator,

        /// Calling something that is not a method.
        NotCallable,

        /// No overload accepts these arguments.
        NoMatchingOverload,

        /// Two overloads accept these arguments equally well.
        AmbiguousCall,

        /// A static member reached through an instance.
        StaticThroughInstance,

        /// An instance member reached through a type.
        InstanceThroughType,

        /// `self` in a static context.
        SelfInStatic,

        /// `super` where there is no base.
        SuperWithoutBase,

        /// Indexing something with no indexer.
        NotIndexable,

        /// `foreach` over something that cannot be iterated.
        NotEnumerable,

        /// `using` on something with nothing to close.
        NotDisposable,

        /// A destructuring pattern the value does not fit.
        BadDestructure,

        /// A `ref` argument that is not storage.
        RefArgNotVariable,

        /// An argument passed in a mode the parameter does not declare.
        RefModeMismatch,

        /// Returning a value from a method that returns nothing.
        ReturnValueInVoid,

        /// Returning nothing from a method that returns something.
        MissingReturnValue,







        /// A handler whose signature does not match its signal.
        HandlerMismatch,


        /// The wrong number of type arguments.
        TypeArgumentCount,


        /// A path out of a method that returns nothing.
        NotAllPathsReturn,

        /// An `out` parameter left unassigned on some path.
        OutNotAssigned,

        /// `break` with nothing to break out of.
        BreakOutsideLoop,

        /// `continue` with no loop.
        ContinueOutsideLoop,


        /// An iterator that does not return an iterable.
        BadIteratorReturn,

        /// `return` with a value inside an iterator.
        IteratorReturnValue,

        /// A bare `throw` outside a catch.
        RethrowOutsideCatch,

        /// Writing to a variable after a closure captured it.
        CapturedReassigned,



        /// Assigning a method to something that is not a delegate.
        NotADelegate,



        /// A bug in the compiler.
        InternalError,

        /// A token the grammar does not allow here.
        UnexpectedToken,

        /// Two declarations of the same name in one scope.
        DuplicateDeclaration,

        /// A name that resolves to nothing.
        UnresolvedName,

        /// A string or character literal with no closing quote.
        UnterminatedLiteral,

        /// A character literal holding none, or more than one, character.
        MalformedCharLiteral,

        /// A raw string over several lines with text beside its opening or closing quotes.
        RawStringLines,

        /// A value the compiler must know and cannot work out.
        NotConstant,

        /// An access, `static` or `extern` modifier on a function outside any class.
        ModifierOutsideClass,

        /// An expression used as a statement that does nothing: its value is thrown away.
        NotAStatement,

        /// `override` on a method no base class has as `virtual`, `abstract` or `override`.
        NothingToOverride,

        /// A choice nested in a choice (`a ? b : c ? d : e`).
        NestedTernary,

        /// A local variable declared and never read.
        UnusedLocal,

        /// A name imported and never used.
        UnusedImport,

        /// A statement after a return, throw, break or continue in its block.
        Unreachable,

        /// An `else` after an `if` whose branch always returns.
        ElseAfterReturn,

        /// A hook called under a condition, in a loop, in a callback or after an early return.
        HookPosition,

        /// A hook called in a function that is neither a component nor a hook.
        HookOutsideComponent,

        /// A hook's dependencies leave out what its function reads of the component.
        HookMissingDeps,

        /// A hook's dependencies name what its function does not read, or what never changes.
        HookExtraDeps,

        /// A function written in an element's handler attribute (made anew every render).
        InlineHandler,

        /// A style of constants written in an element instead of a style sheet.
        InlineStyle,

        /// A hook called in an element's attribute (worked out when the element is made, in its own render).
        HookInAttribute,

        /// An attribute naming no class that extends Attribute.
        UnknownAttribute,

        /// A variable with no type written read in its own initializer (`const id = setInterval(() => clearInterval(id));`).
        ReadInOwnInitializer,

        /// An attribute given a value that is no constant.
        BadAttributeArgument,

        /// A struct whose fields hold the struct itself by value, directly or through other structs.
        StructInItself,

        /// A use of what is marked `@Obsolete`.
        ObsoleteUse,
        FormatArguments,
        UnusedResult,
        NotAwaited,
        SelfAssignment,
        SelfComparison,
        UnusedPrivate,
        IntegerDivision,
    }
}

/// What one [`DiagId`] is: its code, and how bad it is by default.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct DiagInfo {
    /// Which problem.
    pub id: DiagId,

    /// Which phase it belongs to.
    pub category: DiagCategory,

    /// The second half of its code.
    pub name: &'static str,

    /// How bad it is when nothing has been configured.
    pub default_severity: Severity,

    /// Its number (401 for ASL401), written in the table: its category's hundred, never reused.
    pub number: i32,
}

impl DiagInfo {
    /// Its number as a reader sees it, such as `ASL301`.
    ///
    /// By hundreds, a category each, as HTTP's codes are: 000 build and files, 100 lexing, 200 parsing,
    /// 300 names, 400 types, 500 generics, 600 flow, 700 bytecode, 800 faults at run time (an
    /// `ASLException`'s `Code`), 900 the compiler's own. Written in the table beside the diagnostic: one
    /// taken out leaves its number unused, and nothing else moves.
    pub fn number3(&self) -> String {
        format!("ASL{:03}", self.number)
    }

    /// The code a reader sees and a suppression names, such as `lex/invalid-escape`.
    ///
    /// A name rather than a number, so a suppression reads itself, the code can be found by searching
    /// this file, and two branches adding a diagnostic do not both take the next free number.
    pub fn code(&self) -> String {
        format!("{}/{}", self.category.name().to_lowercase(), self.name)
    }

    /// Creates a row.
    pub fn new(id: DiagId, category: DiagCategory, name: &'static str, default_severity: Severity, number: i32) -> DiagInfo {
        DiagInfo { id, category, name, default_severity, number }
    }
}

/// Everything the compiler can say about a program.
///
/// One row per [`DiagId`], in one place, so that adding a diagnostic is adding a line and
/// the set can be read end to end. [`DiagTable::of`] indexes it directly rather than searching.
pub struct DiagTable;

static ROWS: OnceLock<Vec<DiagInfo>> = OnceLock::new();

impl DiagTable {
    fn rows() -> &'static [DiagInfo] {
        ROWS.get_or_init(DiagTable::build)
    }

    /// Every diagnostic there is.
    pub fn all() -> &'static [DiagInfo] {
        DiagTable::rows()
    }

    /// Looks up what a diagnostic is.
    pub fn of(id: DiagId) -> DiagInfo {
        let rows = DiagTable::rows();
        if (id as usize) < rows.len() {
            rows[id as usize]
        } else {
            rows[DiagId::InternalError as usize]
        }
    }

    /// Resolves a code back to its identifier.
    ///
    /// * `code` - A code such as `lex/invalid-escape`.
    ///
    /// None for a code nothing declares (the C#'s false), so a typo in a command-line flag is
    /// reported instead of silently silencing nothing.
    pub fn try_parse(code: &str) -> Option<DiagId> {
        DiagTable::rows().iter().find(|row| row.code().eq_ignore_ascii_case(code)).map(|row| row.id)
    }

    fn build() -> Vec<DiagInfo> {
        let table: &[(DiagId, DiagCategory, i32, &'static str, Severity)] = &[
            (DiagId::UnexpectedCharacter, DiagCategory::Lex, 101, "unexpected-character", Severity::Error),
            (DiagId::UnterminatedComment, DiagCategory::Lex, 104, "unterminated-comment", Severity::Error),
            (DiagId::InvalidEscape, DiagCategory::Lex, 107, "invalid-escape", Severity::Error),
            (DiagId::MalformedNumber, DiagCategory::Lex, 108, "malformed-number", Severity::Error),
            (DiagId::NumberOutOfRange, DiagCategory::Lex, 109, "number-out-of-range", Severity::Error),
            (DiagId::UnterminatedLiteral, DiagCategory::Lex, 112, "unterminated-literal", Severity::Error),
            (DiagId::MalformedCharLiteral, DiagCategory::Lex, 113, "malformed-char", Severity::Error),
            (DiagId::RawStringLines, DiagCategory::Lex, 114, "raw-string-lines", Severity::Error),
            (DiagId::DuplicateModifier, DiagCategory::Parse, 207, "duplicate-modifier", Severity::Error),
            (DiagId::ConflictingAccess, DiagCategory::Parse, 210, "conflicting-access", Severity::Error),
            (DiagId::MixedAutoAccessor, DiagCategory::Parse, 213, "mixed-auto-accessor", Severity::Error),
            (DiagId::WriteOnlyAuto, DiagCategory::Parse, 214, "write-only-auto", Severity::Error),
            (DiagId::MissingBody, DiagCategory::Parse, 221, "missing-body", Severity::Error),
            (DiagId::VarargsNotLast, DiagCategory::Parse, 224, "varargs-not-last", Severity::Error),
            (DiagId::StaticOnInterface, DiagCategory::Parse, 226, "static-on-interface", Severity::Error),
            (DiagId::BodyInInterface, DiagCategory::Parse, 228, "body-in-interface", Severity::Error),
            (DiagId::UnexpectedToken, DiagCategory::Parse, 227, "unexpected-token", Severity::Error),
            (DiagId::DuplicateMember, DiagCategory::Name, 303, "duplicate-member", Severity::Error),
            (DiagId::DuplicateParameter, DiagCategory::Name, 304, "duplicate-parameter", Severity::Error),
            (DiagId::UnknownModule, DiagCategory::Name, 308, "unknown-module", Severity::Error),
            (DiagId::UnknownName, DiagCategory::Name, 309, "unknown-name", Severity::Error),
            (DiagId::UnknownMember, DiagCategory::Name, 310, "unknown-member", Severity::Error),
            (DiagId::Inaccessible, DiagCategory::Name, 311, "inaccessible", Severity::Error),
            (DiagId::DuplicateLocal, DiagCategory::Name, 313, "duplicate-local", Severity::Error),
            (DiagId::DuplicateDeclaration, DiagCategory::Name, 316, "duplicate-declaration", Severity::Error),
            (DiagId::UnresolvedName, DiagCategory::Name, 317, "unresolved-name", Severity::Error),
            (DiagId::ModifierOutsideClass, DiagCategory::Name, 318, "modifier-outside-class", Severity::Error),
            (DiagId::UnknownAttribute, DiagCategory::Name, 319, "unknown-attribute", Severity::Error),
            (DiagId::ReadInOwnInitializer, DiagCategory::Name, 320, "read-in-own-initializer", Severity::Error),
            (DiagId::StaticTypeUsed, DiagCategory::Type, 401, "static-type-used", Severity::Error),
            (DiagId::AwaitOutsideAsync, DiagCategory::Type, 402, "await-outside-async", Severity::Error),
            (DiagId::BitPatternWidened, DiagCategory::Type, 404, "bit-pattern-widened", Severity::Warning),
            (DiagId::AsyncNotPromise, DiagCategory::Type, 405, "async-not-promise", Severity::Error),
            (DiagId::AwaitNotHere, DiagCategory::Type, 406, "await-not-here", Severity::Error),
            (DiagId::BaseNotClass, DiagCategory::Type, 408, "base-not-class", Severity::Error),
            (DiagId::CyclicBase, DiagCategory::Type, 409, "cyclic-base", Severity::Error),
            (DiagId::ExtendsFinal, DiagCategory::Type, 410, "extends-final", Severity::Error),
            (DiagId::NotAnInterface, DiagCategory::Type, 411, "not-an-interface", Severity::Error),
            (DiagId::StructHasBase, DiagCategory::Type, 412, "struct-has-base", Severity::Error),
            (DiagId::AbstractInConcrete, DiagCategory::Type, 413, "abstract-in-concrete", Severity::Error),
            (DiagId::NotImplemented, DiagCategory::Type, 414, "not-implemented", Severity::Error),
            (DiagId::NewAbstract, DiagCategory::Type, 415, "new-abstract", Severity::Error),
            (DiagId::PrivateVirtual, DiagCategory::Type, 416, "private-virtual", Severity::Error),
            (DiagId::OverrideAccess, DiagCategory::Type, 417, "override-access", Severity::Error),
            (DiagId::ConstraintNotMet, DiagCategory::Type, 418, "constraint-not-met", Severity::Error),
            (DiagId::NotAnException, DiagCategory::Type, 419, "not-an-exception", Severity::Error),
            (DiagId::VoidNotAllowed, DiagCategory::Type, 421, "void-not-allowed", Severity::Error),
            (DiagId::BadEnumBacking, DiagCategory::Type, 422, "bad-enum-backing", Severity::Error),
            (DiagId::CannotConvert, DiagCategory::Type, 423, "cannot-convert", Severity::Error),
            (DiagId::NeedsCast, DiagCategory::Type, 424, "needs-cast", Severity::Error),
            (DiagId::NotAssignable, DiagCategory::Type, 425, "not-assignable", Severity::Error),
            (DiagId::ConditionNotBool, DiagCategory::Type, 426, "condition-not-bool", Severity::Error),
            (DiagId::NoSuchOperator, DiagCategory::Type, 427, "no-such-operator", Severity::Error),
            (DiagId::NotCallable, DiagCategory::Type, 428, "not-callable", Severity::Error),
            (DiagId::NoMatchingOverload, DiagCategory::Type, 429, "no-matching-overload", Severity::Error),
            (DiagId::AmbiguousCall, DiagCategory::Type, 430, "ambiguous-call", Severity::Error),
            (DiagId::StaticThroughInstance, DiagCategory::Type, 431, "static-through-instance", Severity::Error),
            (DiagId::InstanceThroughType, DiagCategory::Type, 432, "instance-through-type", Severity::Error),
            (DiagId::SelfInStatic, DiagCategory::Type, 433, "self-in-static", Severity::Error),
            (DiagId::SuperWithoutBase, DiagCategory::Type, 434, "super-without-base", Severity::Error),
            (DiagId::NotIndexable, DiagCategory::Type, 435, "not-indexable", Severity::Error),
            (DiagId::NotEnumerable, DiagCategory::Type, 436, "not-enumerable", Severity::Error),
            (DiagId::NotDisposable, DiagCategory::Type, 437, "not-disposable", Severity::Error),
            (DiagId::BadDestructure, DiagCategory::Type, 438, "bad-destructure", Severity::Error),
            (DiagId::RefArgNotVariable, DiagCategory::Type, 439, "ref-arg-not-variable", Severity::Error),
            (DiagId::RefModeMismatch, DiagCategory::Type, 440, "ref-mode-mismatch", Severity::Error),
            (DiagId::ReturnValueInVoid, DiagCategory::Type, 441, "return-value-in-void", Severity::Error),
            (DiagId::MissingReturnValue, DiagCategory::Type, 442, "missing-return-value", Severity::Error),
            (DiagId::HandlerMismatch, DiagCategory::Type, 448, "handler-mismatch", Severity::Error),
            (DiagId::NotADelegate, DiagCategory::Type, 449, "not-a-delegate", Severity::Error),
            (DiagId::NotConstant, DiagCategory::Type, 450, "not-constant", Severity::Error),
            (DiagId::NotAStatement, DiagCategory::Type, 451, "not-a-statement", Severity::Error),
            (DiagId::NothingToOverride, DiagCategory::Type, 452, "nothing-to-override", Severity::Error),
            (DiagId::BadAttributeArgument, DiagCategory::Type, 453, "bad-attribute-argument", Severity::Error),
            (DiagId::StructInItself, DiagCategory::Type, 454, "struct-in-itself", Severity::Error),
            (DiagId::TypeArgumentCount, DiagCategory::Generic, 501, "type-argument-count", Severity::Error),
            (DiagId::NotAllPathsReturn, DiagCategory::Flow, 601, "not-all-paths-return", Severity::Error),
            (DiagId::OutNotAssigned, DiagCategory::Flow, 602, "out-not-assigned", Severity::Error),
            (DiagId::BreakOutsideLoop, DiagCategory::Flow, 603, "break-outside-loop", Severity::Error),
            (DiagId::ContinueOutsideLoop, DiagCategory::Flow, 604, "continue-outside-loop", Severity::Error),
            (DiagId::BadIteratorReturn, DiagCategory::Flow, 606, "bad-iterator-return", Severity::Error),
            (DiagId::IteratorReturnValue, DiagCategory::Flow, 607, "iterator-return-value", Severity::Error),
            (DiagId::RethrowOutsideCatch, DiagCategory::Flow, 608, "rethrow-outside-catch", Severity::Error),
            (DiagId::CapturedReassigned, DiagCategory::Flow, 609, "captured-reassigned", Severity::Error),
            (DiagId::NestedTernary, DiagCategory::Lint, 801, "nested-ternary", Severity::Warning),
            (DiagId::UnusedLocal, DiagCategory::Lint, 802, "unused-local", Severity::Warning),
            (DiagId::UnusedImport, DiagCategory::Lint, 803, "unused-import", Severity::Warning),
            (DiagId::Unreachable, DiagCategory::Lint, 804, "unreachable", Severity::Warning),
            (DiagId::ElseAfterReturn, DiagCategory::Lint, 805, "else-after-return", Severity::Warning),
            (DiagId::HookPosition, DiagCategory::Lint, 806, "hook-position", Severity::Error),
            (DiagId::HookOutsideComponent, DiagCategory::Lint, 807, "hook-outside-component", Severity::Error),
            (DiagId::HookMissingDeps, DiagCategory::Lint, 808, "hook-missing-deps", Severity::Warning),
            (DiagId::HookExtraDeps, DiagCategory::Lint, 809, "hook-extra-deps", Severity::Warning),
            (DiagId::InlineHandler, DiagCategory::Lint, 810, "inline-handler", Severity::Warning),
            (DiagId::InlineStyle, DiagCategory::Lint, 811, "inline-style", Severity::Warning),
            (DiagId::HookInAttribute, DiagCategory::Lint, 812, "hook-in-attribute", Severity::Warning),
            (DiagId::ObsoleteUse, DiagCategory::Lint, 813, "obsolete", Severity::Warning),
            (DiagId::FormatArguments, DiagCategory::Lint, 814, "format-arguments", Severity::Warning),
            (DiagId::UnusedResult, DiagCategory::Lint, 815, "unused-result", Severity::Warning),
            (DiagId::NotAwaited, DiagCategory::Lint, 816, "not-awaited", Severity::Warning),
            (DiagId::SelfAssignment, DiagCategory::Lint, 817, "self-assignment", Severity::Warning),
            (DiagId::SelfComparison, DiagCategory::Lint, 818, "self-comparison", Severity::Warning),
            (DiagId::UnusedPrivate, DiagCategory::Lint, 819, "unused-private", Severity::Warning),
            (DiagId::IntegerDivision, DiagCategory::Lint, 820, "integer-division", Severity::Warning),
            (DiagId::None, DiagCategory::Internal, 901, "none", Severity::Error),
            (DiagId::InternalError, DiagCategory::Internal, 903, "compiler-bug", Severity::Fatal),
        ];

        let mut rows: Vec<Option<DiagInfo>> = vec![None; table.len()];
        let mut numbers = HashSet::new();
        for &(id, category, number, name, severity) in table {
            if rows[id as usize].is_some() || !numbers.insert(number) || number / 100 != DiagTable::hundred(category) {
                panic!("diagnostic {}: listed twice, its number {} taken, or outside its category's hundred", id, number);
            }

            rows[id as usize] = Some(DiagInfo::new(id, category, name, severity, number));
        }

        rows.into_iter().map(|row| row.expect("a diagnostic is missing from the table")).collect()
    }

    // Each category's hundred: ASL101 is lexing's first
    fn hundred(category: DiagCategory) -> i32 {
        match category {
            DiagCategory::Build => 0,
            DiagCategory::Lex => 1,
            DiagCategory::Parse => 2,
            DiagCategory::Name => 3,
            DiagCategory::Type => 4,
            DiagCategory::Generic => 5,
            DiagCategory::Flow => 6,
            DiagCategory::Il => 7,
            DiagCategory::Lint => 8,
            _ => 9,
        }
    }
}

/// Extra context hung off a diagnostic.
///
/// A note **with** a span renders as its own located line, which is what makes a failed overload
/// readable — one line per candidate saying why that one did not fit. A note without one renders as a
/// trailing line, which is where a suggested spelling goes.
#[derive(Clone, Debug)]
pub struct Note {
    /// Where it points, or the empty span for a note with no location.
    pub span: Span,

    /// What it adds.
    pub message: String,

    /// The file it points into, when it is not the one the diagnostic is in.
    pub file: Option<Rc<SourceFile>>,
}

impl Note {
    /// Creates a note (in the diagnostic's own file).
    pub fn new(span: Span, message: impl Into<String>) -> Note {
        Note { span, message: message.into(), file: None }
    }
}

/// A change to a file's text: what is between a span's ends replaced by a text (empty: taken out).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct TextEdit {
    /// What is replaced.
    pub span: Span,

    /// What it becomes.
    pub text: String,
}

impl TextEdit {
    /// Creates an edit.
    pub fn new(span: Span, text: impl Into<String>) -> TextEdit {
        TextEdit { span, text: text.into() }
    }

    /// A file's text with edits made (each said once; one that overlaps another already made is left out).
    pub fn apply(text: &str, edits: impl IntoIterator<Item = TextEdit>) -> String {
        let mut sorted: Vec<TextEdit> = Vec::new();
        for edit in edits {
            if !sorted.contains(&edit) {
                sorted.push(edit);
            }
        }

        sorted.sort_by(|a, b| b.span.start.cmp(&a.span.start).then(b.span.end.cmp(&a.span.end)));
        let mut result = String::from(text);
        let mut below = i32::MAX;
        for change in sorted {
            if change.span.end > below || change.span.start < 0 || change.span.end > text.len() as i32 {
                continue;
            }

            let (start, end) = (change.span.start as usize, change.span.end.max(change.span.start) as usize);
            if !result.is_char_boundary(start) || !result.is_char_boundary(end) {
                continue;
            }

            result.replace_range(start..end, &change.text);
            below = change.span.start;
        }

        result
    }
}

/// One problem, where it is, and what to say about it.
#[derive(Clone, Debug)]
pub struct Diagnostic {
    /// Which problem.
    pub id: DiagId,

    /// How bad.
    pub severity: Severity,

    /// Where in the file.
    pub span: Span,

    /// What to tell the reader.
    pub message: String,

    /// What is hung off it.
    pub notes: Vec<Note>,

    /// What mends it, when the compiler is sure (an unused import taken out, unreachable code deleted): the
    /// edits to its file; none when it cannot say.
    pub fix: Vec<TextEdit>,

    /// The file it points into.
    ///
    /// Carried on the diagnostic rather than assumed by whoever prints it, because a compilation
    /// holds many files and a span is only an offset — the same offset means a different line in
    /// each one. None only for the reports that have no location at all, such as an unreadable file.
    pub file: Option<Rc<SourceFile>>,
}

impl Diagnostic {
    /// The code a reader sees, such as `type/cannot-convert`.
    pub fn code(&self) -> String {
        DiagTable::of(self.id).code()
    }

    /// Its number, such as `ASL401` (see [`DiagInfo::number3`]).
    pub fn number(&self) -> String {
        DiagTable::of(self.id).number3()
    }

    /// Creates a diagnostic with no notes, no fix and no file.
    pub fn new(id: DiagId, severity: Severity, span: Span, message: impl Into<String>) -> Diagnostic {
        Diagnostic { id, severity, span, message: message.into(), notes: Vec::new(), fix: Vec::new(), file: None }
    }

    /// Renders the diagnostic against its file.
    ///
    /// * `file` - The file it came from (its own file wins when it has one).
    ///
    /// Returns a line a person can act on.
    pub fn format(&self, file: Option<&SourceFile>) -> String {
        let file: Option<&SourceFile> = self.file.as_deref().or(file);
        let Some(file) = file else {
            return format!("{}: {} [{}]", self.severity.name().to_lowercase(), self.message, self.code());
        };

        let position = file.position_of(self.span.start);
        let kind = match self.severity {
            Severity::Warning => "warning",
            Severity::Fatal => "fatal",
            _ => "error",
        };

        let mut text = format!(
            "{}({},{}): {} {}: {} [{}]",
            file.name(),
            position.line,
            position.column,
            kind,
            self.number(),
            self.message,
            self.code()
        );

        // The line itself, and under it where: what a reader looks for first
        if let Some(excerpt) = Diagnostic::excerpt(file, self.span, position) {
            text.push_str(NEW_LINE);
            text.push_str(&excerpt);
        }

        for note in &self.notes {
            if note.span.length() == 0 && note.span.start == 0 {
                text.push_str(NEW_LINE);
                text.push_str("  = ");
                text.push_str(&note.message);
                continue;
            }

            let note_file: &SourceFile = note.file.as_deref().unwrap_or(file);
            let at = note_file.position_of(note.span.start);
            text.push_str(NEW_LINE);
            text.push_str(&format!("  {}({},{}): note: {}", note_file.name(), at.line, at.column, note.message));
        }

        text
    }

    // The source line a span starts on, numbered, with carets under the span (to the line's end)
    fn excerpt(file: &SourceFile, span: Span, position: LineColumn) -> Option<String> {
        let text: &str = file.text();
        let mut start = span.start.clamp(0, text.len() as i32) as usize;
        while start > 0 && !text.is_char_boundary(start) {
            start -= 1;
        }

        // The last '\n' at or before start - 1
        let search = start.saturating_sub(1);
        let mut line_start = text.as_bytes()[..(search + 1).min(text.len())]
            .iter()
            .rposition(|&b| b == b'\n')
            .map_or(0, |i| i + 1);
        if start == 0 {
            line_start = 0;
        }

        let line_end = text[start..].find('\n').map_or(text.len(), |i| start + i);
        let line = text[line_start..line_end.max(line_start)].trim_end_matches('\r');
        if line.trim().is_empty() {
            return None;
        }

        // Columns and widths in characters of the line
        let line_chars: Vec<char> = line.chars().collect();
        let column_bytes = start.saturating_sub(line_start).min(line.len());
        let column = line.get(..column_bytes).map_or(0, |s| s.chars().count());
        let span_end = (span.end.clamp(0, text.len() as i32) as usize).max(start);
        let span_chars = text.get(start..span_end).map_or(span.length().max(0) as usize, |s| s.chars().count()) as i64;
        let room = (line_chars.len() as i64 - column as i64).max(1);
        let width = span_chars.clamp(1, room) as usize;
        let gutter = position.line.to_string();
        let pad = " ".repeat(gutter.len());
        let mut marker = String::new();
        for &c in line_chars.iter().take(column) {
            marker.push(if c == '\t' { '\t' } else { ' ' });
        }

        marker.push_str(&"^".repeat(width));
        Some(format!("  {} | {}{}  {} | {}", gutter, line, NEW_LINE, pad, marker))
    }
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {} at {}: {}", self.severity, self.id, self.span, self.message)
    }
}

/// Everything reported during one compilation.
///
/// Collected rather than thrown. A compiler that stopped at the first error would make fixing a file
/// a matter of running it once per mistake, so every phase reports what it found and carries on as
/// far as it sensibly can.
#[derive(Default, Debug)]
pub struct DiagnosticBag {
    items: Vec<Diagnostic>,
    silenced: HashSet<DiagId>,
    silenced_categories: HashSet<DiagCategory>,

    /// True when at least one error was reported.
    has_errors: bool,

    // Where the notes of a report that went nowhere (silenced, or a repeat) are put, and dropped
    discarded: Vec<Note>,
}

impl DiagnosticBag {
    /// Everything reported, in the order it was found.
    pub fn items(&self) -> &[Diagnostic] {
        &self.items
    }

    /// True when at least one error was reported.
    pub fn has_errors(&self) -> bool {
        self.has_errors
    }

    /// How many diagnostics there are.
    pub fn count(&self) -> i32 {
        self.items.len() as i32
    }

    /// Creates an empty bag.
    pub fn new() -> DiagnosticBag {
        DiagnosticBag::default()
    }

    /// Reports a diagnostic at the severity the table gives it.
    ///
    /// * `file` - The file the span points into.
    ///
    /// Returns the list of notes to hang off it, so context chains onto the report that was just made.
    ///
    /// Always returns a list, silenced or not, so a caller may add notes without first asking whether
    /// the diagnostic survived — the notes then go nowhere along with it.
    pub fn report(&mut self, id: DiagId, span: Span, message: impl Into<String>, file: Option<&Rc<SourceFile>>) -> &mut Vec<Note> {
        let message = message.into();
        let severity = DiagTable::of(id).default_severity;

        // Silencing an error does nothing. A warning may be turned off because the program still
        // means something without it; an error is the statement that it does not.
        if severity == Severity::Warning
            && (self.silenced.contains(&id) || self.silenced_categories.contains(&DiagTable::of(id).category))
        {
            return self.discard();
        }

        // Said once: a script's own variable is bound for its type and again for its value, and the same
        // mistake reported twice is noise. The notes of a repeat go nowhere, as a silenced one's do.
        if self.is_repeat(id, span, &message, file) {
            return self.discard();
        }

        let mut diagnostic = Diagnostic::new(id, severity, span, message);
        diagnostic.file = file.cloned();
        self.items.push(diagnostic);
        self.has_errors |= severity >= Severity::Error;
        &mut self.items.last_mut().unwrap().notes
    }

    /// Reports a diagnostic with what mends it ([`Diagnostic::fix`]).
    pub fn report_with_fix(&mut self, id: DiagId, span: Span, message: impl Into<String>, file: Option<&Rc<SourceFile>>, fix: Vec<TextEdit>) {
        let message = message.into();
        let severity = DiagTable::of(id).default_severity;
        if severity == Severity::Warning
            && (self.silenced.contains(&id) || self.silenced_categories.contains(&DiagTable::of(id).category))
        {
            return;
        }

        if self.is_repeat(id, span, &message, file) {
            return;
        }

        let mut diagnostic = Diagnostic::new(id, severity, span, message);
        diagnostic.file = file.cloned();
        diagnostic.fix = fix;
        self.items.push(diagnostic);
        self.has_errors |= severity >= Severity::Error;
    }

    /// Reports an error.
    ///
    /// Returns the list of notes to hang off it.
    pub fn error(&mut self, id: DiagId, span: Span, message: impl Into<String>, file: Option<&Rc<SourceFile>>) -> &mut Vec<Note> {
        let message = message.into();
        if self.is_repeat(id, span, &message, file) {
            return self.discard();
        }

        let mut diagnostic = Diagnostic::new(id, Severity::Error, span, message);
        diagnostic.file = file.cloned();
        self.items.push(diagnostic);
        self.has_errors = true;
        &mut self.items.last_mut().unwrap().notes
    }

    /// Reports a warning.
    pub fn warning(&mut self, id: DiagId, span: Span, message: impl Into<String>) {
        if !self.silenced.contains(&id) && !self.silenced_categories.contains(&DiagTable::of(id).category) {
            self.items.push(Diagnostic::new(id, Severity::Warning, span, message));
        }
    }

    /// An empty bag that silences what this one does: for work done on another thread, absorbed after.
    pub fn fork(&self) -> DiagnosticBag {
        let mut made = DiagnosticBag::new();
        made.silenced.extend(self.silenced.iter().copied());
        made.silenced_categories.extend(self.silenced_categories.iter().copied());
        made
    }

    /// Takes in what a forked bag collected, in its order, each said once.
    pub fn absorb(&mut self, other: DiagnosticBag) {
        for diagnostic in other.items {
            if self.is_repeat(diagnostic.id, diagnostic.span, &diagnostic.message, diagnostic.file.as_ref()) {
                continue;
            }

            self.has_errors |= diagnostic.severity >= Severity::Error;
            self.items.push(diagnostic);
        }
    }

    /// Turns one warning off.
    pub fn silence(&mut self, id: DiagId) {
        self.silenced.insert(id);
    }

    /// Turns a whole phase's warnings off.
    pub fn silence_category(&mut self, category: DiagCategory) {
        self.silenced_categories.insert(category);
    }

    /// Puts everything in a deterministic order.
    ///
    /// By position, then by code. Sorted here rather than at each print site because method bodies
    /// bind independently and may bind in parallel — without this the order follows scheduling and no
    /// two runs of the same build agree.
    pub fn sort(&mut self) {
        self.items.sort_by(|a, b| {
            if a.span.start != b.span.start {
                a.span.start.cmp(&b.span.start)
            } else {
                a.code().cmp(&b.code())
            }
        });
    }

    /// Drops everything reported after a point.
    ///
    /// For the parser's one speculative read. Trying to parse a type argument list may report
    /// something before it turns out not to be one, and those reports describe a reading that was
    /// abandoned — keeping them would tell the author about a mistake they did not make.
    ///
    /// * `count` - How many to keep.
    pub fn truncate_to(&mut self, count: i32) {
        if count as i64 >= self.items.len() as i64 {
            return;
        }

        self.items.truncate(count.max(0) as usize);
        self.has_errors = self.items.iter().any(|d| d.severity == Severity::Error);
    }

    /// Renders every diagnostic against its file.
    ///
    /// Returns one line each.
    pub fn format(&self, file: &SourceFile) -> String {
        self.items.iter().map(|d| d.format(Some(file))).collect::<Vec<_>>().join(NEW_LINE)
    }

    fn is_repeat(&self, id: DiagId, span: Span, message: &str, file: Option<&Rc<SourceFile>>) -> bool {
        self.items.iter().any(|d| {
            d.id == id
                && d.span == span
                && match (&d.file, file) {
                    (None, None) => true,
                    (Some(a), Some(b)) => Rc::ptr_eq(a, b),
                    _ => false,
                }
                && d.message == message
        })
    }

    fn discard(&mut self) -> &mut Vec<Note> {
        self.discarded.clear();
        &mut self.discarded
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_id_has_its_row_and_codes_read_back() {
        assert_eq!(DiagTable::all().len(), DiagId::ALL.len());
        for row in DiagTable::all() {
            assert_eq!(DiagTable::try_parse(&row.code()), Some(row.id));
        }

        assert_eq!(DiagTable::of(DiagId::InvalidEscape).code(), "lex/invalid-escape");
        assert_eq!(DiagTable::of(DiagId::UnexpectedCharacter).number3(), "ASL101");
        assert_eq!(DiagTable::of(DiagId::InternalError).code(), "internal/compiler-bug");
        assert_eq!(DiagTable::try_parse("LEX/INVALID-ESCAPE"), Some(DiagId::InvalidEscape));
        assert_eq!(DiagTable::try_parse("lex/nothing"), None);
    }

    #[test]
    fn a_repeat_is_said_once_and_silenced_warnings_go_nowhere() {
        let file = Rc::new(SourceFile::new("t.asl", "a b"));
        let mut bag = DiagnosticBag::new();
        bag.error(DiagId::UnknownName, Span::new(0, 1), "no a", Some(&file)).push(Note::new(Span::default(), "advice"));
        bag.error(DiagId::UnknownName, Span::new(0, 1), "no a", Some(&file)).push(Note::new(Span::default(), "again"));
        assert_eq!(bag.count(), 1);
        assert_eq!(bag.items()[0].notes.len(), 1);
        assert!(bag.has_errors());

        bag.silence(DiagId::UnusedLocal);
        bag.report(DiagId::UnusedLocal, Span::new(2, 3), "unused", Some(&file)).push(Note::new(Span::default(), "x"));
        assert_eq!(bag.count(), 1);
        bag.report(DiagId::Unreachable, Span::new(2, 3), "unreachable", Some(&file));
        assert_eq!(bag.count(), 2);

        bag.truncate_to(1);
        assert_eq!(bag.count(), 1);
        assert!(bag.has_errors());
    }

    #[test]
    fn a_diagnostic_formats_with_its_line_and_carets() {
        let file = Rc::new(SourceFile::new("t.asl", "const x = 1;\nfoo bar;\n"));
        let mut bag = DiagnosticBag::new();
        bag.error(DiagId::UnknownName, Span::new(17, 20), "unknown 'bar'", Some(&file))
            .push(Note::new(Span::default(), "did you mean 'baz'?"));
        let number = DiagTable::of(DiagId::UnknownName).number3();
        let expected = [
            format!("t.asl(2,5): error {}: unknown 'bar' [name/unknown-name]", number),
            "  2 | foo bar;".to_string(),
            "    |     ^^^".to_string(),
            "  = did you mean 'baz'?".to_string(),
        ]
        .join(NEW_LINE);
        assert_eq!(bag.format(&file), expected);
    }

    #[test]
    fn edits_apply_from_the_end_and_overlaps_are_left_out() {
        let edits = vec![TextEdit::new(Span::new(0, 1), "A"), TextEdit::new(Span::new(2, 3), ""), TextEdit::new(Span::new(2, 3), "")];
        assert_eq!(TextEdit::apply("abcd", edits), "Abd");
        let overlapping = vec![TextEdit::new(Span::new(0, 3), "zzz"), TextEdit::new(Span::new(2, 4), "")];
        assert_eq!(TextEdit::apply("abcd", overlapping), "ab");
    }
}
