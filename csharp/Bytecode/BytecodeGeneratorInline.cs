#nullable enable
using System.Collections.Generic;

namespace ASL.Bytecode;

using ASL.Semantics;
using ASL.Syntax;

/// <summary>
/// <c>@Inline</c>: a call to a method marked with it is its answer, pasted where the call is. Its receiver and each
/// argument are evaluated once, in the order written, into locals of their own; the method's one <c>return</c> expression
/// is then generated in the caller, its parameters those locals and its <c>self</c> the receiver. No frame is made, and
/// what is pasted may branch (a <c>?:</c>, a <c>&amp;&amp;</c>), which the optimiser's own inlining of small bodies never copies.
/// </summary>
/// <remarks>
/// Refused, and called as any method, where pasting would change what the program means: a virtual, abstract or
/// overriding method, an interface's, a struct's instance method, an async one, a generic one or one of a generic type, one taking <c>ref</c>,
/// <c>out</c> or the rest, one whose body is more than <c>return &lt;expression&gt;;</c>, one whose expression makes a
/// function, reaches <c>super</c> or awaits, and one that reaches itself while it is being pasted.
/// </remarks>
public sealed partial class BytecodeGenerator
{
    // The methods being pasted, innermost last: one met again is called, so a method that reaches itself ends
    private readonly HashSet<MethodSymbol> _inlining = [];

    // `self` of the instance methods being pasted, innermost on top
    private readonly Stack<BytecodeOperand> _inlinedSelf = new();

    // A call to an `@Inline` method, pasted: its answer; false when the method cannot be pasted
    private bool TryInline(BoundCall call, out BytecodeOperand answer)
    {
        answer = default;
        if (InlinedAnswer(call) is not { } expression)
        {
            return false;
        }

        MethodSymbol method = call.Method;
        BytecodeOperand self = call.Target is null ? default : GenerateExpression(call.Target);
        var parameters = new List<ParameterSymbol>(method.Parameters.Count);
        for (int i = 0; i < method.Parameters.Count; i++)
        {
            ParameterSymbol parameter = method.Parameters[i];
            BytecodeOperand slot = _builder.EmitAlloca(TypeOf(parameter.Type));
            _builder.StoreTo(Place.OfSlot(slot), GenerateExpression(call.Arguments[i].Value), parameter.Type);
            _parameterSlots[parameter] = slot;
            parameters.Add(parameter);
        }

        _inlining.Add(method);
        if (call.Target is not null)
        {
            _inlinedSelf.Push(self);
        }

        try
        {
            answer = GenerateExpression(expression);
        }
        finally
        {
            if (call.Target is not null)
            {
                _inlinedSelf.Pop();
            }

            _inlining.Remove(method);
            foreach (ParameterSymbol parameter in parameters)
            {
                _parameterSlots.Remove(parameter);
            }
        }

        return true;
    }

    // What an `@Inline` method answers, bound; null when the call cannot be pasted
    private BoundExpression? InlinedAnswer(BoundCall call)
    {
        MethodSymbol method = call.Method;
        const Modifier dispatched = Modifier.Abstract | Modifier.Virtual | Modifier.Override | Modifier.Extern | Modifier.Async;
        if (!method.HasAttribute("Inline") || _inlining.Contains(method) || (method.Modifiers & dispatched) != 0
            || method.Kind != SymbolKind.Method || method.TypeParameters.Count > 0 || method.InstantiatedFrom is not null
            || call.MethodTypeArguments.Count > 0
            || method.Container is not TypeSymbol { TypeParameters.Count: 0 } owner
            || owner.AggregateKind is not (AggregateKind.Class or AggregateKind.Struct)
            || (owner.AggregateKind == AggregateKind.Struct && !method.IsStatic)
            || call.Target is BoundSuper || (call.Target is null) != method.IsStatic || call.Arguments.Count != method.Parameters.Count)
        {
            return null;
        }

        for (int i = 0; i < method.Parameters.Count; i++)
        {
            if (method.Parameters[i] is not { Mode: ParameterMode.Value, IsVarargs: false } || call.Arguments[i].Mode != ParameterMode.Value)
            {
                return null;
            }
        }

        if (method.Body is not { Statements: [ReturnStatement { Value: { } written }] } || Refusals.In(written)
            || !_compilation.Bodies.TryGetValue(method, out BoundBlock? body)
            || body.Statements is not [BoundReturn { Value: { } answer }])
        {
            return null;
        }

        return answer;
    }

    // What an answer may not hold to be pasted: a function made in it (its closure belongs to the method), `super`, an await
    private sealed class Refusals : SyntaxWalker
    {
        private bool _found;

        public static bool In(Expression expression)
        {
            var walker = new Refusals();
            walker.Visit(expression);
            return walker._found;
        }

        public override void Visit(Expression? expression)
        {
            if (expression is AnonymousMethodExpression or SuperExpression or AwaitExpression)
            {
                _found = true;
                return;
            }

            base.Visit(expression);
        }
    }
}
