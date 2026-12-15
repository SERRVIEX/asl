#nullable enable
using System.Collections.Generic;

namespace ASL.Syntax;

using ASL.Lexing;

/// <summary>Anything that produces a value.</summary>
public abstract class Expression : Node;

/// <summary>A literal, kept as its source text until the binder gives it a type.</summary>
/// <remarks>
/// The text rather than a parsed value, because what <c>1</c> means depends on where it lands: an
/// <c>int</c>, a <c>long</c>, a <c>float</c> in a context expecting one. Parsing it here would fix
/// the answer before anything knew the question.
/// </remarks>
public sealed class LiteralExpression : Expression
{
    /// <summary>Which kind of literal.</summary>
    public TokenKind Literal { get; set; } = TokenKind.IntLiteral;

    /// <summary>Its source text, quotes and suffix included.</summary>
    public string Text { get; set; } = string.Empty;
}

/// <summary>A bare name, possibly with type arguments.</summary>
public sealed class NameExpression : Expression
{
    /// <summary>The identifier.</summary>
    public string Name { get; set; } = string.Empty;

    /// <summary>Its type arguments, if any.</summary>
    public IReadOnlyList<TypeSyntax> TypeArguments { get; set; } = [];
}

/// <summary>The instance a method was called on.</summary>
public sealed class SelfExpression : Expression;

/// <summary>The base type's version of a member.</summary>
public sealed class SuperExpression : Expression;

/// <summary>An expression in parentheses.</summary>
/// <remarks>
/// Kept rather than folded away. It carries no meaning for evaluation, but it does for anything that
/// reads the source back — a formatter, or a diagnostic quoting what was written.
/// </remarks>
public sealed class ParenthesizedExpression : Expression
{
    /// <summary>What was in the parentheses.</summary>
    public Expression? Inner { get; set; }
}

/// <summary>Reaching a member of something.</summary>
public sealed class MemberAccessExpression : Expression
{
    /// <summary>What the member is on.</summary>
    public Expression? Target { get; set; }

    /// <summary>The member's name.</summary>
    public string Name { get; set; } = string.Empty;

    /// <summary>Where the name sits, for a diagnostic that should point at it alone.</summary>
    public Span NameSpan { get; set; }

    /// <summary>Type arguments on the member.</summary>
    public IReadOnlyList<TypeSyntax> TypeArguments { get; set; } = [];
}

/// <summary>Indexing something.</summary>
public sealed class ElementAccessExpression : Expression
{
    /// <summary>What is being indexed.</summary>
    public Expression? Target { get; set; }

    /// <summary>The indices; more than one for a multidimensional array.</summary>
    public IReadOnlyList<Expression> Indices { get; set; } = [];
}

/// <summary>One argument in a call, or one attribute on an element.</summary>
public sealed class ArgumentSyntax : Node
{
    /// <summary>How it is passed.</summary>
    public ParameterMode Mode { get; set; } = ParameterMode.Value;

    /// <summary>The parameter it names, when it is named.</summary>
    public string Name { get; set; } = string.Empty;

    /// <summary>The group label it belongs to.</summary>
    public string Label { get; set; } = string.Empty;

    /// <summary>Where the name sits.</summary>
    public Span NameSpan { get; set; }

    /// <summary>Whether it is positional, part of a group, or an element attribute.</summary>
    public ArgumentPlacement Placement { get; set; } = ArgumentPlacement.Positional;

    /// <summary>The value.</summary>
    public Expression? Value { get; set; }

    /// <summary>A markup spread, <c>&lt;View {...rest} /&gt;</c>: every field of <see cref="Value"/> given as a prop.</summary>
    public bool IsSpread { get; set; }
}

/// <summary>Calling something.</summary>
public sealed class InvocationExpression : Expression
{
    /// <summary>What is being called.</summary>
    public Expression? Target { get; set; }

    /// <summary>The arguments.</summary>
    public IReadOnlyList<ArgumentSyntax> Arguments { get; set; } = [];

    /// <summary>For a capitalized tag (a component, made by the reconciler): the same tag as a plain call,
    /// its key an argument - what the binder uses instead when the name is one of the host's own
    /// components (<c>React.Native</c>: <c>View</c>, <c>Text</c>, <c>Pressable</c>...), which draw
    /// a native control and have no hooks to keep.</summary>
    public InvocationExpression? Native { get; set; }
}

/// <summary>Making an instance of a type.</summary>
public sealed class ObjectCreationExpression : Expression
{
    /// <summary>What to make.</summary>
    public TypeSyntax? Type { get; set; }

    /// <summary>The constructor arguments.</summary>
    public IReadOnlyList<ArgumentSyntax> Arguments { get; set; } = [];

    /// <summary><c>{ Name = "rex", Age = 3 }</c> or <c>{ 1, 2, 3 }</c> after it: assignments and
    /// <c>Add</c> calls on the new object (a <see cref="ConditionalReceiverExpression"/>).</summary>
    public IReadOnlyList<Expression> Initializers { get; set; } = [];
}

/// <summary><c>value switch { 1 =&gt; "one", &lt; 0 =&gt; "negative", _ =&gt; "other" }</c>.</summary>
public sealed class SwitchExpression : Expression
{
    /// <summary>What is matched, evaluated once.</summary>
    public Expression Value { get; set; } = null!;

    /// <summary>The arms, in order: the first that matches gives the value.</summary>
    public IReadOnlyList<SwitchArm> Arms { get; set; } = [];
}

/// <summary>One arm: when it matches (a condition on a <see cref="ConditionalReceiverExpression"/>,
/// null for <c>_</c>), and what it gives.</summary>
public sealed class SwitchArm : Node
{
    /// <summary>The test, or null when the arm matches anything.</summary>
    public Expression? Condition { get; set; }

    /// <summary>The value.</summary>
    public Expression Result { get; set; } = null!;
}

/// <summary>Making an array, either sized or listed.</summary>
public sealed class ArrayCreationExpression : Expression
{
    /// <summary>What the array holds.</summary>
    public TypeSyntax? ElementType { get; set; }

    /// <summary>How long it is, or null when the elements say.</summary>
    public Expression? Length { get; set; }

    /// <summary>The elements, when they were listed.</summary>
    public IReadOnlyList<Expression> Elements { get; set; } = [];

    /// <summary>
    /// Whether elements were written at all.
    /// </summary>
    /// <remarks>
    /// Separate from the list being empty, because <c>new int[0]</c> and <c>new int[] { }</c> are
    /// both empty and only one of them was given a length.
    /// </remarks>
    public bool HasElements { get; set; }
}

/// <summary>A parenthesised cast.</summary>
public sealed class CastExpression : Expression
{
    /// <summary>The type to cast to.</summary>
    public TypeSyntax? Type { get; set; }

    /// <summary>What is being cast.</summary>
    public Expression? Operand { get; set; }
}

/// <summary>An operator before its operand.</summary>
public sealed class UnaryExpression : Expression
{
    /// <summary>Which operator.</summary>
    public TokenKind Operator { get; set; } = TokenKind.Minus;

    /// <summary>What it applies to.</summary>
    public Expression? Operand { get; set; }
}

/// <summary>An operator after its operand.</summary>
public sealed class PostfixExpression : Expression
{
    /// <summary>Which operator.</summary>
    public TokenKind Operator { get; set; } = TokenKind.PlusPlus;

    /// <summary>What it applies to.</summary>
    public Expression? Operand { get; set; }
}

/// <summary>An operator between two operands.</summary>
public sealed class BinaryExpression : Expression
{
    /// <summary>Which operator.</summary>
    public TokenKind Operator { get; set; } = TokenKind.Plus;

    /// <summary>The left operand.</summary>
    public Expression? Left { get; set; }

    /// <summary>The right operand.</summary>
    public Expression? Right { get; set; }
}

/// <summary>A choice between two values.</summary>
public sealed class ConditionalExpression : Expression
{
    /// <summary>What decides.</summary>
    public Expression? Condition { get; set; }

    /// <summary>The value when it holds.</summary>
    public Expression? WhenTrue { get; set; }

    /// <summary>The value when it does not.</summary>
    public Expression? WhenFalse { get; set; }
}

/// <summary>Storing a value, possibly combining it with what is there.</summary>
public sealed class AssignmentExpression : Expression
{
    /// <summary>A script's `const` given its value where its line stands: the one write a read-only variable has.</summary>
    public bool Initializes { get; set; }

    /// <summary>Which assignment: plain, or one of the compound forms.</summary>
    public TokenKind Operator { get; set; } = TokenKind.Equal;

    /// <summary>What is assigned to.</summary>
    public Expression? Target { get; set; }

    /// <summary>What is assigned.</summary>
    public Expression? Value { get; set; }
}

/// <summary>Waiting for something to finish.</summary>
public sealed class AwaitExpression : Expression
{
    /// <summary>What to wait for.</summary>
    public Expression? Operand { get; set; }
}

/// <summary>The runtime handle for a type.</summary>
public sealed class TypeofExpression : Expression
{
    /// <summary>The type.</summary>
    public TypeSyntax? Type { get; set; }
}

/// <summary>Asking whether a value is of a type.</summary>
public sealed class TypeTestExpression : Expression
{
    /// <summary>The value.</summary>
    public Expression? Operand { get; set; }

    /// <summary>The type to test against.</summary>
    public TypeSyntax? Type { get; set; }

    /// <summary><c>x is Dog d</c>: the variable that holds it as one, or null.</summary>
    public string? Designation { get; set; }

    /// <summary>Where the variable's name sits.</summary>
    public Span DesignationSpan { get; set; }
}

/// <summary>Converting a value to a type, yielding null when it is not one.</summary>
public sealed class TypeCastExpression : Expression
{
    /// <summary>The value.</summary>
    public Expression? Operand { get; set; }

    /// <summary>The type to convert to.</summary>
    public TypeSyntax? Type { get; set; }
}

/// <summary>A function written where a value is expected.</summary>
public sealed class AnonymousMethodExpression : Expression
{
    /// <summary>Its parameters.</summary>
    public IReadOnlyList<ParameterSyntax> Parameters { get; set; } = [];

    /// <summary>Its body.</summary>
    public BlockStatement? Body { get; set; }

    /// <summary>Whether it was written <c>=&gt; value</c>: its body one return, which a delegate that
    /// returns nothing takes as a statement.</summary>
    public bool IsArrow { get; set; }

    /// <summary>Whether it was written <c>async</c>: it may await, and gives back a promise.</summary>
    public bool IsAsync { get; set; }

    /// <summary>The return type written after its parameters (<c>(x: int): string =&gt; ...</c>), or null.</summary>
    public TypeSyntax? ReturnType { get; set; }
}

/// <summary><c>target?.rest</c>: the rest only when the target is not null, and null when it is.</summary>
public sealed class ConditionalAccessExpression : Expression
{
    /// <summary>What may be null.</summary>
    public Expression Target { get; set; } = null!;

    /// <summary>What is done with it, built on a <see cref="ConditionalReceiverExpression"/>.</summary>
    public Expression Access { get; set; } = null!;
}

/// <summary>The target of a <see cref="ConditionalAccessExpression"/>, inside its access: already
/// evaluated, and not null.</summary>
public sealed class ConditionalReceiverExpression : Expression;

/// <summary>A <c>case</c> label that is a pattern and not a constant (<c>case int n when n &lt; 0:</c>,
/// <c>case &gt; 10:</c>): a test on the switched value, read through a <see cref="ConditionalReceiverExpression"/>.</summary>
public sealed class PatternLabelExpression : Expression
{
    /// <summary>The test, guard included; null for one that matches anything (<c>case _:</c>).</summary>
    public Expression? Condition { get; set; }
}

/// <summary>One key and value in a JSON object.</summary>
public sealed class ObjectMemberSyntax : Node
{
    /// <summary>The key.</summary>
    public string Key { get; set; } = string.Empty;

    /// <summary>Where the key sits.</summary>
    public Span KeySpan { get; set; }

    /// <summary>The value.</summary>
    public Expression? Value { get; set; }

    /// <summary>Whether it is <c>...value</c>: another object's fields spread in.</summary>
    public bool Spread { get; set; }

    /// <summary><c>[key]: value</c>: the key worked out when it runs, or null for one written.</summary>
    public Expression? ComputedKey { get; set; }
}

/// <summary>A JSON object written inline.</summary>
public sealed class ObjectLiteralExpression : Expression
{
    /// <summary>Its members, in source order.</summary>
    public IReadOnlyList<ObjectMemberSyntax> Members { get; set; } = [];
}

/// <summary>
/// One name of a destructuring declaration (<c>const { a, b = 1, ...rest } = o;</c>, <c>const [x, , ...more] = xs;</c>), read
/// from the value the declaration holds: a field of it, an item of it, or the rest of it. The parser writes the pattern
/// as one declaration of a name for the value and one for each name it takes.
/// </summary>
public sealed class DestructuredExpression : Expression
{
    /// <summary>What it is read from: the name the value is held by.</summary>
    public Expression Source { get; set; } = null!;

    /// <summary>The field it is (an object pattern), or null for an item.</summary>
    public string? Key { get; set; }

    /// <summary>The item it is (an array pattern): its index, or the first the rest takes.</summary>
    public int Index { get; set; }

    /// <summary>Whether it was written in an array pattern: an item, or the rest of the items.</summary>
    public bool IsItem { get; set; }

    /// <summary>Whether it is the rest: the items from <see cref="Index"/> on, or the fields not in <see cref="Taken"/>.</summary>
    public bool IsRest { get; set; }

    /// <summary>The fields the others take, which the rest of an object leaves out.</summary>
    public IReadOnlyList<string> Taken { get; set; } = [];

    /// <summary>Its value when the field or the item is null or not there, or null.</summary>
    public Expression? Default { get; set; }

    /// <summary>For the whole value, held under a name of its own, the type written after the pattern
    /// (<c>const { a }: Props = o;</c>): the source is that value, made that type as a declaration's would be.</summary>
    public TypeSyntax? WholeAs { get; set; }
}

/// <summary>A JSON array written inline.</summary>
public sealed class ArrayLiteralExpression : Expression
{
    /// <summary>Its elements.</summary>
    public IReadOnlyList<Expression> Elements { get; set; } = [];

    /// <summary>Whether any element that is an array is spread into this one (an element's children: what takes them
    /// spreads them).</summary>
    public bool SplicesArrays { get; set; }

    /// <summary>Which elements were written spread (<c>[a, ...more]</c>): their items are this array's, in their place.</summary>
    public IReadOnlyList<bool> Spreads { get; set; } = [];
}
