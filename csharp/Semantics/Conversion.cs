#nullable enable
using System.Collections.Generic;
using System.Linq;
namespace ASL.Semantics;

/// <summary>What sort of conversion carries one type to another.</summary>
/// <remarks>
/// The order matters: everything up to and including <see cref="ImplicitUserDefined"/> applies on its
/// own, and everything after it needs a cast. <see cref="ConversionInfo.IsImplicit"/> is that
/// comparison, so adding a kind in the wrong place changes what the language accepts.
/// </remarks>
public enum ConversionKind : byte
{
    /// <summary>There is none. The two types are unrelated.</summary>
    None,

    /// <summary>The same type.</summary>
    Identity,

    /// <summary>A widening that cannot lose a bit.</summary>
    ImplicitNumeric,

    /// <summary>An integer literal that the target holds exactly.</summary>
    ImplicitLiteral,

    /// <summary>Derived to base, or class to interface.</summary>
    ImplicitReference,

    /// <summary>A value type to <c>any</c>.</summary>
    Boxing,

    /// <summary><c>T</c> to <c>T?</c>.</summary>
    ImplicitNullable,

    /// <summary>An <c>implicit</c> operator the type declared.</summary>
    ImplicitUserDefined,

    /// <summary>A narrowing, which may lose information.</summary>
    ExplicitNumeric,

    /// <summary>Base to derived, checked when it runs.</summary>
    ExplicitReference,

    /// <summary><c>any</c> back to a value type.</summary>
    Unboxing,

    /// <summary><c>T?</c> to <c>T</c>, which fails when it is null.</summary>
    ExplicitNullable,

    /// <summary>An enum to or from its backing type.</summary>
    ExplicitEnum,

    /// <summary>An <c>explicit</c> operator the type declared.</summary>
    ExplicitUserDefined,

    /// <summary><c>string</c> to <c>char[]</c>, by copying.</summary>
    StringToChars,

    /// <summary><c>char[]</c> to <c>string</c>, by copying.</summary>
    CharsToString,

    /// <summary>Anything involving the error type.</summary>
    /// <remarks>
    /// Exists, converts silently and reports nothing. One unresolved name then produces one
    /// diagnostic rather than one plus every conversion that could not be checked because of it.
    /// </remarks>
    ErrorTolerant,
}

/// <summary>A conversion, and the operator behind it when a type declared one.</summary>
/// <param name="Kind">What sort it is.</param>
/// <param name="Method">The user-defined operator, or null.</param>
public readonly record struct ConversionInfo(ConversionKind Kind, MethodSymbol? Method = null)
{
    /// <summary>Nothing carries one type to the other.</summary>
    public static ConversionInfo None => default;

    /// <summary>Whether a conversion exists at all.</summary>
    public bool Exists => Kind != ConversionKind.None;

    /// <summary>Whether it applies without a cast.</summary>
    public bool IsImplicit
        => Kind != ConversionKind.None && Kind <= ConversionKind.ImplicitUserDefined;

    /// <summary>Whether the two types are the same.</summary>
    public bool IsIdentity => Kind == ConversionKind.Identity;

    /// <summary>Whether a type's own operator performs it.</summary>
    public bool IsUserDefined
        => Kind is ConversionKind.ImplicitUserDefined or ConversionKind.ExplicitUserDefined;

    /// <summary>
    /// How good it is, lower being better, for choosing between two applicable overloads.
    /// </summary>
    /// <remarks>
    /// Identity beats a literal that fits, which beats a built-in widening, which beats boxing, which
    /// beats an operator somebody wrote. A user-defined conversion never wins against a built-in one:
    /// a library that declares <c>implicit operator int</c> must not be able to steal a call that
    /// would otherwise have gone somewhere obvious.
    /// </remarks>
    public int Rank => Kind switch
    {
        ConversionKind.ErrorTolerant or ConversionKind.Identity => 0,
        ConversionKind.ImplicitLiteral => 1,
        ConversionKind.ImplicitNumeric or ConversionKind.ImplicitReference => 2,
        ConversionKind.ImplicitNullable => 3,
        ConversionKind.Boxing => 4,
        ConversionKind.ImplicitUserDefined => 5,

        // Everything explicit, and None. Neither ever applies where a rank is being asked for.
        _ => 1000,
    };
}

/// <summary>Decides what converts to what, and which of two conversions is better.</summary>
/// <remarks>
/// <para>
/// Separate from the binder because the rules are a closed set that reads on its own, and because
/// overload resolution asks these questions far more often than it asks anything else.
/// </para>
/// <para>
/// <b>The implicit numeric set is deliberately small.</b> The rule is that an implicit
/// conversion must not lose information. <c>int</c> to <c>float</c> would drop the low
/// bits of anything above 2^24, and <c>long</c> to <c>double</c> would drop them above 2^53 —
/// silently, in the middle of an expression. Both need a cast here. What keeps that from being
/// tiresome is <see cref="ConversionKind.ImplicitLiteral"/>: <c>let speed: float = 5;</c> still works,
/// because the compiler can see that 5 survives; <c>let x: float = someInt;</c> cannot, and the cast is
/// the honest part.
/// </para>
/// </remarks>
public sealed class Conversions
{
    private readonly TypeSystem _types;

    private readonly HashSet<(ASLType, ASLType)> _comparingFunctions = [];

    /// <summary>Creates the rules.</summary>
    /// <param name="types">
    /// The type system, needed to substitute type arguments while walking a base chain.
    /// </param>
    public Conversions(TypeSystem types) => _types = types;

    /// <summary>Classifies the conversion from one type to another.</summary>
    /// <param name="from">The source.</param>
    /// <param name="to">The target.</param>
    /// <returns>The conversion, or <see cref="ConversionInfo.None"/>.</returns>
    public ConversionInfo Classify(ASLType? from, ASLType? to)
    {
        if (from is null || to is null)
        {
            return ConversionInfo.None;
        }

        // This one check is what stops a single unknown name producing a diagnostic at every site
        // that consumed it.
        if (from.IsError || to.IsError)
        {
            return new ConversionInfo(ConversionKind.ErrorTolerant);
        }

        if (ReferenceEquals(from, to))
        {
            return new ConversionInfo(ConversionKind.Identity);
        }

        if (from.IsVoid || to.IsVoid)
        {
            return ConversionInfo.None;
        }

        if (from.IsNull)
        {
            // `null` reaches every reference type and no value type; nothing converts back to it.
            return to.Kind == TypeKind.Nullable ? new ConversionInfo(ConversionKind.ImplicitNullable)
                : to.IsValueType ? ConversionInfo.None
                : new ConversionInfo(ConversionKind.ImplicitReference);
        }

        if (to.IsNull)
        {
            return ConversionInfo.None;
        }

        if (Characters(from, to) is { Exists: true } characters)
        {
            return characters;
        }

        if (to.Kind == TypeKind.Any)
        {
            return new ConversionInfo(from.IsValueType ? ConversionKind.Boxing : ConversionKind.ImplicitReference);
        }

        if (from.Kind == TypeKind.Any)
        {
            return new ConversionInfo(to.IsValueType ? ConversionKind.Unboxing : ConversionKind.ExplicitReference);
        }

        if (Nullables(from, to) is { Exists: true } nullable)
        {
            return nullable;
        }

        // A nullable that reached here has an element that goes nowhere useful.
        if (from.Kind == TypeKind.Nullable)
        {
            return ConversionInfo.None;
        }

        if (Enums(from, to) is { Exists: true } enumeration)
        {
            return enumeration;
        }

        if (Numeric(from, to) is { Exists: true } numeric)
        {
            return numeric;
        }

        // Down the hierarchy without a cast, up it with one, because up can fail.
        if (IsDerivedFrom(from, to))
        {
            return new ConversionInfo(ConversionKind.ImplicitReference);
        }

        if (IsDerivedFrom(to, from))
        {
            return new ConversionInfo(ConversionKind.ExplicitReference);
        }

        if (Arrays(from, to) is { Exists: true } array)
        {
            return array;
        }

        if (Functions(from, to))
        {
            return new ConversionInfo(ConversionKind.ImplicitReference);
        }

        if (from is TypeParameterType parameter
            && (parameter.Symbol.BaseConstraint is { } constraint && HasImplicit(constraint, to)
                || parameter.Symbol.InterfaceConstraints.Any(c => HasImplicit(c, to))))
        {
            return new ConversionInfo(ConversionKind.ImplicitReference);
        }

        // An unconstrained type parameter does not convert to an unrelated type.
        if (from.Kind == TypeKind.TypeParameter || to.Kind == TypeKind.TypeParameter)
        {
            return ConversionInfo.None;
        }

        return UserDefined(from, to);
    }

    /// <summary>Classifies a conversion whose source is a literal the compiler can see the value of.</summary>
    /// <param name="from">The literal's type.</param>
    /// <param name="to">The target.</param>
    /// <param name="isIntegerLiteral">Whether the value below is meaningful.</param>
    /// <param name="value">The literal's value.</param>
    /// <returns>The conversion.</returns>
    /// <remarks>
    /// An integer literal converts implicitly to any numeric type that holds it <b>exactly</b>. That
    /// is the whole difference between <c>let speed: float = 5;</c> and <c>let x: float = someInt;</c> — one
    /// value is on the page and the other is not.
    /// </remarks>
    public ConversionInfo ClassifyFromLiteral(ASLType from, ASLType to, bool isIntegerLiteral, long value)
    {
        ConversionInfo direct = Classify(from, to);
        if (direct.IsImplicit || !isIntegerLiteral || to is null)
        {
            return direct;
        }

        bool fits = to.Kind switch
        {
            TypeKind.Byte => value is >= 0 and <= 255,
            TypeKind.Int => value is >= int.MinValue and <= int.MaxValue,
            TypeKind.Long => true,

            // Exactly representable when the round trip returns the same integer.
            TypeKind.Float => Runtime.IntegerConversion.FromReal((float)value) == value,
            TypeKind.Double => Runtime.IntegerConversion.FromReal(value) == value,
            _ => false,
        };

        return fits ? new ConversionInfo(ConversionKind.ImplicitLiteral) : direct;
    }

    /// <summary>Whether an implicit conversion exists.</summary>
    /// <param name="from">The source.</param>
    /// <param name="to">The target.</param>
    /// <returns>Whether it converts without a cast.</returns>
    public bool HasImplicit(ASLType? from, ASLType? to) => Classify(from, to).IsImplicit;

    /// <summary>Whether converting to one type beats converting to another.</summary>
    /// <param name="from">The argument's type.</param>
    /// <param name="first">One candidate parameter type.</param>
    /// <param name="second">The other.</param>
    /// <returns>Whether the first is the better conversion.</returns>
    public bool IsBetterConversion(ASLType from, ASLType first, ASLType second)
    {
        if (ReferenceEquals(first, second))
        {
            return false;
        }

        ConversionInfo toFirst = Classify(from, first);
        ConversionInfo toSecond = Classify(from, second);

        if (!toFirst.IsImplicit)
        {
            return false;
        }

        if (!toSecond.IsImplicit)
        {
            return true;
        }

        if (toFirst.Rank != toSecond.Rank)
        {
            return toFirst.Rank < toSecond.Rank;
        }

        // Same rank: the more specific target wins. If the first reaches the second and not the other
        // way, the first is nearer the argument — `f(int)` beats `f(long)` for an `int`.
        if (HasImplicit(first, second) && !HasImplicit(second, first))
        {
            return true;
        }

        // Neither reaches the other (a long does not become a double on its own): a whole number is kept whole
        // where it can be, so `f(long)` beats `f(double)` for an `int`
        return !HasImplicit(second, first) && IsWhole(from) && IsWhole(first) && IsReal(second);
    }

    /// <summary>Whether one type inherits from or implements another.</summary>
    /// <param name="derived">The candidate descendant.</param>
    /// <param name="baseType">The candidate ancestor.</param>
    /// <returns>Whether the first reaches the second by extending or implementing.</returns>
    /// <remarks>
    /// Each step carries the type arguments with it. Without that, <c>Derived&lt;int&gt;</c> has the
    /// base <c>Base&lt;T&gt;</c>, which is not <c>Base&lt;int&gt;</c> and not assignable to it — the
    /// whole of generic inheritance stops working, and the diagnostic blames the assignment.
    /// </remarks>
    public bool IsDerivedFrom(ASLType derived, ASLType baseType)
    {
        if (ReferenceEquals(derived, baseType))
        {
            return true;
        }

        if (derived is not AggregateType aggregate)
        {
            return false;
        }

        TypeSymbol definition = aggregate.Definition;

        foreach (ASLType implemented in definition.Interfaces)
        {
            ASLType through = Through(implemented, aggregate);
            if (ReferenceEquals(through, baseType) || IsDerivedFrom(through, baseType))
            {
                return true;
            }
        }

        return definition.BaseType is { } declaredBase
            && IsDerivedFrom(Through(declaredBase, aggregate), baseType);
    }

    internal bool SameFunctionFrame(ASLType from, ASLType to)
    {
        if (from is not AggregateType source || to is not AggregateType target) return false;
        MethodSymbol gives = source.Definition.Members.OfType<MethodSymbol>().First(m => m.Name == "invoke");
        MethodSymbol takes = target.Definition.Members.OfType<MethodSymbol>().First(m => m.Name == "invoke");
        return ReferenceEquals(Through(gives.ReturnType, source), Through(takes.ReturnType, target))
            && gives.Parameters.Count == takes.Parameters.Count
            && gives.Parameters.Zip(takes.Parameters).All(p => p.First.IsVarargs == p.Second.IsVarargs
                && ReferenceEquals(Through(p.First.Type, source), Through(p.Second.Type, target)));
    }

    private static bool IsWhole(ASLType type) => type.Kind is TypeKind.Byte or TypeKind.Char or TypeKind.Int or TypeKind.Long;

    private static bool IsReal(ASLType type) => type.Kind is TypeKind.Float or TypeKind.Double;

    /// <summary>
    /// A widening that cannot lose a bit, which is a shorter list than most languages use.
    /// </summary>
    private static bool IsLossless(TypeKind from, TypeKind to) => from == to || from switch
    {
        // Eight bits, and twenty-one for a code point: exact in every wider type, float included.
        TypeKind.Byte or TypeKind.Char =>
            to is TypeKind.Int or TypeKind.Long or TypeKind.Float or TypeKind.Double,

        // Thirty-two bits are exact in double's fifty-three and NOT in float's twenty-four.
        TypeKind.Int => to is TypeKind.Long or TypeKind.Double,

        // Sixty-four bits are exact in nothing else.
        TypeKind.Long => false,

        TypeKind.Float => to == TypeKind.Double,
        _ => false,
    };

    private static ASLType? EnumBacking(ASLType type)
        => type is AggregateType { Definition: { AggregateKind: AggregateKind.Enum } definition }
            ? definition.BackingType
            : null;

    private static ConversionInfo Numeric(ASLType from, ASLType to)
    {
        bool numericOrChar(ASLType type) => type.IsNumeric || type.Kind == TypeKind.Char;
        if (!numericOrChar(from) || !numericOrChar(to))
        {
            return ConversionInfo.None;
        }

        return new ConversionInfo(IsLossless(from.Kind, to.Kind)
            ? ConversionKind.ImplicitNumeric
            : ConversionKind.ExplicitNumeric);
    }

    /// <summary>
    /// <c>string</c> and <c>char[]</c>, each way.
    /// </summary>
    /// <remarks>
    /// The two hold the same thing, so each reaches the other — but the conversion <b>copies</b>,
    /// which is what lets a <c>char[]</c> be built up and mutated freely and then frozen into a
    /// string. Explicit, because a copy of every character is not something to do by accident.
    /// </remarks>
    private static ConversionInfo Characters(ASLType from, ASLType to)
    {
        static bool IsCharArray(ASLType type)
            => type is ArrayType { Element.Kind: TypeKind.Char };

        if (from.Kind == TypeKind.String && IsCharArray(to))
        {
            return new ConversionInfo(ConversionKind.StringToChars);
        }

        return to.Kind == TypeKind.String && IsCharArray(from)
            ? new ConversionInfo(ConversionKind.CharsToString)
            : ConversionInfo.None;
    }

    /// <summary>
    /// An enum converts to and from its backing type only with a cast, in both directions.
    /// </summary>
    /// <remarks>
    /// There is no implicit case for the literal zero: one would make <c>flags == 0</c> compile and <c>flags == 1</c> not.
    /// </remarks>
    private static ConversionInfo Enums(ASLType from, ASLType to)
    {
        if (EnumBacking(from) is { } fromBacking && (ReferenceEquals(fromBacking, to) || to.IsNumeric))
        {
            return new ConversionInfo(ConversionKind.ExplicitEnum);
        }

        return EnumBacking(to) is { } toBacking && (ReferenceEquals(toBacking, from) || from.IsNumeric)
            ? new ConversionInfo(ConversionKind.ExplicitEnum)
            : ConversionInfo.None;
    }

    /// <summary>
    /// Arrays are covariant on reference element types, invariant on value ones.
    /// </summary>
    /// <remarks>
    /// <c>int[]</c> is not a <c>long[]</c> because the elements are not the same size, and a
    /// reinterpretation would read every one of them wrong.
    /// </remarks>
    private ConversionInfo Arrays(ASLType from, ASLType to)
        => from is ArrayType { Items: not null } tuple && to is ArrayType { Items: null } plain
            ? (ReferenceEquals(tuple.Element, plain.Element) || Arrays(Strip(tuple), plain).IsImplicit
                ? new ConversionInfo(ConversionKind.ImplicitReference) : ConversionInfo.None)
            // (an array is a tuple only when it is made one: `[1, "a"]` where a `[int, string]` is wanted)
            : to is ArrayType { Items: not null } ? ConversionInfo.None
            : from is ArrayType source && to is ArrayType target
            && source.Rank == target.Rank
            && !source.Element.IsValueType
            && IsDerivedFrom(source.Element, target.Element)
                ? new ConversionInfo(ConversionKind.ImplicitReference)
                : ConversionInfo.None;

    // A tuple as the plain array it is held as
    private ASLType Strip(ArrayType tuple) => _types.Array(tuple.Element);

    private bool Functions(ASLType from, ASLType to)
    {
        if (from is not AggregateType { Definition.AggregateKind: AggregateKind.Delegate } source
            || to is not AggregateType { Definition.AggregateKind: AggregateKind.Delegate } target) return false;
        if (!_comparingFunctions.Add((from, to))) return true;
        try
        {
            MethodSymbol gives = source.Definition.Members.OfType<MethodSymbol>().First(m => m.Name == "invoke");
            MethodSymbol takes = target.Definition.Members.OfType<MethodSymbol>().First(m => m.Name == "invoke");
            if (gives.Parameters.Count(p => p.DefaultValue is null && !p.IsVarargs) > takes.Parameters.Count) return false;
            for (int i = 0; i < System.Math.Max(gives.Parameters.Count, takes.Parameters.Count); i++)
            {
                ParameterSymbol? a = At(gives, i), b = At(takes, i);
                if (a is null || b is null) continue;
                ASLType input = Through(b.IsVarargs && b.Type is ArrayType br ? br.Element : b.Type, target);
                ASLType accepts = Through(a.IsVarargs && a.Type is ArrayType ar ? ar.Element : a.Type, source);
                if (a.Mode != b.Mode || (a.Mode != Syntax.ParameterMode.Value
                    ? !ReferenceEquals(input, accepts) : !Assignable(input, accepts))) return false;
            }

            ASLType result = Through(gives.ReturnType, source), wanted = Through(takes.ReturnType, target);
            return wanted.IsVoid || Assignable(result, wanted);
        }
        finally
        {
            _comparingFunctions.Remove((from, to));
        }

        static ParameterSymbol? At(MethodSymbol method, int index) => index < method.Parameters.Count
            ? method.Parameters[index] : method.Parameters.Count > 0 && method.Parameters[^1] is { IsVarargs: true } rest ? rest : null;
        bool Assignable(ASLType value, ASLType wanted) => HasImplicit(value, wanted)
            || value.Kind == TypeKind.Any && Classify(value, wanted).Exists;
    }

    private ConversionInfo Nullables(ASLType from, ASLType to)
    {
        if (to is NullableType target)
        {
            if (ReferenceEquals(target.Element, from))
            {
                return new ConversionInfo(ConversionKind.ImplicitNullable);
            }

            // Lifted: when A reaches B without a cast, so does A? reach B?, and A reach B?.
            if (Classify(from, target.Element) is { IsImplicit: true } inner)
            {
                return new ConversionInfo(ConversionKind.ImplicitNullable, inner.Method);
            }
        }

        if (from is NullableType source
            && (ReferenceEquals(source.Element, to) || Classify(source.Element, to).Exists))
        {
            return new ConversionInfo(ConversionKind.ExplicitNullable);
        }

        return ConversionInfo.None;
    }

    /// <summary>
    /// An <c>implicit</c> or <c>explicit</c> operator, searched on the two types and nowhere else.
    /// </summary>
    /// <remarks>
    /// Only the operand types are searched, not their bases: that narrower rule is what makes
    /// the at-most-one-user-defined-conversion-in-a-chain guarantee hold, and it keeps the search
    /// from being a graph walk on every failed overload candidate.
    /// </remarks>
    private static ConversionInfo UserDefined(ASLType from, ASLType to)
    {
        static ConversionInfo Search(ASLType owner, ASLType from, ASLType to)
        {
            if (owner is not AggregateType aggregate)
            {
                return ConversionInfo.None;
            }

            foreach (Symbol member in aggregate.Definition.Members)
            {
                if (member is MethodSymbol { Kind: SymbolKind.Conversion } conversion
                    && conversion.Parameters.Count == 1
                    && ReferenceEquals(conversion.Parameters[0].Type, from)
                    && ReferenceEquals(conversion.ReturnType, to))
                {
                    return new ConversionInfo(
                        conversion.IsImplicitConversion
                            ? ConversionKind.ImplicitUserDefined
                            : ConversionKind.ExplicitUserDefined,
                        conversion);
                }
            }

            return ConversionInfo.None;
        }

        ConversionInfo found = Search(from, from, to);
        return found.Exists ? found : Search(to, from, to);
    }

    private ASLType Through(ASLType declared, AggregateType aggregate)
        => aggregate.TypeArguments.Count == 0 ? declared : _types.Substitute(declared, aggregate.TypeArguments);
}
