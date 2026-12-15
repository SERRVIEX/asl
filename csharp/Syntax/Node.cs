#nullable enable
using System;
using System.Collections.Generic;

namespace ASL.Syntax;

using ASL.Lexing;

/// <summary>How a parameter is passed.</summary>
public enum ParameterMode : byte
{
    /// <summary>Passed by value.</summary>
    Value,

    /// <summary>Passed by reference.</summary>
    Ref,

    /// <summary>Passed by reference and assigned by the callee.</summary>
    Out,

    /// <summary>Passed by reference and only read (C#'s <c>in</c>): no copy of a struct, and no write to it.</summary>
    In,
}

/// <summary>Where an argument sits in a call.</summary>
public enum ArgumentPlacement : byte
{
    /// <summary>An ordinary argument, matched by position.</summary>
    Positional,

    /// <summary>Part of a labelled group.</summary>
    Group,

    /// <summary>An element attribute, matched by name.</summary>
    Attribute,
}

/// <summary>
/// The modifiers on a declaration, as a set.
/// </summary>
/// <remarks>
/// One value rather than a boolean each, because they are asked about as a group — "is any access
/// modifier present", "is this both abstract and final" — far more often than one at a time.
/// </remarks>
[Flags]
public enum Modifier : ushort
{
    /// <summary>None.</summary>
    None = 0,

    /// <summary>Visible everywhere.</summary>
    Public = 1 << 0,

    /// <summary>Visible only inside the declaring type.</summary>
    Private = 1 << 1,

    /// <summary>Visible to the declaring type and to what extends it.</summary>
    Protected = 1 << 2,

    /// <summary>Visible inside the module.</summary>
    Internal = 1 << 3,

    /// <summary>Belongs to the type rather than to an instance.</summary>
    Static = 1 << 4,

    /// <summary>Has no body and must be overridden.</summary>
    Abstract = 1 << 5,

    /// <summary>May be overridden.</summary>
    Virtual = 1 << 6,

    /// <summary>Replaces an inherited member.</summary>
    Override = 1 << 7,

    /// <summary>Cannot be overridden, extended, or assigned again after it is settled.</summary>
    Final = 1 << 8,

    /// <summary>A folded constant, so its value must be a literal.</summary>
    Const = 1 << 9,

    /// <summary>Implemented outside the language.</summary>
    Extern = 1 << 11,

    /// <summary>May suspend and resume.</summary>
    Async = 1 << 12,
}

/// <summary>The modifiers that decide visibility.</summary>
public static class Modifiers
{
    /// <summary>Every access modifier, so "was one given" is one test.</summary>
    public const Modifier Access = Modifier.Public | Modifier.Private | Modifier.Protected | Modifier.Internal;
}

/// <summary>Anything that came from a range of source.</summary>
/// <remarks>
/// A class hierarchy with pattern matching rather than a tag plus a cast. The C++ carries a
/// <c>NodeKind</c> because it has to switch on something; here the type is the tag, and the compiler
/// checks that every case is handled.
/// </remarks>
public abstract class Node
{
    /// <summary>Where this node's text sits in the file.</summary>
    public Span Span { get; set; }
}

/// <summary>A type as it was written.</summary>
/// <remarks>
/// Syntax, not a resolved type. <c>Foo</c> here is a name and two angle brackets; what it refers to
/// is the binder's answer, and keeping the two apart is what lets a name be reported as unresolved
/// rather than silently becoming something else.
/// </remarks>
public abstract class TypeSyntax : Node;

/// <summary>One part of a dotted type name, with any type arguments attached to it.</summary>
/// <param name="Name">The identifier.</param>
/// <param name="NameSpan">Where it sits.</param>
/// <param name="TypeArguments">Its type arguments, if any.</param>
public readonly record struct NameSegment(string Name, Span NameSpan, IReadOnlyList<TypeSyntax> TypeArguments);

/// <summary>A named type, possibly dotted and possibly generic.</summary>
public sealed class NamedTypeSyntax : TypeSyntax
{
    /// <summary>The dotted parts, outermost first.</summary>
    public IReadOnlyList<NameSegment> Segments { get; set; } = [];
}

/// <summary>One of the built-in types, named by its keyword.</summary>
public sealed class PredefinedTypeSyntax : TypeSyntax
{
    /// <summary>Which keyword.</summary>
    public TokenKind Keyword { get; set; } = TokenKind.Void;
}

/// <summary>An array of something.</summary>
public sealed class TupleTypeSyntax : TypeSyntax
{
    /// <summary>Each item's type, in order.</summary>
    public IReadOnlyList<TypeSyntax> Items { get; set; } = [];
}

/// <summary>An array type: <c>int[]</c>.</summary>
public sealed class ArrayTypeSyntax : TypeSyntax
{
    /// <summary>What the array holds.</summary>
    public TypeSyntax? Element { get; set; }

    /// <summary>How many dimensions; <c>T[,]</c> is two.</summary>
    public int Rank { get; set; } = 1;
}

/// <summary>A literal as a type: <c>"row"</c>, <c>12</c>, <c>true</c>, <c>null</c>.</summary>
public sealed class LiteralTypeSyntax : TypeSyntax
{
    /// <summary>The literal's token kind.</summary>
    public Lexing.TokenKind Literal { get; set; }

    /// <summary>How it is written.</summary>
    public string Text { get; set; } = string.Empty;
}

/// <summary>An object type written where it is used: <c>{ x: int, label?: string }</c>, <c>{}</c>.</summary>
public sealed class ObjectTypeSyntax : TypeSyntax
{
    /// <summary>Its fields, as written: each one's name, whether it may be left out, its type.</summary>
    public IReadOnlyList<(string Name, bool Optional, TypeSyntax Type)> Fields { get; set; } = [];
}

/// <summary>What a function says of a parameter when it returns true, written as its return type:
/// <c>function isCard(x: any): x is Card</c>. It returns a bool; where it returned true, the argument is a Card.</summary>
public sealed class PredicateTypeSyntax : TypeSyntax
{
    /// <summary>The parameter it is about.</summary>
    public string Parameter { get; set; } = string.Empty;

    /// <summary>Where the parameter is named.</summary>
    public Span ParameterSpan { get; set; }

    /// <summary>What the parameter is where it returned true.</summary>
    public TypeSyntax Type { get; set; } = null!;
}

/// <summary><c>keyof Card</c>: the names of a type's fields, as a union of texts (<c>"title" | "price"</c>).</summary>
public sealed class KeyofTypeSyntax : TypeSyntax
{
    /// <summary>The type whose fields are named.</summary>
    public TypeSyntax Type { get; set; } = null!;
}

/// <summary>One of several types: <c>"row" | "column"</c>.</summary>
public sealed class UnionTypeSyntax : TypeSyntax
{
    /// <summary>Its members, as written.</summary>
    public IReadOnlyList<TypeSyntax> Members { get; set; } = [];
}

/// <summary>All of several object types at once, their fields together: <c>ViewProps &amp; { onPress?: Handler }</c>.</summary>
public sealed class IntersectionTypeSyntax : TypeSyntax
{
    /// <summary>Its members, as written.</summary>
    public IReadOnlyList<TypeSyntax> Members { get; set; } = [];
}

/// <summary>A type that may also be null.</summary>
public sealed class NullableTypeSyntax : TypeSyntax
{
    /// <summary>The type that may be null.</summary>
    public TypeSyntax? Element { get; set; }
}
