#nullable enable
using System.Collections.Generic;
using System.Linq;

namespace ASL.Semantics;

using ASL.Syntax;

/// <summary>What is done to an <c>any</c> by calling it, or a method of it: <c>text.toUpper()</c>, <c>item.price()</c>,
/// <c>f(1)</c>, <c>props.onPress()</c>.</summary>
/// <remarks>
/// Worked out on what it holds when it runs, for every kind of value alike: a member of that name on its runtime type
/// (DynamicCall), or the function it holds (DynamicInvoke). Arguments cross either boundary as an any array.
/// </remarks>
public sealed partial class Binder
{
    private BoundExpression BindDynamicCall(InvocationExpression syntax, BoundExpression receiver, string name, Span nameSpan)
    {
        ArgumentList arguments = BindArguments(syntax.Arguments);
        if (arguments.Values.Any(v => v.IsError))
        {
            return MakeError(syntax.Span);
        }

        if (arguments.Names.Any(n => !string.IsNullOrEmpty(n)) || arguments.Modes.Any(m => m != ParameterMode.Value))
        {
            Report(DiagId.NoMatchingOverload, nameSpan, $"'{name}' on an 'any' takes its arguments by position, and by value");
            return MakeError(syntax.Span);
        }

        return new BoundDynamicMethodCall
        {
            Target = receiver,
            Name = name,
            Arguments = AnyArray(arguments.Values, syntax.Span),
            Type = _types.Any,
            Span = syntax.Span,
        };
    }

    // `f(1)` with `f` an `any`: the function it holds, called when it runs
    private BoundExpression InvokeDynamic(BoundExpression callee, ArgumentList arguments, string name, Span span)
    {
        if (arguments.Values.Any(v => v.IsError))
        {
            return MakeError(span);
        }

        if (arguments.Names.Any(n => !string.IsNullOrEmpty(n)) || arguments.Modes.Any(m => m != ParameterMode.Value))
        {
            Report(DiagId.NoMatchingOverload, span, $"'{name}' is an 'any', and takes its arguments by position, and by value");
            return MakeError(span);
        }

        return InvokeDynamic(callee, arguments.Values, name, span);
    }

    private BoundExpression InvokeDynamic(BoundExpression callee, IReadOnlyList<BoundExpression> arguments, string name, Span span)
        => new BoundDynamicInvoke
        {
            Callee = Convert(callee, _types.Any, span),
            Name = name,
            Arguments = AnyArray(arguments, span),
            Type = _types.Any,
            Span = span,
        };

    // The arguments of a call worked out when it runs, as an `any[]` (a spread one's items among them)
    private BoundExpression AnyArray(IReadOnlyList<BoundExpression> arguments, Span span)
        => arguments.Any(a => a is BoundSpreadArgument)
            ? SpreadArguments(arguments, _types.Array(_types.Any), span)
            : AnyItems(arguments, span);

    private BoundArrayCreation AnyItems(IReadOnlyList<BoundExpression> arguments, Span span) => new()
    {
        ElementType = _types.Any,
        Elements = [.. arguments.Select(a => Convert(a, _types.Any, a.Span))],
        Length = new BoundLiteral { Type = _types.Int, IntValue = arguments.Count, Span = span },
        Type = _types.Array(_types.Any),
        Span = span,
    };

    // Arguments a spread is among, as the array of that type: `[a, ...items]`
    private BoundExpression SpreadArguments(IReadOnlyList<BoundExpression> arguments, ArrayType array, Span span)
    {
        var listed = new BoundArrayLiteral
        {
            Elements = [.. arguments.Select(a => a is BoundSpreadArgument spread ? spread.Operand : a)],
            Spreads = [.. arguments.Select(a => a is BoundSpreadArgument)],
            Type = _types.Any,
            Span = span,
        };
        return MakeArray(listed, array);
    }

    // `ArrayItems<element>`: what an array is where an Iterable is wanted (the language's own, beside Iterable)
    private AggregateType? ArrayItemsOf(ASLType element)
        => _compilation.FindType("System.Collections.ArrayItems", 1) is { } items ? _types.Aggregate(items, [element]) : null;

    // An array as an Iterable over it (`new ArrayItems<T>(xs)`), not copied; null when it is no one-dimensional array
    private BoundExpression? ArrayAsItems(BoundExpression array)
    {
        if (array.Type is not ArrayType { Rank: 1 } type || ArrayItemsOf(type.Element) is not { } items
            || items.Definition.Members.OfType<MethodSymbol>().FirstOrDefault(m => m.Kind == SymbolKind.Constructor) is not { } made)
        {
            return null;
        }

        return new BoundObjectCreation
        {
            Constructor = made,
            Arguments = [new BoundArgument(array, ParameterMode.Value)],
            Type = items,
            Span = array.Span,
        };
    }
}
