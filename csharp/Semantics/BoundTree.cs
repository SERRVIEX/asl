#nullable enable
using System.Collections.Generic;

namespace ASL.Semantics;

using ASL.Lexing;
using ASL.Syntax;

/// <summary>Whether an expression names storage or only produces a value.</summary>
/// <remarks>
/// The whole of what makes something assignable. A field access is a variable, a call's result is
/// not, and <c>f() = 1</c> is rejected by asking this rather than by a list of node kinds that
/// happens to be right.
/// </remarks>
public enum ValueCategory : byte
{
    /// <summary>A value; it can be read and nothing more.</summary>
    Value,

    /// <summary>Storage; it can be read, assigned and have its address taken.</summary>
    Variable,

    /// <summary>
    /// Storage that may be read and reached through, and not assigned.
    /// </summary>
    /// <remarks>
    /// <c>self</c> in a class, <c>super</c>, and a <c>final</c> field once it is settled. Distinct
    /// from <see cref="Value"/> because <c>self.count = 1</c> has to work while <c>self = other</c>
    /// must not — treating <c>self</c> as a plain value would forbid both.
    /// </remarks>
    ReadOnly,
}

/// <summary>A node of the tree the binder produces.</summary>
/// <remarks>
/// The bound tree is the syntax tree with every question answered: which symbol a name meant, what
/// type an expression has, which overload a call chose, where a conversion has to happen. The
/// generator reads it and never has to look anything up, which is what keeps code generation a
/// walk rather than a second analysis.
/// </remarks>
public abstract class BoundNode
{
    /// <summary>Where the syntax it came from sits.</summary>
    public Span Span { get; set; }
}

/// <summary>An expression, with its type settled.</summary>
public abstract class BoundExpression : BoundNode
{
    /// <summary>What it produces.</summary>
    public ASLType Type { get; set; } = null!;

    /// <summary>Whether it names storage.</summary>
    public ValueCategory Category { get; set; } = ValueCategory.Value;

    /// <summary>True when this or its type failed to bind.</summary>
    /// <remarks>
    /// Checked before reporting anything about an expression, so one unresolved name produces one
    /// diagnostic instead of one per operation performed on it.
    /// </remarks>
    public bool IsError => this is BoundError || Type is { IsError: true };

    /// <summary>True when it can be assigned to.</summary>
    public bool IsVariable => Category == ValueCategory.Variable;

    /// <summary>True when a member of it can be assigned, whether or not it can be itself.</summary>
    public bool IsStorage => Category is ValueCategory.Variable or ValueCategory.ReadOnly;

    /// <summary>True when it reads through a read-only reference: an <c>in</c> parameter, a <c>ref final</c> local, or
    /// a field of a struct reached through one. Neither it nor a field of it is written, and a method called on it
    /// runs on a copy.</summary>
    public bool IsReadOnlyReference => this switch
    {
        BoundParameter { Parameter.Mode: ParameterMode.In } => true,
        BoundLocal { Local.IsRefFinal: true } => true,
        BoundFieldAccess { Target: { } inner } => inner.IsStruct && inner.IsReadOnlyReference,
        _ => false,
    };

    /// <summary>True when its type is a struct.</summary>
    public bool IsStruct => Type is AggregateType { Definition.AggregateKind: AggregateKind.Struct };
}

/// <summary>A statement.</summary>
public abstract class BoundStatement : BoundNode;

/// <summary>Something that did not bind. Carries the error type so it absorbs further reports.</summary>
public sealed class BoundError : BoundExpression;

/// <summary>A constant.</summary>
public sealed class BoundLiteral : BoundExpression
{
    /// <summary>Its value when it is integral.</summary>
    public long IntValue { get; set; }

    /// <summary>Its value when it is real.</summary>
    public double RealValue { get; set; }

    /// <summary>Its value when it is text.</summary>
    public string TextValue { get; set; } = string.Empty;

    /// <summary>Its value when it is boolean.</summary>
    public bool BoolValue { get; set; }

    /// <summary>Whether it is the null literal.</summary>
    public bool IsNull { get; set; }

    /// <summary>
    /// Whether it was written in hexadecimal or binary and fills all thirty-two bits.
    /// </summary>
    /// <remarks>
    /// <c>0xFFFFFFFF</c> is an <c>int</c> holding those bits, which is −1, because a hexadecimal
    /// literal is a bit pattern and every language in this family reads it as one. Widening that to a
    /// <c>long</c> sign-extends it, so <c>n &amp; 0xFFFFFFFF</c> masks nothing and
    /// <c>let k: long = 0xFFFFFFFF</c> is −1: the number on the page is not the number in the variable.
    /// Recorded here so the conversion can say so instead of doing it silently.
    /// </remarks>
    public bool IsWideBitPattern { get; set; }
}

/// <summary>Reading a local.</summary>
public sealed class BoundLocal : BoundExpression
{
    /// <summary>Which local.</summary>
    public LocalSymbol Local { get; set; } = null!;
}

/// <summary>Reading a parameter.</summary>
public sealed class BoundParameter : BoundExpression
{
    /// <summary>Which parameter.</summary>
    public ParameterSymbol Parameter { get; set; } = null!;
}

/// <summary>The instance the method was called on.</summary>
public sealed class BoundSelf : BoundExpression;

/// <summary>The base type's view of the instance.</summary>
public sealed class BoundSuper : BoundExpression;

/// <summary>A type used where a value would be, as the left of a static access.</summary>
public sealed class BoundTypeExpression : BoundExpression
{
    /// <summary>Which type.</summary>
    public TypeSymbol Referenced { get; set; } = null!;
}

/// <summary>Reading a field.</summary>
public sealed class BoundFieldAccess : BoundExpression
{
    /// <summary>The instance, or null for a static field.</summary>
    public BoundExpression? Target { get; set; }

    /// <summary>The type holding it, for a static field.</summary>
    public ASLType? StaticOwner { get; set; }

    /// <summary>Which field.</summary>
    public FieldSymbol Field { get; set; } = null!;
}

/// <summary>Reading one name of an enumeration.</summary>
public sealed class BoundEnumMemberAccess : BoundExpression
{
    /// <summary>Which member.</summary>
    public EnumMemberSymbol Member { get; set; } = null!;
}

/// <summary>One argument, with how it is passed.</summary>
/// <param name="Value">The value.</param>
/// <param name="Mode">How it is passed.</param>
public readonly record struct BoundArgument(BoundExpression Value, ParameterMode Mode);

/// <summary>Calling a method.</summary>
public sealed class BoundCall : BoundExpression
{
    /// <summary>The instance, or null for a static call.</summary>
    public BoundExpression? Target { get; set; }

    /// <summary>Which method was chosen.</summary>
    public MethodSymbol Method { get; set; } = null!;

    /// <summary>The arguments, already in parameter order with defaults filled in.</summary>
    /// <remarks>
    /// Reordered here rather than at run time, so a call written with named arguments in any order
    /// costs the same as one written positionally.
    /// </remarks>
    public IReadOnlyList<BoundArgument> Arguments { get; set; } = [];

    /// <summary>The type arguments the method was instantiated with.</summary>
    public IReadOnlyList<ASLType> MethodTypeArguments { get; set; } = [];

    /// <summary>The type holding it, for a static call.</summary>
    public ASLType? StaticOwner { get; set; }
}

/// <summary>Making an instance.</summary>
public sealed class BoundObjectCreation : BoundExpression
{
    /// <summary>The constructor, or null for a struct's implicit default.</summary>
    public MethodSymbol? Constructor { get; set; }

    /// <summary>The arguments.</summary>
    public IReadOnlyList<BoundArgument> Arguments { get; set; } = [];
}

/// <summary>Making an array.</summary>
public sealed class BoundArrayCreation : BoundExpression
{
    /// <summary>What it holds.</summary>
    public ASLType ElementType { get; set; } = null!;

    /// <summary>How long, when it was given a length.</summary>
    public BoundExpression? Length { get; set; }

    /// <summary>Its elements, when they were listed.</summary>
    public IReadOnlyList<BoundExpression> Elements { get; set; } = [];
}

/// <summary>An array's length.</summary>
public sealed class BoundArrayLength : BoundExpression
{
    /// <summary>The array.</summary>
    public BoundExpression Target { get; set; } = null!;
}

/// <summary>A member of an <c>any</c>, found by its name when it runs.</summary>
public sealed class BoundDynamicMember : BoundExpression
{
    /// <summary>The value.</summary>
    public BoundExpression Target { get; set; } = null!;

    /// <summary>The member's name.</summary>
    public string Name { get; set; } = string.Empty;
}

/// <summary>An operator on an <c>any</c>: <c>+ - * / %</c> and the comparisons, worked out on what the
/// values are when it runs.</summary>
public sealed class BoundDynamicBinary : BoundExpression
{
    /// <summary>Which operator.</summary>
    public TokenKind Operator { get; set; }

    /// <summary>The left operand, as an <c>any</c>.</summary>
    public BoundExpression Left { get; set; } = null!;

    /// <summary>The right operand, as an <c>any</c>.</summary>
    public BoundExpression Right { get; set; } = null!;
}

/// <summary>A method of an <c>any</c> called by its name: found on what it holds when it runs (a field holding a function,
/// when no method has the name).</summary>
public sealed class BoundDynamicMethodCall : BoundExpression
{
    /// <summary>The value called on, as an <c>any</c>.</summary>
    public BoundExpression Target { get; set; } = null!;

    /// <summary>The method's name.</summary>
    public string Name { get; set; } = string.Empty;

    /// <summary>The arguments, as an <c>any[]</c>.</summary>
    public BoundExpression Arguments { get; set; } = null!;
}

/// <summary>The function an <c>any</c> holds, called.</summary>
public sealed class BoundDynamicInvoke : BoundExpression
{
    /// <summary>The function, as an <c>any</c>.</summary>
    public BoundExpression Callee { get; set; } = null!;

    /// <summary>What it was called by, for what goes wrong.</summary>
    public string Name { get; set; } = string.Empty;

    /// <summary>The arguments, as an <c>any[]</c>.</summary>
    public BoundExpression Arguments { get; set; } = null!;
}

/// <summary>An item of an <c>any</c> by its position (an array's).</summary>
public sealed class BoundDynamicIndex : BoundExpression
{
    /// <summary>The value.</summary>
    public BoundExpression Target { get; set; } = null!;

    /// <summary>The positions, as an <c>any[]</c>.</summary>
    public BoundExpression Index { get; set; } = null!;
}

/// <summary><c>{ ...a, k: v, ...b }</c>: the parts' fields made one new object when it runs.</summary>
public sealed class BoundObjectSpread : BoundExpression
{
    /// <summary>The objects, in order (the fields written made one of their own), as an <c>any[]</c>.</summary>
    public BoundExpression Parts { get; set; } = null!;
}

/// <summary>An <c>any</c> as a condition: truthiness.</summary>
public sealed class BoundDynamicTruthy : BoundExpression
{
    /// <summary>The value.</summary>
    public BoundExpression Value { get; set; } = null!;
}

/// <summary>A string's length.</summary>
public sealed class BoundStringLength : BoundExpression
{
    /// <summary>The string.</summary>
    public BoundExpression Target { get; set; } = null!;
}

/// <summary>One character of a string.</summary>
public sealed class BoundStringIndex : BoundExpression
{
    /// <summary>The string.</summary>
    public BoundExpression Target { get; set; } = null!;

    /// <summary>Which character.</summary>
    public BoundExpression Index { get; set; } = null!;
}

/// <summary>Indexing an array.</summary>
public sealed class BoundElementAccess : BoundExpression
{
    /// <summary>The array.</summary>
    public BoundExpression Target { get; set; } = null!;

    /// <summary>The indices.</summary>
    public IReadOnlyList<BoundExpression> Indices { get; set; } = [];

    /// <summary>The <c>operator []</c> that reads, for a type that declares one.</summary>
    public MethodSymbol? Indexer { get; set; }

    /// <summary>The <c>operator []</c> that writes.</summary>
    /// <remarks>
    /// Looked up when the access is bound rather than at the assignment, because whether an
    /// expression can be written to is a property of the expression. Absent — including when it is
    /// out of reach from here — makes the access read-only, so a <c>private set</c> with a
    /// <c>public get</c> reports at the assignment and says the right thing.
    /// </remarks>
    public MethodSymbol? IndexerSet { get; set; }
}

/// <summary>
/// Changing a value's type.
/// </summary>
/// <remarks>
/// Every conversion is explicit in the bound tree, including the ones written nowhere in the source.
/// The generator then emits exactly what the node says instead of deciding for itself whether an
/// int needs widening — which is how a conversion the binder allowed and the generator forgot stops
/// being possible.
/// </remarks>
public sealed class BoundConversion : BoundExpression
{
    /// <summary>What is being converted.</summary>
    public BoundExpression Operand { get; set; } = null!;

    /// <summary>The user-defined conversion chosen, if any.</summary>
    public MethodSymbol? Method { get; set; }

    /// <summary>Whether the source asked for it.</summary>
    public bool IsExplicit { get; set; }

    /// <summary>Whether a value type is being put in a reference.</summary>
    public bool IsBoxing { get; set; }

    /// <summary>Whether a reference is being taken back out as a value type.</summary>
    public bool IsUnboxing { get; set; }

    /// <summary>Whether a string is being copied out into a character array.</summary>
    public bool IsStringToChars { get; set; }

    /// <summary>Whether a character array is being copied into a string.</summary>
    public bool IsCharsToString { get; set; }
}

/// <summary>An operator with one operand.</summary>
public sealed class BoundUnary : BoundExpression
{
    /// <summary>Which operator.</summary>
    public TokenKind Operator { get; set; } = TokenKind.Minus;

    /// <summary>Whether it was written before its operand.</summary>
    public bool IsPrefix { get; set; } = true;

    /// <summary>The operand.</summary>
    public BoundExpression Operand { get; set; } = null!;

    /// <summary>The user-defined operator chosen, if any.</summary>
    public MethodSymbol? Method { get; set; }
}

/// <summary>An operator with two operands.</summary>
public sealed class BoundBinary : BoundExpression
{
    /// <summary>Which operator.</summary>
    public TokenKind Operator { get; set; } = TokenKind.Plus;

    /// <summary>The left operand.</summary>
    public BoundExpression Left { get; set; } = null!;

    /// <summary>The right operand.</summary>
    public BoundExpression Right { get; set; } = null!;

    /// <summary>The user-defined operator chosen, if any.</summary>
    public MethodSymbol? Method { get; set; }
}

/// <summary>Storing a value.</summary>
public sealed class BoundAssignment : BoundExpression
{
    /// <summary>Where it goes.</summary>
    public BoundExpression Target { get; set; } = null!;

    /// <summary>What is stored.</summary>
    public BoundExpression Value { get; set; } = null!;

    /// <summary>The in-place operator chosen for a compound assignment, if any.</summary>
    public MethodSymbol? CompoundMethod { get; set; }
}

/// <summary>Choosing between two values.</summary>
public sealed class BoundConditional : BoundExpression
{
    /// <summary>What decides.</summary>
    public BoundExpression Condition { get; set; } = null!;

    /// <summary>The value when it holds.</summary>
    public BoundExpression WhenTrue { get; set; } = null!;

    /// <summary>The value when it does not.</summary>
    public BoundExpression WhenFalse { get; set; } = null!;
}

/// <summary><c>target?.access</c>: the access only when the target is not null.</summary>
public sealed class BoundConditionalAccess : BoundExpression
{
    /// <summary>What may be null, evaluated once.</summary>
    public BoundExpression Target { get; set; } = null!;

    /// <summary>The access, its target the <see cref="Receiver"/>.</summary>
    public BoundExpression Access { get; set; } = null!;

    /// <summary>The target's value inside the access.</summary>
    public BoundConditionalReceiver Receiver { get; set; } = null!;
}

/// <summary><c>new T(...) { ... }</c>: the object made, then each assignment or <c>Add</c> on it.</summary>
public sealed class BoundInitializedCreation : BoundExpression
{
    /// <summary>The creation.</summary>
    public BoundExpression Creation { get; set; } = null!;

    /// <summary>The new object inside the actions.</summary>
    public BoundConditionalReceiver Receiver { get; set; } = null!;

    /// <summary>What is done to it, in order.</summary>
    public IReadOnlyList<BoundExpression> Actions { get; set; } = [];
}

/// <summary>A switch expression: the value once, then the first arm whose test holds.</summary>
public sealed class BoundSwitchExpression : BoundExpression
{
    /// <summary>What is matched.</summary>
    public BoundExpression Value { get; set; } = null!;

    /// <summary>The value inside the tests.</summary>
    public BoundConditionalReceiver Receiver { get; set; } = null!;

    /// <summary>The arms: a test (null matches anything) and a result.</summary>
    public IReadOnlyList<(BoundExpression? Condition, BoundExpression Result)> Arms { get; set; } = [];

    /// <summary>What runs when no arm matches, when no arm is <c>_</c>.</summary>
    public BoundStatement? Unmatched { get; set; }
}

/// <summary>The target of a <see cref="BoundConditionalAccess"/>, known not to be null.</summary>
public sealed class BoundConditionalReceiver : BoundExpression;

/// <summary>Evaluates the setup in order, then produces a value.</summary>
public sealed class BoundSequence : BoundExpression
{
    public IReadOnlyList<LocalSymbol> Locals { get; set; } = [];
    public IReadOnlyList<BoundExpression> Before { get; set; } = [];
    public BoundExpression Value { get; set; } = null!;
}

/// <summary>A <c>case</c> label that is a pattern: a test of the switched value, true where the section runs.</summary>
public sealed class BoundPatternLabel : BoundExpression
{
    /// <summary>The test; null for one that matches anything.</summary>
    public BoundExpression? Condition { get; set; }
}

/// <summary>An arrow function with untyped parameters, waiting for the delegate that types them.</summary>
public sealed class BoundUntypedLambda : BoundExpression
{
    /// <summary>What was written.</summary>
    public AnonymousMethodExpression Syntax { get; set; } = null!;
}

/// <summary><c>await</c>: the async function stops until the promise settles, and goes on with its value
/// (an <c>any</c>, converted outside this node), or with its rejection thrown here.</summary>
public sealed class BoundAwait : BoundExpression
{
    /// <summary>The promise, as the library's <c>PromiseLike</c>.</summary>
    public BoundExpression Promise { get; set; } = null!;
}

/// <summary>A type's runtime handle.</summary>
public sealed class BoundTypeof : BoundExpression
{
    /// <summary>The type.</summary>
    public ASLType Referenced { get; set; } = null!;
}

/// <summary>Asking whether a value is of a type.</summary>
public sealed class BoundTypeTest : BoundExpression
{
    /// <summary>The value.</summary>
    public BoundExpression Operand { get; set; } = null!;

    /// <summary>The type tested against.</summary>
    public ASLType TargetType { get; set; } = null!;

    /// <summary><c>x is Dog d</c>'s <c>d</c>: the value as the type when it is one, else its zero.</summary>
    public LocalSymbol? Declared { get; set; }
}

/// <summary>Converting a value, yielding null when it is not of the type.</summary>
public sealed class BoundTypeCast : BoundExpression
{
    /// <summary>The value.</summary>
    public BoundExpression Operand { get; set; } = null!;

    /// <summary>The type converted to.</summary>
    public ASLType TargetType { get; set; } = null!;
}

/// <summary>Reading or writing through a property's accessors.</summary>
public sealed class BoundPropertyAccess : BoundExpression
{
    /// <summary>The instance, or null for a static property.</summary>
    public BoundExpression? Target { get; set; }

    /// <summary>The type holding it, for a static property.</summary>
    public ASLType? StaticOwner { get; set; }

    /// <summary>The getter, when one exists.</summary>
    public MethodSymbol? Getter { get; set; }

    /// <summary>The setter, when one exists.</summary>
    public MethodSymbol? Setter { get; set; }

    /// <summary>The indices, for an indexer.</summary>
    public IReadOnlyList<BoundExpression> Indices { get; set; } = [];
}

/// <summary>A default value for a type, used where one is needed and none was written.</summary>
public sealed class BoundDefaultValue : BoundExpression;

/// <summary>An object written inline (<c>{ title: "Wheat", price: 3 }</c>).</summary>
public sealed class BoundObjectLiteral : BoundExpression
{
    /// <summary>Its members, in source order.</summary>
    public IReadOnlyList<(string Key, BoundExpression Value)> Members { get; set; } = [];

    /// <summary>What it is made as standing alone (an object of its own type), when nothing converts it.</summary>
    public BoundExpression? Natural { get; set; }
}

/// <summary>An array written inline (<c>[1, 2, 3]</c>).</summary>
public sealed class BoundArrayLiteral : BoundExpression
{
    /// <summary>What it is made as standing alone (an array of what its items are), when nothing converts it.</summary>
    public BoundExpression? Natural { get; set; }

    /// <summary>Its elements.</summary>
    public IReadOnlyList<BoundExpression> Elements { get; set; } = [];

    /// <summary>Whether an element that is itself an array spreads into this one.</summary>
    /// <remarks>
    /// What makes an element's children mean what they look like: a list of elements written beside a
    /// literal child is that many children, not one child that happens to be a list.
    /// </remarks>
    public bool SplicesArrays { get; set; }

    /// <summary>Which elements are spread (<c>[a, ...more]</c>): each an array, its items this one's in its place.</summary>
    public IReadOnlyList<bool> Spreads { get; set; } = [];
}

/// <summary>Naming a method without calling it.</summary>
/// <remarks>
/// It carries the whole overload set rather than one method, because a name denoting several has no
/// single type to bind it to. Which one is meant — and whether naming one means anything here at all
/// — is decided where the value lands: a delegate answers both, and anything else reports.
/// </remarks>
public sealed class BoundMethodReference : BoundExpression
{
    /// <summary>The instance, or null for a static method.</summary>
    public BoundExpression? Receiver { get; set; }

    /// <summary>The name as written.</summary>
    public string Name { get; set; } = string.Empty;

    /// <summary>Every method it could mean.</summary>
    public IReadOnlyList<Symbol> Candidates { get; set; } = [];

    /// <summary>Which method, once a delegate has settled it.</summary>
    public MethodSymbol? Method { get; set; }
}

/// <summary>Making a delegate from a named method.</summary>
public sealed class BoundDelegateCreation : BoundExpression
{
    /// <summary>The overloads of a method group taken as an any, selected by its runtime arguments.</summary>
    public IReadOnlyList<MethodSymbol> Candidates { get; set; } = [];

    /// <summary>Which method it will call.</summary>
    public MethodSymbol Method { get; set; } = null!;

    /// <summary>The instance to call it on, or null for a static method.</summary>
    /// <remarks>
    /// Null for a static method even when one was written: holding a receiver would keep an object
    /// alive for a call that never looks at it.
    /// </remarks>
    public BoundExpression? Receiver { get; set; }
}

/// <summary>Calling through a delegate.</summary>
public sealed class BoundDelegateCall : BoundExpression
{
    /// <summary>The delegate.</summary>
    public BoundExpression Target { get; set; } = null!;

    /// <summary>The signature it is called through.</summary>
    public MethodSymbol Invoke { get; set; } = null!;

    /// <summary>The arguments.</summary>
    public IReadOnlyList<BoundArgument> Arguments { get; set; } = [];
}

/// <summary>One thing an anonymous method reads from the scope around it.</summary>
/// <param name="Captured">The symbol being captured.</param>
/// <param name="Field">The field on the closure object holding the copy.</param>
public readonly record struct BoundCapture(Symbol Captured, FieldSymbol Field);

/// <summary><c>f(...items)</c>: an argument whose items go into a <c>...rest</c> parameter, one by one. Never generated:
/// the call puts it in the array its rest is made of.</summary>
public sealed class BoundSpreadArgument : BoundExpression
{
    /// <summary>The items: an array, or an <c>any</c> holding one.</summary>
    public BoundExpression Operand { get; set; } = null!;
}

/// <summary>A function written where a value was expected.</summary>
public sealed class BoundAnonymousMethod : BoundExpression
{
    /// <summary>The method it became, on the closure type.</summary>
    public MethodSymbol Invoke { get; set; } = null!;

    /// <summary>Every <c>return</c> in its body, checked once a delegate settles the return type.</summary>
    public List<BoundReturn> Returns { get; } = [];

    /// <summary>
    /// What it reads from the scope around it.
    /// </summary>
    /// <remarks>
    /// Captured by value. Each closure gets its own copy at the moment it is made, which is what
    /// makes a closure created in a loop remember that pass rather than whatever the loop variable
    /// ended on.
    /// </remarks>
    public IReadOnlyList<BoundCapture> Captures { get; set; } = [];

    /// <summary>The parameters it was written with.</summary>
    public IReadOnlyList<ParameterSymbol> Parameters { get; set; } = [];

    /// <summary>
    /// The locals the body binds those parameters to.
    /// </summary>
    /// <remarks>
    /// One variable with two symbols: a parameter on the generated method, because that is how it
    /// arrives, and a local because that is how the body names it. Both have to end up naming the
    /// same slot, or a closure reads its own arguments as nothing.
    /// </remarks>
    public IReadOnlyList<LocalSymbol> ParameterLocals { get; set; } = [];

    /// <summary>The field holding the enclosing instance, when it captured one.</summary>
    public FieldSymbol? SelfField { get; set; }

    /// <summary>Its body, once a delegate has given it a signature to bind against.</summary>
    public BoundBlock? Body { get; set; }

    /// <summary>The syntax of its body, kept until then.</summary>
    public BlockStatement? Syntax { get; set; }

    /// <summary>Whether it was written <c>async</c>: its invoke makes a machine (<see cref="AsyncInfo"/>) as an async function does.</summary>
    public bool IsAsync { get; set; }

    /// <summary>An async one's locals, its parameters' among them: each a field of its machine.</summary>
    public List<LocalSymbol> Locals { get; } = [];

    /// <summary>The return type written after its parameters, or null: its own type's (a promise, for an async one).</summary>
    public ASLType? WrittenReturn { get; set; }

    /// <summary>An async one's machine, once a delegate has said what its promise holds.</summary>
    public TypeSymbol? Machine { get; set; }

    /// <summary>Whether it reads <c>self</c> from the method that wrote it.</summary>
    public bool CapturesSelf { get; set; }

    /// <summary>The type standing in for the closure object, holding one field per capture.</summary>
    public TypeSymbol? ClosureType { get; set; }
}

/// <summary>The state machine an iterator method becomes.</summary>
/// <remarks>
/// <para>
/// A method with a <c>yield</c> is not one function but four: the factory the caller gets, which
/// makes the machine and copies the arguments in; <c>Next</c>, which is the original body chopped at
/// its yields; <c>Current</c>, which hands back what the last yield wrote; and <c>GetIterator</c>,
/// which returns the machine itself — one object is both the sequence and the cursor over it, so
/// iterating what an iterator returned allocates nothing more.
/// </para>
/// <para>
/// Every parameter and local becomes a field, because the body stops between statements and comes
/// back, and a frame does not survive that.
/// </para>
/// </remarks>
public sealed class IteratorInfo
{
    /// <summary>What the sequence yields.</summary>
    public ASLType ElementType { get; init; } = null!;

    /// <summary>The generated type.</summary>
    public TypeSymbol Machine { get; init; } = null!;

    /// <summary>Where execution resumes: 0 at the start, -1 once finished.</summary>
    public FieldSymbol StateField { get; init; } = null!;

    /// <summary>Whether the suspended body is being returned from.</summary>
    public FieldSymbol ClosingField { get; init; } = null!;

    /// <summary>What the last yield wrote.</summary>
    public FieldSymbol CurrentField { get; init; } = null!;

    /// <summary>The enclosing instance, when the body reads it.</summary>
    public FieldSymbol? SelfField { get; init; }

    /// <summary>Every parameter and local, and the field each became.</summary>
    public List<BoundCapture> Slots { get; } = [];

    /// <summary>Advances the sequence.</summary>
    public MethodSymbol Next { get; init; } = null!;

    /// <summary>Reads what it is on.</summary>
    public MethodSymbol Current { get; init; } = null!;

    /// <summary>Hands back the machine itself.</summary>
    public MethodSymbol GetIterator { get; init; } = null!;

    /// <summary>Returns from the suspended body, running its cleanup.</summary>
    public MethodSymbol Close { get; init; } = null!;
}

/// <summary>Statements in a scope.</summary>
public sealed class BoundBlock : BoundStatement
{
    /// <summary>The statements, in order.</summary>
    public IReadOnlyList<BoundStatement> Statements { get; set; } = [];
}

/// <summary>Introducing a local.</summary>
/// <summary>One name introduced by a declaration, and what it starts as.</summary>
/// <param name="Local">The local.</param>
/// <param name="Initializer">Its initial value, if it was given one.</param>
public readonly record struct BoundDeclarator(LocalSymbol Local, BoundExpression? Initializer);

/// <summary>Introducing one or more locals.</summary>
/// <remarks>
/// A list, because <c>let a = 1, b = 2;</c> is one statement: splitting it here would give the two
/// halves separate spans and make a diagnostic point at half a line.
/// </remarks>
public sealed class BoundLocalDeclaration : BoundStatement
{
    /// <summary>The names it introduces, in order.</summary>
    public List<BoundDeclarator> Declarations { get; } = [];
}

/// <summary>An expression evaluated for its effect.</summary>
public sealed class BoundExpressionStatement : BoundStatement
{
    /// <summary>The expression.</summary>
    public BoundExpression Expression { get; set; } = null!;
}

/// <summary>A branch.</summary>
public sealed class BoundIf : BoundStatement
{
    /// <summary>What decides.</summary>
    public BoundExpression Condition { get; set; } = null!;

    /// <summary>What runs when it holds.</summary>
    public BoundStatement ThenBranch { get; set; } = null!;

    /// <summary>What runs when it does not.</summary>
    public BoundStatement? ElseBranch { get; set; }
}

/// <summary>A loop that tests before each pass.</summary>
public sealed class BoundWhile : BoundStatement
{
    /// <summary>Whether the body runs before the condition is first tested.</summary>
    /// <remarks>
    /// The difference matters to reachability, not only to code generation: a <c>do</c> body runs at
    /// least once, so it decides for the loop, and a <c>while</c> may run zero times.
    /// </remarks>
    public bool IsDoWhile { get; set; }

    /// <summary>What decides.</summary>
    public BoundExpression Condition { get; set; } = null!;

    /// <summary>What repeats.</summary>
    public BoundStatement Body { get; set; } = null!;
}

/// <summary>A loop that tests after each pass.</summary>
public sealed class BoundDoWhile : BoundStatement
{
    /// <summary>What repeats.</summary>
    public BoundStatement Body { get; set; } = null!;

    /// <summary>What decides.</summary>
    public BoundExpression Condition { get; set; } = null!;
}

/// <summary>A counted loop.</summary>
public sealed class BoundFor : BoundStatement
{
    /// <summary>What runs once before it.</summary>
    public BoundStatement? Initializer { get; set; }

    /// <summary>What decides, or null for a loop with no test.</summary>
    public BoundExpression? Condition { get; set; }

    /// <summary>What runs after each pass.</summary>
    public IReadOnlyList<BoundExpression> Increments { get; set; } = [];

    /// <summary>
    /// What runs after each pass before the increments: each loop variable an anonymous function shares put in a new
    /// box holding its value, so a function made in a pass keeps that pass's value rather than the one the loop ends with.
    /// </summary>
    public IReadOnlyList<BoundExpression> Renewals { get; set; } = [];

    /// <summary>What repeats.</summary>
    public BoundStatement Body { get; set; } = null!;
}

/// <summary>A loop over a collection.</summary>
public sealed class BoundForeach : BoundStatement
{
    /// <summary>The locals each element is bound to.</summary>
    public IReadOnlyList<LocalSymbol> Locals { get; set; } = [];

    /// <summary>What is iterated.</summary>
    public BoundExpression Collection { get; set; } = null!;

    /// <summary>What repeats.</summary>
    public BoundStatement Body { get; set; } = null!;

    /// <summary>The iterator the collection hands out, for anything that is not an array.</summary>
    public MethodSymbol? GetIterator { get; set; }

    /// <summary>What <see cref="GetIterator"/> returns.</summary>
    public ASLType? IteratorType { get; set; }

    /// <summary>The iterator's <c>Current</c>.</summary>
    public MethodSymbol? Current { get; set; }

    /// <summary>The iterator's <c>Next</c>.</summary>
    public MethodSymbol? Next { get; set; }

    /// <summary>
    /// For a destructuring loop, which field each name reads.
    /// </summary>
    /// <remarks>
    /// <c>foreach (const [key, value] in map)</c> takes the element apart by its public instance
    /// fields in declaration order, which is what makes a two-field entry type work without the
    /// language knowing anything about maps. Empty for an ordinary loop.
    /// </remarks>
    public IReadOnlyList<FieldSymbol?> DestructuredFields { get; set; } = [];

    /// <summary>In an async function, the locals holding what is iterated and where the loop is (its
    /// index, or its iterator): fields of the machine, so an await in the body does not lose them.</summary>
    public LocalSymbol? KeptCollection { get; set; }

    /// <summary>See <see cref="KeptCollection"/>.</summary>
    public LocalSymbol? KeptCursor { get; set; }
}

/// <summary>One arm of a switch.</summary>
/// <param name="Labels">The values it matches.</param>
/// <param name="HasDefault">Whether it is the default arm.</param>
/// <param name="Statements">What runs.</param>
public readonly record struct BoundSwitchSection(
    IReadOnlyList<BoundExpression> Labels, bool HasDefault, IReadOnlyList<BoundStatement> Statements);

/// <summary>A multi-way branch.</summary>
public sealed class BoundSwitch : BoundStatement
{
    /// <summary>What is matched.</summary>
    public BoundExpression Value { get; set; } = null!;

    /// <summary>The value as a pattern label reads it (<c>case int n when n &lt; 0:</c>).</summary>
    public BoundConditionalReceiver? Receiver { get; set; }

    /// <summary>The arms.</summary>
    public IReadOnlyList<BoundSwitchSection> Sections { get; set; } = [];
}

/// <summary>Leaving the method.</summary>
public sealed class BoundReturn : BoundStatement
{
    /// <summary>The value, or null.</summary>
    public BoundExpression? Value { get; set; }
}

/// <summary>Producing one value from an iterator.</summary>
public sealed class BoundYieldReturn : BoundStatement
{
    /// <summary>The value.</summary>
    public BoundExpression Value { get; set; } = null!;
}

/// <summary>Ending an iterator.</summary>
public sealed class BoundYieldBreak : BoundStatement;

/// <summary>Leaving the nearest loop or switch.</summary>
public sealed class BoundBreak : BoundStatement;

/// <summary>Starting the nearest loop's next pass.</summary>
public sealed class BoundContinue : BoundStatement;

/// <summary>Raising an exception.</summary>
public sealed class BoundThrow : BoundStatement
{
    /// <summary>What to raise, or null to re-raise.</summary>
    public BoundExpression? Value { get; set; }
}

/// <summary>One handler.</summary>
/// <param name="ExceptionType">What it catches, or null for a bare catch.</param>
/// <param name="Local">The local bound to the exception, or null.</param>
/// <param name="Body">What runs.</param>
public readonly record struct BoundCatch(ASLType? ExceptionType, LocalSymbol? Local, BoundBlock Body);

/// <summary>Guarded code.</summary>
public sealed class BoundTry : BoundStatement
{
    /// <summary>The guarded block.</summary>
    public BoundBlock Body { get; set; } = null!;

    /// <summary>The handlers.</summary>
    public IReadOnlyList<BoundCatch> Catches { get; set; } = [];

    /// <summary>What runs however the block was left.</summary>
    public BoundBlock? FinallyBlock { get; set; }
}

/// <summary>Nothing.</summary>
public sealed class BoundNoOp : BoundStatement;

/// <summary>The state machine an async function becomes.</summary>
/// <remarks>
/// Two functions: the function the caller sees, which makes the machine, copies the arguments in and
/// hands it to <c>AsyncRun.start</c> (the promise it returns is the function's), and <c>step</c>, the
/// body cut at its awaits, which the run calls with itself each time the body goes on. Every parameter
/// and local is a field, because the body stops at each await and the frame does not survive it.
/// </remarks>
public sealed class AsyncInfo
{
    /// <summary>The generated type.</summary>
    public TypeSymbol Machine { get; init; } = null!;

    /// <summary>Where the body goes on from: 0 at the start, then one more for each await.</summary>
    public FieldSymbol StateField { get; init; } = null!;

    /// <summary>The enclosing instance, when the body reads it.</summary>
    public FieldSymbol? SelfField { get; init; }

    /// <summary>An async closure's: what its closure holds (its captures, the enclosing instance), each copied
    /// into a field of the machine when the machine is made.</summary>
    public List<(FieldSymbol From, FieldSymbol To)> Copies { get; } = [];

    /// <summary>Whether it is a closure's invoke: the receiver is the closure, read through <see cref="Copies"/>.</summary>
    public bool IsClosure { get; init; }

    /// <summary>Every parameter and local, and the field each became.</summary>
    public List<BoundCapture> Slots { get; } = [];

    /// <summary>The body, taking the run that steps it.</summary>
    public MethodSymbol Step { get; init; } = null!;

    /// <summary>What the promise holds: <c>T</c>, or void.</summary>
    public ASLType Result { get; init; } = null!;

    /// <summary>The library's <c>AsyncBody</c>, which the machine is.</summary>
    public ASLType BodyType { get; init; } = null!;

    /// <summary><c>AsyncRun.start&lt;T&gt;</c>, or <c>startVoid</c>.</summary>
    public MethodSymbol Start { get; init; } = null!;

    /// <summary><c>AsyncRun.suspend</c>: an await stops on a promise.</summary>
    public MethodSymbol Suspend { get; init; } = null!;

    /// <summary><c>AsyncRun.resumed</c>: what the await went on with.</summary>
    public MethodSymbol Resumed { get; init; } = null!;

    /// <summary><c>AsyncRun.finish</c>: a return settles the promise.</summary>
    public MethodSymbol Finish { get; init; } = null!;
}
