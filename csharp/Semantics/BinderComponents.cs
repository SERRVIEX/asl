#nullable enable
using System.Collections.Generic;
using System.Linq;

namespace ASL.Semantics;

using ASL.Syntax;

public sealed partial class Binder
{
    private int _componentValues;

    private BoundExpression KeepComponentProps(BoundExpression bound, InvocationExpression written)
    {
        if (bound is not BoundCall { Arguments: [_, _, { Value: BoundAnonymousMethod make }] } use
            || make.Returns.FirstOrDefault()?.Value is not { } render
            || render.IsError || use.Type is not AggregateType tag) return bound;
        MethodSymbol? method = render switch { BoundCall call => call.Method, BoundDelegateCall call => call.Invoke, _ => null };
        if (method is null) return bound;

        var before = new List<BoundExpression>();
        var props = new List<(string Name, BoundExpression Value)>();
        BoundArgument[] arguments = render is BoundCall direct ? [.. direct.Arguments] : [.. ((BoundDelegateCall)render).Arguments];
        BoundArgument[] useArguments = [.. use.Arguments];
        var kept = new HashSet<int>();

        BoundExpression Hold(BoundExpression value, bool capture)
        {
            LocalSymbol local = DeclareLocal($"prop${_componentValues++}", value.Type, value.Span, isConst: true);
            local.IsAssigned = true;
            var read = new BoundLocal { Local = local, Type = value.Type, Span = value.Span, Category = ValueCategory.Variable };
            before.Add(new BoundAssignment { Target = read, Value = value, Type = value.Type, Span = value.Span });
            if (capture) CaptureInto(make, local, value.Type, value.Span);
            return read;
        }

        // A component held in a value: the function, kept with the tag too (memo knows a component by it)
        BoundExpression? source = null;
        if (render is BoundCall { Target: { } target } instance) instance.Target = Hold(target, true);
        else if (render is BoundDelegateCall function) function.Target = source = Hold(function.Target, true);

        // The props live in the tag alone: the call reads each from the tag rendering (Components.prop(name)), as React
        // renders a function component from its element's props, so memo compares them and cloneElement replaces them
        MethodSymbol readProp = ((TypeSymbol)use.Method.Container!).Members.OfType<MethodSymbol>().First(m => m.Name == "prop" && m.IsStatic);
        BoundExpression Read(string name, ASLType type, Span span) => Convert(new BoundCall
        {
            Method = readProp, Type = _types.Any, Span = span,
            Arguments = [new BoundArgument(new BoundLiteral { Type = _types.String, TextValue = name, Span = span }, ParameterMode.Value)],
        }, type, span);

        // Evaluate the written props and key once, in source order, before the deferred render: the props the call was
        // given, written or spread, and those its `...rest` took (each a field of the rest it is rebuilt with)
        int keyAt = written.Arguments.ToList().FindIndex(a => a.Name == "key" && a.Label.Length == 0);
        void HoldKey()
        {
            useArguments[1] = new BoundArgument(Hold(useArguments[1].Value, false), ParameterMode.Value);
            keyAt = -1;
        }

        IReadOnlyList<BoundArgument> builtArguments = render is BoundCall built ? built.Arguments : ((BoundDelegateCall)render).Arguments;
        var rests = new Dictionary<int, List<(string Key, BoundExpression Value)>>();
        foreach (GivenProp given in _givenProps.GetValueOrDefault(builtArguments) ?? [])
        {
            if (keyAt >= 0 && given.Order >= keyAt) HoldKey();
            BoundExpression value = Hold(given.Value, false);
            props.Add((given.Prop, value));
            if (given.Parameter >= 0)
            {
                if (!kept.Add(given.Parameter)) continue;
                arguments[given.Parameter] = new BoundArgument(Read(given.Prop, given.Value.Type, given.Value.Span), arguments[given.Parameter].Mode);
            }
            else
            {
                if (!rests.TryGetValue(given.RestOf, out var members)) rests[given.RestOf] = members = [];
                members.Add((given.Prop, Read(given.Prop, given.Value.Type, given.Value.Span)));
            }
        }

        if (keyAt >= 0) HoldKey();

        foreach ((int rest, var members) in rests)
        {
            arguments[rest] = new BoundArgument(Convert(new BoundObjectLiteral { Members = members, Type = _types.Any, Span = bound.Span },
                method.Parameters[rest].Type, bound.Span), ParameterMode.Value);
        }

        if (render is BoundCall named) named.Arguments = arguments;
        else ((BoundDelegateCall)render).Arguments = arguments;
        use.Arguments = useArguments;
        MethodSymbol prop = tag.Definition.Members.OfType<MethodSymbol>().First(m => m.Name == "prop");
        MethodSymbol isComponent = tag.Definition.Members.OfType<MethodSymbol>().First(m => m.Name == "isComponent");
        var receiver = new BoundConditionalReceiver { Type = tag, Span = bound.Span };
        BoundExpression filled = receiver;
        if (source is not null)
        {
            MethodSymbol from = tag.Definition.Members.OfType<MethodSymbol>().First(m => m.Name == "from");
            filled = new BoundCall
            {
                Target = filled, Method = from, Type = tag, Span = bound.Span,
                Arguments = [new BoundArgument(Convert(source, _types.Any, bound.Span), ParameterMode.Value)],
            };
        }
        foreach ((string name, BoundExpression value) in props)
        {
            filled = new BoundCall
            {
                Target = filled, Method = prop, Type = tag, Span = value.Span,
                Arguments = [new BoundArgument(new BoundLiteral { Type = _types.String, TextValue = name }, ParameterMode.Value),
                    new BoundArgument(Convert(value, _types.Any, value.Span), ParameterMode.Value)],
            };
        }

        return new BoundSequence
        {
            Locals = [.. before.Cast<BoundAssignment>().Select(a => ((BoundLocal)a.Target).Local)],
            Before = before, Type = tag, Span = bound.Span,
            Value = new BoundInitializedCreation
            {
                Creation = use, Receiver = receiver, Type = tag, Span = bound.Span,
                Actions = [new BoundConditional
                {
                    Condition = new BoundBinary
                    {
                        Operator = Lexing.TokenKind.AmpersandAmpersand, Type = _types.Bool,
                        Left = new BoundBinary
                        {
                            Operator = Lexing.TokenKind.BangEqual, Type = _types.Bool, Left = receiver,
                            Right = new BoundLiteral { Type = tag, IsNull = true },
                        },
                        Right = new BoundCall { Target = receiver, Method = isComponent, Type = _types.Bool },
                    },
                    WhenTrue = filled, WhenFalse = receiver, Type = tag,
                }],
            },
        };
    }
}
