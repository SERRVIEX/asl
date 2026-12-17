#nullable enable
using System.Collections.Generic;
using System.Linq;

namespace ASL.Semantics;

/// <summary>
/// The order the static initialisers run in.
/// </summary>
/// <remarks>
/// <para>
/// They used to run in declaration order, which is only right when no module's statics are built out of
/// another's. The moment one is, declaration order is a coin toss: a module whose initialiser reads a const
/// of a module that has not run yet reads that const as its zero — an empty string, a 0, a null — and
/// carries on without a word. Nothing throws, nothing is logged, and the value is wrong for the life of
/// the program.
/// </para>
/// <para>
/// It surfaced as a theme: one module held the colours, every screen built its stylesheet from them in its
/// own module-level const, and the screens that happened to be listed first got empty strings for every
/// colour. Transparent panels and black text, while the module that owned the colours drew perfectly,
/// because its own initialiser had of course already run by the time it read itself. The colours that were
/// plain literals came out right too — the folder inlines those into the reader at compile time, so they
/// never go near a static — which left only the computed ones wrong and made it look like arithmetic was
/// broken rather than ordering.
/// </para>
/// <para>
/// So the order is worked out instead of assumed: an initialiser runs after every initialiser whose statics
/// it reads, directly or through the functions it calls. A cycle cannot be ordered — two modules each
/// needing the other's statics is a question with no answer — so the first back edge is ignored and
/// each initialiser still runs exactly once.
/// </para>
/// </remarks>
public sealed partial class Compilation
{
    /// <summary>The static initialisers, each after the ones whose statics it reads.</summary>
    /// <returns>Every initialiser exactly once, in an order that is safe to run top to bottom.</returns>
    private IReadOnlyList<MethodSymbol> InDependencyOrder()
    {
        var ordered = new List<MethodSymbol>(_staticInitializers.Count);
        var placed = new HashSet<TypeSymbol>();
        var onPath = new HashSet<TypeSymbol>();

        foreach (TypeSymbol type in _staticInitializers.Keys)
        {
            Visit(type);
        }

        return ordered;

        void Visit(TypeSymbol type)
        {
            if (placed.Contains(type) || !_staticInitializers.TryGetValue(type, out MethodSymbol? initializer))
            {
                return;
            }

            // Already being placed further up this walk: ignore the cycle's back edge.
            if (!onPath.Add(type))
            {
                return;
            }

            foreach (TypeSymbol needed in StaticsRead(initializer))
            {
                Visit(needed);
            }

            onPath.Remove(type);
            if (placed.Add(type))
            {
                ordered.Add(initializer);
            }
        }
    }

    /// <summary>Every type whose statics this initialiser reads, through the calls it makes as well as
    /// directly.</summary>
    /// <param name="initializer">The static initialiser to read.</param>
    /// <returns>The types it depends on, which may include its own.</returns>
    private IReadOnlyCollection<TypeSymbol> StaticsRead(MethodSymbol initializer)
    {
        var found = new HashSet<TypeSymbol>();
        var walked = new HashSet<MethodSymbol>();
        WalkBody(initializer);
        return found;

        void WalkBody(MethodSymbol? method)
        {
            if (method is null || !walked.Add(method))
            {
                return;
            }

            if (_bodies.TryGetValue(method, out BoundBlock? body))
            {
                Walk(body);
            }
            else if (_library?._bodies.TryGetValue(method, out BoundBlock? shared) == true)
            {
                Walk(shared);
            }
            else
            {
                WalkBody(method.InstantiatedFrom);
            }
        }

        void Walk(BoundNode? node)
        {
            switch (node)
            {
                case null:
                    return;

                // A static field read: the module holding it has to have run
                case BoundFieldAccess { StaticOwner: AggregateType owner }:
                    found.Add(owner.Definition);
                    break;

                // A static call: the same, and whatever ITS body reads counts too — a colour built by a
                // helper is still that helper's module's static
                case BoundCall call:
                    if (call.StaticOwner is AggregateType callee)
                    {
                        found.Add(callee.Definition);
                    }

                    WalkBody(call.Method);
                    break;
                case BoundPropertyAccess property:
                    if (property.StaticOwner is AggregateType propertyOwner)
                    {
                        found.Add(propertyOwner.Definition);
                    }

                    WalkBody(property.Getter);
                    WalkBody(property.Setter);
                    break;
                case BoundObjectCreation creation:
                    WalkBody(creation.Constructor);
                    if (creation.Type is AggregateType created)
                    {
                        WalkBody(FieldInitializerFor(created.Definition));
                    }

                    break;
                case BoundConversion conversion:
                    WalkBody(conversion.Method);
                    break;
                case BoundUnary unary:
                    WalkBody(unary.Method);
                    break;
                case BoundBinary binary:
                    WalkBody(binary.Method);
                    break;
                case BoundAssignment assignment:
                    WalkBody(assignment.CompoundMethod);
                    break;
                case BoundElementAccess element:
                    WalkBody(element.Indexer);
                    WalkBody(element.IndexerSet);
                    break;
                case BoundForeach loop:
                    WalkBody(loop.GetIterator);
                    WalkBody(loop.Current);
                    WalkBody(loop.Next);
                    break;
            }

            foreach (BoundNode? child in StaticChildren(node))
            {
                Walk(child);
            }
        }
    }

    // Explicit children also cover nodes inside records and tuples (declarations, catches, switch arms,
    // object members). They are not BoundNodes themselves. No runtime reflection, including on iOS.
    internal static IEnumerable<BoundNode?> StaticChildren(BoundNode node) => node switch
    {
        BoundBlock s => s.Statements,
        BoundLocalDeclaration s => s.Declarations.Select(d => d.Initializer),
        BoundExpressionStatement s => [s.Expression],
        BoundIf s => [s.Condition, s.ThenBranch, s.ElseBranch],
        BoundWhile s => [s.Condition, s.Body],
        BoundDoWhile s => [s.Body, s.Condition],
        BoundFor s => [s.Initializer, s.Condition, .. s.Renewals, .. s.Increments, s.Body],
        BoundForeach s => [s.Collection, s.Body],
        BoundSwitch s => [s.Value, .. s.Sections.SelectMany(section => section.Labels.Cast<BoundNode>().Concat(section.Statements))],
        BoundReturn s => [s.Value],
        BoundYieldReturn s => [s.Value],
        BoundThrow s => [s.Value],
        BoundTry s => [s.Body, .. s.Catches.Select(c => c.Body), s.FinallyBlock],
        BoundFieldAccess e => [e.Target],
        BoundCall e => [e.Target, .. e.Arguments.Select(a => a.Value)],
        BoundObjectCreation e => e.Arguments.Select(a => a.Value),
        BoundArrayCreation e => [e.Length, .. e.Elements],
        BoundArrayLength e => [e.Target],
        BoundDynamicMember e => [e.Target],
        BoundDynamicBinary e => [e.Left, e.Right],
        BoundDynamicMethodCall e => [e.Target, e.Arguments],
        BoundDynamicInvoke e => [e.Callee, e.Arguments],
        BoundDynamicIndex e => [e.Target, e.Index],
        BoundObjectSpread e => [e.Parts],
        BoundDynamicTruthy e => [e.Value],
        BoundStringLength e => [e.Target],
        BoundStringIndex e => [e.Target, e.Index],
        BoundElementAccess e => [e.Target, .. e.Indices],
        BoundConversion e => [e.Operand],
        BoundUnary e => [e.Operand],
        BoundBinary e => [e.Left, e.Right],
        BoundAssignment e => [e.Target, e.Value],
        BoundConditional e => [e.Condition, e.WhenTrue, e.WhenFalse],
        BoundConditionalAccess e => [e.Target, e.Access],
        BoundInitializedCreation e => [e.Creation, .. e.Actions],
        BoundSequence e => [.. e.Before, e.Value],
        BoundSwitchExpression e => [e.Value, .. e.Arms.SelectMany(a => new[] { a.Condition, a.Result }), e.Unmatched],
        BoundPatternLabel e => [e.Condition],
        BoundAwait e => [e.Promise],
        BoundTypeTest e => [e.Operand],
        BoundTypeCast e => [e.Operand],
        BoundPropertyAccess e => [e.Target, .. e.Indices],
        BoundObjectLiteral e => [.. e.Members.Select(m => m.Value), e.Natural],
        BoundArrayLiteral e => [e.Natural, .. e.Elements],
        BoundMethodReference e => [e.Receiver],
        BoundDelegateCreation e => [e.Receiver],
        BoundDelegateCall e => [e.Target, .. e.Arguments.Select(a => a.Value)],
        BoundSpreadArgument e => [e.Operand],
        BoundAnonymousMethod e => [e.Body],
        _ => [],
    };
}
