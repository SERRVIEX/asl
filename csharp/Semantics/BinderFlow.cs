#nullable enable
using System.Linq;

namespace ASL.Semantics;

using ASL.Syntax;

/// <summary>What control reaches, and what it has done by the time it leaves.</summary>
/// <remarks>
/// Every question here is answered <b>conservatively in the direction that matters</b>: it says yes
/// only when it can see the fact on every path, so a shape it cannot follow is reported rather than a
/// real mistake being missed. A compiler that guessed the other way would let a method fall off the
/// end without returning.
/// </remarks>
public sealed partial class Binder
{
    /// <summary>Whether a body contains a <c>yield</c>, asked of the syntax before binding starts.</summary>
    /// <remarks>
    /// Everything about an iterator — what <c>return</c> means, what a yielded value converts to —
    /// depends on the answer, and none of it can wait until the body has been read.
    /// </remarks>
    private static bool ContainsYield(Statement? statement) => statement switch
    {
        null => false,
        YieldReturnStatement or YieldBreakStatement => true,
        BlockStatement block => block.Statements.Any(ContainsYield),
        IfStatement branch => ContainsYield(branch.ThenBranch) || ContainsYield(branch.ElseBranch),
        WhileStatement loop => ContainsYield(loop.Body),
        DoWhileStatement loop => ContainsYield(loop.Body),
        ForStatement loop => ContainsYield(loop.Body),
        ForeachStatement loop => ContainsYield(loop.Body),
        SwitchStatement selection => selection.Sections.Any(s => s.Statements.Any(ContainsYield)),
        UsingStatement held => ContainsYield(held.Body),
        TryStatement attempt => ContainsYield(attempt.Body)
            || ContainsYield(attempt.FinallyBlock)
            || attempt.Catches.Any(c => ContainsYield(c.Body)),
        _ => false,
    };

    /// <summary>Whether every path out of a statement returns or throws.</summary>
    private static bool AlwaysExits(BoundStatement? statement) => statement switch
    {
        BoundReturn or BoundThrow => true,

        BoundBlock block => block.Statements.Any(AlwaysExits),

        // Both halves must exit, and there must BE both halves — an `if` with no `else` always has a
        // path that falls through.
        BoundIf branch => branch.ElseBranch is not null
            && AlwaysExits(branch.ThenBranch)
            && AlwaysExits(branch.ElseBranch),

        // Nothing continues past an endless loop, so the code after it is unreachable and the method
        // is complete without it. Otherwise: a `do` body runs at least once, so it decides for the
        // loop, and a `while` may run zero times.
        BoundWhile loop => IsEndlessLoop(loop) || (loop.IsDoWhile && AlwaysExits(loop.Body)),

        BoundFor loop => IsEndlessLoop(loop),


        BoundTry attempt => AlwaysExits(attempt.FinallyBlock)
            || (AlwaysExits(attempt.Body) && attempt.Catches.All(c => AlwaysExits(c.Body))),

        BoundSwitch selection => SwitchAlwaysExits(selection),

        _ => false,
    };

    private static bool SwitchAlwaysExits(BoundSwitch selection)
    {
        bool sawDefault = false;

        foreach (BoundSwitchSection section in selection.Sections)
        {
            sawDefault |= section.HasDefault;

            bool exits = false;
            foreach (BoundStatement inner in section.Statements)
            {
                if (AlwaysExits(inner))
                {
                    exits = true;
                    break;
                }

                // A `break` leaves the switch and carries on after it.
                if (inner is BoundBreak)
                {
                    return false;
                }
            }

            if (!exits)
            {
                return false;
            }
        }

        // Without a default there is a value that matches nothing and falls through.
        return sawDefault;
    }

    /// <summary>A loop with no way out but <c>return</c> or <c>throw</c>.</summary>
    /// <remarks>
    /// <c>while (true)</c> or <c>for (;;)</c> with no <c>break</c> of its own. Control never
    /// continues past one, so everything after it is unreachable — which is what makes
    /// <c>function f(): int { while (true) { … return 1; } }</c> a complete function.
    /// </remarks>
    private static bool IsEndlessLoop(BoundStatement statement)
    {
        static bool AlwaysTrue(BoundExpression? condition)
            => condition is null || condition is BoundLiteral { BoolValue: true };

        return statement switch
        {
            BoundWhile loop => AlwaysTrue(loop.Condition) && !ContainsOwnBreak(loop.Body),
            BoundFor loop => AlwaysTrue(loop.Condition) && !ContainsOwnBreak(loop.Body),
            _ => false,
        };
    }

    /// <summary>A <c>break</c> that belongs to <b>this</b> construct.</summary>
    /// <remarks>
    /// Nested loops and switches are not entered, because a <c>break</c> inside one of those binds to
    /// it instead.
    /// </remarks>
    private static bool ContainsOwnBreak(BoundStatement? statement) => statement switch
    {
        BoundBreak => true,
        BoundWhile or BoundFor or BoundForeach or BoundSwitch => false,
        BoundBlock block => block.Statements.Any(ContainsOwnBreak),
        BoundIf branch => ContainsOwnBreak(branch.ThenBranch) || ContainsOwnBreak(branch.ElseBranch),
        BoundTry attempt => ContainsOwnBreak(attempt.Body)
            || ContainsOwnBreak(attempt.FinallyBlock)
            || attempt.Catches.Any(c => ContainsOwnBreak(c.Body)),
        _ => false,
    };

    /// <summary>
    /// Whether every path through a statement either assigns a parameter or leaves the method.
    /// </summary>
    private static bool AlwaysAssigns(BoundStatement? statement, ParameterSymbol parameter)
        => statement switch
        {
            BoundReturn or BoundThrow => true,

            BoundExpressionStatement expression => AssignsTo(expression.Expression, parameter),

            BoundBlock block => block.Statements.Any(s => AlwaysAssigns(s, parameter)),

            BoundIf branch => branch.ElseBranch is not null
                && AlwaysAssigns(branch.ThenBranch, parameter)
                && AlwaysAssigns(branch.ElseBranch, parameter),

            // A `do` body runs at least once. A `while` may not run at all, so it proves nothing
            // unless the loop never ends — and then nothing after it matters either.
            BoundWhile loop => loop.IsDoWhile
                ? AlwaysAssigns(loop.Body, parameter)
                : IsEndlessLoop(loop),

            BoundFor loop => IsEndlessLoop(loop),


            BoundTry attempt => AlwaysAssigns(attempt.FinallyBlock, parameter)
                || (AlwaysAssigns(attempt.Body, parameter)
                    && attempt.Catches.All(c => AlwaysAssigns(c.Body, parameter))),

            BoundSwitch selection => selection.Sections.Any(s => s.HasDefault)
                && selection.Sections.All(s => s.Statements.Any(i => AlwaysAssigns(i, parameter))),

            _ => false,
        };

    /// <summary>Whether an expression writes to a parameter.</summary>
    /// <remarks>
    /// Directly, or by handing it on as another method's <c>out</c> — which is a write, because that
    /// method is under the same obligation.
    /// </remarks>
    private static bool AssignsTo(BoundExpression? expression, ParameterSymbol parameter)
        => expression switch
        {
            BoundAssignment assignment =>
                (assignment.Target is BoundParameter target
                    && ReferenceEquals(target.Parameter, parameter))
                || AssignsTo(assignment.Value, parameter),

            BoundCall call => call.Arguments.Any(a =>
                a.Mode == ParameterMode.Out
                && a.Value is BoundParameter passed
                && ReferenceEquals(passed.Parameter, parameter)),

            BoundConversion conversion => AssignsTo(conversion.Operand, parameter),

            _ => false,
        };
}
