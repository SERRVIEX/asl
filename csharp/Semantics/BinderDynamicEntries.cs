#nullable enable
using System.Collections.Generic;
using System.Linq;

namespace ASL.Semantics;

using ASL.Lexing;
using ASL.Syntax;

/// <summary>The boxed calling convention, expressed with the same conversions and calls as typed source.</summary>
public sealed partial class Binder
{
    internal BoundBlock DynamicEntry(MethodSymbol method, ASLType owner, ASLType receiverType, MethodSymbol entry,
        IReadOnlyDictionary<TypeParameterSymbol, ASLType> substitution)
    {
        ASLType Concrete(ASLType type) => _types.SubstituteMethod(type, substitution);
        BoundExpression receiver = new BoundParameter { Parameter = entry.Parameters[0], Type = _types.Any };
        BoundExpression given = new BoundParameter { Parameter = entry.Parameters[1], Type = _types.Array(_types.Any) };
        BoundExpression count = new BoundArrayLength { Target = given, Type = _types.Int };
        var statements = new List<BoundStatement>();
        var arguments = new List<BoundArgument>();
        BoundLiteral Number(int n) => new() { Type = _types.Int, IntValue = n };
        BoundBinary Binary(BoundExpression a, TokenKind op, BoundExpression b, ASLType type)
            => new() { Left = a, Operator = op, Right = b, Type = type };
        BoundElementAccess At(BoundExpression array, BoundExpression index, ASLType type)
            => new() { Target = array, Indices = [index], Type = type, Category = ValueCategory.Variable };
        BoundLocal Local(string name, ASLType type, BoundExpression initial)
        {
            var symbol = new LocalSymbol(name, type);
            var declaration = new BoundLocalDeclaration();
            declaration.Declarations.Add(new BoundDeclarator(symbol, initial));
            statements.Add(declaration);
            return new BoundLocal { Local = symbol, Type = type, Category = ValueCategory.Variable };
        }

        for (int i = 0; i < method.Parameters.Count; i++)
        {
            ParameterSymbol parameter = method.Parameters[i];
            ASLType type = Concrete(parameter.Type);
            BoundExpression present = Binary(count, TokenKind.Greater, Number(i), _types.Bool);
            if (parameter.IsVarargs && type is ArrayType array)
            {
                BoundExpression length = new BoundConditional
                {
                    Condition = present,
                    WhenTrue = Binary(count, TokenKind.Minus, Number(i), _types.Int),
                    WhenFalse = Number(0), Type = _types.Int,
                };
                BoundLocal rest = Local("rest", type, new BoundArrayCreation { ElementType = array.Element, Length = length, Type = type });
                BoundLocal index = Local("index", _types.Int, Number(0));
                statements.Add(new BoundFor
                {
                    Condition = Binary(index, TokenKind.Less, new BoundArrayLength { Target = rest, Type = _types.Int }, _types.Bool),
                    Increments = [new BoundAssignment { Target = index, Value = Binary(index, TokenKind.Plus, Number(1), _types.Int), Type = _types.Int }],
                    Body = new BoundExpressionStatement { Expression = new BoundAssignment
                    {
                        Target = At(rest, index, array.Element),
                        Value = Convert(At(given, Binary(index, TokenKind.Plus, Number(i), _types.Int), _types.Any), array.Element, default),
                        Type = array.Element,
                    } },
                });
                arguments.Add(new BoundArgument(rest, ParameterMode.Value));
                continue;
            }

            BoundExpression fallback = parameter.DefaultValue is { } value
                ? Convert(BindExpression(value), type, value.Span)
                : Convert(new BoundLiteral { Type = _types.Any, IsNull = true }, type, default);
            arguments.Add(new BoundArgument(new BoundConditional
            {
                Condition = present,
                WhenTrue = Convert(At(given, Number(i), _types.Any), type, default),
                WhenFalse = fallback,
                Type = type,
            }, ParameterMode.Value));
        }

        ASLType returns = Concrete(method.ReturnType);
        BoundExpression call = owner is AggregateType { Definition.AggregateKind: AggregateKind.Delegate }
            ? new BoundDelegateCall { Target = Convert(receiver, owner, default), Invoke = method, Arguments = arguments, Type = returns }
            : new BoundCall
            {
                Method = method,
                Target = method.IsStatic ? null : Convert(Convert(receiver, receiverType, default), owner, default),
                StaticOwner = method.IsStatic ? owner : null,
                MethodTypeArguments = [.. method.TypeParameters.Select(p => substitution.GetValueOrDefault(p, _types.Any))],
                Arguments = arguments,
                Type = returns,
            };
        if (returns.IsVoid) statements.Add(new BoundExpressionStatement { Expression = call });
        statements.Add(new BoundReturn { Value = returns.IsVoid ? new BoundLiteral { Type = _types.Any, IsNull = true } : Convert(call, _types.Any, default) });
        return new BoundBlock { Statements = statements };
    }

    internal BoundBlock DynamicDelegate(MethodSymbol entry)
    {
        BoundExpression call = InvokeDynamic(new BoundSelf { Type = _types.Any },
            [.. entry.Parameters.Select(p => (BoundExpression)new BoundParameter { Parameter = p, Type = p.Type })], "invoke", default);
        return new BoundBlock { Statements = entry.ReturnType.IsVoid
            ? [new BoundExpressionStatement { Expression = call }, new BoundReturn()]
            : [new BoundReturn { Value = Convert(call, entry.ReturnType, default) }] };
    }
}
