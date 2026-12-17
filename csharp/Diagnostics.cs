#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;

namespace ASL;

/// <summary>How bad a diagnostic is.</summary>
public enum Severity
{
    /// <summary>Worth saying; compilation continues and succeeds.</summary>
    Warning,

    /// <summary>Compilation continues so more can be reported, but it will not succeed.</summary>
    Error,

    /// <summary>Nothing further can be attempted.</summary>
    Fatal,
}

/// <summary>Which phase a diagnostic belongs to.</summary>
/// <remarks>
/// The first half of the code a reader sees, and the unit a whole class of warnings is silenced by.
/// </remarks>
public enum DiagCategory
{
    /// <summary>Turning characters into tokens.</summary>
    Lex,

    /// <summary>Turning tokens into syntax.</summary>
    Parse,

    /// <summary>Deciding what a name refers to.</summary>
    Name,

    /// <summary>Deciding what an expression means once names are known.</summary>
    Type,

    /// <summary>Generating and verifying bytecode.</summary>
    Il,

    /// <summary>Instantiating a generic.</summary>
    Generic,

    /// <summary>What control reaches, and in what order.</summary>
    Flow,

    /// <summary>Reading files and running the compilation.</summary>
    Build,

    /// <summary>A fault in the compiler itself.</summary>
    Internal,

    /// <summary>Code that runs but is bad: what a linter says (<see cref="Semantics.Linter"/>).</summary>
    Lint,
}

/// <summary>What went wrong, as a code rather than a string.</summary>
/// <remarks>
/// A stable identifier per problem, so a test can assert which diagnostic came out without matching
/// prose, and so wording can be improved without breaking anything. The name is never reused for a
/// different meaning: a suppression written against one release must not quietly start silencing
/// something else in the next.
/// </remarks>
public enum DiagId
{
    /// <summary>No diagnostic.</summary>
    None,

    /// <summary>A character that begins no token.</summary>
    UnexpectedCharacter,



    /// <summary>A block comment with no closing delimiter.</summary>
    UnterminatedComment,



    /// <summary>A backslash sequence the language does not define.</summary>
    InvalidEscape,

    /// <summary>A numeric literal that does not parse.</summary>
    MalformedNumber,

    /// <summary>A number too large for any integer type.</summary>
    NumberOutOfRange,









    /// <summary>The same modifier written twice.</summary>
    DuplicateModifier,



    /// <summary>Two access modifiers on one declaration.</summary>
    ConflictingAccess,



    /// <summary>One accessor with a body and one without.</summary>
    MixedAutoAccessor,

    /// <summary>An automatic property that can be written and not read.</summary>
    WriteOnlyAuto,







    /// <summary>A static type used as a value.</summary>
    StaticTypeUsed,


    /// <summary>A member that needs a body and has none.</summary>
    MissingBody,



    /// <summary>A varargs parameter that is not the last one.</summary>
    VarargsNotLast,



    /// <summary>Two members of the same signature in one type.</summary>
    DuplicateMember,

    /// <summary>Two parameters of the same name.</summary>
    DuplicateParameter,



    /// <summary><c>await</c> outside an <c>async</c> function.</summary>
    AwaitOutsideAsync,


    /// <summary>A hexadecimal constant that no longer fits its apparent width.</summary>
    BitPatternWidened,

    /// <summary>An <c>async</c> function that does not return a <c>Promise</c>.</summary>
    AsyncNotPromise,


    /// <summary><c>await</c> where the state machine cannot stop (inside <c>?.</c>, a <c>do</c> test...).</summary>
    AwaitNotHere,


    /// <summary>An import of a module nothing declares.</summary>
    UnknownModule,

    /// <summary>A name that resolves to nothing.</summary>
    UnknownName,

    /// <summary>A member the type does not have.</summary>
    UnknownMember,

    /// <summary>A member that exists and may not be named from here.</summary>
    Inaccessible,



    /// <summary>Two locals of the same name in one scope.</summary>
    DuplicateLocal,

    /// <summary>A base that is not a class.</summary>
    BaseNotClass,

    /// <summary>A type that reaches itself through its base list.</summary>
    CyclicBase,

    /// <summary>Extending a type marked <c>final</c>.</summary>
    ExtendsFinal,

    /// <summary>An interface list naming something else.</summary>
    NotAnInterface,

    /// <summary>A struct with a base type.</summary>
    StructHasBase,

    /// <summary>An abstract member in a type that is not abstract.</summary>
    AbstractInConcrete,

    /// <summary>An inherited abstract member left unimplemented.</summary>
    NotImplemented,

    /// <summary>Creating an instance of an abstract type.</summary>
    NewAbstract,

    /// <summary>A virtual member nothing outside the type could override.</summary>
    PrivateVirtual,

    /// <summary>An override less visible than what it replaces.</summary>
    OverrideAccess,

    /// <summary>A type argument that does not satisfy its constraint.</summary>
    ConstraintNotMet,

    /// <summary>Throwing or catching something that is not an exception.</summary>
    NotAnException,


    /// <summary>A static member on an interface.</summary>
    StaticOnInterface,

    /// <summary>A body on an interface's method: an interface only says what its classes write.</summary>
    BodyInInterface,


    /// <summary><c>void</c> where a real type is required.</summary>
    VoidNotAllowed,

    /// <summary>An enum backed by something that is not an integer.</summary>
    BadEnumBacking,

    /// <summary>No conversion exists between two types.</summary>
    CannotConvert,

    /// <summary>A conversion that exists but has to be asked for.</summary>
    NeedsCast,

    /// <summary>Assigning to something that is not storage.</summary>
    NotAssignable,

    /// <summary>A condition that is not a <c>bool</c>.</summary>
    ConditionNotBool,

    /// <summary>An operator the operand types do not define.</summary>
    NoSuchOperator,

    /// <summary>Calling something that is not a method.</summary>
    NotCallable,

    /// <summary>No overload accepts these arguments.</summary>
    NoMatchingOverload,

    /// <summary>Two overloads accept these arguments equally well.</summary>
    AmbiguousCall,

    /// <summary>A static member reached through an instance.</summary>
    StaticThroughInstance,

    /// <summary>An instance member reached through a type.</summary>
    InstanceThroughType,

    /// <summary><c>self</c> in a static context.</summary>
    SelfInStatic,

    /// <summary><c>super</c> where there is no base.</summary>
    SuperWithoutBase,

    /// <summary>Indexing something with no indexer.</summary>
    NotIndexable,

    /// <summary><c>foreach</c> over something that cannot be iterated.</summary>
    NotEnumerable,

    /// <summary><c>using</c> on something with nothing to close.</summary>
    NotDisposable,

    /// <summary>A destructuring pattern the value does not fit.</summary>
    BadDestructure,

    /// <summary>A <c>ref</c> argument that is not storage.</summary>
    RefArgNotVariable,

    /// <summary>An argument passed in a mode the parameter does not declare.</summary>
    RefModeMismatch,

    /// <summary>Returning a value from a method that returns nothing.</summary>
    ReturnValueInVoid,

    /// <summary>Returning nothing from a method that returns something.</summary>
    MissingReturnValue,







    /// <summary>A handler whose signature does not match its signal.</summary>
    HandlerMismatch,


    /// <summary>The wrong number of type arguments.</summary>
    TypeArgumentCount,


    /// <summary>A path out of a method that returns nothing.</summary>
    NotAllPathsReturn,

    /// <summary>An <c>out</c> parameter left unassigned on some path.</summary>
    OutNotAssigned,

    /// <summary><c>break</c> with nothing to break out of.</summary>
    BreakOutsideLoop,

    /// <summary><c>continue</c> with no loop.</summary>
    ContinueOutsideLoop,


    /// <summary>An iterator that does not return an iterable.</summary>
    BadIteratorReturn,

    /// <summary><c>return</c> with a value inside an iterator.</summary>
    IteratorReturnValue,

    /// <summary>A bare <c>throw</c> outside a catch.</summary>
    RethrowOutsideCatch,

    /// <summary>Writing to a variable after a closure captured it.</summary>
    CapturedReassigned,



    /// <summary>Assigning a method to something that is not a delegate.</summary>
    NotADelegate,



    /// <summary>A bug in the compiler.</summary>
    InternalError,

    /// <summary>A token the grammar does not allow here.</summary>
    UnexpectedToken,

    /// <summary>Two declarations of the same name in one scope.</summary>
    DuplicateDeclaration,

    /// <summary>A name that resolves to nothing.</summary>
    UnresolvedName,

    /// <summary>A string or character literal with no closing quote.</summary>
    UnterminatedLiteral,

    /// <summary>A character literal holding none, or more than one, character.</summary>
    MalformedCharLiteral,

    /// <summary>A raw string over several lines with text beside its opening or closing quotes.</summary>
    RawStringLines,

    /// <summary>A value the compiler must know and cannot work out.</summary>
    NotConstant,

    /// <summary>An access, <c>static</c> or <c>extern</c> modifier on a function outside any class.</summary>
    ModifierOutsideClass,

    /// <summary>An expression used as a statement that does nothing: its value is thrown away.</summary>
    NotAStatement,

    /// <summary><c>override</c> on a method no base class has as <c>virtual</c>, <c>abstract</c> or <c>override</c>.</summary>
    NothingToOverride,

    /// <summary>A choice nested in a choice (<c>a ? b : c ? d : e</c>).</summary>
    NestedTernary,

    /// <summary>A local variable declared and never read.</summary>
    UnusedLocal,

    /// <summary>A name imported and never used.</summary>
    UnusedImport,

    /// <summary>A statement after a return, throw, break or continue in its block.</summary>
    Unreachable,

    /// <summary>An <c>else</c> after an <c>if</c> whose branch always returns.</summary>
    ElseAfterReturn,

    /// <summary>A hook called under a condition, in a loop, in a callback or after an early return.</summary>
    HookPosition,

    /// <summary>A hook called in a function that is neither a component nor a hook.</summary>
    HookOutsideComponent,

    /// <summary>A hook's dependencies leave out what its function reads of the component.</summary>
    HookMissingDeps,

    /// <summary>A hook's dependencies name what its function does not read, or what never changes.</summary>
    HookExtraDeps,

    /// <summary>A function written in an element's handler attribute (made anew every render).</summary>
    InlineHandler,

    /// <summary>A style of constants written in an element instead of a style sheet.</summary>
    InlineStyle,

    /// <summary>A hook called in an element's attribute (worked out when the element is made, in its own render).</summary>
    HookInAttribute,

    /// <summary>An attribute that names no type (<c>@NoSuchThing</c>).</summary>
    UnknownAttribute,

    /// <summary>A variable with no type written read in its own initializer (<c>const id = setInterval(() => clearInterval(id));</c>).</summary>
    ReadInOwnInitializer,

    /// <summary>An attribute's arguments its constructors and fields do not take, or one that is no constant.</summary>
    BadAttributeArgument,

    /// <summary>A struct whose fields hold the struct itself by value, directly or through other structs.</summary>
    StructInItself,

    /// <summary>A use of what is marked <c>@Obsolete</c>.</summary>
    ObsoleteUse,

    /// <summary><c>string.format</c> with a pattern whose holes and arguments do not match (C#'s CA2241).</summary>
    FormatArguments,

    /// <summary>A call whose only work is its result, and the result thrown away (C#'s CA1806).</summary>
    UnusedResult,

    /// <summary>A promise made in an async function and neither awaited nor kept (C#'s CS4014).</summary>
    NotAwaited,

    /// <summary>A variable assigned to itself (C#'s CS1717).</summary>
    SelfAssignment,

    /// <summary>A value compared with itself (C#'s CS1718).</summary>
    SelfComparison,

    /// <summary>A private member nothing uses (C#'s IDE0051 and CS0169).</summary>
    UnusedPrivate,

    /// <summary>Whole numbers divided where a fraction is wanted: the fraction is lost before it is widened.</summary>
    IntegerDivision,
}

/// <summary>What one <see cref="DiagId"/> is: its code, and how bad it is by default.</summary>
/// <param name="Id">Which problem.</param>
/// <param name="Category">Which phase it belongs to.</param>
/// <param name="Name">The second half of its code.</param>
/// <param name="DefaultSeverity">How bad it is when nothing has been configured.</param>
/// <param name="Number">Its number (401 for ASL401), written in the table: its category's hundred, never reused.</param>
public readonly record struct DiagInfo(
    DiagId Id, DiagCategory Category, string Name, Severity DefaultSeverity, int Number)
{
    /// <summary>Its number as a reader sees it, such as <c>ASL301</c>.</summary>
    /// <remarks>
    /// By hundreds, a category each, as HTTP's codes are: 000 build and files, 100 lexing, 200 parsing,
    /// 300 names, 400 types, 500 generics, 600 flow, 700 bytecode, 800 faults at run time (an
    /// <see cref="ASLException"/>'s <see cref="ASLException.Code"/>), 900 the compiler's own. Written in
    /// the table beside the diagnostic: one taken out leaves its number unused, and nothing else moves.
    /// </remarks>
    public string Number3 => $"ASL{Number:D3}";

    /// <summary>The code a reader sees and a suppression names, such as <c>lex/invalid-escape</c>.</summary>
    /// <remarks>
    /// A name rather than a number, so a suppression reads itself, the code can be found by searching
    /// this file, and two branches adding a diagnostic do not both take the next free number.
    /// </remarks>
    public string Code => $"{Category.ToString().ToLowerInvariant()}/{Name}";
}

/// <summary>Everything the compiler can say about a program.</summary>
/// <remarks>
/// One row per <see cref="DiagId"/>, in one place, so that adding a diagnostic is adding a line and
/// the set can be read end to end. <see cref="Of"/> indexes it directly rather than searching.
/// </remarks>
public static class DiagTable
{
    private static readonly DiagInfo[] Rows = Build();

    /// <summary>Every diagnostic there is.</summary>
    public static IReadOnlyList<DiagInfo> All => Rows;

    /// <summary>Looks up what a diagnostic is.</summary>
    /// <param name="id">Which problem.</param>
    /// <returns>Its row.</returns>
    public static DiagInfo Of(DiagId id)
        => (int)id < Rows.Length ? Rows[(int)id] : Rows[(int)DiagId.InternalError];

    /// <summary>Resolves a code back to its identifier.</summary>
    /// <param name="code">A code such as <c>lex/invalid-escape</c>.</param>
    /// <param name="id">The identifier, when one matched.</param>
    /// <returns>Whether the code names a diagnostic.</returns>
    /// <remarks>
    /// False for a code nothing declares, so a typo in a command-line flag is reported instead of
    /// silently silencing nothing.
    /// </remarks>
    public static bool TryParse(string code, out DiagId id)
    {
        foreach (DiagInfo row in Rows)
        {
            if (string.Equals(row.Code, code, StringComparison.OrdinalIgnoreCase))
            {
                id = row.Id;
                return true;
            }
        }

        id = DiagId.None;
        return false;
    }

    private static DiagInfo[] Build()
    {
        (DiagId Id, DiagCategory Category, int Number, string Name, Severity Severity)[] table =
        [
            (DiagId.UnexpectedCharacter, DiagCategory.Lex, 101, "unexpected-character", Severity.Error),
            (DiagId.UnterminatedComment, DiagCategory.Lex, 104, "unterminated-comment", Severity.Error),
            (DiagId.InvalidEscape, DiagCategory.Lex, 107, "invalid-escape", Severity.Error),
            (DiagId.MalformedNumber, DiagCategory.Lex, 108, "malformed-number", Severity.Error),
            (DiagId.NumberOutOfRange, DiagCategory.Lex, 109, "number-out-of-range", Severity.Error),
            (DiagId.UnterminatedLiteral, DiagCategory.Lex, 112, "unterminated-literal", Severity.Error),
            (DiagId.MalformedCharLiteral, DiagCategory.Lex, 113, "malformed-char", Severity.Error),
            (DiagId.RawStringLines, DiagCategory.Lex, 114, "raw-string-lines", Severity.Error),
            (DiagId.DuplicateModifier, DiagCategory.Parse, 207, "duplicate-modifier", Severity.Error),
            (DiagId.ConflictingAccess, DiagCategory.Parse, 210, "conflicting-access", Severity.Error),
            (DiagId.MixedAutoAccessor, DiagCategory.Parse, 213, "mixed-auto-accessor", Severity.Error),
            (DiagId.WriteOnlyAuto, DiagCategory.Parse, 214, "write-only-auto", Severity.Error),
            (DiagId.MissingBody, DiagCategory.Parse, 221, "missing-body", Severity.Error),
            (DiagId.VarargsNotLast, DiagCategory.Parse, 224, "varargs-not-last", Severity.Error),
            (DiagId.StaticOnInterface, DiagCategory.Parse, 226, "static-on-interface", Severity.Error),
            (DiagId.BodyInInterface, DiagCategory.Parse, 228, "body-in-interface", Severity.Error),
            (DiagId.UnexpectedToken, DiagCategory.Parse, 227, "unexpected-token", Severity.Error),
            (DiagId.DuplicateMember, DiagCategory.Name, 303, "duplicate-member", Severity.Error),
            (DiagId.DuplicateParameter, DiagCategory.Name, 304, "duplicate-parameter", Severity.Error),
            (DiagId.UnknownModule, DiagCategory.Name, 308, "unknown-module", Severity.Error),
            (DiagId.UnknownName, DiagCategory.Name, 309, "unknown-name", Severity.Error),
            (DiagId.UnknownMember, DiagCategory.Name, 310, "unknown-member", Severity.Error),
            (DiagId.Inaccessible, DiagCategory.Name, 311, "inaccessible", Severity.Error),
            (DiagId.DuplicateLocal, DiagCategory.Name, 313, "duplicate-local", Severity.Error),
            (DiagId.DuplicateDeclaration, DiagCategory.Name, 316, "duplicate-declaration", Severity.Error),
            (DiagId.UnresolvedName, DiagCategory.Name, 317, "unresolved-name", Severity.Error),
            (DiagId.ModifierOutsideClass, DiagCategory.Name, 318, "modifier-outside-class", Severity.Error),
            (DiagId.UnknownAttribute, DiagCategory.Name, 319, "unknown-attribute", Severity.Error),
            (DiagId.ReadInOwnInitializer, DiagCategory.Name, 320, "read-in-own-initializer", Severity.Error),
            (DiagId.StaticTypeUsed, DiagCategory.Type, 401, "static-type-used", Severity.Error),
            (DiagId.AwaitOutsideAsync, DiagCategory.Type, 402, "await-outside-async", Severity.Error),
            (DiagId.BitPatternWidened, DiagCategory.Type, 404, "bit-pattern-widened", Severity.Warning),
            (DiagId.AsyncNotPromise, DiagCategory.Type, 405, "async-not-promise", Severity.Error),
            (DiagId.AwaitNotHere, DiagCategory.Type, 406, "await-not-here", Severity.Error),
            (DiagId.BaseNotClass, DiagCategory.Type, 408, "base-not-class", Severity.Error),
            (DiagId.CyclicBase, DiagCategory.Type, 409, "cyclic-base", Severity.Error),
            (DiagId.ExtendsFinal, DiagCategory.Type, 410, "extends-final", Severity.Error),
            (DiagId.NotAnInterface, DiagCategory.Type, 411, "not-an-interface", Severity.Error),
            (DiagId.StructHasBase, DiagCategory.Type, 412, "struct-has-base", Severity.Error),
            (DiagId.AbstractInConcrete, DiagCategory.Type, 413, "abstract-in-concrete", Severity.Error),
            (DiagId.NotImplemented, DiagCategory.Type, 414, "not-implemented", Severity.Error),
            (DiagId.NewAbstract, DiagCategory.Type, 415, "new-abstract", Severity.Error),
            (DiagId.PrivateVirtual, DiagCategory.Type, 416, "private-virtual", Severity.Error),
            (DiagId.OverrideAccess, DiagCategory.Type, 417, "override-access", Severity.Error),
            (DiagId.ConstraintNotMet, DiagCategory.Type, 418, "constraint-not-met", Severity.Error),
            (DiagId.NotAnException, DiagCategory.Type, 419, "not-an-exception", Severity.Error),
            (DiagId.VoidNotAllowed, DiagCategory.Type, 421, "void-not-allowed", Severity.Error),
            (DiagId.BadEnumBacking, DiagCategory.Type, 422, "bad-enum-backing", Severity.Error),
            (DiagId.CannotConvert, DiagCategory.Type, 423, "cannot-convert", Severity.Error),
            (DiagId.NeedsCast, DiagCategory.Type, 424, "needs-cast", Severity.Error),
            (DiagId.NotAssignable, DiagCategory.Type, 425, "not-assignable", Severity.Error),
            (DiagId.ConditionNotBool, DiagCategory.Type, 426, "condition-not-bool", Severity.Error),
            (DiagId.NoSuchOperator, DiagCategory.Type, 427, "no-such-operator", Severity.Error),
            (DiagId.NotCallable, DiagCategory.Type, 428, "not-callable", Severity.Error),
            (DiagId.NoMatchingOverload, DiagCategory.Type, 429, "no-matching-overload", Severity.Error),
            (DiagId.AmbiguousCall, DiagCategory.Type, 430, "ambiguous-call", Severity.Error),
            (DiagId.StaticThroughInstance, DiagCategory.Type, 431, "static-through-instance", Severity.Error),
            (DiagId.InstanceThroughType, DiagCategory.Type, 432, "instance-through-type", Severity.Error),
            (DiagId.SelfInStatic, DiagCategory.Type, 433, "self-in-static", Severity.Error),
            (DiagId.SuperWithoutBase, DiagCategory.Type, 434, "super-without-base", Severity.Error),
            (DiagId.NotIndexable, DiagCategory.Type, 435, "not-indexable", Severity.Error),
            (DiagId.NotEnumerable, DiagCategory.Type, 436, "not-enumerable", Severity.Error),
            (DiagId.NotDisposable, DiagCategory.Type, 437, "not-disposable", Severity.Error),
            (DiagId.BadDestructure, DiagCategory.Type, 438, "bad-destructure", Severity.Error),
            (DiagId.RefArgNotVariable, DiagCategory.Type, 439, "ref-arg-not-variable", Severity.Error),
            (DiagId.RefModeMismatch, DiagCategory.Type, 440, "ref-mode-mismatch", Severity.Error),
            (DiagId.ReturnValueInVoid, DiagCategory.Type, 441, "return-value-in-void", Severity.Error),
            (DiagId.MissingReturnValue, DiagCategory.Type, 442, "missing-return-value", Severity.Error),
            (DiagId.HandlerMismatch, DiagCategory.Type, 448, "handler-mismatch", Severity.Error),
            (DiagId.NotADelegate, DiagCategory.Type, 449, "not-a-delegate", Severity.Error),
            (DiagId.NotConstant, DiagCategory.Type, 450, "not-constant", Severity.Error),
            (DiagId.NotAStatement, DiagCategory.Type, 451, "not-a-statement", Severity.Error),
            (DiagId.NothingToOverride, DiagCategory.Type, 452, "nothing-to-override", Severity.Error),
            (DiagId.BadAttributeArgument, DiagCategory.Type, 453, "bad-attribute-argument", Severity.Error),
            (DiagId.StructInItself, DiagCategory.Type, 454, "struct-in-itself", Severity.Error),
            (DiagId.TypeArgumentCount, DiagCategory.Generic, 501, "type-argument-count", Severity.Error),
            (DiagId.NotAllPathsReturn, DiagCategory.Flow, 601, "not-all-paths-return", Severity.Error),
            (DiagId.OutNotAssigned, DiagCategory.Flow, 602, "out-not-assigned", Severity.Error),
            (DiagId.BreakOutsideLoop, DiagCategory.Flow, 603, "break-outside-loop", Severity.Error),
            (DiagId.ContinueOutsideLoop, DiagCategory.Flow, 604, "continue-outside-loop", Severity.Error),
            (DiagId.BadIteratorReturn, DiagCategory.Flow, 606, "bad-iterator-return", Severity.Error),
            (DiagId.IteratorReturnValue, DiagCategory.Flow, 607, "iterator-return-value", Severity.Error),
            (DiagId.RethrowOutsideCatch, DiagCategory.Flow, 608, "rethrow-outside-catch", Severity.Error),
            (DiagId.CapturedReassigned, DiagCategory.Flow, 609, "captured-reassigned", Severity.Error),
            (DiagId.NestedTernary, DiagCategory.Lint, 801, "nested-ternary", Severity.Warning),
            (DiagId.UnusedLocal, DiagCategory.Lint, 802, "unused-local", Severity.Warning),
            (DiagId.UnusedImport, DiagCategory.Lint, 803, "unused-import", Severity.Warning),
            (DiagId.Unreachable, DiagCategory.Lint, 804, "unreachable", Severity.Warning),
            (DiagId.ElseAfterReturn, DiagCategory.Lint, 805, "else-after-return", Severity.Warning),
            (DiagId.HookPosition, DiagCategory.Lint, 806, "hook-position", Severity.Error),
            (DiagId.HookOutsideComponent, DiagCategory.Lint, 807, "hook-outside-component", Severity.Error),
            (DiagId.HookMissingDeps, DiagCategory.Lint, 808, "hook-missing-deps", Severity.Warning),
            (DiagId.HookExtraDeps, DiagCategory.Lint, 809, "hook-extra-deps", Severity.Warning),
            (DiagId.InlineHandler, DiagCategory.Lint, 810, "inline-handler", Severity.Warning),
            (DiagId.InlineStyle, DiagCategory.Lint, 811, "inline-style", Severity.Warning),
            (DiagId.HookInAttribute, DiagCategory.Lint, 812, "hook-in-attribute", Severity.Warning),
            (DiagId.ObsoleteUse, DiagCategory.Lint, 813, "obsolete", Severity.Warning),
            (DiagId.FormatArguments, DiagCategory.Lint, 814, "format-arguments", Severity.Warning),
            (DiagId.UnusedResult, DiagCategory.Lint, 815, "unused-result", Severity.Warning),
            (DiagId.NotAwaited, DiagCategory.Lint, 816, "not-awaited", Severity.Warning),
            (DiagId.SelfAssignment, DiagCategory.Lint, 817, "self-assignment", Severity.Warning),
            (DiagId.SelfComparison, DiagCategory.Lint, 818, "self-comparison", Severity.Warning),
            (DiagId.UnusedPrivate, DiagCategory.Lint, 819, "unused-private", Severity.Warning),
            (DiagId.IntegerDivision, DiagCategory.Lint, 820, "integer-division", Severity.Warning),
            (DiagId.None, DiagCategory.Internal, 901, "none", Severity.Error),
            (DiagId.InternalError, DiagCategory.Internal, 903, "compiler-bug", Severity.Fatal),
        ];

        var rows = new DiagInfo[table.Length];
        var numbers = new HashSet<int>();
        foreach ((DiagId id, DiagCategory category, int number, string name, Severity severity) in table)
        {
            if (rows[(int)id].Name is not null || !numbers.Add(number) || number / 100 != Hundred(category))
            {
                throw new InvalidOperationException($"diagnostic {id}: listed twice, its number {number} taken, or outside its category's hundred");
            }

            rows[(int)id] = new DiagInfo(id, category, name, severity, number);
        }

        return Array.TrueForAll(rows, row => row.Name is not null)
            ? rows
            : throw new InvalidOperationException("a diagnostic is missing from the table");
    }

    // Each category's hundred: ASL101 is lexing's first
    private static int Hundred(DiagCategory category) => category switch
    {
        DiagCategory.Build => 0,
        DiagCategory.Lex => 1,
        DiagCategory.Parse => 2,
        DiagCategory.Name => 3,
        DiagCategory.Type => 4,
        DiagCategory.Generic => 5,
        DiagCategory.Flow => 6,
        DiagCategory.Il => 7,
        DiagCategory.Lint => 8,
        _ => 9,
    };
}

/// <summary>Extra context hung off a diagnostic.</summary>
/// <param name="Span">Where it points, or the empty span for a note with no location.</param>
/// <param name="Message">What it adds.</param>
/// <remarks>
/// A note <b>with</b> a span renders as its own located line, which is what makes a failed overload
/// readable — one line per candidate saying why that one did not fit. A note without one renders as a
/// trailing line, which is where a suggested spelling goes.
/// </remarks>
public readonly record struct Note(Span Span, string Message)
{
    /// <summary>The file it points into, when it is not the one the diagnostic is in.</summary>
    public SourceFile? File { get; init; }
}

/// <summary>A change to a file's text: what is between a span's ends replaced by a text (empty: taken out).</summary>
/// <param name="Span">What is replaced.</param>
/// <param name="Text">What it becomes.</param>
public readonly record struct TextEdit(Span Span, string Text)
{
    /// <summary>A file's text with edits made (each said once; one that overlaps another already made is left out).</summary>
    /// <param name="text">The text.</param>
    /// <param name="edits">The edits.</param>
    /// <returns>The text changed.</returns>
    public static string Apply(string text, IEnumerable<TextEdit> edits)
    {
        var sorted = edits.Distinct().OrderByDescending(e => e.Span.Start).ThenByDescending(e => e.Span.End).ToList();
        var result = new System.Text.StringBuilder(text);
        int below = int.MaxValue;
        foreach (TextEdit change in sorted)
        {
            if (change.Span.End > below || change.Span.Start < 0 || change.Span.End > text.Length) continue;
            result.Remove(change.Span.Start, change.Span.End - change.Span.Start).Insert(change.Span.Start, change.Text);
            below = change.Span.Start;
        }

        return result.ToString();
    }
}

/// <summary>One problem, where it is, and what to say about it.</summary>
/// <param name="Id">Which problem.</param>
/// <param name="Severity">How bad.</param>
/// <param name="Span">Where in the file.</param>
/// <param name="Message">What to tell the reader.</param>
public readonly record struct Diagnostic(DiagId Id, Severity Severity, Span Span, string Message)
{
    /// <summary>What is hung off it.</summary>
    public List<Note> Notes { get; init; } = [];

    /// <summary>What mends it, when the compiler is sure (an unused import taken out, unreachable code deleted): the
    /// edits to its file; none when it cannot say.</summary>
    public IReadOnlyList<TextEdit> Fix { get; init; } = [];

    /// <summary>
    /// The file it points into.
    /// </summary>
    /// <remarks>
    /// Carried on the diagnostic rather than assumed by whoever prints it, because a compilation
    /// holds many files and a span is only an offset — the same offset means a different line in
    /// each one. Null only for the reports that have no location at all, such as an unreadable file.
    /// </remarks>
    public SourceFile? File { get; init; }

    /// <summary>The code a reader sees, such as <c>type/cannot-convert</c>.</summary>
    public string Code => DiagTable.Of(Id).Code;

    /// <summary>Its number, such as <c>ASL401</c> (see <see cref="DiagInfo.Number3"/>).</summary>
    public string Number => DiagTable.Of(Id).Number3;

    /// <summary>Renders the diagnostic against its file.</summary>
    /// <param name="file">The file it came from.</param>
    /// <returns>A line a person can act on.</returns>
    public string Format(SourceFile? file = null)
    {
        file = File ?? file;
        if (file is null)
        {
            return $"{Severity.ToString().ToLowerInvariant()}: {Message} [{Code}]";
        }

        LineColumn position = file.PositionOf(Span.Start);
        string kind = Severity switch
        {
            Severity.Warning => "warning",
            Severity.Fatal => "fatal",
            _ => "error",
        };

        var text = new System.Text.StringBuilder(
            $"{file.Name}({position.Line},{position.Column}): {kind} {Number}: {Message} [{Code}]");

        // The line itself, and under it where: what a reader looks for first
        if (Excerpt(file, Span, position) is { } excerpt)
        {
            text.Append(Environment.NewLine).Append(excerpt);
        }

        foreach (Note note in Notes)
        {
            if (note.Span.Length == 0 && note.Span.Start == 0)
            {
                text.Append(Environment.NewLine).Append("  = ").Append(note.Message);
                continue;
            }

            SourceFile noteFile = note.File ?? file;
            LineColumn at = noteFile.PositionOf(note.Span.Start);
            text.Append(Environment.NewLine)
                .Append(System.Globalization.CultureInfo.InvariantCulture, $"  {noteFile.Name}({at.Line},{at.Column}): note: {note.Message}");
        }

        return text.ToString();
    }

    /// <inheritdoc/>
    public override string ToString() => $"{Severity} {Id} at {Span}: {Message}";

    // The source line a span starts on, numbered, with carets under the span (to the line's end)
    private static string? Excerpt(SourceFile file, Span span, LineColumn position)
    {
        string text = file.Text;
        int start = Math.Clamp(span.Start, 0, text.Length);
        int lineStart = text.LastIndexOf('\n', Math.Max(start - 1, 0)) + 1;
        if (start == 0)
        {
            lineStart = 0;
        }

        int lineEnd = text.IndexOf('\n', start);
        if (lineEnd < 0)
        {
            lineEnd = text.Length;
        }

        string line = text[lineStart..lineEnd].TrimEnd('\r');
        if (line.Trim().Length == 0)
        {
            return null;
        }

        int column = Math.Clamp(start - lineStart, 0, line.Length);
        int width = Math.Clamp(span.Length, 1, Math.Max(line.Length - column, 1));
        string gutter = position.Line.ToString(System.Globalization.CultureInfo.InvariantCulture);
        string pad = new(' ', gutter.Length);
        var marker = new System.Text.StringBuilder();
        for (int i = 0; i < column; i++)
        {
            marker.Append(line[i] == '\t' ? '\t' : ' ');
        }

        marker.Append('^', width);
        return $"  {gutter} | {line}{Environment.NewLine}  {pad} | {marker}";
    }
}

/// <summary>Everything reported during one compilation.</summary>
/// <remarks>
/// Collected rather than thrown. A compiler that stopped at the first error would make fixing a file
/// a matter of running it once per mistake, so every phase reports what it found and carries on as
/// far as it sensibly can.
/// </remarks>
public sealed class DiagnosticBag
{
    private readonly List<Diagnostic> _items = [];
    private readonly HashSet<DiagId> _silenced = [];
    private readonly HashSet<DiagCategory> _silencedCategories = [];

    /// <summary>Everything reported, in the order it was found.</summary>
    public IReadOnlyList<Diagnostic> Items => _items;

    /// <summary>True when at least one error was reported.</summary>
    public bool HasErrors { get; private set; }

    /// <summary>How many diagnostics there are.</summary>
    public int Count => _items.Count;

    /// <summary>Reports a diagnostic at the severity the table gives it.</summary>
    /// <param name="id">Which problem.</param>
    /// <param name="span">Where.</param>
    /// <param name="message">What to say.</param>
    /// <param name="file">The file the span points into.</param>
    /// <returns>
    /// The list of notes to hang off it, so context chains onto the report that was just made.
    /// </returns>
    /// <remarks>
    /// Always returns a list, silenced or not, so a caller may add notes without first asking whether
    /// the diagnostic survived — the notes then go nowhere along with it.
    /// </remarks>
    public List<Note> Report(DiagId id, Span span, string message, SourceFile? file = null)
    {
        Severity severity = DiagTable.Of(id).DefaultSeverity;

        // Silencing an error does nothing. A warning may be turned off because the program still
        // means something without it; an error is the statement that it does not.
        if (severity == Severity.Warning
            && (_silenced.Contains(id) || _silencedCategories.Contains(DiagTable.Of(id).Category)))
        {
            return [];
        }

        // Said once: a script's own variable is bound for its type and again for its value, and the same
        // mistake reported twice is noise. The notes of a repeat go nowhere, as a silenced one's do.
        if (IsRepeat(id, span, message, file))
        {
            return [];
        }

        var diagnostic = new Diagnostic(id, severity, span, message) { File = file };
        _items.Add(diagnostic);
        HasErrors |= severity >= Severity.Error;
        return diagnostic.Notes;
    }

    /// <summary>Reports a diagnostic with what mends it (<see cref="Diagnostic.Fix"/>).</summary>
    /// <param name="id">Which problem.</param>
    /// <param name="span">Where.</param>
    /// <param name="message">What to say.</param>
    /// <param name="file">The file the span points into.</param>
    /// <param name="fix">The edits that mend it.</param>
    public void Report(DiagId id, Span span, string message, SourceFile? file, IReadOnlyList<TextEdit> fix)
    {
        Severity severity = DiagTable.Of(id).DefaultSeverity;
        if (severity == Severity.Warning
            && (_silenced.Contains(id) || _silencedCategories.Contains(DiagTable.Of(id).Category)))
        {
            return;
        }

        if (IsRepeat(id, span, message, file)) return;
        _items.Add(new Diagnostic(id, severity, span, message) { File = file, Fix = fix });
        HasErrors |= severity >= Severity.Error;
    }

    /// <summary>Reports an error.</summary>
    /// <param name="id">Which problem.</param>
    /// <param name="span">Where.</param>
    /// <param name="message">What to say.</param>
    /// <param name="file">The file the span points into.</param>
    /// <returns>The list of notes to hang off it.</returns>
    public List<Note> Error(DiagId id, Span span, string message, SourceFile? file = null)
    {
        if (IsRepeat(id, span, message, file))
        {
            return [];
        }

        var diagnostic = new Diagnostic(id, Severity.Error, span, message) { File = file };
        _items.Add(diagnostic);
        HasErrors = true;
        return diagnostic.Notes;
    }

    /// <summary>Reports a warning.</summary>
    /// <param name="id">Which problem.</param>
    /// <param name="span">Where.</param>
    /// <param name="message">What to say.</param>
    public void Warning(DiagId id, Span span, string message)
    {
        if (!_silenced.Contains(id) && !_silencedCategories.Contains(DiagTable.Of(id).Category))
        {
            _items.Add(new Diagnostic(id, Severity.Warning, span, message));
        }
    }

    /// <summary>An empty bag that silences what this one does: for work done on another thread, absorbed after.</summary>
    /// <returns>The bag.</returns>
    public DiagnosticBag Fork()
    {
        var made = new DiagnosticBag();
        made._silenced.UnionWith(_silenced);
        made._silencedCategories.UnionWith(_silencedCategories);
        return made;
    }

    /// <summary>Takes in what a forked bag collected, in its order, each said once.</summary>
    /// <param name="other">The bag.</param>
    public void Absorb(DiagnosticBag other)
    {
        foreach (Diagnostic diagnostic in other._items)
        {
            if (IsRepeat(diagnostic.Id, diagnostic.Span, diagnostic.Message, diagnostic.File)) continue;
            _items.Add(diagnostic);
            HasErrors |= diagnostic.Severity >= Severity.Error;
        }
    }

    /// <summary>Turns one warning off.</summary>
    /// <param name="id">Which one.</param>
    public void Silence(DiagId id) => _silenced.Add(id);

    /// <summary>Turns a whole phase's warnings off.</summary>
    /// <param name="category">Which phase.</param>
    public void Silence(DiagCategory category) => _silencedCategories.Add(category);

    /// <summary>Puts everything in a deterministic order.</summary>
    /// <remarks>
    /// By position, then by code. Sorted here rather than at each print site because method bodies
    /// bind independently and may bind in parallel — without this the order follows scheduling and no
    /// two runs of the same build agree.
    /// </remarks>
    public void Sort()
        => _items.Sort((a, b) => a.Span.Start != b.Span.Start
            ? a.Span.Start.CompareTo(b.Span.Start)
            : string.CompareOrdinal(a.Code, b.Code));

    /// <summary>
    /// Drops everything reported after a point.
    /// </summary>
    /// <remarks>
    /// For the parser's one speculative read. Trying to parse a type argument list may report
    /// something before it turns out not to be one, and those reports describe a reading that was
    /// abandoned — keeping them would tell the author about a mistake they did not make.
    /// </remarks>
    /// <param name="count">How many to keep.</param>
    public void TruncateTo(int count)
    {
        if (count >= _items.Count)
        {
            return;
        }

        _items.RemoveRange(count, _items.Count - count);
        HasErrors = _items.Any(d => d.Severity == Severity.Error);
    }

    /// <summary>Renders every diagnostic against its file.</summary>
    /// <param name="file">The file they came from.</param>
    /// <returns>One line each.</returns>
    public string Format(SourceFile file)
        => string.Join(Environment.NewLine, _items.Select(d => d.Format(file)));

    private bool IsRepeat(DiagId id, Span span, string message, SourceFile? file)
        => _items.Exists(d => d.Id == id && d.Span == span && ReferenceEquals(d.File, file) && d.Message == message);
}
