#nullable enable
using System;
using System.Collections.Concurrent;
using System.Linq;

namespace ASL.Runtime;

using System.Globalization;
using ASL.Semantics;

/// <summary>The rules every engine keeps the same: what a type test passes, how a real prints, what a
/// host's exception becomes.</summary>
internal static class RuntimeRules
{
    private static readonly ConcurrentDictionary<TypeSymbol, string?> Frames = new();

    /// <summary>Whether a class is, extends or implements a type: the type test.</summary>
    /// <param name="valueType">The object's class.</param>
    /// <param name="type">The type tested for.</param>
    /// <returns>Whether an object of the class passes.</returns>
    internal static bool Derives(TypeSymbol? valueType, TypeSymbol type)
    {
        for (TypeSymbol? current = valueType; current is not null; current = current.BaseSymbol)
        {
            if (ReferenceEquals(current, type) || Implements(current, type))
            {
                return true;
            }
        }

        // A function is any function type of its parameters and result, as TypeScript's are: one made as
        // `Action<GestureResponderEvent>` (a `useCallback`'s) is a `GestureHandler`
        return valueType is { AggregateKind: AggregateKind.Delegate } && type.AggregateKind == AggregateKind.Delegate
            && Frame(type) is { } wanted && string.Equals(Frame(valueType), wanted, StringComparison.Ordinal);
    }

    /// <summary>What was really thrown, past whatever wrapped it.</summary>
    /// <remarks>
    /// A binding that reaches its method by reflection gets the exception back inside a
    /// TargetInvocationException, and reporting <em>that</em> to a script means the script catches
    /// the wrong thing - an index the host rejected would not be an OutOfRangeException.
    /// </remarks>
    internal static Exception Unwrapped(Exception thrown)
        => thrown is System.Reflection.TargetInvocationException { InnerException: { } inner }
            ? Unwrapped(inner)
            : thrown;

    /// <summary>Which of the language's exceptions a host's exception arrives as.</summary>
    /// <remarks>
    /// Matched on the ones that mean the same thing on both sides, so a script catching
    /// <c>OutOfRangeException</c> catches an index the host rejected as well as one it rejected
    /// itself. Everything else is the general one: a script has no business knowing the host's
    /// exception hierarchy, and pretending otherwise would tie the two together for ever.
    /// </remarks>
    internal static string FaultFor(Exception thrown) => thrown switch
    {
        NullReferenceException or ArgumentNullException => "System.NullReferenceException",
        IndexOutOfRangeException or ArgumentOutOfRangeException => "System.OutOfRangeException",
        NotImplementedException or NotSupportedException => "System.NotImplementedException",
        _ => "System.InvalidOperationException",
    };

    /// <summary>A real, printed the way the language prints one.</summary>
    /// <param name="value">The real.</param>
    /// <returns>Its text.</returns>
    /// <remarks>
    /// A whole number keeps a trailing zero, so <c>1.0</c> reads as a real and not as an int — which
    /// is the difference between a value a reader can tell the type of and one they cannot. The three
    /// that are not numbers are written <c>NaN</c>, <c>Infinity</c> and <c>-Infinity</c>, the names
    /// <c>double.parse</c> reads back.
    /// </remarks>
    internal static string TextOfReal(double value)
    {
        if (double.IsNaN(value))
        {
            return "NaN";
        }

        if (double.IsPositiveInfinity(value))
        {
            return "Infinity";
        }

        if (double.IsNegativeInfinity(value))
        {
            return "-Infinity";
        }

        return Pointed(value.ToString("R", CultureInfo.InvariantCulture));
    }

    /// <summary>A float as text: its own shortest digits (0.33333334), not the double it widens to.</summary>
    internal static string TextOfSingle(float value)
        => float.IsFinite(value) ? Pointed(value.ToString("R", CultureInfo.InvariantCulture)) : TextOfReal(value);

    // A delegate type's parameters and result, as text, its type arguments put in (null: an open generic)
    private static string? Frame(TypeSymbol type) => Frames.GetOrAdd(type, static delegateType =>
    {
        TypeSymbol definition = delegateType.InstantiatedFrom ?? delegateType;
        if (definition.TypeParameters.Count > delegateType.TypeArguments.Count) return null;
        MethodSymbol? invoke = definition.Members.OfType<MethodSymbol>().FirstOrDefault(m => m.Name == "invoke");
        if (invoke is null) return null;
        string Text(ASLType written)
        {
            if (written is TypeParameterType parameter)
            {
                for (int i = 0; i < definition.TypeParameters.Count; i++)
                {
                    if (ReferenceEquals(definition.TypeParameters[i], parameter.Symbol)) return delegateType.TypeArguments[i].ToString();
                }
            }

            return written.ToString();
        }

        return Text(invoke.ReturnType) + "(" + string.Join(",", invoke.Parameters.Select(p => (p.IsVarargs ? "..." : "") + Text(p.Type))) + ")";
    });

    private static bool Implements(TypeSymbol type, TypeSymbol wanted)
    {
        foreach (ASLType implemented in type.Interfaces)
        {
            if (implemented is not AggregateType aggregate)
            {
                continue;
            }

            if (ReferenceEquals(aggregate.Definition, wanted) || Implements(aggregate.Definition, wanted))
            {
                return true;
            }
        }

        return false;
    }

    private static string Pointed(string text)
    {
        return text.Contains('.', StringComparison.Ordinal)
            || text.Contains('E', StringComparison.Ordinal)
                ? text
                : text + ".0";
    }
}
