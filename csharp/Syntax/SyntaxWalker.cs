#nullable enable
using System.Collections.Generic;

namespace ASL.Syntax;

/// <summary>Visits every statement and expression under a node, for passes that look at syntax.</summary>
/// <remarks>
/// Override a <c>Visit</c> and call the base to keep going down. Types are not visited: nothing written
/// in a type names a variable.
/// </remarks>
public abstract class SyntaxWalker
{
    /// <summary>Visits a statement and everything in it.</summary>
    /// <param name="statement">The statement, or null.</param>
    public virtual void Visit(Statement? statement)
    {
        switch (statement)
        {
            case BlockStatement block:
                Visit(block.Statements);
                break;
            case LocalDeclarationStatement declaration:
                foreach (VariableDeclarator declarator in declaration.Declarators)
                {
                    Visit(declarator.Initializer);
                }

                break;
            case ExpressionStatement expression:
                Visit(expression.Expression);
                break;
            case IfStatement branch:
                Visit(branch.Condition);
                Visit(branch.ThenBranch);
                Visit(branch.ElseBranch);
                break;
            case WhileStatement loop:
                Visit(loop.Condition);
                Visit(loop.Body);
                break;
            case DoWhileStatement loop:
                Visit(loop.Body);
                Visit(loop.Condition);
                break;
            case ForStatement loop:
                Visit(loop.Initializer);
                Visit(loop.Condition);
                Visit(loop.Increments);
                Visit(loop.Body);
                break;
            case ForeachStatement loop:
                Visit(loop.Collection);
                Visit(loop.Body);
                break;
            case SwitchStatement selection:
                Visit(selection.Value);
                foreach (SwitchSection section in selection.Sections)
                {
                    Visit(section.Labels);
                    Visit(section.Statements);
                }

                break;
            case ReturnStatement returned:
                Visit(returned.Value);
                break;
            case YieldReturnStatement yielded:
                Visit(yielded.Value);
                break;
            case ThrowStatement thrown:
                Visit(thrown.Value);
                break;
            case TryStatement attempt:
                Visit(attempt.Body);
                foreach (CatchClause clause in attempt.Catches)
                {
                    Visit(clause.Body);
                }

                Visit(attempt.FinallyBlock);
                break;
            case UsingStatement held:
                Visit(held.Resource);
                Visit(held.Body);
                break;
        }
    }

    /// <summary>Visits an expression and everything in it.</summary>
    /// <param name="expression">The expression, or null.</param>
    public virtual void Visit(Expression? expression)
    {
        switch (expression)
        {
            case ParenthesizedExpression parenthesized:
                Visit(parenthesized.Inner);
                break;
            case MemberAccessExpression member:
                Visit(member.Target);
                break;
            case ElementAccessExpression element:
                Visit(element.Target);
                Visit(element.Indices);
                break;
            case InvocationExpression invocation:
                Visit(invocation.Target);
                Visit(invocation.Arguments);
                break;
            case ObjectCreationExpression creation:
                Visit(creation.Arguments);
                Visit(creation.Initializers);
                break;
            case ArrayCreationExpression array:
                Visit(array.Length);
                Visit(array.Elements);
                break;
            case CastExpression cast:
                Visit(cast.Operand);
                break;
            case UnaryExpression unary:
                Visit(unary.Operand);
                break;
            case PostfixExpression postfix:
                Visit(postfix.Operand);
                break;
            case BinaryExpression binary:
                Visit(binary.Left);
                Visit(binary.Right);
                break;
            case ConditionalExpression conditional:
                Visit(conditional.Condition);
                Visit(conditional.WhenTrue);
                Visit(conditional.WhenFalse);
                break;
            case AssignmentExpression assignment:
                Visit(assignment.Target);
                Visit(assignment.Value);
                break;
            case AwaitExpression awaited:
                Visit(awaited.Operand);
                break;
            case TypeTestExpression test:
                Visit(test.Operand);
                break;
            case TypeCastExpression cast:
                Visit(cast.Operand);
                break;
            case AnonymousMethodExpression anonymous:
                Visit(anonymous.Body);
                break;
            case SwitchExpression selection:
                Visit(selection.Value);
                foreach (SwitchArm arm in selection.Arms)
                {
                    Visit(arm.Condition);
                    Visit(arm.Result);
                }

                break;
            case ConditionalAccessExpression conditional:
                Visit(conditional.Target);
                Visit(conditional.Access);
                break;
            case DestructuredExpression destructured:
                Visit(destructured.Source);
                Visit(destructured.Default);
                break;
            case ObjectLiteralExpression json:
                foreach (ObjectMemberSyntax member in json.Members)
                {
                    Visit(member.ComputedKey);
                    Visit(member.Value);
                }

                break;
            case ArrayLiteralExpression json:
                Visit(json.Elements);
                break;
        }
    }

    private void Visit(IReadOnlyList<Statement> statements)
    {
        foreach (Statement statement in statements)
        {
            Visit(statement);
        }
    }

    private void Visit(IReadOnlyList<Expression> expressions)
    {
        foreach (Expression expression in expressions)
        {
            Visit(expression);
        }
    }

    private void Visit(IReadOnlyList<ArgumentSyntax> arguments)
    {
        foreach (ArgumentSyntax argument in arguments)
        {
            Visit(argument.Value);
        }
    }
}
