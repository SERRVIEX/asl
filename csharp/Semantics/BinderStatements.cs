#nullable enable
using System.Collections.Generic;
using System.Collections.Immutable;
using System.Linq;

namespace ASL.Semantics;

using ASL.Syntax;

/// <summary>Binding statements, and the control flow they make.</summary>
public sealed partial class Binder
{
    private bool _isIterator;
    private ASLType? _elementType;

    // Names the element of a `foreach` taken apart is held by, one each
    private int _elements;

    // The values a function returns while its return type is being worked out (null when it is not)
    private List<BoundExpression>? _inferredReturns;

    private bool IsAsync => _method is not null && (_method.Modifiers & Modifier.Async) != 0;

    /// <summary>
    /// The field initialisers of one type, as a body.
    /// </summary>
    /// <param name="statics">Whether to take the static fields or the instance ones.</param>
    /// <returns>One assignment per initialised field, in declaration order.</returns>
    /// <remarks>
    /// These were parsed, recorded on the symbol, and then read by nothing at all — so
    /// <c>public int n = 5</c> silently meant zero, and because the expression was never bound,
    /// <c>public int n = "wrong"</c> compiled clean. Binding them here is what type-checks them, and
    /// making them a body is what lets the generator run them between the allocation and the
    /// constructor without knowing anything about fields.
    /// </remarks>
    public BoundBlock BindFieldInitializers(bool statics)
    {
        var statements = new List<BoundStatement>();
        if (_type is null)
        {
            return new BoundBlock();
        }

        foreach (FieldSymbol field in _type.Members.OfType<FieldSymbol>().ToList())
        {
            // A script's own variable set where its line stands is not set again as the file loads (a struct still made)
            if (field.IsStatic != statics || field.SetByScript && field.Initializer is not null)
            {
                continue;
            }

            // A struct field with no value is a struct of zeros, not a null: a struct is an object
            // of its own here, and `body.Pos.X = 1` must not fault
            BoundExpression value;
            if (field.InferredInitializer is { } inferred)
            {
                // Its type is this value's, bound already (InferField)
                value = inferred;
            }
            else if (field.Initializer is { } initializer)
            {
                // Converted to the field's type, so a narrower literal widens and a wrong one is
                // reported here rather than accepted and dropped.
                value = Convert(BindExpression(initializer), field.Type, initializer.Span);
            }
            else if (field.Type is AggregateType { Definition.AggregateKind: AggregateKind.Struct } structType
                && !field.IsConstant && !structType.TypeArguments.Any(a => a is TypeParameterType))
            {
                value = new BoundObjectCreation { Type = field.Type, Span = field.Span };
            }
            else
            {
                continue;
            }

            // A `const` is worked out now. The store below still happens, so the field is there for
            // anything that reads the program rather than runs it.
            if (field.IsConstant)
            {
                field.Constant = FoldConstant(value);
            }

            var access = new BoundFieldAccess
            {
                Field = field,
                Type = field.Type,
                Category = ValueCategory.Variable,
                Span = field.Span,
                Target = statics ? null : new BoundSelf { Type = SelfType, Span = field.Span },
                StaticOwner = statics ? SelfType : null,
            };

            statements.Add(new BoundExpressionStatement
            {
                Expression = new BoundAssignment
                {
                    Target = access,
                    Value = value,
                    Type = field.Type,
                    Span = field.Span,
                },
                Span = field.Span,
            });
        }

        return new BoundBlock { Statements = statements };
    }

    /// <summary>Binds a whole method body.</summary>
    /// <param name="body">The body's syntax.</param>
    /// <returns>The bound block.</returns>
    public BoundBlock BindBody(BlockStatement? body)
    {
        // Decided from the syntax, before anything is bound. An iterator's `return` means something
        // else, its yielded values convert to an element type rather than to the declared return
        // type, and both questions are asked while binding rather than after it.
        _isIterator = _method is not null && ContainsYield(body);
        if (_isIterator)
        {
            _elementType = IteratorElementType();
        }

        // An async function's: its promise's type and the library it runs on, known before its awaits
        // and returns are bound
        _async = IsAsync && !_isIterator && body is not null ? StartAsync() : null;

        // An async function's and an iterator's frame is put away between steps: an alias into the caller's has
        // nothing to point at by then (C#'s CS1988, CS1623)
        if ((IsAsync || _isIterator) && body is not null)
        {
            foreach (ParameterSymbol aliased in (_method?.Parameters ?? []).Where(p => p.Mode != ParameterMode.Value))
            {
                Report(DiagId.RefModeMismatch, aliased.Span,
                        $"{(_isIterator ? "an iterator" : "an async function")} cannot take '{ModeWord(aliased.Mode)}' parameters")
                    .Add(new Note(default, "its frame is put away between steps, and the variable the alias names may be gone; return the value instead"));
            }
        }

        // The variables an anonymous function here shares, found before anything is bound: the write
        // that makes one shared may come after the function
        _shared = _isIterator ? ([], []) : SharedVariables.In(body);

        PushScope();

        // A shared parameter: copied into its box first, and from then on the name means the box
        var boxes = new List<BoundStatement>();
        foreach (ParameterSymbol parameter in _method?.Parameters ?? [])
        {
            if (parameter.Mode == ParameterMode.Value && IsShared(parameter.ScopeName, parameter.Type)
                && Share(parameter.Type, new BoundParameter { Parameter = parameter, Type = parameter.Type, Span = parameter.Span, Category = ValueCategory.Variable }, parameter.Span) is { } shared)
            {
                LocalSymbol held = DeclareLocal(parameter.ScopeName, shared.Box, parameter.Span, standsForParameter: true);
                held.SharedValue = shared.Value;
                held.SharedType = parameter.Type;
                held.IsAssigned = true;
                var declaration = new BoundLocalDeclaration { Span = parameter.Span };
                declaration.Declarations.Add(new BoundDeclarator(held, shared.Creation));
                boxes.Add(declaration);
            }
        }

        BoundBlock bound = BindBlock(body);
        if (boxes.Count > 0)
        {
            bound.Statements = [.. boxes, .. bound.Statements];
        }

        PopScope();

        // After the whole body, because a write to a captured variable may come below the closure.
        CheckCaptures();

        if (_isIterator)
        {
            KeepLoops(bound);
            BuildIterator();
        }

        if (_method is null)
        {
            return bound;
        }

        // An async function with nothing to give back may run off its end: its promise still settles
        if (_async is { Result.IsVoid: true } && !AlwaysExits(bound))
        {
            bound.Statements = [.. bound.Statements, new BoundReturn { Value = AsyncResult(null, _method.Span), Span = _method.Span }];
        }

        // An iterator returns its elements through `yield`, so its `Iterable<T>` return is not
        // something a path has to produce — which is why this is asked after the body, not before.
        if (!_sawYield
            && _method.Kind != SymbolKind.Constructor
            && _method.ReturnType is { IsVoid: false, IsError: false }
            && !AlwaysExits(bound))
        {
            Report(
                DiagId.NotAllPathsReturn,
                _method.Span,
                $"'{_method.Name}' returns '{_method.ReturnType}', and not every path returns a value");
        }

        CheckOutParameters(bound);

        // Its awaits each a statement of its own, then every local a field of the machine
        // (Not while its return type is being worked out: that binding is a trial, and nothing it makes is kept)
        if (_async is not null && _inferredReturns is null)
        {
            SpillAwaits(bound);
            BuildAsync();
        }

        return bound;
    }

    /// <summary>
    /// <c>let</c> and <c>const</c> with no type written take the initializer's type exactly.
    /// </summary>
    /// <remarks>
    /// No conversion is applied and none is searched for, which is what makes it inference rather
    /// than a guess.
    /// </remarks>
    /// <summary>A field with no type written (<c>const Rows = Make();</c>): its initializer bound, its type that value's.</summary>
    public void InferField(FieldSymbol field)
    {
        BoundExpression? value = field.Initializer is { } initializer ? BindExpression(initializer) : null;
        if (value is not null && FunctionType(value) is { } natural)
        {
            value = Convert(value, natural, field.Span);
        }

        value = value is null ? null : Natural(value);
        field.Type = InferAuto(value, field.Span);
        field.InferredInitializer = value is null || field.Type.IsError ? null : value;
    }

    /// <summary>
    /// The return type of a function written without one: what its returns give — one type, numbers mixed a
    /// double, a type and null that type, objects of different types an <c>any</c> — or void when it returns nothing.
    /// Its body is bound on trial to find out, nothing it says kept (binding it for real reports it).
    /// </summary>
    public ASLType InferReturnType(BlockStatement body)
    {
        int reported = _compilation.Diagnostics.Count;
        _inferredReturns = [];
        _trial++;
        try
        {
            BindBody(body);
        }
        finally
        {
            _trial--;
            _compilation.Diagnostics.TruncateTo(reported);
        }

        ASLType? common = null;
        bool nulls = false;
        foreach (BoundExpression value in _inferredReturns)
        {
            ASLType type = value is BoundObjectLiteral or BoundArrayLiteral && NaturalType(value) is { } natural ? natural : value.Type;
            if (type.IsError) continue;
            if (type.IsNull)
            {
                nulls = true;
                continue;
            }

            if (common is null || ReferenceEquals(common, type)) common = type;
            else if (common.IsNumeric && type.IsNumeric) common = ArithmeticResult(common, type);
            else if (_conversions.HasImplicit(type, common)) { }
            else if (_conversions.HasImplicit(common, type)) common = type;
            else common = _types.Any;
        }

        _inferredReturns = null;
        ASLType inferred = common is null ? (nulls ? _types.Any : _types.Void)
            : nulls && common.IsValueType ? _types.Nullable(common) : common;

        // An async function gives back a promise of what it returns
        return IsAsync ? PromiseOf(inferred) : inferred;
    }

    /// <summary>
    /// What a <c>const</c> initialiser comes to, when the compiler can see it.
    /// </summary>
    /// <remarks>
    /// A literal, a conversion of one, or another <c>const</c> that has already been folded — which
    /// works because the initialisers of every type are bound before anything is generated, so this
    /// is a copy rather than a re-evaluation. Null when the expression is not something the compiler
    /// can evaluate, which the caller may then report.
    /// </remarks>
    private static BoundLiteral? FoldConstant(BoundExpression expression) => expression switch
    {
        BoundLiteral literal => literal,
        BoundConversion conversion => FoldConstant(conversion.Operand),
        BoundFieldAccess { Field.Constant: { } folded } => folded,
        _ => null,
    };

    /// <summary>
    /// Builds the state machine, once the body is bound and every local is known.
    /// </summary>
    /// <remarks>
    /// The machine <b>implements</b> what the method promised to return, which is what makes
    /// returning it convert and what makes a <c>foreach</c> over the result work.
    /// </remarks>
    private void BuildIterator()
    {
        if (_method is null || _type is null || _elementType is not { IsError: false } element)
        {
            return;
        }

        // (Overloads each have one: the name no other member has)
        string machineName = $"{_method.Name}$iter";
        for (int n = 1; _type.Members.Any(m => m.Name == machineName); n++) machineName = $"{_method.Name}$iter{n}";
        var machine = new TypeSymbol(machineName, AggregateKind.Class)
        {
            Container = _type,
            Modifiers = Modifier.Internal | Modifier.Final,
            Span = _method.Span,
            File = _file.File,
            Interfaces = [_method.ReturnType],
            // Generic over every type parameter in reach, as a closure's type is: a `Box<int>`'s machine holds ints
            TypeParameters = [.. _type.TypeParameters, .. _method.TypeParameters.Where(p => !_type.TypeParameters.Contains(p))],
            InheritedTypeParameters = _type.TypeParameters.Count,
        };

        _type.Members.Add(machine);

        FieldSymbol Field(string name, ASLType type)
        {
            var field = new FieldSymbol(name, type)
            {
                Container = machine,
                Modifiers = Modifier.Internal,
                Span = _method.Span,
                File = _file.File,
            };

            machine.Members.Add(field);
            return field;
        }

        MethodSymbol Method(string name, ASLType returnType)
        {
            var method = new MethodSymbol(SymbolKind.Method, name)
            {
                Container = machine,
                Modifiers = Modifier.Internal,
                Span = _method.Span,
                File = _file.File,
                ReturnType = returnType,
            };

            machine.Members.Add(method);
            return method;
        }

        var info = new IteratorInfo
        {
            ElementType = element,
            Machine = machine,
            StateField = Field("state", _types.Int),
            ClosingField = Field("closing", _types.Bool),
            CurrentField = Field("value", element),
            SelfField = _usesSelf && !_isStatic ? Field("capture$self", SelfType) : null,

            // The three the iterable contract names. GetIterator returns the machine itself.
            Next = Method("next", _types.Bool),
            Current = Method("current", element),
            GetIterator = Method("getIterator", _types.Aggregate(machine)),
            Close = Method("$close", _types.Void),
        };

        // A parameter is read after the first resume, by which time the caller's frame has gone — so
        // it is copied in when the machine is made, exactly as a closure copies a capture. Every
        // local for the same reason: the body stops between statements and comes back.
        foreach (ParameterSymbol parameter in _method.Parameters)
        {
            info.Slots.Add(new BoundCapture(parameter, Field($"arg${parameter.Name}", parameter.Type)));
        }

        foreach (LocalSymbol local in _allLocals)
        {
            info.Slots.Add(new BoundCapture(local, Field($"local${local.Name}", local.Type)));
        }

        _compilation.AddIterator(_method, info);
    }

    /// <summary>
    /// An <c>out</c> parameter is a promise the callee makes.
    /// </summary>
    /// <remarks>
    /// The caller stops treating its variable as its own, so a path that leaves without writing hands
    /// back whatever was already there.
    /// </remarks>
    private void CheckOutParameters(BoundBlock body)
    {
        if (_method is null || (_method.Modifiers & (Modifier.Abstract | Modifier.Extern)) != 0)
        {
            return;
        }

        foreach (ParameterSymbol parameter in _method.Parameters)
        {
            if (parameter.Mode != ParameterMode.Out)
            {
                continue;
            }

            if (_sawYield)
            {
                Report(
                    DiagId.RefModeMismatch,
                    parameter.Span,
                    "an iterator cannot take 'ref' or 'out'")
                    .Add(new Note(
                        default,
                        "the body resumes after the frame the alias points into has gone"));
                continue;
            }

            if (!AlwaysAssigns(body, parameter))
            {
                Report(
                    DiagId.OutNotAssigned,
                    parameter.Span,
                    $"'{parameter.Name}' is an 'out' parameter, and not every path through "
                    + $"'{_method.Name}' assigns it")
                    .Add(new Note(
                        default,
                        "the caller stops treating its variable as its own, so a path that leaves "
                        + "without writing hands back whatever was already there"));
            }
        }
    }

    private ASLType IteratorElementType()
    {
        if (_method?.ReturnType is AggregateType aggregate)
        {
            if (aggregate.TypeArguments.Count == 1)
            {
                return aggregate.TypeArguments[0];
            }

            Report(
                DiagId.BadIteratorReturn,
                _method.Span,
                $"an iterator returns a generic type with one argument, and "
                + $"'{_method.ReturnType}' has {aggregate.TypeArguments.Count}")
                .Add(new Note(default, "declare it as 'Iterable<T>' for the element type T"));
            return _types.Error;
        }

        Report(
            DiagId.BadIteratorReturn,
            _method?.Span ?? default,
            $"an iterator must return a generic type, not '{_method?.ReturnType}'")
            .Add(new Note(default, "declare it as 'Iterable<T>' for the element type T"));
        return _types.Error;
    }

    private BoundBlock BindBlock(BlockStatement? syntax)
    {
        if (syntax is null)
        {
            return new BoundBlock();
        }

        PushScope();
        var statements = new List<BoundStatement>(syntax.Statements.Count);
        foreach (Statement statement in syntax.Statements)
        {
            if (BindStatement(statement) is { } bound)
            {
                statements.Add(bound);
            }
        }

        PopScope();
        return new BoundBlock { Statements = statements, Span = syntax.Span };
    }

    private BoundStatement? BindStatement(Statement? syntax) => syntax switch
    {
        null => null,
        BlockStatement block => BindBlock(block),
        LocalDeclarationStatement declaration => BindLocalDeclaration(declaration),
        IfStatement branch => BindIf(branch),
        WhileStatement loop => BindWhile(loop),
        DoWhileStatement loop => BindDoWhile(loop),
        ForStatement loop => BindFor(loop),
        ForeachStatement loop => BindForgetting(loop, () => BindForeach(loop)),
        SwitchStatement selection => BindForgetting(selection, () => BindSwitch(selection)),
        ReturnStatement returned => BindReturn(returned),
        TryStatement attempt => BindForgetting(attempt, () => BindTry(attempt)),
        UsingStatement held => BindForgetting(held, () => BindUsing(held)),
        ThrowStatement thrown => BindThrow(thrown),
        ExpressionStatement expression => BindExpressionStatement(expression),
        BreakStatement => BindBreak(syntax),
        ContinueStatement => BindContinue(syntax),
        YieldReturnStatement yielded => BindYieldReturn(yielded),
        YieldBreakStatement => BindYieldBreak(syntax),
        EmptyStatement => new BoundNoOp { Span = syntax.Span },
        _ => null,
    };

    private BoundStatement BindBreak(Statement syntax)
    {
        if (_loopDepth == 0 && _switchDepth == 0)
        {
            Report(DiagId.BreakOutsideLoop, syntax.Span, "'break' is only inside a loop or a switch");
        }

        return new BoundBreak { Span = syntax.Span };
    }

    private BoundStatement BindContinue(Statement syntax)
    {
        if (_loopDepth == 0)
        {
            Report(DiagId.ContinueOutsideLoop, syntax.Span, "'continue' is only inside a loop");
        }

        return new BoundContinue { Span = syntax.Span };
    }

    private BoundStatement BindYieldReturn(YieldReturnStatement syntax)
    {
        _sawYield = true;
        BoundExpression value = BindExpression(syntax.Value);

        // The element type comes from the method's own return type: `Iterable<int>` yields ints.
        return new BoundYieldReturn
        {
            Value = _elementType is null ? value : Convert(value, _elementType, syntax.Span),
            Span = syntax.Span,
        };
    }

    private BoundStatement BindYieldBreak(Statement syntax)
    {
        _sawYield = true;
        return new BoundYieldBreak { Span = syntax.Span };
    }

    /// <summary>An anonymous function's own type, when nothing says what it should be: the library's
    /// <c>Func</c> of its parameter types and what it returns, or <c>Action</c> when it returns nothing.</summary>
    private ASLType? NaturalDelegate(BoundAnonymousMethod anonymous)
    {
        var parameters = anonymous.Parameters.Select(p => p.Type).ToList();

        // What it was written to give back
        if (anonymous.WrittenReturn is { } written) return DelegateOf(parameters, written);

        // A null says nothing about the type it would be
        BoundExpression? returned = anonymous.Returns.Select(r => r.Value).FirstOrDefault(v => v is not null);
        if (returned is BoundLiteral { IsNull: true } or { IsError: true }) return null;

        // An async one gives back the promise of what it returns
        ASLType result = returned?.Type ?? _types.Void;
        return DelegateOf(parameters, anonymous.IsAsync ? PromiseOf(result) : result);
    }

    // The library's Func of these parameters and what is returned, or its Action when nothing is; null when they are too many
    private AggregateType? DelegateOf(List<ASLType> parameters, ASLType returned)
    {
        (string name, int most) = returned.IsVoid ? ("System.Action", 4) : ("System.Func", 5);
        List<ASLType> arguments = returned.IsVoid ? parameters : [.. parameters, returned];
        return arguments.Count <= most && _compilation.FindType(name, arguments.Count) is { } definition && definition.OwnArity == arguments.Count
            ? _types.Aggregate(definition, arguments) : null;
    }

    // The type of a function nothing gives one: written in place, or a method named and not called
    private ASLType? FunctionType(BoundExpression value) => value switch
    {
        BoundAnonymousMethod { Type.Kind: TypeKind.Any } anonymous => NaturalDelegate(anonymous),
        BoundMethodReference reference => NaturalDelegate(reference),
        _ => null,
    };

    // A named method's own type; null when the name is of several methods, or the method's type has no Func or Action
    private ASLType? NaturalDelegate(BoundMethodReference reference)
    {
        if (reference.Candidates is not [MethodSymbol { TypeParameters.Count: 0 } method] || method.Parameters.Any(p => p.Mode != ParameterMode.Value))
        {
            return null;
        }

        ASLType? owner = OwnerOfMember(method, reference.Receiver?.Type);
        return DelegateOf([.. method.Parameters.Select(p => Substituted(p.Type, owner))], Substituted(method.ReturnType, owner));
    }

    // Whether a variable of this name and type is shared with an anonymous function (SharedVariables)
    private bool IsShared(string name, ASLType type, bool isConst = false)
        => !isConst && _shared.Written.Contains(name) || _shared.Changed.Contains(name)
            && type is TypeParameterType or AggregateType { Definition.AggregateKind: AggregateKind.Struct };

    /// <summary>The box a shared variable of this type lives in, its field, and the <c>new</c> that makes
    /// it holding the initial value (or nothing, when there is none); null when there is no box to have.</summary>
    private (ASLType Box, FieldSymbol Value, BoundExpression Creation)? Share(ASLType type, BoundExpression? initial, Span span)
    {
        if (type.IsError || type.IsVoid || _compilation.FindType("System.Captured", 1) is not { } definition
            || definition.Members.OfType<FieldSymbol>().FirstOrDefault(f => f.Name == "value") is not { } value)
        {
            return null;
        }

        AggregateType box = _types.Aggregate(definition, [type]);
        int arguments = initial is null ? 0 : 1;
        if (definition.Members.OfType<MethodSymbol>()
            .FirstOrDefault(m => m.Kind == SymbolKind.Constructor && m.Parameters.Count == arguments) is not { } constructor)
        {
            return null;
        }

        var creation = new BoundObjectCreation
        {
            Constructor = constructor,
            Arguments = initial is null ? [] : [new BoundArgument(initial, ParameterMode.Value)],
            Type = box,
            Span = span,
        };
        return (box, value, creation);
    }

    private BoundStatement BindLocalDeclaration(LocalDeclarationStatement syntax)
    {
        if (syntax.IsRef)
        {
            return BindRefLocal(syntax);
        }

        var bound = new BoundLocalDeclaration { Span = syntax.Span };
        ASLType? declared = syntax.IsAuto ? null : ResolveTypeSyntax(syntax.Type);

        if (declared is AggregateType aggregate
            && (aggregate.Definition.Modifiers & Modifier.Static) != 0)
        {
            // A static class is a place to put functions, so there is no value of it to hold.
            Report(
                DiagId.StaticTypeUsed,
                syntax.Type?.Span ?? syntax.Span,
                $"'{declared}' is static, so there is no value of it to declare")
                .Add(new Note(
                    aggregate.Definition.Span, "call its members through the type instead")
                {
                    File = aggregate.Definition.File,
                });
            declared = _types.Error;
        }

        foreach (VariableDeclarator declarator in syntax.Declarators)
        {
            BoundExpression? initializer =
                declarator.Initializer is null ? null : BindExpression(declarator.Initializer);

            ASLType type;
            if (declared is not null)
            {
                type = declared;
                if (initializer is not null)
                {
                    initializer = Convert(initializer, type, declarator.NameSpan);
                }
            }
            else if (initializer is not null && FunctionType(initializer) is { } natural)
            {
                // `const add = (a: int, b: int) => a + b;` is a Func<int, int, int>, and so is `const add = Numbers.add;`
                type = natural;
                initializer = Convert(initializer, natural, declarator.NameSpan);
            }
            else
            {
                initializer = initializer is null ? null : Natural(initializer);
                type = InferAuto(initializer, declarator.NameSpan);
            }

            if (IsShared(declarator.Name, type, syntax.IsConst) && Share(type, initializer, declarator.NameSpan) is { } shared)
            {
                // Shared with an anonymous function: kept in a Captured<T> both of them hold
                LocalSymbol held = DeclareLocal(declarator.Name, shared.Box, declarator.NameSpan, syntax.IsConst);
                held.SharedValue = shared.Value;
                held.SharedType = type;
                held.IsAssigned = true;
                bound.Declarations.Add(new BoundDeclarator(held, shared.Creation));
                continue;
            }

            LocalSymbol local =
                DeclareLocal(declarator.Name, type, declarator.NameSpan, syntax.IsConst);
            local.IsAssigned = initializer is not null;
            bound.Declarations.Add(new BoundDeclarator(local, initializer));
        }

        return bound;
    }

    /// <summary>
    /// <c>ref p = ref items[i];</c>: a local that is another name for a variable (a local, a parameter, a field, an
    /// array's element), its type that variable's exactly. What it names is settled once, where it is declared; every
    /// read and write after goes to that variable. A <c>ref final</c> one may name what is read-only and writes nothing.
    /// </summary>
    private BoundStatement BindRefLocal(LocalDeclarationStatement syntax)
    {
        VariableDeclarator declarator = syntax.Declarators[0];
        BoundExpression target = BindExpression(declarator.Initializer!);
        Span at = declarator.Initializer!.Span;
        bool refFinal = syntax.IsRefFinal;
        if (!target.IsError)
        {
            bool named = target is BoundLocal or BoundParameter or BoundFieldAccess
                || target is BoundElementAccess { Indexer: null, Target.Type: ArrayType };
            if (_async is not null || _isIterator)
            {
                Report(DiagId.RefModeMismatch, syntax.Span, "a ref local cannot be declared in an async function or an iterator")
                    .Add(new Note(default, "its frame is put away between steps, and a reference into it with it"));
            }
            else if (!named || !(target.IsVariable || (refFinal && target.IsStorage)))
            {
                Report(DiagId.RefArgNotVariable, at, !named
                        ? "'ref' needs a variable: a local, a parameter, a field or an array's element"
                        : "this is read-only: name it with 'ref final'")
                    .Add(new Note(default, "a property or an indexer is a call, and a result has nowhere to live"));
            }
        }

        ASLType type = target.Type;
        if (!syntax.IsAuto && ResolveTypeSyntax(syntax.Type) is { } declared && !target.IsError && !ReferenceEquals(declared, type))
        {
            Report(DiagId.CannotConvert, syntax.Type!.Span, $"a ref local names a '{type}', and is one exactly, not a '{declared}'");
        }

        if (!refFinal)
        {
            NoteWrite(target);
        }

        LocalSymbol local = DeclareLocal(declarator.Name, type, declarator.NameSpan);
        local.IsRef = true;
        local.IsRefFinal = refFinal;
        local.IsAssigned = true;
        var bound = new BoundLocalDeclaration { Span = syntax.Span };
        bound.Declarations.Add(new BoundDeclarator(local, target));
        return bound;
    }

    private ASLType InferAuto(BoundExpression? initializer, Span span)
    {
        // `let x;`: nothing says what it will hold, so anything
        if (initializer is null)
        {
            return _types.Any;
        }

        if (initializer.Type.IsVoid)
        {
            Report(DiagId.VoidNotAllowed, span, "a declaration with no type cannot take it from a call that returns 'void'");
            return _types.Error;
        }

        // `let x = null;`: nothing says what it will hold, so anything
        if (initializer.Type.IsNull)
        {
            return _types.Any;
        }

        // A function whose parameters have no types, or whose result says nothing about its own
        if (initializer is BoundUntypedLambda or BoundAnonymousMethod { Type.Kind: TypeKind.Any })
        {
            Report(DiagId.CannotConvert, span, "a declaration with no type cannot tell this function's type")
                .Add(new Note(default, "write it: 'const twice: Func<int, int> = x => x * 2;', or type the parameters: '(x: int) => x * 2'"));
            return _types.Error;
        }

        // A method of several overloads, or one whose type has to be written
        if (initializer is BoundMethodReference reference)
        {
            Report(DiagId.CannotConvert, span, $"a declaration with no type cannot tell which function '{reference.Name}' is")
                .Add(new Note(default, "write its type: 'const twice: (x: int) => int = Numbers.twice;'"));
            return _types.Error;
        }

        return initializer.Type;
    }

    // Each branch knows what the condition proves for it (BinderNarrowing)
    private BoundStatement BindIf(IfStatement syntax) => BindIfNarrowing(syntax);

    private BoundStatement BindWhile(WhileStatement syntax)
    {
        // The body is entered again by the back edge: what it writes is not known at its top
        ForgetWrittenIn(syntax);
        ImmutableDictionary<Reference, ASLType> entry = _facts;
        int from = _written.Count;

        BoundExpression condition =
            RequireBool(BindExpression(syntax.Condition), "condition of 'while'");
        var (whenTrue, whenFalse) = Proves(condition);

        _loopDepth++;
        _facts = With(_facts, whenTrue);
        BoundStatement body = BindStatement(syntax.Body) ?? new BoundNoOp { Span = syntax.Span };
        _loopDepth--;

        // Out by the condition being false, unless a `break` leaves from inside
        _facts = Restored(entry, from);
        if (!ContainsOwnBreak(body)) _facts = With(_facts, whenFalse);
        return new BoundWhile { Condition = condition, Body = body, Span = syntax.Span };
    }

    private BoundStatement BindDoWhile(DoWhileStatement syntax)
    {
        ForgetWrittenIn(syntax);
        ImmutableDictionary<Reference, ASLType> entry = _facts;
        int from = _written.Count;

        _loopDepth++;
        BoundStatement body = BindStatement(syntax.Body) ?? new BoundNoOp { Span = syntax.Span };
        _loopDepth--;

        BoundExpression condition = RequireBool(BindExpression(syntax.Condition), "condition of 'do'");
        _facts = Restored(entry, from);
        if (!ContainsOwnBreak(body)) _facts = With(_facts, Proves(condition).WhenFalse);
        return new BoundWhile
        {
            IsDoWhile = true,
            Body = body,
            Condition = condition,
            Span = syntax.Span,
        };
    }

    private BoundStatement BindFor(ForStatement syntax)
    {
        var bound = new BoundFor { Span = syntax.Span };

        // The initializer's locals are scoped to the loop, so `for (int i = 0; ...)` twice in a row
        // is two separate `i`s rather than a redeclaration.
        PushScope();
        bound.Initializer = BindStatement(syntax.Initializer);
        bound.Renewals = Renewals(bound.Initializer, syntax.Span);

        // The condition, the increments and the body run again by the back edge (BinderNarrowing)
        ForgetWrittenIn(syntax);
        ImmutableDictionary<Reference, ASLType> entry = _facts;
        int from = _written.Count;
        ImmutableDictionary<Reference, ASLType> whenTrue = ImmutableDictionary<Reference, ASLType>.Empty;
        ImmutableDictionary<Reference, ASLType> whenFalse = whenTrue;
        if (syntax.Condition is not null)
        {
            bound.Condition = RequireBool(BindExpression(syntax.Condition), "condition of 'for'");
            (whenTrue, whenFalse) = Proves(bound.Condition);
        }

        _facts = With(_facts, whenTrue);
        bound.Increments = [.. syntax.Increments.Select(BindExpression)];

        _loopDepth++;
        bound.Body = BindStatement(syntax.Body) ?? new BoundNoOp { Span = syntax.Span };
        _loopDepth--;
        PopScope();

        _facts = Restored(entry, from);
        if (syntax.Condition is not null && !ContainsOwnBreak(bound.Body)) _facts = With(_facts, whenFalse);

        return bound;
    }

    /// <summary>
    /// A new box each pass for every loop variable an anonymous function shares, holding the value it has: a function
    /// made in a pass keeps that pass's value — a list of rows
    /// built in a <c>for</c> loop, each row's markup reading <c>items[i]</c>, gets its own row and not the last.
    /// </summary>
    private List<BoundExpression> Renewals(BoundStatement? initializer, Span span)
    {
        var renewals = new List<BoundExpression>();
        if (initializer is not BoundLocalDeclaration declaration) return renewals;
        foreach (BoundDeclarator declarator in declaration.Declarations)
        {
            if (declarator.Local is not { SharedValue: { } value, SharedType: { } held } box) continue;
            var current = new BoundFieldAccess
            {
                Target = new BoundLocal { Local = box, Type = box.Type, Span = span, Category = ValueCategory.Variable },
                Field = value,
                Type = held,
                Span = span,
                Category = ValueCategory.Variable,
            };
            if (Share(held, current, span) is not { } shared) continue;
            renewals.Add(new BoundAssignment
            {
                Target = new BoundLocal { Local = box, Type = box.Type, Span = span, Category = ValueCategory.Variable },
                Value = shared.Creation,
                Type = box.Type,
                Span = span,
            });
        }

        return renewals;
    }

    private BoundStatement BindForeach(ForeachStatement syntax)
    {
        var bound = new BoundForeach
        {
            Collection = BindExpression(syntax.Collection),
            Span = syntax.Span,
        };

        PushScope();

        ASLType elementType = bound.Collection.IsError
            ? _types.Error
            : ResolveElementType(bound, syntax);

        // `foreach (const [key, value] in Object.entries(o))`: an element that is a tuple, an array or an any is taken
        // apart as `const [key, value] = element;` would take it, first thing in the body
        Statement? body = syntax.Body;
        if (syntax.IsDestructuring && elementType is ArrayType or { Kind: TypeKind.Any } && syntax.Body is not null)
        {
            string held = $"$element{_elements++}";
            LocalSymbol element = DeclareLocal(held, elementType, syntax.Span);
            element.IsAssigned = true;
            bound.Locals = [element];
            var unpacked = new LocalDeclarationStatement
            {
                IsConst = true,
                IsLetOrConst = true,
                IsAuto = true,
                Declarators = [.. syntax.Names.Select((n, i) => new VariableDeclarator(n.Name, n.NameSpan, new DestructuredExpression
                {
                    Source = new NameExpression { Name = held, Span = n.NameSpan }, Index = i, IsItem = true, Span = n.NameSpan,
                }))],
                Span = syntax.Span,
            };
            body = new BlockStatement { Statements = [unpacked, syntax.Body], Span = syntax.Body.Span };
        }
        else if (syntax.IsDestructuring)
        {
            DeclareDestructured(bound, syntax, elementType);
        }
        else
        {
            ASLType type = elementType;
            LocalSymbol local =
                DeclareLocal(syntax.Names[0].Name, type, syntax.Names[0].NameSpan);
            local.IsAssigned = true;
            bound.Locals = [local];
        }

        _loopDepth++;
        bound.Body = BindStatement(body) ?? new BoundNoOp { Span = syntax.Span };
        _loopDepth--;
        PopScope();

        return bound;
    }

    /// <summary>
    /// What a collection's elements are.
    /// </summary>
    /// <remarks>
    /// Anything with a <c>GetIterator()</c> is enumerable. Bound against the <b>contract</b> rather
    /// than against a named library type, because the shape is what the language actually depends on
    /// and a library that spells it differently is still a library.
    /// </remarks>
    private ASLType ResolveElementType(BoundForeach bound, ForeachStatement syntax)
    {
        ASLType source = bound.Collection.Type;

        // A string walks its characters: as the char[] it converts to, by index like any array
        if (source.Kind == TypeKind.String)
        {
            bound.Collection = ConvertExplicit(bound.Collection, _types.Array(_types.Char), syntax.Collection?.Span ?? syntax.Span);
            return _types.Char;
        }

        if (source is ArrayType array)
        {
            return array.Element;
        }

        Span where = syntax.Collection?.Span ?? syntax.Span;

        MethodSymbol? getIterator = LookupMembers(source, "getIterator")
            .OfType<MethodSymbol>()
            .FirstOrDefault(m => m.Parameters.Count == 0);

        if (getIterator is null)
        {
            Report(DiagId.NotEnumerable, where, $"'{source}' cannot be iterated")
                .Add(new Note(default, "an array can, and so can a type with 'getIterator()'"));
            return _types.Error;
        }

        bound.GetIterator = getIterator;

        // Through the type GetIterator was DECLARED on, not through the receiver. A
        // `Map<string, int>` reaches it via `Iterable<KeyValue<string, int>>`, and substituting the
        // map's own arguments there gives `Iterator<string>` — an element type nothing ever holds.
        bound.IteratorType = Substituted(getIterator.ReturnType, OwnerOfMember(getIterator, source));

        bound.Current = LookupMembers(bound.IteratorType, "current")
            .OfType<MethodSymbol>()
            .FirstOrDefault(m => m.Parameters.Count == 0);

        bound.Next = LookupMembers(bound.IteratorType, "next")
            .OfType<MethodSymbol>()
            .FirstOrDefault(m => m.Parameters.Count == 0 && m.ReturnType.Kind == TypeKind.Bool);

        if (bound.Current is null || bound.Next is null)
        {
            Report(DiagId.NotEnumerable, where, $"'{bound.IteratorType}' is not an iterator")
                .Add(new Note(
                    default,
                    "an iterator has 'next(): bool' and a 'current()' that returns the element"));
            return _types.Error;
        }

        return Substituted(bound.Current.ReturnType, OwnerOfMember(bound.Current, bound.IteratorType));
    }

    private void DeclareDestructured(
        BoundForeach bound, ForeachStatement syntax, ASLType elementType)
    {
        var fields = elementType is AggregateType aggregate
            ? aggregate.Definition.Members.OfType<FieldSymbol>().Where(f => !f.IsStatic).ToList()
            : [];

        if (!elementType.IsError && fields.Count < syntax.Names.Count)
        {
            Report(
                DiagId.BadDestructure,
                syntax.Span,
                $"'{elementType}' has {fields.Count} field{(fields.Count == 1 ? "" : "s")}, "
                + $"and {syntax.Names.Count} names were given");
        }

        var locals = new List<LocalSymbol>(syntax.Names.Count);
        var chosen = new List<FieldSymbol?>(syntax.Names.Count);

        for (int i = 0; i < syntax.Names.Count; i++)
        {
            // Through the element type: a `KeyValue<string, int>` has a `TValue Value`, and `TValue`
            // means int only once the argument is put in.
            ASLType type = i < fields.Count
                ? Substituted(fields[i].Type, OwnerOfMember(fields[i], elementType))
                : _types.Error;

            LocalSymbol local = DeclareLocal(syntax.Names[i].Name, type, syntax.Names[i].NameSpan);
            local.IsAssigned = true;
            locals.Add(local);
            chosen.Add(i < fields.Count ? fields[i] : null);
        }

        bound.Locals = locals;
        bound.DestructuredFields = chosen;
    }

    private BoundStatement BindSwitch(SwitchStatement syntax)
    {
        BoundExpression value = BindExpression(syntax.Value);
        var sections = new List<BoundSwitchSection>(syntax.Sections.Count);

        _switchDepth++;
        ImmutableDictionary<Reference, ASLType> entry = _facts;

        // What a pattern label (`case int n when n < 0:`) tests: the value, read once
        var receiver = new BoundConditionalReceiver { Type = value.Type, Span = syntax.Value?.Span ?? syntax.Span, Category = ValueCategory.Value };
        List<object>? named = [];
        foreach (SwitchSection section in syntax.Sections)
        {
            _facts = entry; // each section is entered from the switch, not from the one above it

            // In the section's scope: the name a pattern gives (`case Dog d:`) is its body's
            PushScope();
            var labels = section.Labels
                .Select(label => label is PatternLabelExpression pattern ? BindPatternLabel(pattern, receiver, value)
                    : value.IsError ? BindExpression(label)
                    : Convert(BindExpression(label), value.Type, label.Span))
                .ToList();

            // `switch (shape.kind)`: a section knows the members its labels are the kind of (BinderNarrowing)
            // The default, last, knows the members none of the labels above it named
            if (!value.IsError && Discriminant(value) is { } discriminant)
            {
                List<object?> values = [.. labels.Select(LiteralValue)];
                if (section.HasDefault)
                {
                    if (labels.Count == 0 && named is not null && ReferenceEquals(section, syntax.Sections[^1]))
                    {
                        _facts = With(_facts, ByDiscriminant(discriminant, named).Others);
                    }
                }
                else if (values.Count > 0 && values.All(v => v is not null))
                {
                    _facts = With(_facts, ByDiscriminant(discriminant, [.. values.OfType<object>()]).Matched);
                }

                if (named is not null && values.All(v => v is not null)) named.AddRange(values.OfType<object>());
                else named = null;
            }
            var statements = new List<BoundStatement>(section.Statements.Count);
            foreach (Statement statement in section.Statements)
            {
                if (BindStatement(statement) is { } inner)
                {
                    statements.Add(inner);
                }
            }

            PopScope();
            sections.Add(new BoundSwitchSection(labels, section.HasDefault, statements));
        }

        _switchDepth--;

        return new BoundSwitch { Value = value, Receiver = receiver, Sections = sections, Span = syntax.Span };
    }

    private BoundExpression BindPatternLabel(PatternLabelExpression pattern, BoundConditionalReceiver receiver, BoundExpression value)
    {
        if (value.IsError)
        {
            return MakeError(pattern.Span);
        }

        _receivers.Add(receiver);
        BoundExpression? condition = pattern.Condition is null ? null : RequireBool(BindExpression(pattern.Condition), "pattern");
        _receivers.RemoveAt(_receivers.Count - 1);
        return new BoundPatternLabel { Condition = condition, Type = _types.Bool, Span = pattern.Span };
    }

    /// <summary>An expression that is a statement: one that does something.</summary>
    /// <remarks>
    /// A call, an assignment, <c>++</c> or <c>--</c>, <c>new</c> and <c>await</c> act; anything else
    /// only makes a value, and a statement throws its value away. <c>"total " + total;</c> on its own
    /// line is almost always a <c>return</c> somebody forgot, so it is an error rather than nothing.
    /// </remarks>
    private BoundStatement BindExpressionStatement(ExpressionStatement syntax)
    {
        Expression? inner = syntax.Expression;
        bool acts = inner is null or InvocationExpression or ObjectCreationExpression or AssignmentExpression
            or AwaitExpression or PostfixExpression or ConditionalAccessExpression { Access: InvocationExpression or AssignmentExpression }
            or UnaryExpression { Operator: ASL.Lexing.TokenKind.PlusPlus or ASL.Lexing.TokenKind.MinusMinus };
        BoundExpression bound = BindExpression(inner);
        if (!acts && !bound.IsError)
        {
            Report(DiagId.NotAStatement, syntax.Span, "this makes a value and does nothing with it")
                .Add(new Note(default, "to give it back, write 'return' before it; a statement is a call, an "
                    + "assignment, '++', '--', 'new' or 'await'"));
        }

        if (Linting && !bound.IsError) Discarded(bound, syntax.Span);
        return new BoundExpressionStatement { Expression = bound, Span = syntax.Span };
    }

    // The library's holders whose functions only work a value out (a string's, a number's, a parse's): calling one and
    // throwing the answer away is a mistake, as C#'s CA1806 says
    private static readonly HashSet<string> PureHolders = new(System.StringComparer.Ordinal)
    {
        "System.Int", "System.Long", "System.Double", "System.Float", "System.Bool", "System.Char", "System.Math",
        "System.Texts", "System.TOML", "System.XML", "System.JSON", "System.Text.Strings", "System.Text.Numbers",
    };

    // A statement's value thrown away: a result that was the call's only work, a promise neither awaited nor kept
    private void Discarded(BoundExpression bound, Span span)
    {
        if (bound is not BoundCall call || call.Method.ReturnType.IsVoid || call.Method.ReturnType.IsError) return;
        if (call.Method.ReturnType is AggregateType { Definition: var promise } && IsPromise(promise))
        {
            if (_async is not null && _currentClosure is not { IsAsync: false })
                Report(DiagId.NotAwaited, span, $"'{call.Method.Name}' gives a promise, and it is neither awaited nor kept: what follows runs before it is done")
                    .Add(new Note(default, $"write 'await {call.Method.Name}(...)', or keep it ('const job = {call.Method.Name}(...);') to await later"));
            return;
        }

        bool pure = (call.Method.Container is TypeSymbol holder && PureHolders.Contains((holder.InstantiatedFrom ?? holder).QualifiedName))
            || call.Target?.Type.Kind == TypeKind.String
            || call.Method.Name is "toString" or "equals" or "getHashCode" or "compareTo" or "getType";
        if (pure && call.Method.Parameters.All(p => p.Mode == ParameterMode.Value))
            Report(DiagId.UnusedResult, span, $"the result of '{call.Method.Name}' is thrown away, and working it out is all '{call.Method.Name}' does")
                .Add(new Note(default, call.Target?.Type.Kind == TypeKind.String
                    ? "a string never changes: keep the new one ('const upper = name.toUpper();')"
                    : $"keep it: 'const result = ...{call.Method.Name}(...);'"));
    }

    private BoundStatement BindReturn(ReturnStatement syntax)
    {
        var bound = new BoundReturn { Span = syntax.Span };

        // Working out a return type that was not written: what each return gives, nothing converted
        if (_inferredReturns is not null && _currentClosure is null)
        {
            if (syntax.Value is not null)
            {
                bound.Value = Plain(BindExpression(syntax.Value));
                _inferredReturns.Add(bound.Value);
            }

            return bound;
        }

        // Inside a closure there is no return type yet: it belongs to the delegate this will be
        // assigned to, and that has not happened. Collected now, checked when it does.
        if (_currentClosure is not null)
        {
            if (syntax.Value is not null)
            {
                bound.Value = BindExpression(syntax.Value);
            }

            _currentClosure.Returns.Add(bound);
            return bound;
        }

        ASLType expected = _method?.ReturnType ?? _types.Void;
        bool isConstructor = _method is { Kind: SymbolKind.Constructor };

        // An async function returns the VALUE, not the promise: `async function f(): Promise<int>`
        // ends with `return 5;`, and the promise its caller was handed is what the 5 goes into
        if (_async is not null)
        {
            expected = _async.Result;
        }

        // In an iterator a bare `return;` ends the sequence, exactly as `yield break` does, and a
        // `return value;` is meaningless — the values leave through `yield`.
        if (_isIterator)
        {
            if (syntax.Value is not null)
            {
                Report(
                    DiagId.IteratorReturnValue,
                    syntax.Value.Span,
                    "an iterator returns its values through 'yield return'")
                    .Add(new Note(
                        default, "a bare 'return;' ends the sequence, the same as 'yield break;'"));
                bound.Value = BindExpression(syntax.Value);
            }

            return bound;
        }

        if (syntax.Value is null)
        {
            if (_async is not null && expected.IsVoid)
            {
                bound.Value = AsyncResult(null, syntax.Span);
                return bound;
            }

            // A bare `return;` ends a script early, giving back nothing
            if (_method is { IsScriptBody: true } && expected == _types.Any)
            {
                bound.Value = BindExpression(new LiteralExpression { Literal = ASL.Lexing.TokenKind.Null, Text = "null", Span = syntax.Span });
                return bound;
            }

            if (!expected.IsVoid && !expected.IsError && !isConstructor && !_sawYield)
            {
                Report(
                    DiagId.MissingReturnValue,
                    syntax.Span,
                    $"'{_method?.Name}' returns '{expected}', so 'return' needs a value");
            }

            return bound;
        }

        BoundExpression value = BindExpression(syntax.Value);
        if (expected.IsVoid || isConstructor)
        {
            Report(
                DiagId.ReturnValueInVoid,
                syntax.Value.Span,
                isConstructor
                    ? "a constructor does not return a value"
                    : $"'{_method?.Name}' returns 'void', so 'return' takes no value");
            bound.Value = value;
            return bound;
        }

        bound.Value = Convert(value, expected, syntax.Value.Span);
        if (_async is not null)
        {
            bound.Value = AsyncResult(bound.Value, syntax.Value.Span);
        }

        return bound;
    }

    private BoundStatement BindTry(TryStatement syntax)
    {
        var catches = new List<BoundCatch>(syntax.Catches.Count);
        ImmutableDictionary<Reference, ASLType> entry = _facts;
        BoundBlock body = BindBlock(syntax.Body);

        foreach (CatchClause clause in syntax.Catches)
        {
            // A throw may come from anywhere in the body: what it went on to prove is not known here
            _facts = entry;
            PushScope();

            ASLType? exceptionType = null;
            LocalSymbol? local = null;

            if (clause.ExceptionType is { } typeSyntax)
            {
                exceptionType = ResolveTypeSyntax(typeSyntax);
                CheckException(exceptionType, typeSyntax.Span, "only an exception can be caught");

                if (!string.IsNullOrEmpty(clause.Name))
                {
                    local = DeclareLocal(clause.Name, exceptionType, clause.NameSpan);
                    local.IsAssigned = true;
                }
            }

            _catchDepth++;
            BoundBlock handler = BindBlock(clause.Body);
            _catchDepth--;
            PopScope();

            catches.Add(new BoundCatch(exceptionType, local, handler));
        }

        _facts = entry;
        return new BoundTry
        {
            Body = body,
            Catches = catches,
            FinallyBlock = syntax.FinallyBlock is null ? null : BindBlock(syntax.FinallyBlock),
            Span = syntax.Span,
        };
    }

    /// <summary>
    /// <c>using</c> IS try/finally.
    /// </summary>
    /// <remarks>
    /// The only thing it adds is writing the call for you, so it is desugared here: building the same
    /// bound tree means the generator, the unwind edges and the duplicated finally are all the ones
    /// that already work.
    /// </remarks>
    private BoundStatement BindUsing(UsingStatement syntax)
    {
        PushScope();

        BoundExpression resource = BindExpression(syntax.Resource);
        BoundExpression target = resource;
        BoundLocalDeclaration? declaration = null;

        // The declaration form gets a local, so the body can name it and the dispose call has
        // something to reach after the body has gone.
        if (syntax.Declares)
        {
            ASLType declared = syntax.Type is null ? resource.Type : ResolveTypeSyntax(syntax.Type);
            if (syntax.Type is not null)
            {
                resource = Convert(resource, declared, syntax.Span);
            }

            LocalSymbol local = DeclareLocal(syntax.Name, declared, syntax.NameSpan);
            local.IsAssigned = true;

            declaration = new BoundLocalDeclaration { Span = syntax.Span };
            declaration.Declarations.Add(new BoundDeclarator(local, resource));

            target = new BoundLocal
            {
                Local = local,
                Type = local.Type,
                Span = syntax.Span,
                Category = ValueCategory.Variable,
            };
        }

        // Disposable is a shape, the way enumerable is: a `Dispose()` taking nothing.
        MethodSymbol? dispose = null;
        if (!target.IsError)
        {
            dispose = LookupMembers(target.Type, "dispose")
                .OfType<MethodSymbol>()
                .FirstOrDefault(m => m.Parameters.Count == 0);

            if (dispose is null)
            {
                Report(
                    DiagId.NotDisposable,
                    syntax.Resource?.Span ?? syntax.Span,
                    $"'{target.Type}' has no 'dispose()'")
                    .Add(new Note(
                        default,
                        "'using' releases what it holds however the block is left, and that is the "
                        + "call it makes"));
            }
        }

        var cleanup = new BoundBlock { Span = syntax.Span };
        if (dispose is not null)
        {
            cleanup.Statements =
            [
                new BoundExpressionStatement
                {
                    Expression = new BoundCall
                    {
                        Target = target,
                        Method = dispose,
                        Type = dispose.ReturnType,
                        Span = syntax.Span,
                    },
                    Span = syntax.Span,
                },
            ];
        }

        var attempt = new BoundTry
        {
            Body = new BoundBlock
            {
                Statements = BindStatement(syntax.Body) is { } inner ? [inner] : [],
                Span = syntax.Span,
            },
            FinallyBlock = cleanup,
            Span = syntax.Span,
        };

        PopScope();

        // The declaration has to run before the try, or the resource would be acquired inside the
        // region that releases it.
        return declaration is null
            ? attempt
            : new BoundBlock { Statements = [declaration, attempt], Span = syntax.Span };
    }

    private BoundStatement BindThrow(ThrowStatement syntax)
    {
        var bound = new BoundThrow { Span = syntax.Span };

        if (syntax.Value is not null)
        {
            bound.Value = BindExpression(syntax.Value);
            CheckException(bound.Value.Type, syntax.Value.Span, "only an exception can be thrown");
        }
        else if (_catchDepth == 0)
        {
            // A bare `throw;` rethrows what was caught, keeping its stack trace. Outside a catch
            // there is nothing to rethrow.
            Report(
                DiagId.RethrowOutsideCatch,
                syntax.Span,
                "a bare 'throw' rethrows the exception being handled, and there is none here");
        }

        return bound;
    }

    /// <summary>
    /// Everything thrown and everything caught is an <c>Exception</c>, or something extending one.
    /// </summary>
    /// <remarks>
    /// <para>
    /// The alternative is a language where a handler has to know every type a program might raise,
    /// and where catching the root is not a guarantee. One root is what makes that guarantee true.
    /// </para>
    /// <para>
    /// Enforced only when the library is present. A program compiled without it can still throw,
    /// because the rule is about the library's promise and not about the machine.
    /// </para>
    /// </remarks>
    private bool CheckException(ASLType type, Span span, string what)
    {
        if (type.IsError)
        {
            return true;
        }

        if (_compilation.FindType("System.Exception") is not { } root)
        {
            return true;
        }

        for (TypeSymbol? current = (type as AggregateType)?.Definition;
            current is not null;
            current = current.BaseSymbol)
        {
            if (ReferenceEquals(current, root))
            {
                return true;
            }
        }

        Report(DiagId.NotAnException, span, $"'{type}' is not an exception, and {what}")
            .Add(new Note(root.Span, "extend 'Exception', or one of the kinds that already do")
            {
                File = root.File,
            });
        return false;
    }
}
