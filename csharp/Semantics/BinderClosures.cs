#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;

namespace ASL.Semantics;

using ASL.Syntax;

/// <summary>Anonymous methods, what they capture, and giving them a delegate to be.</summary>
public sealed partial class Binder
{
    private readonly List<BoundAnonymousMethod> _closures = [];
    private readonly Dictionary<BoundUntypedLambda, BoundAnonymousMethod> _dynamicLambdas = [];
    private readonly List<BoundAnonymousMethod> _closureStack = [];

    /// <summary>
    /// The scope index below which a name belongs to the enclosing method, per closure being bound.
    /// </summary>
    /// <remarks>
    /// Everything declared at or above a closure's floor belongs to it; anything referenced below is
    /// a capture. Keeping it as an index rather than a set of symbols is what makes the test one
    /// comparison however many locals are in scope.
    /// </remarks>
    private readonly List<int> _closureScopeFloor = [];

    private readonly List<BoundConditionalReceiver> _receivers = [];

    // Above zero while an expression is bound on trial (what an arrow function gives back): a function
    // inside it is bound for its type and nothing of it is kept
    private int _trial;
    private readonly HashSet<BlockStatement> _arrows = [];
    private BoundAnonymousMethod? _currentClosure;
    private int _closureCounter;

    /// <summary>Binds a function written where a value was expected.</summary>
    /// <remarks>
    /// It becomes an ordinary class with an ordinary method: nothing below the binder knows a closure
    /// is special, which is what keeps the generator, the verifier and the backend simple.
    /// </remarks>
    private BoundExpression BindAnonymousMethod(AnonymousMethodExpression syntax, IReadOnlyList<ASLType>? types = null, ASLType? returns = null)
    {
        if (_type is null)
        {
            Report(DiagId.SelfInStatic, syntax.Span, "an anonymous method needs an enclosing type");
            return MakeError(syntax.Span);
        }

        // Generic over every type parameter in reach (the type's, then the method's): inside `Make<T>` a
        // captured `List<T>` is a `List<int>` in the int instantiation, and the closure's layout and its
        // Invoke are made for each, as any generic type's are
        // Its name one no other member of the type has: overloads each count their closures from 0, and two
        // `then$0`s would be one type where they are instantiated
        string closureName;
        do closureName = $"{_method?.Name ?? "body"}${_closureCounter++}";
        while (_type.Members.Any(m => m.Name == closureName));
        var closureType = new TypeSymbol(closureName, AggregateKind.Class)
        {
            Container = _type,
            Modifiers = Modifier.Internal | Modifier.Final,
            TypeParameters = [.. _type.TypeParameters, .. (_method?.TypeParameters ?? []).Where(p => !_type.TypeParameters.Contains(p))],
            InheritedTypeParameters = _type.TypeParameters.Count,
            Span = syntax.Span,
            File = _file.File,
        };
        if (_trial == 0)
        {
            _type.Members.Add(closureType);
        }

        var invoke = new MethodSymbol(SymbolKind.Method, "invoke")
        {
            Container = closureType,
            Modifiers = Modifier.Internal,
            Span = syntax.Span,
            File = _file.File,
            ReturnType = _types.Void,
        };
        closureType.Members.Add(invoke);

        var anonymous = new BoundAnonymousMethod
        {
            Span = syntax.Span,
            ClosureType = closureType,
            Invoke = invoke,
            IsAsync = syntax.IsAsync,
        };

        // An async one's locals, its parameters' first: every one a field of its machine
        int firstLocal = _allLocals.Count;

        PushScope();
        _closureScopeFloor.Add(_scopes.Count - 1);
        _closureStack.Add(anonymous);

        var parameters = new List<ParameterSymbol>(syntax.Parameters.Count);
        var parameterLocals = new List<LocalSymbol>(syntax.Parameters.Count);
        for (int i = 0; i < syntax.Parameters.Count; i++)
        {
            ParameterSyntax parameterSyntax = syntax.Parameters[i];
            var parameter = new ParameterSymbol(
                parameterSyntax.Name, types?[i] ?? (parameterSyntax.IsVarargs ? _types.Array(ResolveTypeSyntax(parameterSyntax.Type)) : ResolveTypeSyntax(parameterSyntax.Type)), i)
            {
                Container = invoke,
                Mode = parameterSyntax.Mode,
                DefaultValue = parameterSyntax.DefaultValue,
                IsVarargs = parameterSyntax.IsVarargs,
                Span = parameterSyntax.NameSpan,
                File = _file.File,
            };
            _compilation.CheckAttributes(_type, _file, parameterSyntax.Attributes);

            // An alias cannot outlive the frame it points into, and a closure can. An error rather
            // than a warning: the alternative is a dangling pointer with safe-looking syntax.
            if (parameter.Mode != ParameterMode.Value)
            {
                Report(
                    DiagId.RefModeMismatch,
                    parameterSyntax.Span,
                    $"an anonymous method cannot take '{ModeWord(parameter.Mode)}'")
                    .Add(new Note(default, "the alias would outlive the frame it points into"));
            }

            parameters.Add(parameter);

            LocalSymbol local = DeclareLocal(parameter.Name, parameter.Type, parameterSyntax.NameSpan);
            local.IsAssigned = true;
            parameterLocals.Add(local);
        }

        anonymous.Parameters = parameters;
        anonymous.ParameterLocals = parameterLocals;
        invoke.Parameters = parameters;

        BoundAnonymousMethod? previous = _currentClosure;
        _currentClosure = anonymous;

        // A parameter an inner function shares: copied into its box first, the name meaning the box
        PushScope();
        var boxes = new List<BoundStatement>();
        foreach (LocalSymbol parameterLocal in parameterLocals)
        {
            if (IsShared(parameterLocal.Name, parameterLocal.Type)
                && Share(parameterLocal.Type, new BoundLocal { Local = parameterLocal, Type = parameterLocal.Type, Span = parameterLocal.Span, Category = ValueCategory.Variable }, parameterLocal.Span) is { } shared)
            {
                LocalSymbol held = DeclareLocal(parameterLocal.Name, shared.Box, parameterLocal.Span);
                held.SharedValue = shared.Value;
                held.SharedType = parameterLocal.Type;
                held.IsAssigned = true;
                var declaration = new BoundLocalDeclaration { Span = parameterLocal.Span };
                declaration.Declarations.Add(new BoundDeclarator(held, shared.Creation));
                boxes.Add(declaration);
            }
        }

        // Its awaits bound as an async function's; what its promise holds is the delegate's to say
        AsyncContext? outerAsync = _async;
        if (syntax.IsAsync) _async = AsyncLibrary(_types.Any);
        anonymous.Body = BindInsideFunction(() => BindBlock(syntax.Body));
        _async = outerAsync;
        if (syntax.IsAsync) anonymous.Locals.AddRange(_allLocals.Skip(firstLocal));
        if (syntax.ReturnType is { } written) Returning(anonymous, syntax, ResolveTypeSyntax(written));

        if (ReferenceEquals(returns, _types.Any))
        {
            foreach (BoundReturn returned in anonymous.Returns)
            {
                if (returned.Value is BoundUntypedLambda or BoundAnonymousMethod)
                    returned.Value = Convert(returned.Value, _types.Any, returned.Value.Span);
            }
        }

        // `a => b => a + b`: the inner function is typed while the outer's parameters are in scope
        if (returns is not null && DelegateInvokeOf(returns) is not null)
        {
            foreach (BoundReturn returned in anonymous.Returns)
            {
                if (returned.Value is BoundUntypedLambda inner)
                {
                    returned.Value = BindUntypedLambdaTo(inner, returns, returned.Span);
                }
            }
        }

        if (boxes.Count > 0)
        {
            anonymous.Body.Statements = [.. boxes, .. anonymous.Body.Statements];
        }

        PopScope();
        _currentClosure = previous;

        _closureStack.RemoveAt(_closureStack.Count - 1);
        _closureScopeFloor.RemoveAt(_closureScopeFloor.Count - 1);
        PopScope();

        anonymous.Syntax = syntax.Body;
        if (syntax.IsArrow && syntax.Body is { } arrow && _trial == 0)
        {
            _arrows.Add(arrow);
        }

        if (_trial == 0)
        {
            _closures.Add(anonymous);
        }

        // The generated method's body, registered so it is generated like any other. Nothing below
        // the binder knows a closure is special: it is an ordinary class with an ordinary method.
        if (_trial == 0)
        {
            _compilation.AddClosure(invoke, anonymous);
        }

        // Untyped until it meets a delegate. An anonymous method has no type of its own — two
        // delegates with the same shape are different types, and picking one here would be arbitrary.
        anonymous.Type = _types.Any;
        return anonymous;
    }

    private BoundAnonymousMethod DynamicLambda(BoundUntypedLambda lambda)
    {
        if (_trial == 0 && _dynamicLambdas.TryGetValue(lambda, out BoundAnonymousMethod? known)) return known;
        ASLType[] types = [.. lambda.Syntax.Parameters.Select(p => p.Type is not null ? (p.IsVarargs ? _types.Array(ResolveTypeSyntax(p.Type)) : ResolveTypeSyntax(p.Type))
            : p.IsVarargs ? _types.Array(_types.Any) : p.DefaultValue is { } value ? BindExpression(value).Type : _types.Any)];
        BoundAnonymousMethod made = (BoundAnonymousMethod)BindAnonymousMethod(lambda.Syntax, types, _types.Any);
        DynamicAnonymous(made);
        if (_trial == 0) _dynamicLambdas[lambda] = made;
        return made;
    }

    private BoundAnonymousMethod DynamicAnonymous(BoundAnonymousMethod anonymous)
    {
        if (anonymous.Type.Kind != TypeKind.Any) return anonymous;
        foreach (BoundReturn returned in anonymous.Returns)
        {
            returned.Value = returned.Value is { } value ? Convert(value, _types.Any, value.Span)
                : new BoundLiteral { Type = _types.Any, IsNull = true };
        }
        anonymous.Body!.Statements = [.. anonymous.Body.Statements,
            new BoundReturn { Value = new BoundLiteral { Type = _types.Any, IsNull = true } }];

        // An async one gives back the promise of what it returns
        ASLType returns = anonymous.IsAsync ? PromiseOf(_types.Any) : _types.Any;
        if (anonymous.IsAsync) BuildClosureAsync(anonymous, _types.Any);
        anonymous.Invoke.ReturnType = returns;
        var type = new TypeSymbol("$Function", AggregateKind.Delegate) { Container = anonymous.ClosureType };
        var invoke = new MethodSymbol(SymbolKind.Method, "invoke") { Container = type, ReturnType = returns };
        invoke.Parameters = [.. anonymous.Parameters.Select(p => new ParameterSymbol(p.Name, p.Type, p.Ordinal)
        {
            Container = invoke, DefaultValue = p.DefaultValue, IsVarargs = p.IsVarargs,
        })];
        type.Members.Add(invoke);
        anonymous.Type = _types.Aggregate(type, []);
        return anonymous;
    }

    /// <summary>An arrow function with untyped parameters meets its delegate: bound now, its
    /// parameters the delegate's.</summary>
    private BoundExpression BindUntypedLambdaTo(BoundUntypedLambda lambda, ASLType delegateType, Span span)
    {
        if (DelegateInvokeOf(delegateType) is not { } signature)
        {
            Report(
                DiagId.NotADelegate,
                span,
                $"a function needs a delegate type, and '{delegateType}' is not one");
            return MakeError(span);
        }

        // Fewer is fine, as TypeScript's: a function need not take what it does not read (`onPress={() => go()}`)
        if (lambda.Syntax.Parameters.Count > signature.Parameters.Count)
        {
            Report(
                DiagId.HandlerMismatch,
                span,
                $"'{delegateType}' takes {signature.Parameters.Count} "
                + $"parameter{(signature.Parameters.Count == 1 ? "" : "s")}, "
                + $"and this takes {lambda.Syntax.Parameters.Count}");
            return MakeError(span);
        }

        var types = new ASLType[lambda.Syntax.Parameters.Count];
        for (int i = 0; i < types.Length; i++)
        {
            types[i] = lambda.Syntax.Parameters[i].Type is { } written
                ? ResolveTypeSyntax(written)
                : Substituted(signature.Parameters[i].Type, delegateType);
        }

        BoundExpression bound = BindAnonymousMethod(lambda.Syntax, types, Substituted(signature.ReturnType, delegateType));
        return bound is BoundAnonymousMethod anonymous ? BindAnonymousMethodTo(anonymous, delegateType, span) : bound;
    }

    /// <summary>Gives an anonymous method the delegate type it is being assigned to.</summary>
    private BoundExpression BindAnonymousMethodTo(
        BoundAnonymousMethod anonymous, ASLType delegateType, Span span)
    {
        if (DelegateInvokeOf(delegateType) is not { } signature)
        {
            Report(
                DiagId.NotADelegate,
                span,
                $"an anonymous method needs a delegate type, and '{delegateType}' is not one");
            return MakeError(span);
        }

        // Its own parameters (one an earlier delegate added, as below, is not: an overload tried first may pass more)
        if (anonymous.Parameters.Any(p => p.Name.StartsWith('$')))
        {
            List<ParameterSymbol> own = [.. anonymous.Parameters.Where(p => !p.Name.StartsWith('$'))];
            anonymous.Parameters = own;
            anonymous.Invoke.Parameters = own;
        }

        if (anonymous.Parameters.Count > signature.Parameters.Count)
        {
            Report(
                DiagId.HandlerMismatch,
                span,
                $"'{delegateType}' takes {signature.Parameters.Count} "
                + $"parameter{(signature.Parameters.Count == 1 ? "" : "s")}, "
                + $"and this takes {anonymous.Parameters.Count}")
                .Add(new Note(signature.Span, "declared here") { File = signature.File });
            return MakeError(span);
        }

        for (int i = 0; i < anonymous.Parameters.Count; i++)
        {
            ASLType wanted = Substituted(signature.Parameters[i].Type, delegateType);
            // A parameter written `any` takes what the delegate passes, as TypeScript's (`onPress={(e: any) => ...}`): its
            // body was bound reading an `any`, and the function is the delegate's
            if (ReferenceEquals(anonymous.Parameters[i].Type, _types.Any) && !ReferenceEquals(wanted, _types.Any))
            {
                if (_trial == 0) anonymous.Parameters[i].Type = wanted;
                continue;
            }

            if (!ReferenceEquals(wanted, anonymous.Parameters[i].Type))
            {
                Report(
                    DiagId.HandlerMismatch,
                    anonymous.Parameters[i].Span,
                    $"parameter {i + 1} is '{anonymous.Parameters[i].Type}', "
                    + $"and '{delegateType}' declares '{wanted}'");
                return MakeError(span);
            }
        }

        // The parameters it does not take, still passed: its Invoke is the delegate's, the ones past its own never read
        if (anonymous.Parameters.Count < signature.Parameters.Count)
        {
            var padded = new List<ParameterSymbol>(anonymous.Parameters);
            for (int i = anonymous.Parameters.Count; i < signature.Parameters.Count; i++)
            {
                padded.Add(new ParameterSymbol($"${i}", Substituted(signature.Parameters[i].Type, delegateType), i)
                {
                    Container = anonymous.Invoke, Span = anonymous.Span, File = _file.File,
                });
            }

            anonymous.Parameters = padded;
            anonymous.Invoke.Parameters = padded;
        }

        // The delegate's own arguments put in, once, for everything below: a `Maker<int>` returns an
        // int and not a `T`, and the body's returns are checked against what the caller will see.
        ASLType returnType = Substituted(signature.ReturnType, delegateType);

        // The delegate supplies the return type, which is why an anonymous method needs no annotation.
        anonymous.Invoke.ReturnType = returnType;
        anonymous.Type = delegateType;

        // An async one gives back its promise, and its returns what the promise holds: given to a delegate that
        // returns nothing (`onPress={async () => { await save(); }}`), its promise is let go, as TypeScript's
        if (anonymous.IsAsync)
        {
            if (returnType.IsVoid || returnType.Kind == TypeKind.Any) { }
            else if (AwaitedType(returnType) is { } held && returnType is AggregateType promised && IsPromise(promised.Definition))
            {
                returnType = held;
            }
            else
            {
                Report(DiagId.AsyncNotPromise, span, $"an async function returns a 'Promise', and '{delegateType}' returns '{returnType}'");
                return MakeError(span);
            }
        }

        // `x => Log(x)` given to an Action: the value is not returned, the call is the point
        if (returnType.IsVoid && anonymous.Syntax is { } arrowBody && _arrows.Contains(arrowBody)
            && anonymous.Body is { Statements: [BoundReturn { Value: { } value } only] } voidBody)
        {
            voidBody.Statements = [new BoundExpressionStatement { Expression = value, Span = only.Span }];
            anonymous.Returns.Clear();
        }

        foreach (BoundReturn returned in anonymous.Returns)
        {
            if (returnType.IsVoid)
            {
                if (returned.Value is not null)
                {
                    Report(
                        DiagId.ReturnValueInVoid,
                        returned.Span,
                        $"'{delegateType}' returns 'void', so 'return' takes no value");
                }

                continue;
            }

            if (returned.Value is null)
            {
                Report(
                    DiagId.MissingReturnValue,
                    returned.Span,
                    $"'{delegateType}' returns '{returnType}', so 'return' needs a value");
                continue;
            }

            returned.Value = Convert(returned.Value, returnType, returned.Span);
        }

        if (!returnType.IsVoid && anonymous.Body is { } body && !AlwaysExits(body))
        {
            Report(
                DiagId.NotAllPathsReturn,
                span,
                $"'{delegateType}' returns '{returnType}', and not every path of this anonymous "
                + "method returns a value");
        }

        if (anonymous.IsAsync)
        {
            BuildClosureAsync(anonymous, returnType);
        }

        return anonymous;
    }

    /// <summary><c>(x: int): string =&gt; ...</c>: its returns each made the type written (what the promise holds, for an
    /// async one), and that its own type's return.</summary>
    private void Returning(BoundAnonymousMethod anonymous, AnonymousMethodExpression syntax, ASLType written)
    {
        if (written.IsError) return;
        ASLType gives = written;
        if (syntax.IsAsync)
        {
            if (written is not AggregateType promised || !IsPromise(promised.Definition))
            {
                Report(DiagId.AsyncNotPromise, syntax.ReturnType!.Span, $"an async function returns a 'Promise', and this returns '{written}'")
                    .Add(new Note(default, "write ': Promise<int>' (what it gives back), or ': Promise<void>' when it gives nothing"));
                return;
            }

            gives = AwaitedType(written)!;
        }

        anonymous.WrittenReturn = written;

        // `(x): void => log(x)`: the call is the point
        if (gives.IsVoid && syntax.IsArrow && anonymous.Body is { Statements: [BoundReturn { Value: { } value } only] } arrowBody)
        {
            arrowBody.Statements = [new BoundExpressionStatement { Expression = value, Span = only.Span }];
            anonymous.Returns.Clear();
        }

        foreach (BoundReturn returned in anonymous.Returns)
        {
            if (gives.IsVoid && returned.Value is not null)
            {
                Report(DiagId.ReturnValueInVoid, returned.Span, "this function returns 'void', so 'return' takes no value");
            }
            else if (!gives.IsVoid && returned.Value is null)
            {
                Report(DiagId.MissingReturnValue, returned.Span, $"this function returns '{gives}', so 'return' needs a value");
            }
            else if (returned.Value is { } given)
            {
                returned.Value = Convert(given, gives, given.Span);
            }
        }

        if (!gives.IsVoid && anonymous.Body is { } body && !AlwaysExits(body))
        {
            Report(DiagId.NotAllPathsReturn, syntax.Span, $"this function returns '{gives}', and not every path returns a value");
        }
    }

    /// <summary>An async function written in place, once a delegate has said what its promise holds: its returns
    /// settle the promise, its awaits are statements of their own, and its invoke makes the machine.</summary>
    /// <param name="anonymous">The function.</param>
    /// <param name="result">What its promise holds (void for nothing).</param>
    private void BuildClosureAsync(BoundAnonymousMethod anonymous, ASLType result)
    {
        if (anonymous.Body is not { } body || AsyncLibrary(result) is not { } library)
        {
            return;
        }

        foreach (BoundReturn returned in anonymous.Returns)
        {
            returned.Value = AsyncResult(returned.Value, returned.Span);
        }

        if (!AlwaysExits(body))
        {
            body.Statements = [.. body.Statements, new BoundReturn { Value = AsyncResult(null, anonymous.Span), Span = anonymous.Span }];
        }

        // What spilling keeps across an await is a local of the machine too
        int before = _allLocals.Count;
        SpillAwaits(body);
        anonymous.Locals.AddRange(_allLocals.Skip(before));

        if (_trial > 0 || _type is null || anonymous.ClosureType is not { } closureType)
        {
            return;
        }

        var machine = new TypeSymbol($"{closureType.Name}$async", AggregateKind.Class)
        {
            Container = _type,
            Modifiers = Modifier.Internal | Modifier.Final,
            Span = anonymous.Span,
            File = _file.File,
            Interfaces = [library.Body],
            TypeParameters = closureType.TypeParameters,
            InheritedTypeParameters = closureType.InheritedTypeParameters,
        };
        if (anonymous.Machine is { } built) _type.Members.Remove(built);
        anonymous.Machine = machine;
        _type.Members.Add(machine);

        FieldSymbol Field(string name, ASLType type)
        {
            var field = new FieldSymbol(name, type) { Container = machine, Modifiers = Modifier.Internal, Span = anonymous.Span, File = _file.File };
            machine.Members.Add(field);
            return field;
        }

        var step = new MethodSymbol(SymbolKind.Method, "step")
        {
            Container = machine,
            Modifiers = Modifier.Public,
            Span = anonymous.Span,
            File = _file.File,
            ReturnType = _types.Void,
        };
        step.Parameters = [new ParameterSymbol("run", _types.Aggregate(library.Run, []), 0) { Container = step, Span = anonymous.Span, File = _file.File }];
        machine.Members.Add(step);

        var info = new AsyncInfo
        {
            Machine = machine,
            StateField = Field("state", _types.Int),
            SelfField = anonymous.SelfField is { } self ? Field("capture$self", self.Type) : null,
            IsClosure = true,
            Step = step,
            Result = library.Result,
            BodyType = library.Body,
            Start = library.Start,
            Suspend = library.Suspend,
            Resumed = library.Resumed,
            Finish = library.Finish,
        };

        if (anonymous.SelfField is { } selfField) info.Copies.Add((selfField, info.SelfField!));
        foreach (BoundCapture capture in anonymous.Captures)
        {
            FieldSymbol held = Field($"capture${capture.Field.Name}", capture.Field.Type);
            info.Slots.Add(new BoundCapture(capture.Captured, held));
            info.Copies.Add((capture.Field, held));
        }

        // A parameter arrives as the invoke's and is named as a local: both the one field
        for (int i = 0; i < anonymous.Parameters.Count; i++)
        {
            ParameterSymbol parameter = anonymous.Parameters[i];
            FieldSymbol field = Field($"arg${i}", parameter.Type);
            info.Slots.Add(new BoundCapture(parameter, field));
            if (i < anonymous.ParameterLocals.Count) info.Slots.Add(new BoundCapture(anonymous.ParameterLocals[i], field));
        }

        foreach (LocalSymbol local in anonymous.Locals.Distinct())
        {
            if (anonymous.ParameterLocals.Contains(local)) continue;
            info.Slots.Add(new BoundCapture(local, Field($"local${local.Name}${info.Slots.Count}", local.Type)));
        }

        _compilation.AddAsync(anonymous.Invoke, info);
    }

    /// <summary>Gives a named method the delegate type it is being assigned to.</summary>
    /// <remarks>
    /// Matched <b>exactly</b>, not convertibly. A delegate is called through a signature, so a
    /// parameter the caller may pass anything convertible to is one the callee would receive
    /// unconverted.
    /// </remarks>
    private BoundExpression BindMethodReferenceTo(
        BoundMethodReference reference, ASLType delegateType, Span span)
    {
        if (ReferenceEquals(delegateType, _types.Any))
        {
            MethodSymbol[] methods = [.. reference.Candidates.OfType<MethodSymbol>()];
            return new BoundDelegateCreation
            {
                Method = methods[0], Candidates = methods, Receiver = reference.Receiver,
                Type = _types.Any, Span = span,
            };
        }

        if (DelegateInvokeOf(delegateType) is not { } invoke)
        {
            Report(DiagId.NotCallable, span, $"'{reference.Name}' is a method; call it with '()'")
                .Add(new Note(
                    default,
                    "a method can be used as a value only where a delegate is expected, and "
                    + $"'{delegateType}' is not one"));
            return MakeError(span);
        }

        MethodSymbol? found = null;
        foreach (Symbol candidate in reference.Candidates)
        {
            // Its types as the receiver has them: a `List<int>`'s `add` takes an int
            ASLType? owner = candidate is MethodSymbol ? OwnerOfMember(candidate, reference.Receiver?.Type) : null;
            if (candidate is not MethodSymbol method
                || !ReferenceEquals(Substituted(method.ReturnType, owner), Substituted(invoke.ReturnType, delegateType))
                || method.Parameters.Count != invoke.Parameters.Count)
            {
                continue;
            }

            bool matches = true;
            for (int i = 0; i < invoke.Parameters.Count; i++)
            {
                matches &= ReferenceEquals(
                        Substituted(method.Parameters[i].Type, owner),
                        Substituted(invoke.Parameters[i].Type, delegateType))
                    && method.Parameters[i].Mode == invoke.Parameters[i].Mode;
            }

            if (matches)
            {
                found = method;
                break;
            }
        }

        if (found is null)
        {
            string wanted = string.Join(
                ", ", invoke.Parameters.Select(p => Substituted(p.Type, delegateType).ToString()));
            List<Note> notes = Report(
                DiagId.HandlerMismatch,
                span,
                $"no overload of '{reference.Name}' matches '{delegateType}', which is "
                + $"{Substituted(invoke.ReturnType, delegateType)}({wanted})");

            foreach (MethodSymbol method in reference.Candidates.OfType<MethodSymbol>())
            {
                string got = string.Join(", ", method.Parameters.Select(p => p.Type.ToString()));
                notes.Add(new Note(method.Span, $"candidate is {method.ReturnType}({got})")
                {
                    File = method.File,
                });
            }

            return MakeError(span);
        }

        if (!found.IsStatic && reference.Receiver is null)
        {
            Report(DiagId.UnknownName, span, $"no name '{reference.Name}' in scope")
                .Add(new Note(
                    default, $"'{reference.Name}' is an instance method; write 'self.{reference.Name}'"));
            return MakeError(span);
        }

        CheckAccessible(found, span);
        return new BoundDelegateCreation
        {
            Method = found,

            // A static method has no receiver to carry, and the delegate must not hold one: it would
            // keep an object alive for a call that never looks at it.
            Receiver = found.IsStatic ? null : reference.Receiver,
            Type = delegateType,
            Span = span,
        };
    }

    /// <summary>Records a capture and gives it a field on the closure, once per captured symbol.</summary>
    private void CaptureInto(BoundAnonymousMethod closure, Symbol source, ASLType type, Span span)
    {
        foreach (BoundCapture existing in closure.Captures)
        {
            if (ReferenceEquals(existing.Captured, source))
            {
                return;
            }
        }

        var field = new FieldSymbol($"capture${source.Name}", type)
        {
            Container = closure.ClosureType,
            Modifiers = Modifier.Internal,
            Span = span,
            File = _file.File,
        };

        closure.ClosureType?.Members.Add(field);
        closure.Captures = [.. closure.Captures, new BoundCapture(source, field)];
    }

    /// <summary>
    /// Captures a local into every closure between the reference and the declaration.
    /// </summary>
    /// <remarks>
    /// Every level, not only the innermost: each one is what copies the value into the next, so a
    /// capture the middle closure does not hold is one the inner cannot be given. Outermost first, so
    /// the middle of a nest holds what the inside will ask it for.
    /// </remarks>
    private void CaptureLocal(LocalSymbol local, Span span)
    {
        if (_currentClosure is null || _closureScopeFloor.Count == 0)
        {
            return;
        }

        int declaredAt = _scopes.Count;
        for (int i = _scopes.Count - 1; i >= 0 && declaredAt == _scopes.Count; i--)
        {
            if (_scopes[i].Contains(local))
            {
                declaredAt = i;
            }
        }

        for (int level = 0; level < _closureStack.Count; level++)
        {
            if (declaredAt < _closureScopeFloor[level] && local.IsRef)
            {
                Report(DiagId.RefModeMismatch, span, $"'{local.Name}' is a ref local, and an anonymous function cannot hold it")
                    .Add(new Note(default, "the function may outlive the variable it names; copy the value into a local first"));
                return;
            }

            if (declaredAt < _closureScopeFloor[level])
            {
                CaptureInto(_closureStack[level], local, local.Type, span);
            }
        }
    }

    /// <summary>
    /// Captures a parameter of the enclosing method into every closure being bound.
    /// </summary>
    /// <remarks>
    /// A closure's own parameters are declared as locals, so they never reach here.
    /// </remarks>
    private void CaptureParameter(ParameterSymbol parameter, Span span)
    {
        // An alias names the caller's variable, and a function may outlive the call (C#'s CS1628)
        if (parameter.Mode != ParameterMode.Value && _closureStack.Count > 0)
        {
            Report(DiagId.RefModeMismatch, span,
                    $"'{parameter.Name}' is passed by '{ModeWord(parameter.Mode)}', and an anonymous function cannot use it")
                .Add(new Note(default, "the function may outlive the call; copy the value into a local first"));
            return;
        }

        foreach (BoundAnonymousMethod level in _closureStack)
        {
            CaptureInto(level, parameter, parameter.Type, span);
        }
    }

    /// <summary><c>self</c> inside a closure is the enclosing instance, which it has to hold on to.</summary>
    private void CaptureSelf(Span span)
    {
        if (_isStatic || _type is null)
        {
            return;
        }

        foreach (BoundAnonymousMethod closure in _closureStack)
        {
            if (closure.CapturesSelf) continue;
            closure.CapturesSelf = true;
            closure.SelfField = new FieldSymbol("capture$self", SelfType)
            {
                Container = closure.ClosureType,
                Modifiers = Modifier.Internal,
                Span = span,
                File = _file.File,
            };

            closure.ClosureType?.Members.Add(closure.SelfField);
        }
    }

    /// <summary>
    /// Refuses a capture of something the body assigns.
    /// </summary>
    /// <remarks>
    /// Captured <b>by value</b>, so a later write would not be seen inside and an earlier one would
    /// change what was captured depending on where the closure sits. Checked once the
    /// whole body is bound, because the write may come after the closure.
    /// </remarks>
    private void CheckCaptures()
    {
        foreach (BoundAnonymousMethod closure in _closures)
        {
            foreach (BoundCapture capture in closure.Captures)
            {
                if (capture.Captured is not LocalSymbol { WriteCount: > 0 } local)
                {
                    continue;
                }

                Report(
                    DiagId.CapturedReassigned,
                    local.Span,
                    $"'{local.Name}' is captured by a closure, so it cannot be assigned afterwards")
                    .AddRange(
                    [
                        new Note(closure.Span, "captured here") { File = _file.File },
                        new Note(
                            default,
                            "a closure copies what it captures; make a new variable for the new value"),
                    ]);
            }
        }
    }
}
