#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;

namespace ASL.Semantics;

using ASL.Lexing;
using ASL.Syntax;

/// <summary>The names in a body that an anonymous function shares with what made it.</summary>
/// <remarks>
/// <para>
/// A name an anonymous function uses without declaring it, and that something writes — the function
/// or the body around it. Such a variable cannot be copied into the function, as one only read is: a
/// write on either side has to be seen on the other. The binder keeps each in a
/// <c>Captured&lt;T&gt;</c> instead, which both sides hold.
/// </para>
/// <para>
/// By name, from the syntax, before anything is bound, because the write may come after the function.
/// A name that happens to match in two places is shared in both, which costs one small object and is
/// never wrong.
/// </para>
/// <para>
/// One only changed inside (<c>at.x = 1</c>, <c>at.move()</c>) is shared when it is a struct, whose values are the
/// variable's own; an object is the same one on both sides however it is held.
/// </para>
/// </remarks>
internal sealed class SharedVariables : SyntaxWalker
{
    private readonly HashSet<string> _written = new(StringComparer.Ordinal);
    private readonly HashSet<string> _changed = new(StringComparer.Ordinal);
    private readonly HashSet<string> _captured = new(StringComparer.Ordinal);
    private readonly List<HashSet<string>> _declaredByFunction = [];

    /// <summary>The shared names in a body.</summary>
    /// <param name="body">The body.</param>
    /// <returns>The names written, and those only changed inside: shared when they are structs.</returns>
    public static (HashSet<string> Written, HashSet<string> Changed) In(BlockStatement? body)
    {
        var scan = new SharedVariables();
        scan.Visit(body);
        scan._written.IntersectWith(scan._captured);
        scan._changed.IntersectWith(scan._captured);
        return (scan._written, scan._changed);
    }

    // What an expression writes: the name itself, or something in what it names
    private void Write(Expression? target)
    {
        if (target is NameExpression name) _written.Add(name.Name);
        else if (RootOf(target) is { } root) _changed.Add(root);
    }

    // The name at the start of `name.field[0].field`
    private static string? RootOf(Expression? expression) => expression switch
    {
        NameExpression name => name.Name,
        MemberAccessExpression member => RootOf(member.Target),
        ElementAccessExpression element => RootOf(element.Target),
        ParenthesizedExpression inner => RootOf(inner.Inner),
        _ => null,
    };

    /// <inheritdoc/>
    public override void Visit(Expression? expression)
    {
        switch (expression)
        {
            case NameExpression name when _declaredByFunction.Count > 0
                && !_declaredByFunction[^1].Contains(name.Name):
                _captured.Add(name.Name);
                break;

            case AssignmentExpression assignment:
                Write(assignment.Target);
                break;

            case UnaryExpression { Operator: TokenKind.PlusPlus or TokenKind.MinusMinus } unary:
                Write(unary.Operand);
                break;

            case PostfixExpression { Operator: TokenKind.PlusPlus or TokenKind.MinusMinus } postfix:
                Write(postfix.Operand);
                break;

            case InvocationExpression invocation:
                // (A method may change the struct it is called on)
                if (invocation.Target is MemberAccessExpression called && RootOf(called.Target) is { } receiver) _changed.Add(receiver);
                foreach (ArgumentSyntax argument in invocation.Arguments)
                {
                    if (argument.Mode is ParameterMode.Ref or ParameterMode.Out) Write(argument.Value);
                }

                break;

            case AnonymousMethodExpression anonymous:
                // What it declares is its own; everything else it names is the enclosing body's
                var declared = new HashSet<string>(anonymous.Parameters.Select(p => p.Name), StringComparer.Ordinal);
                Declarations.Into(declared, anonymous.Body);
                _declaredByFunction.Add(declared);
                base.Visit(expression);
                _declaredByFunction.RemoveAt(_declaredByFunction.Count - 1);
                return;
        }

        base.Visit(expression);
    }

    // The names a function body declares for itself, not counting the functions inside it
    private sealed class Declarations(HashSet<string> into) : SyntaxWalker
    {
        public static void Into(HashSet<string> into, BlockStatement? body) => new Declarations(into).Visit(body);

        public override void Visit(Statement? statement)
        {
            switch (statement)
            {
                case LocalDeclarationStatement declaration:
                    into.UnionWith(declaration.Declarators.Select(d => d.Name));
                    break;
                case ForeachStatement loop:
                    into.UnionWith(loop.Names.Select(d => d.Name));
                    break;
                case UsingStatement { Declares: true } held:
                    into.Add(held.Name);
                    break;
                case TryStatement attempt:
                    into.UnionWith(attempt.Catches.Where(c => !string.IsNullOrEmpty(c.Name)).Select(c => c.Name));
                    break;
            }

            base.Visit(statement);
        }

        public override void Visit(Expression? expression)
        {
            if (expression is not AnonymousMethodExpression)
            {
                base.Visit(expression);
            }
        }
    }
}
