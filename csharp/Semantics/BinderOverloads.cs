#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;

namespace ASL.Semantics;

using ASL.Syntax;

/// <summary>What one call wrote, in the form overload resolution needs.</summary>
/// <remarks>
/// <para>
/// Kept as parallel lists rather than a list of records because every stage below asks a different
/// question of a different column — applicability walks the modes, matching walks the names, building
/// walks the values — and none of them wants the others in cache.
/// </para>
/// <para>
/// The two readings of a trailing <c>{ … }</c> are both here at once. A brace written where an
/// argument goes is an object literal <em>and</em> one of the call's named groups; which it is depends on
/// the method the call reaches, so <see cref="Expanded"/> holds the second reading and the method
/// picks. The values are bound once and shared, so a mistake inside the braces is reported once.
/// </para>
/// </remarks>
public sealed class ArgumentList
{
    /// <summary>The group number meaning "whichever parameter carries this name".</summary>
    /// <remarks>
    /// An element attribute — <c>&lt;UI.Button width={2} /&gt;</c> — writes no braces, so its name
    /// reaches a positional parameter or one in any group.
    /// </remarks>
    public const byte AnyGroup = 0xFF;

    /// <summary>Each argument, bound.</summary>
    public List<BoundExpression> Values { get; } = [];

    /// <summary>How each is passed.</summary>
    public List<ParameterMode> Modes { get; } = [];

    /// <summary>Where each was written.</summary>
    public List<Span> Spans { get; } = [];

    /// <summary>The name each was given, or empty for a positional one.</summary>
    public List<string> Names { get; } = [];

    /// <summary>Which <c>{ }</c> each came out of: 0 bare, 1+ that group, <see cref="AnyGroup"/>.</summary>
    public List<byte> FromGroup { get; } = [];

    /// <summary>The label written before the dot on an element attribute, or empty.</summary>
    public List<string> Labels { get; } = [];

    /// <summary>Type arguments written at the call site.</summary>
    /// <remarks>
    /// Written, not inferred. Overload resolution needs them: a parameter typed
    /// <c>Iterable&lt;T&gt;</c> only accepts a <c>List&lt;int&gt;</c> once <c>T</c> is known, and
    /// inference cannot get there from an argument that merely implements the interface.
    /// </remarks>
    public List<ASLType> ExplicitTypeArguments { get; } = [];

    /// <summary>For each <c>{ }</c> written, how many slots came before it.</summary>
    /// <remarks>
    /// A group's place in the list is part of the signature — <c>f({ }, int)</c> and <c>f(int, { })</c>
    /// are different methods — so the call has to say where it put each one.
    /// </remarks>
    public List<int> GroupPositions { get; } = [];

    /// <summary>The same call read as "the last argument is the named group".</summary>
    public ArgumentList? Expanded { get; set; }

    /// <summary>How many arguments there are.</summary>
    public int Count => Values.Count;

    /// <summary>Whether each one may be null for "not given": an optional field of a value passed for a destructured
    /// parameter (<c>f(n, opts)</c>), which takes the parameter's default where it is null.</summary>
    public List<bool> MayBeNotGiven { get; } = [];

    /// <summary>Whether each one is a field of a value passed for a destructured parameter, which the parameter may
    /// not take (a value may have more fields than are destructured; a literal's every key must be taken).</summary>
    public List<bool> Spare { get; } = [];

    /// <summary>Adds one argument.</summary>
    /// <param name="value">Its bound value.</param>
    /// <param name="mode">How it is passed.</param>
    /// <param name="span">Where it was written.</param>
    /// <param name="name">The name it was given, or empty.</param>
    /// <param name="group">Which brace group it came from.</param>
    /// <param name="label">The label before the dot, or empty.</param>
    /// <param name="mayBeNotGiven">Whether it may be null for "not given" (see <see cref="MayBeNotGiven"/>).</param>
    /// <param name="spare">Whether the parameter may not take it (see <see cref="Spare"/>).</param>
    public void Add(
        BoundExpression value,
        ParameterMode mode,
        Span span,
        string name = "",
        byte group = 0,
        string label = "",
        bool mayBeNotGiven = false,
        bool spare = false)
    {
        Spare.Add(spare);
        Values.Add(value);
        Modes.Add(mode);
        Spans.Add(span);
        Names.Add(name);
        FromGroup.Add(group);
        Labels.Add(label);
        MayBeNotGiven.Add(mayBeNotGiven);
    }
}

/// <summary>Choosing which method a call means.</summary>
public sealed partial class Binder
{
    /// <summary>The argument index standing for a parameter nothing filled.</summary>
    private const int NoArgument = -1;

    private readonly Dictionary<(BoundUntypedLambda, ASLType), ASLType?> _lambdaResults = [];

    // The props each call's arguments were given, by the arguments built
    private readonly Dictionary<IReadOnlyList<BoundArgument>, List<GivenProp>> _givenProps = new(ReferenceEqualityComparer.Instance);

    // The keyword a mode is written with
    private static string ModeWord(ParameterMode mode) => mode switch
    {
        ParameterMode.Ref => "ref",
        ParameterMode.Out => "out",
        ParameterMode.In => "in",
        _ => "",
    };

    /// <summary>A method as a message shows it: its parameters by type, a <c>{ }</c> group by name and type as it
    /// is written and passed (<c>card({ label: string, width?: int })</c>).</summary>
    private static string Shown(MethodSymbol method)
    {
        var parts = new List<string>();
        for (int i = 0; i < method.Parameters.Count; i++)
        {
            ParameterSymbol parameter = method.Parameters[i];
            if (!parameter.IsNamed)
            {
                parts.Add(parameter.Type.ToString());
                continue;
            }

            var group = new List<string>();
            for (; i < method.Parameters.Count && method.Parameters[i].IsNamed && method.Parameters[i].Group == parameter.Group; i++)
            {
                ParameterSymbol member = method.Parameters[i];
                group.Add($"{member.Name}{(member.DefaultValue is null ? "" : "?")}: {member.Type}");
            }

            i--;
            parts.Add("{ " + string.Join(", ", group) + " }");
        }

        return $"{method.Name}({string.Join(", ", parts)})";
    }

    /// <summary>The reading of a call that suits one method.</summary>
    /// <remarks>
    /// The group expanded when the method declares one, and the call as written otherwise.
    /// </remarks>
    private static ArgumentList ArgumentsFor(MethodSymbol method, ArgumentList arguments)
    {
        if (arguments.Expanded is null || !method.Parameters.Any(p => p.IsNamed))
        {
            return arguments;
        }

        // Filled after the expansion was built, so it is carried across here rather than at
        // construction.
        arguments.Expanded.ExplicitTypeArguments.Clear();
        arguments.Expanded.ExplicitTypeArguments.AddRange(arguments.ExplicitTypeArguments);
        return arguments.Expanded;
    }

    /// <summary>
    /// For each parameter, which argument fills it — or <see cref="NoArgument"/> for one left out.
    /// </summary>
    /// <remarks>
    /// Applicability and argument building both need exactly this and have to agree, so it is worked
    /// out once here rather than twice in two shapes.
    /// </remarks>
    private static bool MatchArguments(
        MethodSymbol method,
        ArgumentList arguments,
        out int[] slots,
        out List<int> varargs,
        Explain? whyNot = null)
    {
        IReadOnlyList<ParameterSymbol> parameters = method.Parameters;
        slots = new int[parameters.Count];
        System.Array.Fill(slots, NoArgument);
        varargs = [];

        bool hasVarargs = parameters.Count > 0 && parameters[^1].IsVarargs;
        int varargsAt = hasVarargs ? parameters.Count - 1 : NoArgument;
        int[] placed = slots;
        List<int> collected = varargs;

        void Place(int parameter, int argument)
        {
            placed[parameter] = argument;
            if (parameter == varargsAt)
            {
                collected.Add(argument);
            }
        }

        // How many arguments a caller writes without naming them. The group is not among them wherever
        // it sits: `f(int index, { int size }, bool on)` takes TWO positional arguments, with the
        // props written in braces between them.
        int positionalCount = parameters.Count(p => !p.IsNamed);

        if (!CheckGroupPlacement(parameters, arguments, positionalCount, whyNot))
        {
            return false;
        }

        int next = 0;
        for (int i = 0; i < arguments.Count; i++)
        {
            if (!string.IsNullOrEmpty(arguments.Names[i]))
            {
                // A prop no member of its group takes: the group's `...rest` has it
                if (RestFor(parameters, arguments, i) >= 0)
                {
                    continue;
                }

                // A field of a given value no parameter of its group takes: left where it is (a spread's go to any
                // parameter of their name, as an attribute does)
                if (arguments.Spare[i] && !parameters.Any(p => p.Name == arguments.Names[i] && !p.IsPropsRest
                    && (p.Group == arguments.FromGroup[i] || arguments.FromGroup[i] == ArgumentList.AnyGroup)))
                {
                    continue;
                }

                // A field of the group's props that no member of it takes: given, as TypeScript lets it be (`{ style }:
                // ViewProps` takes only `style`, and a `testID` is still a ViewProps')
                if (UntakenField(parameters, arguments, i) is not null)
                {
                    continue;
                }

                // `aria-x`, `data-x` that nothing takes: let through, as TypeScript lets a dashed attribute be
                if (arguments.FromGroup[i] == ArgumentList.AnyGroup && arguments.Names[i].Contains('-')
                    && !parameters.Any(p => p.Name == arguments.Names[i]))
                {
                    continue;
                }

                if (!MatchNamed(parameters, arguments, i, slots, whyNot, out int found))
                {
                    return false;
                }

                Place(found, i);
                continue;
            }

            // Positional. It fills the next parameter no name has taken, SKIPPING the group wherever
            // it is — a positional argument never reaches into one, because an argument written there
            // could only be told from the next by counting. A varargs parameter is never stepped
            // over: it takes everything that reaches it, so it stays the destination however many
            // have already landed there.
            while (next < parameters.Count
                && !parameters[next].IsVarargs
                && (parameters[next].IsNamed || slots[next] != NoArgument))
            {
                next++;
            }

            if (next >= parameters.Count)
            {
                if (whyNot is not null)
                {
                    // Both counts, and "positional" only when some of them are not — a method with no
                    // named group should not explain a distinction it does not make.
                    bool anyNamed = positionalCount != parameters.Count;
                    string why = $"takes {positionalCount}{(anyNamed ? " positional" : "")} "
                        + $"argument{(positionalCount == 1 ? "" : "s")}, called with {arguments.Count}";

                    if (parameters.FirstOrDefault(p => p.IsNamed) is { } named)
                    {
                        why += $" - '{named.Name}' is in the '{{ }}' group, so it is passed as "
                            + $"'{{ {named.Name}: ... }}'";
                    }

                    whyNot(why);
                }

                return false;
            }

            Place(next, i);
            if (!parameters[next].IsVarargs)
            {
                next++;
            }
        }

        for (int p = 0; p < parameters.Count; p++)
        {
            // One with a default (`name = value`, `name?: Type`) may be left out; a named one with neither is a field
            // the props type says is needed (`{ label }: CardProps` with `label: string`), and is needed here too
            if (slots[p] == NoArgument && !parameters[p].IsVarargs && !parameters[p].IsPropsRest && parameters[p].DefaultValue is null)
            {
                whyNot?.Invoke(parameters[p].IsNamed
                    ? $"'{parameters[p].Name}' is needed and not given: '{{ {parameters[p].Name}: ... }}'"
                    : $"'{parameters[p].Name}' has no argument");
                return false;
            }
        }

        return true;
    }

    /// <summary>
    /// Where each pair of braces was written has to be where that group is declared.
    /// </summary>
    /// <remarks>
    /// Without this a group is invisible at the call site, and <c>f(1, { }, true)</c> matches
    /// <c>f(int, { }, bool)</c> and <c>f({ }, int, bool)</c> equally well. Only checked when the
    /// positional counts agree: a call missing an argument shifts every brace along with it, and
    /// "'a' has no argument" is what went wrong — not where the braces ended up.
    /// </remarks>
    private static bool CheckGroupPlacement(
        IReadOnlyList<ParameterSymbol> parameters,
        ArgumentList arguments,
        int positionalCount,
        Explain? whyNot)
    {
        if (arguments.GroupPositions.Count == 0)
        {
            return true;
        }

        int positionalGiven = arguments.Names.Count(string.IsNullOrEmpty);
        if (positionalGiven != positionalCount)
        {
            return true;
        }

        // The declared slot of each group, in order: a positional parameter is one slot, and a whole
        // group is one more however wide it is.
        var declared = new List<int>();
        int slot = 0;
        byte seen = 0;
        foreach (ParameterSymbol parameter in parameters)
        {
            if (parameter.Group == 0)
            {
                slot++;
                continue;
            }

            if (parameter.Group != seen)
            {
                seen = parameter.Group;
                declared.Add(slot++);
            }
        }

        if (arguments.GroupPositions.Count != declared.Count)
        {
            int written = arguments.GroupPositions.Count;
            whyNot?.Invoke(
                $"the call writes {written} '{{ }}' group{(written == 1 ? "" : "s")}, "
                + $"and this takes {declared.Count}");
            return false;
        }

        for (int g = 0; g < declared.Count; g++)
        {
            if (arguments.GroupPositions[g] == declared[g])
            {
                continue;
            }

            int at = arguments.GroupPositions[g];
            whyNot?.Invoke(
                $"a '{{ }}' group is written after {at} argument{(at == 1 ? "" : "s")}, "
                + $"and declared after {declared[g]}");
            return false;
        }

        return true;
    }

    /// <summary>
    /// The <c>...rest</c> of destructured props a named argument goes into: one in its group, whose object type has the
    /// field, when no other member of the group is named so. -1 when none.
    /// </summary>
    // The field of its group's props a named argument is when no member of the group takes it (nor a `...rest`), or null
    private static FieldSymbol? UntakenField(IReadOnlyList<ParameterSymbol> parameters, ArgumentList arguments, int i)
    {
        string name = arguments.Names[i];
        byte braced = arguments.FromGroup[i];
        string label = arguments.Labels[i];
        bool InGroup(ParameterSymbol p) => braced == ArgumentList.AnyGroup ? p.IsNamed && (label.Length == 0 || p.GroupLabel == label) : p.Group == braced;
        if (parameters.Any(p => p.Name == name && (InGroup(p) || braced == ArgumentList.AnyGroup && p.Group == 0)) || RestFor(parameters, arguments, i) >= 0)
        {
            return null;
        }

        foreach (ParameterSymbol p in parameters)
        {
            if (InGroup(p) && p.GroupProps is AggregateType { Definition: var shape }
                && shape.Members.OfType<FieldSymbol>().FirstOrDefault(f => f.Name == name && !f.IsStatic) is { } field)
            {
                return field;
            }
        }

        return null;
    }

    private static int RestFor(IReadOnlyList<ParameterSymbol> parameters, ArgumentList arguments, int i)
    {
        string name = arguments.Names[i];
        byte braced = arguments.FromGroup[i];
        string label = arguments.Labels[i];
        bool InGroup(ParameterSymbol p) => braced == ArgumentList.AnyGroup ? p.IsNamed && (label.Length == 0 || p.GroupLabel == label) : p.Group == braced;
        if (!parameters.Any(p => p.IsPropsRest) || parameters.Any(p => !p.IsPropsRest && p.Name == name && (InGroup(p) || braced == ArgumentList.AnyGroup && p.Group == 0)))
        {
            return -1;
        }

        for (int q = 0; q < parameters.Count; q++)
        {
            if (parameters[q].IsPropsRest && InGroup(parameters[q])
                && parameters[q].Type is AggregateType { Definition: var shape } && shape.Members.Any(m => m is FieldSymbol && m.Name == name))
            {
                return q;
            }
        }

        return -1;
    }

    /// <summary>The value a <c>...rest</c> of destructured props is given: an object of the props it took, converted to its fields.</summary>
    private BoundExpression BuildRest(ParameterSymbol rest, int at, ArgumentList arguments, IReadOnlyList<ParameterSymbol> parameters, Span span, List<GivenProp> given)
    {
        var shape = ((AggregateType)rest.Type).Definition;
        var members = new List<(string Key, BoundExpression Value)>();
        for (int i = 0; i < arguments.Count; i++)
        {
            if (string.IsNullOrEmpty(arguments.Names[i]) || RestFor(parameters, arguments, i) != at)
            {
                continue;
            }

            // A later one of the same name wins, as a later attribute does (`<View {...a} hitSlop={4} />`)
            FieldSymbol field = shape.Members.OfType<FieldSymbol>().First(f => f.Name == arguments.Names[i]);
            members.RemoveAll(m => m.Key == field.Name);
            given.RemoveAll(g => g.RestOf == at && g.Prop == field.Name);
            BoundExpression value = Convert(arguments.Values[i], field.Type, arguments.Spans[i]);
            members.Add((field.Name, value));
            given.Add(new GivenProp(i, field.Name, -1, at, value));
        }

        return Convert(new BoundObjectLiteral { Members = members, Type = _types.Any, Span = span }, rest.Type, span);
    }

    /// <summary>Finds which parameter a named argument fills.</summary>
    /// <remarks>
    /// A name written inside braces belongs to <b>that</b> group; a bare one belongs to the positional
    /// parameters. Keeping them apart is what lets <c>f(int width, {int width})</c> exist at all, and
    /// what lets two groups each declare a <c>width</c> — the braces say which is meant.
    /// </remarks>
    private static bool MatchNamed(
        IReadOnlyList<ParameterSymbol> parameters,
        ArgumentList arguments,
        int i,
        int[] slots,
        Explain? whyNot,
        out int found)
    {
        string name = arguments.Names[i];
        byte braced = arguments.FromGroup[i];
        string label = arguments.Labels[i];

        found = NoArgument;
        int matches = 0;

        for (int p = 0; p < parameters.Count; p++)
        {
            if (parameters[p].IsPropsRest || !string.Equals(parameters[p].Name, name, StringComparison.Ordinal))
            {
                continue;
            }

            if (braced != ArgumentList.AnyGroup)
            {
                if (parameters[p].Group == braced)
                {
                    found = p;
                }

                continue;
            }

            // An element attribute writes no braces, so its name reaches whichever parameter carries
            // it. A label narrows it to one group, which is the only way to tell apart two groups
            // that both declare the name.
            if (!string.IsNullOrEmpty(label))
            {
                if (string.Equals(parameters[p].GroupLabel, label, StringComparison.Ordinal))
                {
                    found = p;
                    matches++;
                }

                continue;
            }

            // No label. A POSITIONAL parameter of that name wins outright — that is what makes
            // `Tag View(int a, {int b})` read as `<View a=.. b=..>`, with `a` required and `b`
            // optional. Only when none is positional do the groups compete, and then two of them
            // declaring the name is genuinely ambiguous.
            if (parameters[p].Group == 0)
            {
                found = p;
                matches = 1;
                break;
            }

            found = p;
            matches++;
        }

        if (matches > 1)
        {
            if (whyNot is not null)
            {
                string why = $"'{name}' is declared in more than one group";
                ParameterSymbol? labelled = parameters.FirstOrDefault(p =>
                    string.Equals(p.Name, name, StringComparison.Ordinal)
                    && !string.IsNullOrEmpty(p.GroupLabel));
                if (labelled is not null)
                {
                    why += $" - write '{labelled.GroupLabel}.{name}' for one of them";
                }

                whyNot(why);
            }

            return false;
        }

        if (found == NoArgument)
        {
            if (whyNot is not null)
            {
                string kind = braced switch
                {
                    ArgumentList.AnyGroup => "parameter",
                    0 => "parameter",
                    _ => "named parameter",
                };

                string why = $"no {kind} '{name}'";
                if (parameters.FirstOrDefault(p => string.Equals(p.Name, name, StringComparison.Ordinal))
                    is { } exists)
                {
                    why += exists.IsNamed
                        ? " - it is in a '{ }' group, so write it inside those braces"
                        : " - it is positional, so write it without braces";
                }

                whyNot(why);
            }

            return false;
        }

        if (slots[found] != NoArgument)
        {
            whyNot?.Invoke($"'{name}' is given twice");
            return false;
        }

        return true;
    }

    /// <summary>What a generic method's own type parameters are, for one call.</summary>
    /// <remarks>
    /// Read off the arguments: <c>Id&lt;T&gt;(T v)</c> called with an int makes <c>T</c> an int. What
    /// the call site wrote comes first — an explicit argument is not a guess, and nothing inferred
    /// should overwrite it.
    /// </remarks>
    private Dictionary<TypeParameterSymbol, ASLType> InferMethodTypes(
        MethodSymbol method, ArgumentList arguments, ASLType? receiver)
    {
        var bindings = new Dictionary<TypeParameterSymbol, ASLType>();
        if (method.TypeParameters.Count == 0)
        {
            return bindings;
        }

        int explicitCount = System.Math.Min(
            method.TypeParameters.Count, arguments.ExplicitTypeArguments.Count);
        for (int i = 0; i < explicitCount; i++)
        {
            bindings[method.TypeParameters[i]] = arguments.ExplicitTypeArguments[i];
        }

        // Each parameter with the argument that fills it: by name too, wherever it was written
        // (`<FlatList cls="x" data={rows} ... />`), by place when the call cannot be matched at all
        arguments = ArgumentsFor(method, arguments);
        var pairs = new List<(ParameterSymbol Parameter, BoundExpression Argument)>();
        if (MatchArguments(method, arguments, out int[] slots, out _, null))
        {
            for (int p = 0; p < method.Parameters.Count; p++)
            {
                if (slots[p] >= 0 && slots[p] < arguments.Values.Count && !method.Parameters[p].IsVarargs)
                {
                    pairs.Add((method.Parameters[p], arguments.Values[slots[p]]));
                }
            }
        }
        else
        {
            int count = System.Math.Min(method.Parameters.Count, arguments.Count);
            for (int i = 0; i < count; i++)
            {
                pairs.Add((method.Parameters[i], arguments.Values[i]));
            }
        }

        foreach ((ParameterSymbol parameter, BoundExpression argument) in pairs)
        {
            Unify(parameter.Type, argument.Type, bindings);
        }

        // `useCallback((e: GestureResponderEvent) => ..., [])`: a function whose parameters are all written, where a bare
        // type parameter is wanted, is the function type it naturally is (TypeScript's `T extends Function`)
        foreach ((ParameterSymbol parameter, BoundExpression argument) in pairs)
        {
            if (parameter.Type is TypeParameterType { Symbol: var own } && method.TypeParameters.Skip(explicitCount).Contains(own)
                && (!bindings.TryGetValue(own, out ASLType? had) || had.Kind == TypeKind.Any)
                && argument is BoundAnonymousMethod { Type.Kind: TypeKind.Any } written && NaturalDelegate(written) is { } natural)
            {
                bindings[own] = natural;
            }
        }

        // `xs.Select(x => x * 10)`: what a function gives back says what the method's own type is,
        // once its parameters are known from everything else
        foreach ((ParameterSymbol parameter, BoundExpression argument) in pairs)
        {
            if (argument is not (BoundUntypedLambda or BoundAnonymousMethod { Type.Kind: TypeKind.Any }))
            {
                continue;
            }

            ASLType declared = _types.SubstituteMethod(Substituted(parameter.Type, OwnerOfMember(method, receiver)), bindings);
            if (DelegateInvokeOf(declared) is not { } invoke)
            {
                continue;
            }

            ASLType wanted = Substituted(invoke.ReturnType, declared);
            if (!HasOwnTypeParameter(wanted))
            {
                continue;
            }

            ASLType? result = null;
            if (argument is BoundAnonymousMethod typed)
            {
                result = typed.Returns.Select(r => r.Value).FirstOrDefault(v => v is not null and not BoundLiteral { IsNull: true })?.Type;
            }
            else if (argument is BoundUntypedLambda lambda && lambda.Syntax.Parameters.Count <= invoke.Parameters.Count)
            {
                var types = invoke.Parameters.Select(p => Substituted(p.Type, declared)).ToList();
                if (!types.Any(HasOwnTypeParameter))
                {
                    result = ArrowResultType(lambda, types);
                }
            }

            if (result is { IsError: false, IsVoid: false })
            {
                Unify(wanted, result, bindings);
            }
        }

        return bindings;
    }

    // Whether a function written in place gives back a value: its returns, for one in braces; null for
    // an arrow (what it gives back is its expression's type, worked out against each delegate)
    private bool? ReturnsValue(BoundExpression argument) => argument switch
    {
        BoundAnonymousMethod typed when typed.Syntax is { } body && !_arrows.Contains(body) => typed.Returns.Any(r => r.Value is not null),
        BoundUntypedLambda { Syntax: { IsArrow: false, Body: { } body } } => new ValueReturns().Find(body),
        _ => null,
    };

    // What an arrow gives back when given to this delegate type (its parameters known), or null
    private ASLType? LambdaResult(BoundUntypedLambda lambda, ASLType delegateType)
    {
        if (_lambdaResults.TryGetValue((lambda, delegateType), out ASLType? known))
        {
            return known;
        }

        ASLType? result = null;
        if (DelegateInvokeOf(delegateType) is { } invoke && lambda.Syntax.Parameters.Count <= invoke.Parameters.Count)
        {
            var types = invoke.Parameters.Select(p => Substituted(p.Type, delegateType)).ToList();
            if (!types.Any(HasOwnTypeParameter))
            {
                result = ArrowResultType(lambda, types);
            }
        }

        _lambdaResults[(lambda, delegateType)] = result;
        return result;
    }

    // Whether a type still names a method's own type parameter: not known yet
    private static bool HasOwnTypeParameter(ASLType type) => type switch
    {
        TypeParameterType { Symbol.Container: not TypeSymbol and not null } => true,
        ArrayType array => HasOwnTypeParameter(array.Element),
        NullableType nullable => HasOwnTypeParameter(nullable.Element),
        AggregateType aggregate => aggregate.TypeArguments.Any(HasOwnTypeParameter),
        _ => false,
    };

    // The type a lambda's body would have with these parameters: bound on trial, nothing kept. A block
    // body is read by its last statement, `return value;`, the statements before it bound first (for
    // the locals the value reads).
    private ASLType? ArrowResultType(BoundUntypedLambda lambda, IReadOnlyList<ASLType> types)
    {
        if (lambda.Syntax.Body is not { Statements: [.., ReturnStatement { Value: { } body }] statements })
        {
            return null;
        }

        int locals = _allLocals.Count;
        int reported = _compilation.Diagnostics.Count;
        _trial++;
        PushScope();
        var made = new List<LocalSymbol>(types.Count);
        for (int i = 0; i < types.Count && i < lambda.Syntax.Parameters.Count; i++)
        {
            LocalSymbol local = DeclareLocal(lambda.Syntax.Parameters[i].Name, types[i], lambda.Syntax.Parameters[i].NameSpan);
            local.IsAssigned = true;
            made.Add(local);
        }

        BoundExpression bound;
        AsyncContext? outerAsync = _async;
        if (lambda.Syntax.IsAsync) _async = AsyncLibrary(_types.Any);
        try
        {
            for (int i = 0; i < statements.Count - 1; i++)
            {
                BindStatement(statements[i]);
            }

            bound = BindExpression(body);
        }
        finally
        {
            _trial--;
            _async = outerAsync;
        }

        PopScope();
        foreach (LocalSymbol local in made)
        {
            _allLocals.Remove(local);
        }

        if (_allLocals.Count > locals)
        {
            _allLocals.RemoveRange(locals, _allLocals.Count - locals);
        }

        _compilation.Diagnostics.TruncateTo(reported);
        return bound.IsError ? null : lambda.Syntax.IsAsync ? PromiseOf(bound.Type) : bound.Type;
    }

    /// <summary>Reads a type parameter's value out of an argument that matched a parameter.</summary>
    private void Unify(
        ASLType parameterType, ASLType argumentType, Dictionary<TypeParameterSymbol, ASLType> into)
    {
        switch (parameterType)
        {
            // A method's own parameter only. One belonging to the enclosing TYPE is already fixed by
            // the receiver, and binding it here would overwrite the answer with the argument's type.
            case TypeParameterType { Symbol: { Container: not TypeSymbol and not null } symbol }:
                if (!into.ContainsKey(symbol))
                {
                    into[symbol] = argumentType;
                }

                return;

            case ArrayType wanted when argumentType is ArrayType given:
                Unify(wanted.Element, given.Element, into);
                return;

            case RecordType wanted when argumentType is RecordType given:
                Unify(wanted.Key, given.Key, into);
                Unify(wanted.Value, given.Value, into);
                return;

            case AggregateType wanted when argumentType is AggregateType given
                && ReferenceEquals(wanted.Definition, given.Definition):
                {
                    int count = System.Math.Min(wanted.TypeArguments.Count, given.TypeArguments.Count);
                    for (int i = 0; i < count; i++)
                    {
                        Unify(wanted.TypeArguments[i], given.TypeArguments[i], into);
                    }

                    return;
                }

            // An array where an Iterable is wanted: the ArrayItems<element> it is
            case AggregateType { Definition.AggregateKind: AggregateKind.Interface } wanted when argumentType is ArrayType { Rank: 1 } given
                && ArrayItemsOf(given.Element) is { } asItems:
                Unify(wanted, asItems, into);
                return;

            // Another type that IS the one wanted, through its base or an interface: a Set<int> where an Iterable<T> is
            // wanted is the Iterable<int> it implements, and T is int
            case AggregateType wanted when argumentType is AggregateType given && wanted.TypeArguments.Count > 0:
                if (Supertype(given, wanted.Definition) is { } found)
                {
                    Unify(wanted, found, into);
                }

                return;

            default:
                return;
        }
    }

    /// <summary>The base or interface of <paramref name="type"/> (up its whole chain) defined as <paramref name="wanted"/>, with
    /// the type's arguments put in; null when it has none.</summary>
    private AggregateType? Supertype(AggregateType type, TypeSymbol wanted)
    {
        var seen = new HashSet<TypeSymbol>();
        var pending = new Stack<AggregateType>();
        pending.Push(type);
        while (pending.Count > 0)
        {
            AggregateType at = pending.Pop();
            if (!seen.Add(at.Definition))
            {
                continue;
            }

            if (ReferenceEquals(at.Definition, wanted))
            {
                return at;
            }

            IEnumerable<ASLType> above = at.Definition.Interfaces;
            if (at.Definition.BaseType is { } baseType)
            {
                above = above.Append(baseType);
            }

            foreach (ASLType up in above)
            {
                if ((at.TypeArguments.Count > 0 ? _types.Substitute(up, at.TypeArguments) : up) is AggregateType next)
                {
                    pending.Push(next);
                }
            }
        }

        return null;
    }

    /// <summary>Whether a method can be called with these arguments at all.</summary>
    private bool IsApplicable(MethodSymbol method, ArgumentList written, ASLType? receiver, Explain? whyNot)
    {
        ArgumentList arguments = ArgumentsFor(method, written);

        // `Stable<Handler>(...)` names a generic of one type parameter; a method of none does not apply
        if (arguments.ExplicitTypeArguments.Count > 0 && method.TypeParameters.Count != arguments.ExplicitTypeArguments.Count)
        {
            whyNot?.Invoke($"it takes {method.TypeParameters.Count} type argument{(method.TypeParameters.Count == 1 ? "" : "s")}, and {arguments.ExplicitTypeArguments.Count} were given");
            return false;
        }

        IReadOnlyList<ParameterSymbol> parameters = method.Parameters;
        Dictionary<TypeParameterSymbol, ASLType> bindings = InferMethodTypes(method, arguments, receiver);

        bool hasVarargs = parameters.Count > 0 && parameters[^1].IsVarargs;
        int fixedCount = hasVarargs ? parameters.Count - 1 : parameters.Count;

        if (!MatchArguments(method, arguments, out int[] slots, out List<int> varargsSlots, whyNot))
        {
            return false;
        }

        // What a `...rest` takes has to fit its field, and so does a field of the props no parameter takes
        for (int i = 0; i < arguments.Count; i++)
        {
            if (!string.IsNullOrEmpty(arguments.Names[i]) && UntakenField(parameters, arguments, i) is { } untaken
                && !arguments.Values[i].IsError && arguments.Values[i] is not (BoundUntypedLambda or BoundAnonymousMethod or BoundMethodReference)
                && !ConvertsImplicitly(arguments.Values[i], untaken.Type))
            {
                whyNot?.Invoke($"no conversion from '{arguments.Values[i].Type}' to '{untaken.Type}' for '{untaken.Name}'");
                return false;
            }

            if (string.IsNullOrEmpty(arguments.Names[i]) || RestFor(parameters, arguments, i) is not (>= 0 and var r)
                || arguments.Values[i].IsError || arguments.Values[i] is BoundUntypedLambda or BoundAnonymousMethod or BoundMethodReference)
            {
                continue;
            }

            FieldSymbol field = ((AggregateType)parameters[r].Type).Definition.Members.OfType<FieldSymbol>().First(f => f.Name == arguments.Names[i]);
            if (!ConvertsImplicitly(arguments.Values[i], field.Type))
            {
                whyNot?.Invoke($"no conversion from '{arguments.Values[i].Type}' to '{field.Type}' for '{field.Name}'");
                return false;
            }
        }

        // The `T...` parameter takes any number of arguments, so it is checked here rather than in
        // the loop below — which has one slot per parameter and would only see the last of them.
        if (hasVarargs && !VarargsApplicable(method, arguments, varargsSlots, bindings, receiver, whyNot))
        {
            return false;
        }

        for (int p = 0; p < parameters.Count; p++)
        {
            if (hasVarargs && p == fixedCount)
            {
                continue;
            }

            int i = slots[p];

            // Left out, which the match already established is allowed: the default answers for it,
            // and a default is checked where it is declared rather than at every call.
            if (i == NoArgument)
            {
                continue;
            }

            BoundExpression argument = arguments.Values[i];
            ASLType parameterType = ParameterTypeAt(method, p, fixedCount, receiver, bindings);
            ParameterMode wanted = p < fixedCount ? parameters[p].Mode : ParameterMode.Value;

            // Items go one by one into a `...rest`, never into one parameter (a tuple's do: they are known)
            if (argument is BoundSpreadArgument)
            {
                whyNot?.Invoke($"argument {i + 1} is spread, and '{parameters[p].Name}' is no '...' parameter (a tuple's items can be spread anywhere)");
                return false;
            }

            // `ref` and `out` are part of the call, not a detail of it: passing by value where an
            // alias is wanted is a different call, so it does not merely fail to convert — it does
            // not apply.
            // `in` may be written at the call or left out, as C# has it
            ParameterMode given = arguments.Modes[i] == ParameterMode.Value && wanted == ParameterMode.In ? ParameterMode.In : arguments.Modes[i];
            if (wanted != given)
            {
                whyNot?.Invoke(wanted == ParameterMode.Value
                    ? $"argument {i + 1} is not passed by reference"
                    : $"argument {i + 1} needs '{ModeWord(wanted)}'");
                return false;
            }

            if (argument.IsError)
            {
                continue;
            }

            // A method GROUP is the same case: `Task.Run(BuildChunk)` names a method, not a value,
            // and it has no type until it meets the delegate it is being passed to.
            if (argument is BoundMethodReference && DelegateInvokeOf(parameterType) is not null)
            {
                continue;
            }

            // A function whose parameters say their types fits only a delegate that takes those:
            // `useCallback((string text) => ...)` is the TextHandler overload, not the HandlerOf one
            if (DelegateInvokeOf(parameterType) is { } takesTyped && !ParametersFit(argument, takesTyped, parameterType))
            {
                whyNot?.Invoke($"argument {i + 1} takes parameters '{parameterType}' does not");
                return false;
            }

            // A function that gives back a value fits a delegate that returns one, and only that; one that
            // returns nothing fits a void delegate: `useEffect(() { ... })` and `useEffect(() { ...;
            // return cleanup; })` choose their overloads by it
            if (argument is BoundUntypedLambda or BoundAnonymousMethod { Type.Kind: TypeKind.Any }
                && DelegateInvokeOf(parameterType) is { } shape && ReturnsValue(argument) is bool gives
                && gives == Substituted(shape.ReturnType, parameterType).IsVoid)
            {
                whyNot?.Invoke(gives ? $"argument {i + 1} gives back a value, and '{parameterType}' returns nothing"
                    : $"argument {i + 1} gives back nothing, and '{parameterType}' returns a value");
                return false;
            }

            // A function where a union of function types is wanted: one of them takes as many parameters as it has (which,
            // settled when it is converted)
            if (FunctionArity(argument) is int arity && FunctionChoices(parameterType) is { } functions)
            {
                if (functions.Any(f => DelegateInvokeOf(f) is { } shape && arity <= shape.Parameters.Count)) continue;
                whyNot?.Invoke($"argument {i + 1} is a function, and none of '{parameterType}' takes {arity} parameter{(arity == 1 ? "" : "s")}");
                return false;
            }

            if (argument is BoundUntypedLambda untyped)
            {
                if (ReferenceEquals(parameterType, _types.Any)) continue;
                MethodSymbol? takes = DelegateInvokeOf(parameterType);
                // (fewer parameters than the delegate passes is fine, as TypeScript's: `onPress={() => go()}`)
                if (takes is not null && untyped.Syntax.Parameters.Count <= takes.Parameters.Count)
                {
                    // What it gives back has to fit what the delegate returns
                    ASLType returns = Substituted(takes.ReturnType, parameterType);
                    if (!returns.IsVoid && !HasOwnTypeParameter(returns) && LambdaResult(untyped, parameterType) is { } result
                        && !_conversions.HasImplicit(result, returns))
                    {
                        whyNot?.Invoke($"argument {i + 1} gives back '{result}', and '{parameterType}' returns '{returns}'");
                        return false;
                    }

                    continue;
                }

                whyNot?.Invoke($"argument {i + 1} is a function, and '{parameterType}'"
                    + (takes is null ? " is not a delegate" : " takes a different number of parameters"));
                return false;
            }

            if (argument is BoundAnonymousMethod closure && argument.Type.Kind == TypeKind.Any)
            {
                // An anonymous method converts from nothing, and would make every overload taking one
                // inapplicable. The parameter is the delegate it is measured against; whether it
                // really fits is settled when the argument is converted.
                MethodSymbol? invoke = DelegateInvokeOf(parameterType);
                if (invoke is not null && closure.Parameters.Count <= invoke.Parameters.Count)
                {
                    ASLType returns = Substituted(invoke.ReturnType, parameterType);

                    // An async one's returns give what its promise holds
                    if (closure.IsAsync && !returns.IsVoid && returns.Kind != TypeKind.Any)
                    {
                        if (returns is not AggregateType promised || !IsPromise(promised.Definition))
                        {
                            whyNot?.Invoke($"argument {i + 1} is an async function, and '{parameterType}' returns no promise");
                            return false;
                        }

                        returns = AwaitedType(returns)!;
                    }

                    if (!returns.IsVoid && !HasOwnTypeParameter(returns)
                        && closure.Returns.Any(r => r.Value is null || !ConvertsImplicitly(r.Value, returns)))
                    {
                        whyNot?.Invoke($"argument {i + 1} gives back a value that '{returns}' cannot take");
                        return false;
                    }

                    continue;
                }

                // Given to an `any` (a callback prop): it goes as its own type, when its parameters say what that is
                if (p < fixedCount && ReferenceEquals(parameters[p].Type, _types.Any) && NaturalDelegate(closure) is not null)
                {
                    continue;
                }

                whyNot?.Invoke($"argument {i + 1} is an anonymous method, and '{parameterType}'"
                    + (invoke is null ? " is not a delegate" : " takes a different number of parameters"));
                return false;
            }

            // An alias must match exactly. A conversion would need somewhere to put the converted
            // value, and writing back through it would write the wrong type. An `in` converts into a copy it reads.
            if (wanted is ParameterMode.Ref or ParameterMode.Out)
            {
                if (!ReferenceEquals(argument.Type, parameterType))
                {
                    whyNot?.Invoke($"argument {i + 1} is '{argument.Type}', and a reference parameter "
                        + $"needs '{parameterType}' exactly");
                    return false;
                }

                continue;
            }

            // An optional field given for a destructured parameter with a default: its `T?` is the parameter's `T`, the
            // default where it holds none
            bool fallsBack = arguments.MayBeNotGiven[i] && parameters[p].DefaultValue is not (null or LiteralExpression { Literal: Lexing.TokenKind.Null })
                && argument.Type is NullableType { Element: var held } && ConvertsImplicitly(new BoundDefaultValue { Type = held, Span = argument.Span }, parameterType);
            if (!fallsBack && !ConvertsImplicitly(argument, parameterType))
            {
                whyNot?.Invoke(
                    $"no conversion from '{argument.Type}' to '{parameterType}' for argument {i + 1}");
                return false;
            }
        }

        return true;
    }

    /// <summary>Whether the arguments that landed on a <c>T...</c> parameter can be passed to it.</summary>
    /// <remarks>
    /// Two shapes are allowed: the elements
    /// written out one by one, and a ready-made array passed straight through. The second is what
    /// lets a method that collects its arguments also be called with a collection somebody has.
    /// </remarks>
    private bool VarargsApplicable(
        MethodSymbol method,
        ArgumentList arguments,
        List<int> varargsSlots,
        Dictionary<TypeParameterSymbol, ASLType> bindings,
        ASLType? receiver,
        Explain? whyNot)
    {
        (ASLType whole, ASLType element) = VarargsTypes(method, receiver, bindings);

        if (varargsSlots.Count == 1 && ConvertsImplicitly(arguments.Values[varargsSlots[0]], whole))
        {
            return true;
        }

        foreach (int i in varargsSlots)
        {
            if (arguments.Modes[i] != ParameterMode.Value)
            {
                whyNot?.Invoke(
                    $"argument {i + 1} is not passed by value, and a '...' parameter takes no aliases");
                return false;
            }

            if (arguments.Values[i] is BoundSpreadArgument spread)
            {
                if (!_conversions.HasImplicit(SpreadItem(spread.Operand), element))
                {
                    whyNot?.Invoke($"the items of '{spread.Operand.Type}' are not '{element}' for argument {i + 1}");
                    return false;
                }

                continue;
            }

            if (!ConvertsImplicitly(arguments.Values[i], element))
            {
                whyNot?.Invoke(
                    $"no conversion from '{arguments.Values[i].Type}' to '{element}' for argument {i + 1}");
                return false;
            }
        }

        return true;
    }

    /// <summary>Picks one method from a set.</summary>
    /// <remarks>
    /// When nothing applies it reports the candidates <b>and</b> why each one failed, which is the
    /// whole difference between a message someone can act on and one they have to guess at.
    /// </remarks>
    private MethodSymbol? ResolveOverload(
        IReadOnlyList<Symbol> candidates,
        ArgumentList arguments,
        string name,
        Span span,
        ASLType? receiver = null)
    {
        var applicable = new List<MethodSymbol>();
        var rejected = new List<(MethodSymbol Method, string Why)>();

        foreach (Symbol candidate in candidates)
        {
            if (candidate is not MethodSymbol { Kind: SymbolKind.Method or SymbolKind.Constructor } method)
            {
                continue;
            }

            string why = string.Empty;
            if (IsApplicable(method, arguments, receiver, reason => why = reason))
            {
                applicable.Add(method);
            }
            else
            {
                rejected.Add((method, why));
            }
        }

        if (applicable.Count == 1)
        {
            return applicable[0];
        }

        if (applicable.Count == 0)
        {
            if (rejected.Count == 0)
            {
                return null;
            }

            string argumentText = string.Join(", ", arguments.Values.Select(v => v.Type.ToString()));
            List<Note> notes = Report(
                DiagId.NoMatchingOverload, span, $"no overload of '{name}' matches ({argumentText})");

            foreach ((MethodSymbol method, string why) in rejected)
            {
                notes.Add(new Note(method.Span, $"candidate '{Shown(method)}' - {why}")
                {
                    File = method.File,
                });
            }

            return null;
        }

        return BestOf(applicable, arguments, name, span, receiver);
    }

    /// <summary>The one applicable method that is better than every other for every argument.</summary>
    private MethodSymbol BestOf(
        List<MethodSymbol> applicable, ArgumentList arguments, string name, Span span, ASLType? receiver)
    {
        var parameterTypes = new Dictionary<MethodSymbol, Dictionary<BoundExpression, ASLType>>();
        foreach (MethodSymbol method in applicable)
        {
            ArgumentList given = ArgumentsFor(method, arguments);
            Dictionary<TypeParameterSymbol, ASLType> bindings = InferMethodTypes(method, given, receiver);
            MatchArguments(method, given, out int[] slots, out List<int> rest);
            var types = new Dictionary<BoundExpression, ASLType>();
            int fixedCount = method.Parameters.Count - (method.Parameters.Count > 0 && method.Parameters[^1].IsVarargs ? 1 : 0);
            for (int p = 0; p < slots.Length; p++)
            {
                if (slots[p] >= 0) types[given.Values[slots[p]]] = ParameterTypeAt(method, p, fixedCount, receiver, bindings);
            }
            foreach (int a in rest) types[given.Values[a]] = ParameterTypeAt(method, fixedCount, fixedCount, receiver, bindings);
            parameterTypes[method] = types;
        }

        // Better for at least one argument and worse for none
        bool Beats(MethodSymbol one, MethodSymbol other)
        {
            bool better = false;
            foreach ((BoundExpression argument, ASLType oneType) in parameterTypes[one])
            {
                if (argument.IsError || !parameterTypes[other].TryGetValue(argument, out ASLType? otherType))
                {
                    continue;
                }

                // A function fits the delegate passing it the fewest parameters it does not take: `map(x => ...)` is
                // the overload of `(item: T)`, not of `(item: T, index: int)`
                if (FunctionArity(argument) is not null && DelegateInvokeOf(oneType) is { } oneTakes
                    && DelegateInvokeOf(otherType) is { } otherTakes && oneTakes.Parameters.Count != otherTakes.Parameters.Count)
                {
                    if (otherTakes.Parameters.Count < oneTakes.Parameters.Count) return false;
                    better = true;
                    continue;
                }

                // A function whose parameters are written as the delegate's beats one its `any` parameters only take:
                // `useCallback((e: any) => ...)` is the HandlerOf overload, not the TextHandler one
                if (FunctionArity(argument) is not null && DelegateInvokeOf(oneType) is { } oneShape
                    && DelegateInvokeOf(otherType) is { } otherShape)
                {
                    bool oneExact = ParametersFit(argument, oneShape, oneType, strict: true);
                    bool otherExact = ParametersFit(argument, otherShape, otherType, strict: true);
                    if (oneExact != otherExact)
                    {
                        if (otherExact) return false;
                        better = true;
                        continue;
                    }
                }

                // An `any` where a number is wanted is a double, the overload taking one wins
                if (argument is not (BoundUntypedLambda or BoundAnonymousMethod) && ReferenceEquals(argument.Type, _types.Any))
                {
                    bool oneFunction = DelegateInvokeOf(oneType) is not null;
                    bool otherFunction = DelegateInvokeOf(otherType) is not null;
                    if (oneFunction != otherFunction)
                    {
                        if (oneFunction) return false;
                        better = true;
                        continue;
                    }

                    TypeKind oneKind = oneType.Kind, otherKind = otherType.Kind;
                    if (oneKind != otherKind && oneType.IsNumeric && otherType.IsNumeric)
                    {
                        if (otherKind == TypeKind.Double) return false;
                        if (oneKind == TypeKind.Double) better = true;
                        continue;
                    }
                }

                // A function is judged by what it gives back: `x => x` fits Func<T, int> better than Func<T, double>
                if (argument is BoundUntypedLambda lambda)
                {
                    if (LambdaResult(lambda, oneType) is { } gives && DelegateInvokeOf(oneType) is { } oneInvoke
                        && DelegateInvokeOf(otherType) is { } otherInvoke)
                    {
                        ASLType oneReturns = Substituted(oneInvoke.ReturnType, oneType);
                        ASLType otherReturns = Substituted(otherInvoke.ReturnType, otherType);

                        // A value given back is better kept than dropped
                        if (!gives.IsVoid && oneReturns.IsVoid != otherReturns.IsVoid)
                        {
                            if (oneReturns.IsVoid)
                            {
                                return false;
                            }

                            better = true;
                            continue;
                        }

                        if (_conversions.IsBetterConversion(gives, otherReturns, oneReturns))
                        {
                            return false;
                        }

                        better |= _conversions.IsBetterConversion(gives, oneReturns, otherReturns);
                    }

                    continue;
                }

                // A spread one's items, against what each rest holds
                ASLType from = argument.Type, oneTo = oneType, otherTo = otherType;
                if (argument is BoundSpreadArgument spread)
                {
                    from = SpreadItem(spread.Operand);
                }

                if (_conversions.IsBetterConversion(from, otherTo, oneTo))
                {
                    return false;
                }

                better |= _conversions.IsBetterConversion(from, oneTo, otherTo);
            }

            // Nothing else between them: the one that is not generic, as C# chooses (`useCallback(() => n, [])` is the
            // overload of a Func, not of `T` made the function's own type)
            // Then the one whose parameters are written more specifically, as C# chooses: `then(Func<T, Promise<R>>)`
            // over `then(Func<T, R>)` for a function giving back a promise
            return better || (one.TypeParameters.Count == 0 && other.TypeParameters.Count > 0)
                || MoreSpecific(one.InstantiatedFrom ?? one, other.InstantiatedFrom ?? other);
        }

        bool Mixed(MethodSymbol one, MethodSymbol other)
        {
            foreach ((BoundExpression argument, ASLType oneType) in parameterTypes[one])
            {
                if (!argument.IsError && parameterTypes[other].TryGetValue(argument, out ASLType? otherType)
                    && (_conversions.IsBetterConversion(argument.Type, oneType, otherType)
                        || _conversions.IsBetterConversion(argument.Type, otherType, oneType)))
                {
                    return true;
                }
            }

            return false;
        }

        // A tie does not settle anything: `Of(int)` after `Of(double)` and `Of(long)` beats both
        MethodSymbol best = applicable[0];
        for (int i = 1; i < applicable.Count; i++)
        {
            if (Beats(applicable[i], best))
            {
                best = applicable[i];
            }
        }

        // Ambiguous only when nothing tells them apart; better for some arguments and worse for
        // others keeps the one found first
        foreach (MethodSymbol other in applicable)
        {
            if (parameterTypes[best].Count == parameterTypes[other].Count
                && parameterTypes[best].All(p => parameterTypes[other].TryGetValue(p.Key, out ASLType? type)
                    && ReferenceEquals(p.Value, type))) continue;
            if (!ReferenceEquals(other, best) && !Beats(best, other) && !Beats(other, best) && !Mixed(best, other))
            {
                Report(DiagId.AmbiguousCall, span, $"'{name}' is ambiguous between two overloads")
                    .AddRange(
                    [
                        new Note(best.Span, $"'{best.Signature}'") { File = best.File },
                        new Note(other.Span, $"'{other.Signature}'") { File = other.File },
                    ]);
                return best;
            }
        }

        return best;
    }

    /// <summary>Builds the arguments a chosen method is actually called with.</summary>
    /// <remarks>
    /// In <b>parameter</b> order, not argument order. A named argument may be written anywhere and
    /// the call that comes out of this is positional, so this is where the two orders are reconciled.
    /// </remarks>
    private List<BoundArgument> BuildCallArguments(
        MethodSymbol method, ArgumentList written, Span span, ASLType? receiver)
    {
        ArgumentList arguments = ArgumentsFor(method, written);
        IReadOnlyList<ParameterSymbol> parameters = method.Parameters;

        // The same bindings applicability used, so the conversion aims at the concrete type rather
        // than at `T`.
        Dictionary<TypeParameterSymbol, ASLType> bindings = InferMethodTypes(method, arguments, receiver);
        bool hasVarargs = parameters.Count > 0 && parameters[^1].IsVarargs;
        int fixedCount = hasVarargs ? parameters.Count - 1 : parameters.Count;

        MatchArguments(method, arguments, out int[] slots, out List<int> varargsSlots);

        var built = new List<BoundArgument>(slots.Length);
        var given = new List<GivenProp>();
        for (int p = 0; p < slots.Length; p++)
        {
            if (hasVarargs && p == fixedCount)
            {
                built.Add(BuildVarargsArgument(method, arguments, varargsSlots, bindings, receiver, span));
                continue;
            }

            ASLType parameterType = ParameterTypeAt(method, p, fixedCount, receiver, bindings);
            int i = slots[p];

            if (parameters[p].IsPropsRest)
            {
                built.Add(new BoundArgument(BuildRest(parameters[p], p, arguments, parameters, span, given), ParameterMode.Value));
                continue;
            }

            if (i == NoArgument)
            {
                // Left out. Its declared default if it has one, and the type's zero if it does not —
                // bound here, in the CALLER's scope, which is why a default has to be a constant.
                BoundExpression value = parameters[p].DefaultValue is { } fallback
                    ? Convert(BindExpression(fallback), parameterType, span)
                    : new BoundDefaultValue { Type = parameterType, Span = span };
                built.Add(new BoundArgument(value, parameters[p].Mode == ParameterMode.In ? ParameterMode.In : ParameterMode.Value));
                continue;
            }

            if (arguments.Values[i] is BoundSpreadArgument misplaced)
            {
                Report(DiagId.CannotConvert, misplaced.Span, $"items are spread into a '...' parameter, and '{parameters[p].Name}' is none (a tuple's can be spread anywhere)");
                built.Add(new BoundArgument(MakeError(misplaced.Span), ParameterMode.Value));
                continue;
            }

            ParameterMode mode = arguments.Modes[i];
            if (mode is ParameterMode.Ref or ParameterMode.Out)
            {
                // Only a variable can be aliased. A `ref` to a computed value would write into a
                // temporary that stops existing before the caller could read it.
                if (!arguments.Values[i].IsError && !arguments.Values[i].IsVariable)
                {
                    Report(
                        DiagId.RefArgNotVariable,
                        arguments.Spans[i],
                        $"'{ModeWord(mode)}' needs a variable")
                        .Add(new Note(default, "a literal, a result or a constant has nowhere to write back to"));
                }

                // Written through the alias: what tells `let` from `const`
                NoteWrite(arguments.Values[i]);
                built.Add(new BoundArgument(arguments.Values[i], mode));
                continue;
            }

            // An optional field of a value given for a destructured parameter: the default where it is null
            if (arguments.MayBeNotGiven[i] && parameters[p].DefaultValue is { } otherwise and not LiteralExpression { Literal: Lexing.TokenKind.Null })
            {
                built.Add(new BoundArgument(new BoundBinary
                {
                    Operator = Lexing.TokenKind.QuestionQuestion,
                    Left = arguments.Values[i],
                    Right = Convert(BindExpression(otherwise), parameterType, span),
                    Type = parameterType,
                    Span = arguments.Spans[i],
                }, parameters[p].Mode == ParameterMode.In ? ParameterMode.In : ParameterMode.Value));
                continue;
            }

            built.Add(new BoundArgument(
                Convert(arguments.Values[i], parameterType, arguments.Spans[i]), parameters[p].Mode == ParameterMode.In ? ParameterMode.In : ParameterMode.Value));
        }

        // What it was given by name, in the order written: a component's props (KeepComponentProps)
        for (int p = 0; p < slots.Length && p < built.Count; p++)
        {
            if (slots[p] != NoArgument && !parameters[p].IsVarargs && !string.IsNullOrEmpty(arguments.Names[slots[p]]))
            {
                string label = arguments.Labels[slots[p]];
                string prop = label.Length > 0 ? label + "." + parameters[p].Name : parameters[p].Name;
                given.Add(new GivenProp(slots[p], prop, p, -1, built[p].Value));
            }
        }

        // A field of the props no parameter takes: checked as its field's type, and not passed (the function does not read it)
        for (int i = 0; i < arguments.Count; i++)
        {
            if (!string.IsNullOrEmpty(arguments.Names[i]) && UntakenField(parameters, arguments, i) is { } untaken)
            {
                Convert(arguments.Values[i], untaken.Type, arguments.Spans[i]);
            }
        }

        given.Sort((a, b) => a.Order.CompareTo(b.Order));
        _givenProps[built] = given;
        return built;
    }

    /// <summary>
    /// The <c>T...</c> argument: one array holding everything the call wrote after the fixed
    /// parameters.
    /// </summary>
    /// <remarks>
    /// Empty when nothing was written — <c>Total()</c> passes a zero-length array, not null, because
    /// the body walks it and a null would be a crash at the first <c>foreach</c>.
    /// </remarks>
    private BoundArgument BuildVarargsArgument(
        MethodSymbol method,
        ArgumentList arguments,
        List<int> varargsSlots,
        Dictionary<TypeParameterSymbol, ASLType> bindings,
        ASLType? receiver,
        Span span)
    {
        (ASLType whole, ASLType element) = VarargsTypes(method, receiver, bindings);

        // `f(a, ...items)`: everything written there, spread or not, one array
        if (varargsSlots.Any(i => arguments.Values[i] is BoundSpreadArgument) && whole is ArrayType wholeArray)
        {
            return new BoundArgument(SpreadArguments([.. varargsSlots.Select(i => arguments.Values[i])], wholeArray, span), ParameterMode.Value);
        }

        // An array already of the right type is the argument, not the first element of a new one.
        if (varargsSlots.Count == 1
            && !arguments.Values[varargsSlots[0]].IsError
            && _conversions.HasImplicit(arguments.Values[varargsSlots[0]].Type, whole))
        {
            return new BoundArgument(
                Convert(arguments.Values[varargsSlots[0]], whole, arguments.Spans[varargsSlots[0]]),
                ParameterMode.Value);
        }

        var array = new BoundArrayCreation
        {
            ElementType = element,
            Length = new BoundLiteral
            {
                IntValue = varargsSlots.Count,
                Type = _types.Int,
                Span = span,
            },
            Elements = [.. varargsSlots.Select(i => Convert(arguments.Values[i], element, arguments.Spans[i]))],
            Type = _types.Array(element),
            Span = span,
        };

        return new BoundArgument(array, ParameterMode.Value);
    }

    private (ASLType Whole, ASLType Element) VarargsTypes(
        MethodSymbol method, ASLType? receiver, Dictionary<TypeParameterSymbol, ASLType> bindings)
    {
        ParameterSymbol parameter = method.Parameters[^1];
        ASLType? owner = OwnerOfMember(method, receiver);
        ASLType whole = _types.SubstituteMethod(Substituted(parameter.Type, owner), bindings);
        ASLType element = parameter.Type is ArrayType array
            ? _types.SubstituteMethod(Substituted(array.Element, owner), bindings)
            : _types.Error;

        return (whole, element);
    }

    private ASLType ParameterTypeAt(
        MethodSymbol method,
        int p,
        int fixedCount,
        ASLType? receiver,
        Dictionary<TypeParameterSymbol, ASLType> bindings)
    {
        ASLType declared = p < fixedCount
            ? method.Parameters[p].Type
            : method.Parameters[^1].Type is ArrayType array ? array.Element : _types.Error;

        return _types.SubstituteMethod(Substituted(declared, OwnerOfMember(method, receiver)), bindings);
    }

    private bool ConvertsImplicitly(BoundExpression argument, ASLType target)
    {
        if (argument.IsError)
        {
            return true;
        }

        if (argument is BoundArrayLiteral listed && target is ArrayType array
            && (!listed.SplicesArrays || array.Element.Kind == TypeKind.Any))
        {
            return array.Items is { } slots
                ? !listed.Spreads.Contains(true) && listed.Elements.Count == slots.Count && listed.Elements.Select((e, i) => ConvertsImplicitly(e, slots[i])).All(f => f)
                : ItemsFit(listed, array.Element);
        }

        if (argument is BoundObjectLiteral literal && ShapeOf(target) is { } shape)
        {
            return FitsShape(literal, shape, target, ConvertsImplicitly);
        }

        // An array (or array literal) where an Iterable is wanted: as its items
        if (target is AggregateType { Definition.AggregateKind: AggregateKind.Interface }
            && (argument.Type is ArrayType { Rank: 1 } ? argument.Type : argument is BoundArrayLiteral listedItems ? NaturalType(listedItems) : null)
                is ArrayType { Rank: 1 } items
            && ArrayItemsOf(items.Element) is { } asItems)
        {
            return _conversions.HasImplicit(asItems, target);
        }

        if (!ReferenceEquals(argument.Type, target) && ShapeOf(argument.Type) is not null && ShapeOf(target) is not null)
        {
            return ShapeFits(argument.Type, target, 0) is null;
        }

        if (!ReferenceEquals(argument.Type, target) && (IsUnionLike(target) || IsUnionLike(argument.Type)))
        {
            return IsUnionLike(target) ? UnionAccepts(argument, target) : MembersOf(argument.Type).All(m => TypeFits(m, target));
        }

        bool isIntegerLiteral = argument is BoundLiteral && argument.Type.IsIntegral;
        long value = isIntegerLiteral ? ((BoundLiteral)argument).IntValue : 0;
        ConversionInfo conversion = _conversions.ClassifyFromLiteral(argument.Type, target, isIntegerLiteral, value);
        // An `any` goes into anything when it is put there, but chooses no function overload: `Set(value)` is the value,
        // not an updater
        return conversion.IsImplicit
            || conversion.Exists && ReferenceEquals(argument.Type, _types.Any);
    }

    // Whether the types a written function gives its parameters are the delegate's (a parameter with no
    // type written takes the delegate's; one written `any` takes whatever it is passed, as TypeScript's, unless strict)
    private bool ParametersFit(BoundExpression argument, MethodSymbol takes, ASLType delegateType, bool strict = false)
    {
        switch (argument)
        {
            case BoundUntypedLambda untyped when untyped.Syntax.Parameters.Count <= takes.Parameters.Count:
                for (int i = 0; i < untyped.Syntax.Parameters.Count; i++)
                {
                    if (untyped.Syntax.Parameters[i].Type is not { } written)
                    {
                        continue;
                    }

                    int reported = _compilation.Diagnostics.Count;
                    ASLType type = ResolveTypeSyntax(written);
                    _compilation.Diagnostics.TruncateTo(reported);
                    ASLType wanted = Substituted(takes.Parameters[i].Type, delegateType);
                    if (!type.IsError && !HasOwnTypeParameter(wanted) && !ReferenceEquals(type, wanted)
                        && (strict || !ReferenceEquals(type, _types.Any)))
                    {
                        return false;
                    }
                }

                return true;

            case BoundAnonymousMethod { Type.Kind: TypeKind.Any } anonymous when anonymous.Parameters.Count <= takes.Parameters.Count:
                for (int i = 0; i < anonymous.Parameters.Count; i++)
                {
                    ASLType wanted = Substituted(takes.Parameters[i].Type, delegateType);
                    if (!HasOwnTypeParameter(wanted) && !ReferenceEquals(anonymous.Parameters[i].Type, wanted)
                        && (strict || !ReferenceEquals(anonymous.Parameters[i].Type, _types.Any)))
                    {
                        return false;
                    }
                }

                return true;

            default:
                return true;
        }
    }

    // How many parameters a function written in place takes, or null for any other value
    private static int? FunctionArity(BoundExpression argument) => argument switch
    {
        BoundUntypedLambda untyped => untyped.Syntax.Parameters.Count,
        BoundAnonymousMethod { Type.Kind: TypeKind.Any } anonymous => anonymous.Parameters.Count,
        _ => null,
    };

    /// <summary>The <c>Invoke</c> of a delegate type, or null when the type is not one.</summary>
    private static MethodSymbol? DelegateInvokeOf(ASLType? type)
        => type is AggregateType { Definition.AggregateKind: AggregateKind.Delegate } aggregate
            ? aggregate.Definition.Members.OfType<MethodSymbol>()
                .FirstOrDefault(m => string.Equals(m.Name, "invoke", StringComparison.Ordinal))
            : null;

    // Whether one method's parameters are written at least as specifically as another's, and one more so: a type
    // parameter is the least specific type, a type made of others as specific as they are
    private static bool MoreSpecific(MethodSymbol one, MethodSymbol other)
    {
        if (one.Parameters.Count != other.Parameters.Count || one.TypeParameters.Count == 0 || other.TypeParameters.Count == 0) return false;
        bool more = false;
        for (int i = 0; i < one.Parameters.Count; i++)
        {
            int compared = Specificity(one.Parameters[i].Type, other.Parameters[i].Type);
            if (compared < 0) return false;
            more |= compared > 0;
        }

        return more;
    }

    // 1 when the first is more specific, -1 when the second is, 0 when neither
    private static int Specificity(ASLType one, ASLType other)
    {
        bool oneOpen = one is TypeParameterType, otherOpen = other is TypeParameterType;
        if (oneOpen || otherOpen) return oneOpen == otherOpen ? 0 : oneOpen ? -1 : 1;
        if (one is AggregateType a && other is AggregateType b && ReferenceEquals(a.Definition, b.Definition)
            && a.TypeArguments.Count == b.TypeArguments.Count)
        {
            int result = 0;
            for (int i = 0; i < a.TypeArguments.Count; i++)
            {
                int compared = Specificity(a.TypeArguments[i], b.TypeArguments[i]);
                if (compared != 0 && result != 0 && compared != result) return 0;
                if (compared != 0) result = compared;
            }

            return result;
        }

        if (one is ArrayType x && other is ArrayType y) return Specificity(x.Element, y.Element);
        return 0;
    }

    private delegate void Explain(string why);

    // A `return value;` in a body, not counting the functions inside it
    private sealed class ValueReturns : SyntaxWalker
    {
        private bool _found;

        public bool Find(BlockStatement body)
        {
            Visit(body);
            return _found;
        }

        public override void Visit(Statement? statement)
        {
            if (statement is ReturnStatement { Value: not null })
            {
                _found = true;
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

    /// <summary>A prop a call was given: where it was written, its name, the parameter it fills or the rest it is a field of, its value.</summary>
    internal readonly record struct GivenProp(int Order, string Prop, int Parameter, int RestOf, BoundExpression Value);
}
