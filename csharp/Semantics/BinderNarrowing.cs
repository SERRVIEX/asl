#nullable enable
using System.Collections.Generic;
using System.Collections.Immutable;
using System.Linq;

namespace ASL.Semantics;

using ASL.Lexing;
using ASL.Syntax;

/// <summary>
/// Narrowing: what a check has proved about a variable holds where control can only arrive having passed it.
/// </summary>
/// <remarks>
/// <para>
/// Flow typing: after <c>if (x != null)</c> an
/// <c>int?</c> is an <c>int</c>, after <c>if (u is string)</c> a <c>string | int</c> is a <c>string</c> (and in the
/// <c>else</c> an <c>int</c>), after <c>if (a is Dog)</c> an <c>Animal</c> is a <c>Dog</c>, and so after
/// <c>if (x == null) return;</c> for the rest of the block. A reference is a local, a parameter, <c>self</c> or a
/// static field, and the fields and properties read off one (<c>card.price.bucks</c>).
/// </para>
/// <para>
/// What is known is a set of facts, reference to type, carried through the body as it is bound: a branch adds its
/// condition's, an assignment ends what was known of what it writes (and may start a fact of its own:
/// <c>x = 5</c> makes an <c>int?</c> an <c>int</c>), two paths meeting keep what both knew. A loop forgets what it
/// writes anywhere inside it before its body is bound, since the next turn arrives by the back edge; a function
/// written inside keeps only what its constants are, since it may run when anything has changed.
/// </para>
/// <para>
/// A narrowed read is a checked conversion (a nullable's value, a cast), so a fact made wrong behind the binder's
/// back (another reference to the same object writing the field) is an exception where it is read, never a word
/// read as what it is not.
/// </para>
/// </remarks>
public sealed partial class Binder
{
    private static readonly object SelfRoot = new();

    /// <summary>What is known at this point of the body.</summary>
    private ImmutableDictionary<Reference, ASLType> _facts = ImmutableDictionary<Reference, ASLType>.Empty;

    /// <summary>Every reference written, in order, so a scope can forget what was written inside it.</summary>
    private readonly List<Reference> _written = [];

    /// <summary>The conversions narrowing made, seen through when a reference is named again.</summary>
    private readonly HashSet<BoundExpression> _narrowings = new(ReferenceEqualityComparer.Instance);

    /// <summary>The syntax being bound as a place (written, incremented, passed by <c>ref</c>), which is the
    /// variable and not what is known of its value.</summary>
    private Expression? _place;

    // ---- reading -------------------------------------------------------------------------------------------------

    /// <summary>A reference read where something is known of it: the value as that type.</summary>
    private BoundExpression Narrowed(Expression syntax, BoundExpression bound)
    {
        if (bound.IsError || ReferenceEquals(syntax, _place) || _facts.IsEmpty
            || ReferenceOf(bound) is not { } reference || !_facts.TryGetValue(reference, out ASLType? known)
            || ReferenceEquals(known, bound.Type) || !_conversions.Classify(bound.Type, known).Exists)
        {
            return bound;
        }

        BoundExpression narrowed = ConvertExplicit(bound, known, bound.Span);
        _narrowings.Add(narrowed);
        return narrowed;
    }

    /// <summary>A place bound as itself, nothing known of it applied.</summary>
    private BoundExpression BindPlace(Expression? syntax)
    {
        Expression? outer = _place;
        _place = Unparenthesized(syntax);
        BoundExpression bound = BindExpression(syntax);
        _place = outer;
        return bound;
    }

    private static Expression? Unparenthesized(Expression? syntax)
    {
        while (syntax is ParenthesizedExpression parenthesized) syntax = parenthesized.Inner;
        return syntax;
    }

    /// <summary>A value with what narrowing did to it taken off: the variable's own type (<c>x != null</c> is asked of
    /// the <c>int?</c>, not of the <c>int</c> it was narrowed to).</summary>
    private BoundExpression Unnarrowed(BoundExpression value)
        => value is BoundConversion conversion && _narrowings.Contains(value) ? conversion.Operand : value;

    /// <summary>The reference a bound expression reads, or null when it is no reference.</summary>
    private Reference? ReferenceOf(BoundExpression? bound)
    {
        switch (bound)
        {
            case BoundConversion conversion when _narrowings.Contains(conversion):
                return ReferenceOf(conversion.Operand);
            case BoundLocal local:
                return new Reference(local.Local, "");
            case BoundParameter parameter:
                return new Reference(parameter.Parameter, "");
            case BoundSelf:
                return new Reference(SelfRoot, "");

            // A local a function shares is a field of its box: the local all the same
            case BoundFieldAccess { Target: BoundLocal { Local: { SharedValue: { } value } local }, Field: var shared } when ReferenceEquals(shared, value):
                return new Reference(local, "");

            case BoundFieldAccess { Target: null, Field: var field }:
                return new Reference(field, "");
            case BoundFieldAccess { Target: { } target, Field: var field }:
                return ReferenceOf(target) is { } owner ? owner with { Path = owner.Path + "." + field.Name } : null;
            case BoundPropertyAccess { Target: { } target, Indices.Count: 0 } property when (property.Getter ?? property.Setter) is { } accessor:
                return ReferenceOf(target) is { } holder ? holder with { Path = holder.Path + "." + accessor.Name } : null;
            default:
                return null;
        }
    }

    // ---- writing -------------------------------------------------------------------------------------------------

    /// <summary>A reference written: nothing is known of it or of what is read off it any more.</summary>
    private void Forget(BoundExpression target)
    {
        if (ReferenceOf(target) is { } reference)
        {
            Forget(reference);
        }
    }

    private void Forget(Reference reference)
    {
        _written.Add(reference);
        if (!_facts.IsEmpty)
        {
            _facts = Without(_facts, reference);
        }
    }

    private static ImmutableDictionary<Reference, ASLType> Without(ImmutableDictionary<Reference, ASLType> facts, Reference written)
    {
        foreach (Reference known in facts.Keys)
        {
            if (ReferenceEquals(known.Root, written.Root) && (known.Path == written.Path || known.Path.StartsWith(written.Path + ".", System.StringComparison.Ordinal)))
            {
                facts = facts.Remove(known);
            }
        }

        return facts;
    }

    /// <summary>An assignment: what it writes is no longer known, and <c>x = 5</c> knows x holds an int.</summary>
    private BoundExpression BindAssignment(AssignmentExpression syntax)
    {
        BoundExpression bound = BindAssignmentWritten(syntax);
        if (bound is BoundAssignment { Target: var target, Value: var value } && !target.IsError)
        {
            if (syntax.Operator == TokenKind.Equal && value is not null)
            {
                Assigned(target, value is BoundConversion { IsExplicit: false } widened ? widened.Operand : value);
            }
            else
            {
                Forget(target);
            }
        }
        else
        {
            ForgetNamed(syntax);
        }

        return bound;
    }

    /// <summary>What a piece of syntax writes, forgotten by name (where it was not bound to a reference).</summary>
    private void ForgetNamed(Expression syntax)
    {
        if (_facts.IsEmpty) return;
        var writes = new WrittenNames();
        writes.Visit(syntax);
        foreach (Reference known in _facts.Keys.Where(k => writes.Names.Contains(RootName(k))).ToList())
        {
            Forget(known);
        }
    }

    private static string RootName(Reference reference) => reference.Root switch
    {
        LocalSymbol local => local.Name,
        ParameterSymbol parameter => parameter.Name,
        FieldSymbol field => field.Name,
        _ => "self",
    };

    /// <summary>After <c>x = value</c>: what the value's own type says of x, when it is narrower than x's (an
    /// <c>int</c> put in an <c>int?</c>, a <c>string</c> in a <c>string | int</c>).</summary>
    private void Assigned(BoundExpression target, BoundExpression value)
    {
        Forget(target);
        if (ReferenceOf(target) is not { } reference || value.IsError)
        {
            return;
        }

        ASLType given = value.Type;
        if (given.IsNull) return;
        bool narrower = target.Type switch
        {
            NullableType { Element: var element } => ReferenceEquals(given, element),
            UnionType union => union.Members.Any(m => ReferenceEquals(m, given)),
            _ => false,
        };

        if (narrower && _conversions.Classify(target.Type, given).Exists)
        {
            _facts = _facts.SetItem(reference, given);
        }
    }

    /// <summary>The facts as they were before a part bound since <paramref name="from"/>, less what that part wrote.</summary>
    private ImmutableDictionary<Reference, ASLType> Restored(ImmutableDictionary<Reference, ASLType> before, int from)
    {
        for (int i = from; i < _written.Count && !before.IsEmpty; i++)
        {
            before = Without(before, _written[i]);
        }

        return before;
    }

    /// <summary>Where two paths meet: what both knew alike.</summary>
    private static ImmutableDictionary<Reference, ASLType> Joined(ImmutableDictionary<Reference, ASLType> a, ImmutableDictionary<Reference, ASLType> b)
    {
        if (a.IsEmpty || b.IsEmpty) return ImmutableDictionary<Reference, ASLType>.Empty;
        ImmutableDictionary<Reference, ASLType> both = a;
        foreach ((Reference reference, ASLType type) in a)
        {
            if (!b.TryGetValue(reference, out ASLType? other) || !ReferenceEquals(type, other))
            {
                both = both.Remove(reference);
            }
        }

        return both;
    }

    private static ImmutableDictionary<Reference, ASLType> With(ImmutableDictionary<Reference, ASLType> facts, ImmutableDictionary<Reference, ASLType> more)
        => more.IsEmpty ? facts : facts.SetItems(more);

    // ---- what a condition proves ---------------------------------------------------------------------------------

    /// <summary>What a condition proves when it is true, and when it is false.</summary>
    private (ImmutableDictionary<Reference, ASLType> WhenTrue, ImmutableDictionary<Reference, ASLType> WhenFalse) Proves(BoundExpression condition)
    {
        ImmutableDictionary<Reference, ASLType> none = ImmutableDictionary<Reference, ASLType>.Empty;

        // `shape.kind == "circle"` of a `Circle | Square`: the members whose `kind` can be that (discriminated
        // unions); where it is false, the others
        if (condition is BoundBinary { Operator: TokenKind.EqualEqual or TokenKind.BangEqual } discriminated)
        {
            var (field, value) = Discriminant(discriminated.Left) is { } left && LiteralValue(discriminated.Right) is { } right ? (left, right)
                : Discriminant(discriminated.Right) is { } other && LiteralValue(discriminated.Left) is { } given ? (other, given)
                : default;
            if (value is not null)
            {
                var (matched, rest) = ByDiscriminant(field, [value]);
                return discriminated.Operator == TokenKind.EqualEqual ? (matched, rest) : (rest, matched);
            }
        }

        switch (condition)
        {
            case BoundUnary { Operator: TokenKind.Bang, Operand: var operand }:
                {
                    var (t, f) = Proves(operand);
                    return (f, t);
                }

            case BoundBinary { Operator: TokenKind.AmpersandAmpersand, Method: null, Left: var left, Right: var right }:
                {
                    var (lt, lf) = Proves(left);
                    var (rt, rf) = Proves(right);
                    return (With(lt, rt), Joined(lf, With(lt, rf)));
                }

            case BoundBinary { Operator: TokenKind.PipePipe, Method: null, Left: var left, Right: var right }:
                {
                    var (lt, lf) = Proves(left);
                    var (rt, rf) = Proves(right);
                    return (Joined(lt, With(lf, rt)), With(lf, rf));
                }

            // `x != null`, `null == x`: an `int?` holds an int where it is not null
            case BoundBinary { Operator: TokenKind.EqualEqual or TokenKind.BangEqual, Method: null } compared:
                {
                    BoundExpression? other = compared.Right.Type.IsNull ? compared.Left : compared.Left.Type.IsNull ? compared.Right : null;
                    if (other is null || ReferenceOf(other) is not { } reference
                        || Unnarrowed(other).Type is not NullableType { Element: var element })
                    {
                        return (none, none);
                    }

                    ImmutableDictionary<Reference, ASLType> notNull = none.Add(reference, element);
                    return compared.Operator == TokenKind.BangEqual ? (notNull, none) : (none, notNull);
                }

            // `if (card.rare)` of a `bool?` (bound as `rare ?? false`): true only when it holds true
            case BoundBinary { Operator: TokenKind.QuestionQuestion, Left: var held, Right: BoundLiteral { BoolValue: false } }
                when held.Type is NullableType { Element.Kind: TypeKind.Bool } flag && ReferenceOf(held) is { } reference:
                return (none.Add(reference, flag.Element), none);

            // `x is T`: x is a T where it passed, and where it did not, a union is what is left of it
            case BoundTypeTest { Operand: var operand, TargetType: var target } when !target.IsError && ReferenceOf(operand) is { } reference:
                {
                    ASLType current = operand.Type;
                    ImmutableDictionary<Reference, ASLType> passed = TestedAs(current, target) is { } narrowed ? none.Add(reference, narrowed) : none;
                    ImmutableDictionary<Reference, ASLType> failed = none;
                    if (current is UnionType union && union.Members.Where(m => !_conversions.HasImplicit(m, target)).ToList() is { Count: > 0 } rest
                        && rest.Count < union.Members.Count)
                    {
                        ASLType left = rest.Count == 1 ? rest[0] : _types.Union(rest);
                        if (_conversions.Classify(Unnarrowed(operand).Type, left).Exists) failed = none.Add(reference, left);
                    }

                    return (passed, failed);
                }

            // `isCard(x)` of a `function isCard(x: any): x is Card`: as `x is Card`
            case BoundCall { Method.Predicate: ({ } index, { } proven), Arguments: var arguments } when index < arguments.Count:
                {
                    BoundExpression given = arguments[index].Value;
                    while (given is BoundConversion { IsExplicit: false, Operand: var inner } && !_narrowings.Contains(given)) given = inner;
                    return Proves(new BoundTypeTest { Operand = given, TargetType = proven, Type = _types.Bool, Span = condition.Span });
                }

            default:
                return (none, none);
        }
    }

    /// <summary>A union of objects' field read (<c>shape.kind</c>): the reference it is read off, that reference's
    /// union, and the field; null for anything else.</summary>
    private (Reference Owner, UnionType Union, ASLType Declared, string Field)? Discriminant(BoundExpression read)
    {
        while (read is BoundConversion { Operand: var inner } && !_narrowings.Contains(read)) read = inner;
        if (read is not BoundDynamicMember { Target: var target, Name: var name }) return null;
        while (target is BoundConversion { Operand: var held } && !_narrowings.Contains(target)) target = held;
        return target.Type is UnionType union && ReferenceOf(target) is { } owner
            ? (owner, union, Unnarrowed(target).Type, name)
            : null;
    }

    /// <summary>A constant's value (a string, a whole number, a flag), as a literal type holds it; null for no constant.</summary>
    private static object? LiteralValue(BoundExpression value)
    {
        while (value is BoundConversion { Operand: var inner }) value = inner;
        return value is BoundLiteral { IsNull: false } literal
            ? literal.Type.Kind switch
            {
                TypeKind.String => literal.TextValue,
                TypeKind.Bool => literal.BoolValue,
                TypeKind.Int or TypeKind.Long or TypeKind.Byte or TypeKind.Char => literal.IntValue,
                _ => null,
            }
            : null;
    }

    private static object Normal(object value) => value switch
    {
        int or long or short or byte or char => System.Convert.ToInt64(value, System.Globalization.CultureInfo.InvariantCulture),
        _ => value,
    };

    /// <summary>The members of a union whose field can hold one of these values, and the members whose cannot (a
    /// member whose field is no literal type is in both).</summary>
    private (ImmutableDictionary<Reference, ASLType> Matched, ImmutableDictionary<Reference, ASLType> Others) ByDiscriminant(
        (Reference Owner, UnionType Union, ASLType Declared, string Field) discriminant, IReadOnlyList<object> values)
    {
        ImmutableDictionary<Reference, ASLType> none = ImmutableDictionary<Reference, ASLType>.Empty;
        var matched = new List<ASLType>();
        var others = new List<ASLType>();
        foreach (ASLType member in discriminant.Union.Members)
        {
            IEnumerable<ASLType> held = member is AggregateType aggregate
                && LookupMembers(aggregate, discriminant.Field).OfType<FieldSymbol>().FirstOrDefault(f => !f.IsStatic) is { } field
                ? field.Type is UnionType literals ? literals.Members : [field.Type]
                : [];
            List<ASLType> kinds = [.. held];
            bool exact = kinds.Count > 0 && kinds.All(k => k is LiteralType);
            bool can = !exact || kinds.Any(k => k is LiteralType literal && values.Any(v => Normal(v).Equals(Normal(literal.Value))));
            bool always = exact && kinds.All(k => k is LiteralType literal && values.Any(v => Normal(v).Equals(Normal(literal.Value))));
            if (can) matched.Add(member);
            if (!always) others.Add(member);
        }

        return (Fact(discriminant, matched), Fact(discriminant, others));
    }

    private ImmutableDictionary<Reference, ASLType> Fact((Reference Owner, UnionType Union, ASLType Declared, string Field) discriminant, List<ASLType> members)
    {
        ImmutableDictionary<Reference, ASLType> none = ImmutableDictionary<Reference, ASLType>.Empty;
        if (members.Count == 0 || members.Count == discriminant.Union.Members.Count) return none;
        ASLType narrowed = members.Count == 1 ? members[0] : _types.Union(members);
        return _conversions.Classify(discriminant.Declared, narrowed).Exists ? none.Add(discriminant.Owner, narrowed) : none;
    }

    /// <summary>What a value of one type is known to be once it is a <paramref name="target"/>; null when that says
    /// nothing narrower.</summary>
    private ASLType? TestedAs(ASLType current, ASLType target)
    {
        if (ReferenceEquals(current, target)) return null;
        if (current.Kind == TypeKind.Any) return target;
        if (current is NullableType { Element: var element }) return ReferenceEquals(element, target) ? element : null;
        if (current is UnionType union)
        {
            return union.Members.Any(m => ReferenceEquals(m, target)) || _conversions.HasImplicit(target, current) ? target : null;
        }

        // A class or an interface to one that derives from it; not the other way, which would make it wider
        return _conversions.HasImplicit(target, current) && !_conversions.HasImplicit(current, target) ? target : null;
    }

    // ---- expressions ---------------------------------------------------------------------------------------------

    /// <summary><c>a &amp;&amp; b</c> and <c>a || b</c>: b runs only when a was true (false), so it knows what that proves.</summary>
    private BoundExpression BindLogical(BinaryExpression syntax)
    {
        string context = "left operand of a logical operator";
        BoundExpression left = Plain(BindExpression(syntax.Left));
        if (!left.IsError) left = RequireBool(left, context);
        var (whenTrue, whenFalse) = left.IsError ? default : Proves(left);

        ImmutableDictionary<Reference, ASLType> before = _facts;
        int from = _written.Count;
        if (!left.IsError) _facts = With(before, syntax.Operator == TokenKind.AmpersandAmpersand ? whenTrue : whenFalse);
        BoundExpression right = Plain(BindExpression(syntax.Right));
        if (!right.IsError) right = RequireBool(right, "right operand of a logical operator");
        _facts = Restored(before, from);

        if (left.IsError || right.IsError)
        {
            return MakeError(syntax.Span);
        }

        return new BoundBinary { Operator = syntax.Operator, Left = left, Right = right, Type = _types.Bool, Span = syntax.Span };
    }

    /// <summary><c>c ? a : b</c>: each side knows what the condition proves for it.</summary>
    private (BoundExpression WhenTrue, BoundExpression WhenFalse) BindBranches(BoundExpression condition, Expression? whenTrue, Expression? whenFalse)
    {
        var (provedTrue, provedFalse) = Proves(condition);
        ImmutableDictionary<Reference, ASLType> before = _facts;
        int from = _written.Count;
        _facts = With(before, provedTrue);
        BoundExpression a = BindExpression(whenTrue);
        _facts = With(Restored(before, from), provedFalse);
        BoundExpression b = BindExpression(whenFalse);
        _facts = Restored(before, from);
        return (a, b);
    }

    // ---- statements ----------------------------------------------------------------------------------------------

    /// <summary>Whether control cannot go on past a statement to the one after it.</summary>
    private static bool EndsHere(BoundStatement? statement) => statement switch
    {
        BoundReturn or BoundThrow or BoundBreak or BoundContinue or BoundYieldBreak => true,
        BoundBlock block => block.Statements.Any(EndsHere),
        BoundIf branch => branch.ElseBranch is not null && EndsHere(branch.ThenBranch) && EndsHere(branch.ElseBranch),
        _ => AlwaysExits(statement),
    };

    /// <summary>A statement bound with some facts added, giving back what is known at its end (null when control
    /// does not get there).</summary>
    private (BoundStatement? Bound, ImmutableDictionary<Reference, ASLType>? After) BindKnowing(
        Statement? syntax, ImmutableDictionary<Reference, ASLType> facts)
    {
        _facts = facts;
        BoundStatement? bound = BindStatement(syntax);
        return (bound, EndsHere(bound) ? null : _facts);
    }

    private BoundStatement BindIfNarrowing(IfStatement syntax)
    {
        BoundExpression condition = RequireBool(BindExpression(syntax.Condition), "condition of 'if'");
        var (whenTrue, whenFalse) = Proves(condition);
        ImmutableDictionary<Reference, ASLType> before = _facts;

        var (then, afterThen) = BindKnowing(syntax.ThenBranch, With(before, whenTrue));
        // No else: the path that skipped the branch knows what the condition being false proves
        var (otherwise, afterElse) = syntax.ElseBranch is null
            ? (null, With(before, whenFalse))
            : BindKnowing(syntax.ElseBranch, With(before, whenFalse));

        // Where the two meet: what both knew; one that does not get there says nothing
        _facts = (afterThen, afterElse) switch
        {
            (null, null) => ImmutableDictionary<Reference, ASLType>.Empty,
            (null, { } only) => only,
            ({ } only, null) => only,
            ({ } a, { } b) => Joined(a, b),
        };

        return new BoundIf
        {
            Condition = condition,
            ThenBranch = then ?? new BoundNoOp { Span = syntax.Span },
            ElseBranch = otherwise,
            Span = syntax.Span,
        };
    }

    /// <summary>Before a loop: what it writes anywhere inside is not known when its body starts again.</summary>
    private void ForgetWrittenIn(Node loop)
    {
        if (_facts.IsEmpty) return;
        var writes = new WrittenNames();
        switch (loop)
        {
            case Statement statement:
                writes.Visit(statement);
                break;
            case Expression expression:
                writes.Visit(expression);
                break;
        }

        if (writes.Names.Count == 0) return;
        foreach (Reference known in _facts.Keys)
        {
            string root = RootName(known);
            if (writes.Names.Contains(root) || known.Path.Split('.').Any(writes.Members.Contains))
            {
                _facts = _facts.Remove(known);
            }
        }
    }

    /// <summary>A part bound where nothing it proves outlives it, and what it writes is forgotten after it: a
    /// <c>switch</c>, a <c>try</c>, a <c>foreach</c> body.</summary>
    private BoundStatement? BindForgetting(Statement syntax, System.Func<BoundStatement?> bind)
    {
        ForgetWrittenIn(syntax);
        ImmutableDictionary<Reference, ASLType> before = _facts;
        int from = _written.Count;
        BoundStatement? bound = bind();
        _facts = Restored(before, from);
        return bound;
    }

    /// <summary>A function written inside the body: it may run when anything has changed, so it knows only what is
    /// known of constants.</summary>
    private T BindInsideFunction<T>(System.Func<T> bind)
    {
        ImmutableDictionary<Reference, ASLType> before = _facts;
        int from = _written.Count;
        _facts = _facts.Where(f => f.Key is { Root: LocalSymbol { IsConst: true } }).ToImmutableDictionary();
        T bound = bind();

        // What it writes may be written whenever it runs: not known after it either
        _facts = Restored(before, from);
        return bound;
    }

    /// <summary>A reference narrowing can know something of: its root (a local, a parameter, a static field or
    /// <see cref="SelfRoot"/>) and the members read off it.</summary>
    private readonly record struct Reference(object Root, string Path);

    /// <summary>The names a piece of syntax writes: assigned, incremented, passed by <c>ref</c> or <c>out</c> (each
    /// by its root, <c>a.b.c = 1</c> writes <c>a</c>), and the members written (<c>c</c>).</summary>
    private sealed class WrittenNames : SyntaxWalker
    {
        public HashSet<string> Names { get; } = [];

        public HashSet<string> Members { get; } = [];

        public override void Visit(Expression? expression)
        {
            switch (expression)
            {
                case AssignmentExpression assignment:
                    Wrote(assignment.Target);
                    break;
                case UnaryExpression { Operator: TokenKind.PlusPlus or TokenKind.MinusMinus } unary:
                    Wrote(unary.Operand);
                    break;
                case PostfixExpression postfix:
                    Wrote(postfix.Operand);
                    break;
                case InvocationExpression invocation:
                    foreach (ArgumentSyntax argument in invocation.Arguments.Where(a => a.Mode is ParameterMode.Ref or ParameterMode.Out))
                    {
                        Wrote(argument.Value);
                    }

                    break;
            }

            base.Visit(expression);
        }

        private void Wrote(Expression? target)
        {
            bool direct = true;
            while (true)
            {
                switch (target)
                {
                    case ParenthesizedExpression parenthesized:
                        target = parenthesized.Inner;
                        continue;
                    case MemberAccessExpression member:
                        if (direct) Members.Add(member.Name);
                        direct = false;
                        target = member.Target;
                        continue;
                    case ElementAccessExpression element:
                        direct = false;
                        target = element.Target;
                        continue;
                    case NameExpression name:
                        Names.Add(name.Name);
                        return;
                    case SelfExpression:
                        Names.Add("self");
                        return;
                    default:
                        return;
                }
            }
        }
    }
}
