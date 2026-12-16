#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;

namespace ASL.Semantics;

using ASL.Syntax;

/// <summary>Binding a call, and making the thing a call is made on.</summary>
public sealed partial class Binder
{
    /// <summary>
    /// Binds a call.
    /// </summary>
    /// <remarks>
    /// A call is resolved from the <b>syntax</b> of its target, not from a bound method group: a name
    /// denoting several overloads has no single type, so binding it first would have to invent one.
    /// </remarks>
    private BoundExpression BindInvocation(InvocationExpression syntax)
    {
        // `<View>`, `<Pressable>`: the host's own components are calls, not components with hooks
        if (syntax.Native is { Target: { } tag } native && IsNativeComponent(tag))
        {
            return BindInvocation(native);
        }

        if (syntax.Target is SuperExpression)
        {
            return BindSuperConstructorCall(syntax);
        }

        string name = string.Empty;
        Span nameSpan = syntax.Span;
        BoundExpression? receiver = null;
        ASLType? staticOwner = null;
        var candidates = new List<Symbol>();
        BoundExpression? callee = null;
        BoundExpression? array = null;

        if (syntax.Target is MemberAccessExpression access)
        {
            name = access.Name;
            nameSpan = access.NameSpan;

            // The receiver comes first, and the arguments only after it: `handler.Connect(OnHit)`
            // names a METHOD, and binding the arguments eagerly would resolve it as a value and fail.
            // `Lib.Words.Shout(...)`: a module's own function, called through the module
            receiver = ModulePathOf(access.Target) is { } module && LooseHolderWith(module, name) is { } holder
                ? new BoundTypeExpression { Referenced = holder, Type = _types.Aggregate(holder, []), Span = access.Target!.Span }
                : BindExpression(access.Target);
            if (receiver.IsError)
            {
                return MakeError(syntax.Span);
            }

            if (receiver is BoundTypeExpression typeExpression)
            {
                candidates.AddRange(typeExpression.Referenced.Lookup(name));

                // `Object.values(o)`, `Object.entries(o)`: what Object has beyond keys is System.Objects's
                if (candidates.Count == 0 && typeExpression.Referenced.Name == Builtins.ObjectName
                    && typeExpression.Referenced.Container is null or { Name: Builtins.SystemModule }
                    && LibraryMethods("Objects", name) is { Count: > 0 } objects)
                {
                    candidates.AddRange(objects);
                }

                // `String.format("{0}", x)`, `String.join(", ", parts)`: string's static helpers are System.Text.Strings's,
                // as C#'s are string's
                if (typeExpression.Referenced.IsBuiltIn && typeExpression.Referenced.Name == Builtins.StringName
                    && !candidates.Any(c => c.IsStatic)
                    && _compilation.FindType("System.Text.Strings", 0) is { } strings
                    && strings.Lookup(name).Where(m => m is MethodSymbol && m.IsStatic && (m.Modifiers & Modifier.Public) != 0).ToList() is { Count: > 0 } helpers)
                {
                    candidates.Clear();
                    candidates.AddRange(helpers);
                }

                // Kept: a static call has no receiver, but `Counter<int>.Bump()` still says which one.
                staticOwner = receiver.Type;
                receiver = null;
            }
            else
            {
                candidates.AddRange(LookupMembers(receiver.Type, name));

                // `items.map(f)`: what an array is asked for (it has only its length) is System.Arrays's, as
                // TypeScript's arrays have it, called with the array first
                if (candidates.Count == 0 && receiver.Type.Kind == TypeKind.Array && ArrayMethods(name) is { Count: > 0 } methods)
                {
                    candidates.AddRange(methods);
                    array = receiver;
                    staticOwner = _types.Aggregate((TypeSymbol)methods[0].Container!, []);
                    receiver = null;
                }

                // `text.padStart(3, "0")`: what a string has beyond its own methods is System.Texts's, called with the
                // string first
                else if (candidates.Count == 0 && ReferenceEquals(receiver.Type, _types.String) && LibraryMethods("Texts", name) is { Count: > 0 } texts)
                {
                    candidates.AddRange(texts);
                    array = receiver;
                    staticOwner = _types.Aggregate((TypeSymbol)texts[0].Container!, []);
                    receiver = null;
                }

                // `typeof(Mob).getFields()`: reflection is System.Types's, called with the type first
                else if (candidates.Count == 0 && receiver.Type is AggregateType { Definition: { IsBuiltIn: true, Name: Builtins.TypeHandleName } }
                    && LibraryMethods("Types", name) is { Count: > 0 } reflection)
                {
                    candidates.AddRange(reflection);
                    array = receiver;
                    staticOwner = _types.Aggregate((TypeSymbol)reflection[0].Container!, []);
                    receiver = null;
                }

                // `text.toUpper()` with `text` an `any`: found by what it holds when it runs
                if (receiver is not null && ReferenceEquals(receiver.Type, _types.Any))
                {
                    return BindDynamicCall(syntax, receiver, name, nameSpan);
                }
            }

            // A field or property holding a delegate, reached through whatever holds it. A method of
            // the same name wins — `x.F()` calls the method `F`, and the field is reached by naming
            // it in a variable first.
            if (candidates.Count > 0 && !candidates.Any(c => c is MethodSymbol { Kind: SymbolKind.Method }))
            {
                callee = BindExpression(syntax.Target);
            }
        }
        else if (syntax.Target is NameExpression named
            && (FindLocal(named.Name) is not null || FindParameter(named.Name) is not null))
        {
            // A local or parameter in call position is a delegate being invoked, not a method name.
            callee = BindExpression(syntax.Target);
        }
        else if (syntax.Target is NameExpression field && IsDelegateField(field.Name))
        {
            // A field holding a delegate, named bare: a static of this class, or a variable of the
            // script's (`Fn sq = (int x) { … }; sq(3)`). A method of the same name would win.
            callee = BindExpression(syntax.Target);
        }
        else if (syntax.Target is not NameExpression)
        {
            // Anything else — an element of an array of delegates, the result of a call, a
            // parenthesised choice between two — can only be a value, so it is bound and then asked
            // whether it is callable.
            callee = BindExpression(syntax.Target);
        }

        ArgumentList arguments = BindArguments(syntax.Arguments);
        if (array is not null)
        {
            arguments = WithFirst(array, arguments);
        }

        foreach (TypeSyntax argument in TypeArgumentsOf(syntax.Target))
        {
            arguments.ExplicitTypeArguments.Add(ResolveTypeSyntax(argument));
        }

        if (callee is not null)
        {
            return BindDelegateCall(callee, arguments, syntax);
        }

        if (syntax.Target is NameExpression bare)
        {
            name = bare.Name;
            nameSpan = bare.Span;

            // A bare call names a static method on the enclosing type — an instance one needs
            // `self.`, for the same reason a field does. Then what this file imported from a type,
            // so a method of your own always wins and an import cannot quietly take over a name.
            if (_type is not null)
            {
                candidates.AddRange(_type.Lookup(name));
            }

            if (candidates.Count == 0)
            {
                candidates.AddRange(_compilation.ImportedMembers(_file, name));
            }

            // The public functions the System module declares outside any class (setTimeout,
            // queueMicrotask...) are named bare everywhere, as its types are
            if (candidates.Count == 0
                && _compilation.Modules.GetValueOrDefault(Builtins.SystemModule) is { } system
                && LooseHolderWith(system, name) is { } global)
            {
                candidates.AddRange(global.Members.Where(m => m.IsStatic && (m.Modifiers & Modifier.Public) != 0
                    && string.Equals(m.Name, name, StringComparison.Ordinal)));
            }

            if (candidates.Count == 0)
            {
                List<Note> notes = Report(
                    DiagId.UnknownName, nameSpan, $"no method '{name}' in scope");
                if (_type is not null && LookupMembers(SelfType, name).Count > 0)
                {
                    notes.Add(new Note(
                        default, $"'{name}' is an instance method; write 'self.{name}(...)'"));
                }

                return MakeError(syntax.Span);
            }
        }

        if (candidates.Count == 0)
        {
            // The type it was written through, receiver or not: a static call has no receiver, and
            // "'<type>' has no method" tells nobody which type was meant.
            string through = receiver?.Type.ToString() ?? staticOwner?.ToString() ?? "<type>";
            Report(DiagId.UnknownMember, nameSpan, $"'{through}' has no method '{name}'");
            return MakeError(syntax.Span);
        }

        BoundExpression resolved = BindResolvedCall(syntax, candidates, arguments, name, nameSpan, receiver, staticOwner);
        return syntax.Native is not null ? KeepComponentProps(resolved, syntax.Native) : resolved;
    }

    /// <summary>System.Arrays's public functions of a name: the methods an array has.</summary>
    private List<Symbol> ArrayMethods(string name) => LibraryMethods("Arrays", name);

    // The public statics of that name of one of System's classes (Arrays, Texts, Objects)
    private List<Symbol> LibraryMethods(string holder, string name)
    {
        TypeSymbol? holds = _compilation.Modules.GetValueOrDefault(Builtins.SystemModule)?.Types
            .FirstOrDefault(t => string.Equals(t.Name, holder, StringComparison.Ordinal));
        return holds is null
            ? []
            : holds.Lookup(name).Where(m => m is MethodSymbol && m.IsStatic && (m.Modifiers & Modifier.Public) != 0).ToList();
    }

    /// <summary>The arguments with one put before them: the array a method of System.Arrays is called on.</summary>
    private static ArgumentList WithFirst(BoundExpression first, ArgumentList rest)
    {
        var made = new ArgumentList();
        made.Add(first, ParameterMode.Value, first.Span);
        for (int i = 0; i < rest.Count; i++)
        {
            made.Add(rest.Values[i], rest.Modes[i], rest.Spans[i], rest.Names[i], rest.FromGroup[i], rest.Labels[i], rest.MayBeNotGiven[i], rest.Spare[i]);
        }

        foreach (int position in rest.GroupPositions)
        {
            made.GroupPositions.Add(position + 1);
        }

        made.Expanded = rest.Expanded is null ? null : WithFirst(first, rest.Expanded);
        return made;
    }

    private BoundExpression BindResolvedCall(
        InvocationExpression syntax,
        List<Symbol> candidates,
        ArgumentList arguments,
        string name,
        Span nameSpan,
        BoundExpression? receiver,
        ASLType? staticOwner)
    {
        // The type the call was written through, receiver or not. A static call names a closed
        // generic by its arguments, and those decide the parameter types as much as a receiver's.
        ASLType? receiverType = receiver?.Type ?? staticOwner;
        MethodSymbol? method = ResolveOverload(candidates, arguments, name, nameSpan, receiverType);
        if (method is null)
        {
            return MakeError(syntax.Span);
        }

        // Checked on the chosen overload, not on the candidate list: which method a call means is
        // decided by the arguments, and only then is there something to ask about.
        CheckAccessible(method, nameSpan);

        if (method.IsStatic && receiver is not null)
        {
            Report(
                DiagId.StaticThroughInstance,
                nameSpan,
                $"'{method.Name}' is static; call it through the type");
        }
        else if (!method.IsStatic && receiver is null && !_isStatic
            && _type is not null && _type.Lookup(name).Count > 0)
        {
            Report(
                DiagId.InstanceThroughType,
                nameSpan,
                $"'{method.Name}' belongs to an instance; write 'self.{name}(...)'");
        }
        else if (!method.IsStatic && receiver is null && (staticOwner is not null || _isStatic && _type?.Lookup(name).Count > 0))
        {
            // `Hero.heal(5)`, or `heal(5)` in a static method: there is no object for it to run on
            Report(
                DiagId.InstanceThroughType,
                nameSpan,
                staticOwner is not null
                    ? $"'{method.Name}' belongs to an instance of '{staticOwner}'; call it on one"
                    : $"'{method.Name}' belongs to an instance, and a static method has none");
        }

        // A generic method returns what its own parameters say once they are known: `Id<T>(T)` called
        // with an int returns an int, not a `T`.
        Dictionary<TypeParameterSymbol, ASLType> bindings = InferMethodTypes(method, arguments, receiverType);

        return new BoundCall
        {
            Target = receiver,
            StaticOwner = staticOwner,
            Method = method,
            Type = _types.SubstituteMethod(
                Substituted(method.ReturnType, OwnerOfMember(method, receiverType)), bindings),
            MethodTypeArguments =
                [.. method.TypeParameters.Select(p => bindings.GetValueOrDefault(p, _types.Error))],
            Arguments = BuildCallArguments(method, arguments, syntax.Span, receiverType),
            Span = syntax.Span,
        };
    }

    /// <summary>
    /// <c>super(...)</c> in a constructor, which runs the base class's constructor on this object.
    /// </summary>
    /// <remarks>
    /// Without it a derived type cannot initialise what it inherits except by writing every base
    /// field itself, which it can only do for the ones it can see.
    /// </remarks>
    // Whether a bare name is a field and not a method: one of this class's, or one the file declared
    private bool IsDelegateField(string name)
    {
        IReadOnlyList<Symbol> own = _type is not null ? _type.Lookup(name) : [];
        IReadOnlyList<Symbol> found = own.Count > 0 ? own : _compilation.ImportedMembers(_file, name);
        return found.Count > 0 && found.All(m => m is FieldSymbol);
    }

    // Whether a tag's name means only methods of React.Native: bound on trial, nothing kept
    private bool IsNativeComponent(Expression target)
    {
        int reported = _compilation.Diagnostics.Count;
        _trial++;
        BoundExpression bound;
        try
        {
            bound = BindExpression(target);
        }
        finally
        {
            _trial--;
        }

        _compilation.Diagnostics.TruncateTo(reported);
        return bound is BoundMethodReference { Candidates.Count: > 0 } reference
            && reference.Candidates.All(c => c is MethodSymbol { Container: TypeSymbol { Container: ModuleSymbol { Name: "React.Native" } } });
    }

    private BoundExpression BindSuperConstructorCall(InvocationExpression syntax)
    {
        if (_method is not { Kind: SymbolKind.Constructor })
        {
            Report(
                DiagId.NotCallable,
                syntax.Span,
                "'super(...)' runs the base constructor and belongs in a constructor")
                .Add(new Note(default, "to call a base method, write 'super.name(...)'"));
            return MakeError(syntax.Span);
        }

        if (_type?.BaseSymbol is not { } baseType)
        {
            Report(DiagId.NotCallable, syntax.Span, $"'{_type?.Name}' has no base class to call");
            return MakeError(syntax.Span);
        }

        var constructors = baseType.Members
            .Where(m => m is MethodSymbol { Kind: SymbolKind.Constructor })
            .ToList();

        // A base that declares none has nothing to call. Every class implicitly extends the root, so
        // without this `super()` in a class with no `extends` would bind to nothing and emit nothing.
        if (constructors.Count == 0)
        {
            Report(
                DiagId.NotCallable,
                syntax.Span,
                $"'{baseType.Name}' declares no constructor to call");
            return MakeError(syntax.Span);
        }

        ArgumentList arguments = BindArguments(syntax.Arguments);
        MethodSymbol? chosen =
            ResolveOverload(constructors, arguments, baseType.Name, syntax.Span, SelfType);
        if (chosen is null)
        {
            return MakeError(syntax.Span);
        }

        CheckAccessible(chosen, syntax.Span);

        return new BoundCall
        {
            // A Super target is what tells the generator to call directly rather than virtually —
            // required here, since a constructor is never overridden and dispatch would find this one.
            Target = new BoundSuper { Type = _type.BaseType!, Span = syntax.Span },
            Method = chosen,
            Arguments = BuildCallArguments(chosen, arguments, syntax.Span, SelfType),
            Type = _types.Void,
            Span = syntax.Span,
        };
    }

    private BoundExpression BindDelegateCall(
        BoundExpression callee, ArgumentList arguments, InvocationExpression syntax)
    {
        // `f(1)` with `f` an `any`: called as the function it holds when it runs
        if (ReferenceEquals(callee.Type, _types.Any))
        {
            string name = syntax.Target switch
            {
                NameExpression named => named.Name,
                MemberAccessExpression member => member.Name,
                _ => "the value",
            };
            return InvokeDynamic(callee, arguments, name, syntax.Span);
        }

        if (DelegateInvokeOf(callee.Type) is not { } signature)
        {
            Report(
                DiagId.NotADelegate,
                syntax.Span,
                $"'{callee.Type}' is not a delegate and cannot be called");
            return MakeError(syntax.Span);
        }

        var call = new BoundDelegateCall
        {
            Target = callee,
            Invoke = signature,

            // `Maker<int>` declares `function invoke(): T`, and the call yields an int. The invoke is declared
            // on the delegate DEFINITION, so its signature means nothing until the arguments go in.
            Type = Substituted(signature.ReturnType, callee.Type),
            Span = syntax.Span,
        };

        // Matched the same way a method call is, so a delegate over a signature with a `{ }` group is
        // called the way that signature reads — with the rest defaulted. The alternative was a
        // delegate whose parameters are optional at the declaration and mandatory at the call, which
        // is not a signature the caller can see the shape of.
        string whyNot = string.Empty;
        if (!MatchArguments(
            signature, ArgumentsFor(signature, arguments), out _, out _, reason => whyNot = reason))
        {
            Report(DiagId.NoMatchingOverload, syntax.Span, $"'{callee.Type}' {whyNot}");
            return call;
        }

        call.Arguments = BuildCallArguments(signature, arguments, syntax.Span, callee.Type);
        return call;
    }

    private static IReadOnlyList<TypeSyntax> TypeArgumentsOf(Expression? target) => target switch
    {
        MemberAccessExpression access => access.TypeArguments,
        NameExpression name => name.TypeArguments,
        _ => [],
    };

    /// <summary>Binds the arguments of one call, both readings of a trailing brace included.</summary>
    private ArgumentList BindArguments(IReadOnlyList<ArgumentSyntax> syntax)
    {
        var arguments = new ArgumentList();

        foreach (ArgumentSyntax argument in syntax)
        {
            if (argument.IsSpread && argument.Placement == ArgumentPlacement.Positional)
            {
                SpreadItems(arguments, argument);
                continue;
            }

            if (argument.IsSpread)
            {
                SpreadInto(arguments, argument);
                continue;
            }

            // What is passed by `ref` or `out` is the variable, written by the call (BinderNarrowing)
            bool written = argument.Mode is ParameterMode.Ref or ParameterMode.Out;
            BoundExpression value = written ? BindPlace(argument.Value) : BindExpression(argument.Value);
            if (written) Forget(value);
            arguments.Add(
                value,
                argument.Mode,
                argument.Span,
                argument.Name,
                argument.Placement switch
                {
                    ArgumentPlacement.Attribute => ArgumentList.AnyGroup,
                    ArgumentPlacement.Group => 1,
                    _ => 0,
                },
                argument.Label);
        }

        // Markup with a `{...spread}`: a prop given again wins over what came before, as in TypeScript (no braces to expand)
        if (syntax.Any(a => a.IsSpread && a.Placement != ArgumentPlacement.Positional))
        {
            return Overridden(arguments);
        }

        ExpandGroups(syntax, arguments);
        return arguments;
    }

    /// <summary>
    /// <c>f(...items)</c>: a tuple's items each the argument at its place (it is read once for each: a name); anything else
    /// whose items can be walked goes into the <c>...rest</c> parameter, item by item.
    /// </summary>
    private void SpreadItems(ArgumentList arguments, ArgumentSyntax argument)
    {
        BoundExpression value = Plain(BindExpression(argument.Value));
        if (value.IsError)
        {
            arguments.Add(value, ParameterMode.Value, argument.Span);
            return;
        }

        if (value.Type is ArrayType { Items: { } items })
        {
            if (ReferenceOf(value) is null)
            {
                Report(DiagId.CannotConvert, argument.Span, "a tuple spread is read once for each item: name it first (`const pair = ...;` then `f(...pair)`)");
                arguments.Add(MakeError(argument.Span), ParameterMode.Value, argument.Span);
                return;
            }

            for (int i = 0; i < items.Count; i++)
            {
                var index = new LiteralExpression { Literal = Lexing.TokenKind.IntLiteral, Text = i.ToString(System.Globalization.CultureInfo.InvariantCulture), Span = argument.Span };
                arguments.Add(BindExpression(new ElementAccessExpression { Target = argument.Value, Indices = [index], Span = argument.Span }), ParameterMode.Value, argument.Span);
            }

            return;
        }

        BoundExpression part = SpreadPart(value);
        arguments.Add(part.IsError ? part : new BoundSpreadArgument { Operand = part, Type = part.Type, Span = argument.Span }, ParameterMode.Value, argument.Span);
    }

    /// <summary>
    /// <c>&lt;View {...rest} /&gt;</c>: every field of a value of an object type, each a prop as if written there (an optional
    /// one only when it holds something: TypeScript's spread of an optional property). Extra fields go nowhere, as a
    /// spread's are never checked as excess.
    /// </summary>
    private void SpreadInto(ArgumentList arguments, ArgumentSyntax argument)
    {
        BoundExpression value = Plain(BindExpression(argument.Value));
        if (value.IsError)
        {
            return;
        }

        if (ShapeOf(value.Type) is not { } shape)
        {
            Report(DiagId.CannotConvert, argument.Span, value.Type.Kind == TypeKind.Any
                ? "a spread is of an object type: give it one (`const props: ViewProps = ...`)"
                : $"spread types may only be created from object types, and '{value.Type}' is none");
            return;
        }

        if (ReferenceOf(value) is null)
        {
            Report(DiagId.CannotConvert, argument.Span, "a spread reads its value once for each field: name it first (`const props = ...;` then `{...props}`)");
            return;
        }

        foreach (FieldSymbol field in shape.Members.OfType<FieldSymbol>().Where(f => !f.IsStatic))
        {
            var read = new BoundFieldAccess { Target = value, Field = field, Type = field.Type, Span = argument.Span, Category = ValueCategory.Value };
            arguments.Add(read, ParameterMode.Value, argument.Span, field.Name, ArgumentList.AnyGroup, mayBeNotGiven: field.IsOptional, spare: true);
        }
    }

    /// <summary>
    /// A prop given more than once with a spread among them, as one: the later wins, an optional field of a spread only
    /// when it holds something (<c>spread.style ?? style</c>). A prop written before a spread that always has it is
    /// overwritten, and said so (TypeScript's 2783).
    /// </summary>
    private ArgumentList Overridden(ArgumentList arguments)
    {
        var merged = new ArgumentList();
        var at = new Dictionary<string, int>(StringComparer.Ordinal);
        for (int i = 0; i < arguments.Count; i++)
        {
            string name = arguments.Names[i];
            if (name.Length == 0 || arguments.FromGroup[i] != ArgumentList.AnyGroup || !at.TryGetValue(name, out int known)
                || !arguments.Spare[i] && !merged.Spare[known])
            {
                if (name.Length > 0 && arguments.FromGroup[i] == ArgumentList.AnyGroup) at.TryAdd(name, merged.Count);
                merged.Add(arguments.Values[i], arguments.Modes[i], arguments.Spans[i], name, arguments.FromGroup[i], arguments.Labels[i],
                    arguments.MayBeNotGiven[i], arguments.Spare[i]);
                continue;
            }

            BoundExpression later = arguments.Values[i];
            if (arguments.MayBeNotGiven[i])
            {
                ASLType held = later.Type is NullableType { Element: var element } ? element : later.Type;
                bool stillMaybe = merged.MayBeNotGiven[known];
                merged.Values[known] = new BoundBinary
                {
                    Operator = Lexing.TokenKind.QuestionQuestion, Left = later, Right = Convert(merged.Values[known], held, merged.Spans[known]),
                    Type = stillMaybe ? later.Type : held, Span = arguments.Spans[i],
                };
                merged.Spare[known] = merged.Spare[known] && arguments.Spare[i];
                continue;
            }

            if (!merged.Spare[known])
            {
                Report(DiagId.DuplicateMember, merged.Spans[known], $"'{name}' is specified more than once, so this usage will be overwritten")
                    .Add(new Note(arguments.Spans[i], "this spread always has it"));
            }

            merged.Values[known] = later;
            merged.Spans[known] = arguments.Spans[i];
            merged.MayBeNotGiven[known] = false;
            merged.Spare[known] = arguments.Spare[i];
        }

        return merged;
    }

    /// <summary>
    /// Builds the second reading of a call that wrote <c>{ … }</c> where an argument goes.
    /// </summary>
    /// <remarks>
    /// A brace there is two things at once: an object literal, and one of the call's named groups written
    /// the way the declaration writes it — <c>Rect(3, { fill: "#" })</c>. Nothing here decides which;
    /// both readings are built and the method the call reaches picks one. The values are bound
    /// <b>once</b> and shared, so a bad expression inside the braces is reported once.
    /// </remarks>
    private void ExpandGroups(IReadOnlyList<ArgumentSyntax> syntax, ArgumentList arguments)
    {
        var braces = new List<int>();
        for (int i = 0; i < syntax.Count && i < arguments.Count; i++)
        {
            if (string.IsNullOrEmpty(syntax[i].Name)
                && syntax[i].Mode == ParameterMode.Value
                && (syntax[i].Value is ObjectLiteralExpression && arguments.Values[i] is BoundObjectLiteral || IsGivenProps(arguments.Values[i])))
            {
                braces.Add(i);
            }
        }

        if (braces.Count == 0)
        {
            return;
        }

        var expanded = new ArgumentList();

        // The arguments that are not braces keep their order, because they are positional and the
        // order is what they are. Each group's members follow, tagged with which group they came out
        // of — a name means nothing without that, since two groups may both have a `width`.
        var slotOf = new int[braces.Count];
        int slot = 0;
        int nextBrace = 0;

        for (int i = 0; i < arguments.Count; i++)
        {
            if (nextBrace < braces.Count && braces[nextBrace] == i)
            {
                slotOf[nextBrace++] = slot++;
                continue;
            }

            expanded.Add(
                arguments.Values[i],
                arguments.Modes[i],
                arguments.Spans[i],
                arguments.Names[i],
                0,
                arguments.Labels[i]);

            if (string.IsNullOrEmpty(arguments.Names[i]))
            {
                slot++;
            }
        }

        for (int g = 0; g < braces.Count; g++)
        {
            Span at = arguments.Spans[braces[g]];
            if (arguments.Values[braces[g]] is BoundObjectLiteral group)
            {
                foreach ((string key, BoundExpression value) in group.Members)
                {
                    expanded.Add(value, ParameterMode.Value, at, key, (byte)(g + 1));
                }
            }
            else
            {
                // A value of an object type (`f(n, opts)`): each of its fields, read off it, an optional one taking the
                // parameter's default where it holds none
                BoundExpression given = arguments.Values[braces[g]];
                foreach (FieldSymbol field in ((AggregateType)given.Type).Definition.Members.OfType<FieldSymbol>().Where(f => !f.IsStatic))
                {
                    var read = new BoundFieldAccess { Target = given, Field = field, Type = field.Type, Span = at, Category = ValueCategory.Value };
                    expanded.Add(read, ParameterMode.Value, at, field.Name, (byte)(g + 1), mayBeNotGiven: field.IsOptional, spare: true);
                }
            }

            expanded.GroupPositions.Add(slotOf[g]);
        }

        arguments.Expanded = expanded;
    }

    // A value of an object type that is read again as often as it has fields: a local, a parameter, `self`, or a field
    // of one (anything else would run once per field)
    private bool IsGivenProps(BoundExpression value)
        => value.Type is AggregateType { Definition.IsShape: true } && ReferenceOf(value) is not null;

    private BoundExpression BindObjectCreation(ObjectCreationExpression syntax)
    {
        ASLType type = ResolveTypeSyntax(syntax.Type);
        if (type.IsError)
        {
            return MakeError(syntax.Span);
        }

        if (type is not AggregateType aggregate)
        {
            Report(DiagId.CannotConvert, syntax.Span, $"'{type}' cannot be constructed with 'new'");
            return MakeError(syntax.Span);
        }

        TypeSymbol definition = aggregate.Definition;
        if (CheckConstructible(definition, type, syntax) is { } refusal)
        {
            return refusal;
        }

        ArgumentList arguments = BindArguments(syntax.Arguments);
        var creation = new BoundObjectCreation { Type = type, Span = syntax.Span };

        var constructors = definition.Members
            .Where(m => m is MethodSymbol { Kind: SymbolKind.Constructor })
            .ToList();

        if (constructors.Count == 0 || definition.AggregateKind == AggregateKind.Struct && arguments.Count == 0
            && !constructors.OfType<MethodSymbol>().Any(m => m.Parameters.Count == 0))
        {
            // A struct always has an implicit zeroing constructor; a class with none declared has one
            // only when nothing is passed to it.
            if (arguments.Count > 0)
            {
                Report(
                    DiagId.NoMatchingOverload,
                    syntax.Span,
                    $"'{definition.Name}' has no constructor taking arguments");
                return MakeError(syntax.Span);
            }

            return creation;
        }

        creation.Constructor =
            ResolveOverload(constructors, arguments, definition.Name, syntax.Span, type);
        if (creation.Constructor is null)
        {
            return MakeError(syntax.Span);
        }

        CheckAccessible(creation.Constructor, syntax.Span);
        creation.Arguments = BuildCallArguments(creation.Constructor, arguments, syntax.Span, type);
        return creation;
    }

    /// <summary>
    /// Refuses the types <c>new</c> cannot make: an abstract one is a promise with a hole in it, an
    /// interface is all hole, and a static class is a place to put functions rather than a thing
    /// there is one of.
    /// </summary>
    private BoundExpression? CheckConstructible(
        TypeSymbol definition, ASLType type, ObjectCreationExpression syntax)
    {
        Span where = syntax.Type?.Span ?? syntax.Span;

        if ((definition.Modifiers & Modifier.Static) != 0)
        {
            Report(DiagId.NewAbstract, where, $"'{type}' is static and cannot be constructed")
                .Add(new Note(
                    definition.Span,
                    $"call its members through the type: '{definition.Name}.Member(...)'")
                {
                    File = definition.File,
                });
            return MakeError(syntax.Span);
        }

        bool isInterface = definition.AggregateKind == AggregateKind.Interface;
        if ((definition.Modifiers & Modifier.Abstract) == 0 && !isInterface)
        {
            return null;
        }

        Report(
            DiagId.NewAbstract,
            where,
            $"'{type}' is {(isInterface ? "an interface" : "abstract")} and cannot be constructed")
            .Add(new Note(
                definition.Span,
                isInterface ? "construct a class that implements it" : "construct a class that extends it")
            {
                File = definition.File,
            });
        return MakeError(syntax.Span);
    }

    private BoundExpression BindArrayCreation(ArrayCreationExpression syntax)
    {
        ASLType element = ResolveTypeSyntax(syntax.ElementType);
        if (element.IsVoid)
        {
            Report(
                DiagId.VoidNotAllowed,
                syntax.ElementType?.Span ?? syntax.Span,
                "'void' cannot be an array element");
            return MakeError(syntax.Span);
        }

        var elements = syntax.Elements
            .Select(value => Convert(BindExpression(value), element, value.Span))
            .ToList();

        var bound = new BoundArrayCreation
        {
            ElementType = element,
            Elements = elements,
            Type = element.IsError ? _types.Error : _types.Array(element),
            Span = syntax.Span,
        };

        if (syntax.Length is { } lengthSyntax)
        {
            bound.Length = Convert(BindExpression(lengthSyntax), _types.Int, lengthSyntax.Span);

            // A written length and a list of elements have to agree, or one of the two is a lie about
            // what the array holds.
            if (syntax.HasElements
                && AsConstant(bound.Length) is { } constant
                && constant.IntValue != elements.Count)
            {
                Report(
                    DiagId.CannotConvert,
                    syntax.Span,
                    $"the length says {constant.IntValue} and {elements.Count} "
                    + $"element{(elements.Count == 1 ? " was" : "s were")} given");
            }
        }
        else
        {
            // `new int[] { 1, 2, 3 }` — the elements ARE the length.
            bound.Length = new BoundLiteral
            {
                Type = _types.Int,
                IntValue = elements.Count,
                Span = syntax.Span,
            };
        }

        return bound;
    }
}
