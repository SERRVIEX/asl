#nullable enable
using System.Collections.Generic;
using System.Linq;

namespace ASL.Semantics;

using ASL.Lexing;
using ASL.Syntax;

/// <summary>An async function: the promise it returns, its awaits, and the machine it becomes.</summary>
/// <remarks>
/// <para>
/// An async function returns a <c>Promise&lt;T&gt;</c> (or a <c>Promise</c>, written <c>Promise&lt;void&gt;</c>).
/// Its body becomes a state machine as an iterator's does: every parameter and local a field, the body
/// one <c>step</c> method cut at its awaits. The function itself makes the machine and hands it to
/// <c>AsyncRun.start</c> (the library), which runs the body until its first await and gives back the
/// promise. An await hands the promise it waits for to the run and returns; when that promise settles
/// the run steps the machine again, which goes on from where it stopped, with the value or with the
/// rejection thrown there.
/// </para>
/// <para>
/// A frame does not survive the return an await makes, so nothing may be held in one across it: an
/// await inside an expression has what was worked out before it (<c>f(a(), await b)</c>'s <c>a()</c>)
/// put in a local of the machine first, and the await itself moved to a statement of its own. That is
/// <see cref="SpillAwaits"/>, run on the bound body once it is complete.
/// </para>
/// </remarks>
public sealed partial class Binder
{
    // What the body being bound is, when it is an async function's
    private AsyncContext? _async;
    private int _spilled;

    // Whether a type is the library's Promise, either arity
    private static bool IsPromise(TypeSymbol definition)
        => (definition.InstantiatedFrom ?? definition).QualifiedName == "System.Promise";

    /// <summary>What an async function's body needs, or null (reported) when its return type is no promise.</summary>
    private AsyncContext? StartAsync()
    {
        if (_method is null)
        {
            return null;
        }

        // Its return type being worked out (`async function load() { ... }`): its awaits bound as an async
        // function's, what it returns collected as it is (InferReturnType makes it a Promise of that)
        bool inferring = _inferredReturns is not null && _method.ReturnType.IsError;
        AggregateType? promise = _method.ReturnType as AggregateType;
        if (!inferring && (promise is null || !IsPromise(promise.Definition)))
        {
            if (!_method.ReturnType.IsError)
            {
                Report(
                    DiagId.AsyncNotPromise,
                    _method.Span,
                    $"an async function returns a 'Promise', and '{_method.Name}' returns '{_method.ReturnType}'")
                    .Add(new Note(default, "write ': Promise<int>' (what it gives back), or ': Promise<void>' when it gives nothing"));
            }

            return null;
        }

        bool none = !inferring && promise!.TypeArguments.Count == 0;
        return AsyncLibrary(inferring ? _types.Any : none ? _types.Void : promise!.TypeArguments[0]);
    }

    /// <summary>The library an async body runs on, for a promise of that (void: a <c>Promise</c>); null when it is not there.</summary>
    private AsyncContext? AsyncLibrary(ASLType result)
    {
        if (_compilation.FindType("System.AsyncRun", 0) is not { } run
            || _compilation.FindType("System.PromiseLike", 0) is not { } like
            || _compilation.FindType("System.AsyncBody", 0) is not { } body)
        {
            return null;
        }

        MethodSymbol? Find(string name) => run.Members.OfType<MethodSymbol>().FirstOrDefault(m => m.Name == name);
        if (Find(result.IsVoid ? "startVoid" : "start") is not { } start || Find("suspend") is not { } suspend
            || Find("resumed") is not { } resumed || Find("finish") is not { } finish)
        {
            return null;
        }

        return new AsyncContext
        {
            Result = result,
            Run = run,
            Like = _types.Aggregate(like, []),
            Body = _types.Aggregate(body, []),
            Start = start,
            Suspend = suspend,
            Resumed = resumed,
            Finish = finish,
        };
    }

    /// <summary>The return type an async function written without one has: a <c>Promise</c> of what it returns
    /// (<c>Promise&lt;void&gt;</c> when it returns nothing).</summary>
    private ASLType PromiseOf(ASLType result)
    {
        if (result.IsVoid || result.IsError)
        {
            return _compilation.FindType("System.Promise", 0) is { } plain ? _types.Aggregate(plain, []) : result;
        }

        return _compilation.FindType("System.Promise", 1) is { } generic ? _types.Aggregate(generic, [result]) : result;
    }

    /// <summary>What awaiting a value of this type gives: void for a <c>Promise</c>, <c>T</c> for a
    /// <c>Promise&lt;T&gt;</c>, null for something that is no promise.</summary>
    private ASLType? AwaitedType(ASLType type)
    {
        if (type is not AggregateType aggregate)
        {
            return null;
        }

        if (IsPromise(aggregate.Definition))
        {
            return aggregate.TypeArguments.Count == 0 ? _types.Void : aggregate.TypeArguments[0];
        }

        return aggregate.Definition.QualifiedName == "System.PromiseLike" ? _types.Any : null;
    }

    /// <summary><c>await promise</c>: the function stops here and goes on with the promise's value.</summary>
    private BoundExpression BindAwait(AwaitExpression syntax)
    {
        BoundExpression operand = BindExpression(syntax.Operand);
        if (operand.IsError)
        {
            return MakeError(syntax.Span);
        }

        if (_async is null || _currentClosure is { IsAsync: false })
        {
            Report(DiagId.AwaitOutsideAsync, syntax.Span, "'await' is only allowed in an async function")
                .Add(new Note(
                    default,
                    _currentClosure is not null
                        ? "a function written inside another is not async itself: write it 'async () => { ... }'"
                        : $"mark '{_method?.Name ?? "it"}' async, returning a Promise"));
            return MakeError(syntax.Span);
        }

        // An `any` is waited for when it holds a promise, as JavaScript's: what it settles with, or the value itself
        if (operand.Type.Kind == TypeKind.Any
            && _async.Run.Members.OfType<MethodSymbol>().FirstOrDefault(m => m.Name == "awaited") is { } awaited)
        {
            return new BoundAwait
            {
                Promise = new BoundCall
                {
                    Method = awaited, StaticOwner = _types.Aggregate(_async.Run, []), Type = _async.Like, Span = syntax.Span,
                    Arguments = [new BoundArgument(operand, ParameterMode.Value)],
                },
                Type = _types.Any,
                Span = syntax.Span,
            };
        }

        // A value that is no promise is what awaiting it gives
        if (AwaitedType(operand.Type) is not { } produced)
        {
            return operand;
        }

        var await = new BoundAwait
        {
            Promise = Convert(operand, _async.Like, syntax.Span),
            Type = produced.IsVoid ? _types.Void : _types.Any,
            Span = syntax.Span,
        };

        if (produced.IsVoid || produced == _types.Any)
        {
            return await;
        }

        // The value comes back as `any` (boxed, when it is a number): made what the promise holds
        return new BoundConversion
        {
            Operand = await,
            IsExplicit = true,
            IsUnboxing = produced.IsValueType,
            Type = produced,
            Span = syntax.Span,
        };
    }

    /// <summary>An async function's <c>return value;</c>: the value, as the <c>any</c> the run settles
    /// the caller's promise with (the generator calls <c>finish</c>).</summary>
    private BoundExpression AsyncResult(BoundExpression? value, Span span)
        => value is null
            ? new BoundLiteral { IsNull = true, Type = _types.Any, Span = span }
            : Convert(value, _types.Any, span);

    /// <summary>Builds the machine, once the body is bound, spilled, and every local is known.</summary>
    private void BuildAsync()
    {
        if (_method is null || _type is null || _async is null)
        {
            return;
        }

        // (Overloads each have one: the name no other member has)
        string machineName = $"{_method.Name}$async";
        for (int n = 1; _type.Members.Any(m => m.Name == machineName); n++) machineName = $"{_method.Name}$async{n}";
        var machine = new TypeSymbol(machineName, AggregateKind.Class)
        {
            Container = _type,
            Modifiers = Modifier.Internal | Modifier.Final,
            Span = _method.Span,
            File = _file.File,
            Interfaces = [_async.Body],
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

        ASLType runType = _types.Aggregate(_async.Run, []);
        var step = new MethodSymbol(SymbolKind.Method, "step")
        {
            Container = machine,
            Modifiers = Modifier.Public,
            Span = _method.Span,
            File = _file.File,
            ReturnType = _types.Void,
        };
        step.Parameters = [new ParameterSymbol("run", runType, 0) { Container = step, Span = _method.Span, File = _file.File }];
        machine.Members.Add(step);

        var info = new AsyncInfo
        {
            Machine = machine,
            StateField = Field("state", _types.Int),
            SelfField = _usesSelf && !_isStatic ? Field("capture$self", SelfType) : null,
            Step = step,
            Result = _async.Result,
            BodyType = _async.Body,
            Start = _async.Start,
            Suspend = _async.Suspend,
            Resumed = _async.Resumed,
            Finish = _async.Finish,
        };

        // A parameter is read after the first await, when the caller's frame has gone; every local
        // for the same reason
        foreach (ParameterSymbol parameter in _method.Parameters)
        {
            info.Slots.Add(new BoundCapture(parameter, Field($"arg${parameter.Name}", parameter.Type)));
        }

        foreach (LocalSymbol local in _allLocals)
        {
            info.Slots.Add(new BoundCapture(local, Field($"local${local.Name}${info.Slots.Count}", local.Type)));
        }

        _compilation.AddAsync(_method, info);
    }

    // ---- spilling -------------------------------------------------------------------------------------

    /// <summary>Moves every await in the body to a statement of its own: <c>const t = await p;</c>.</summary>
    /// <remarks>
    /// What is worked out before an await in the same expression is kept in a local of its own first, so
    /// it is evaluated in the order it was written and survives the stop. <c>&amp;&amp;</c>, <c>||</c>
    /// and <c>?:</c> with an await on the side that may not run become an <c>if</c>; a loop whose test
    /// awaits tests at the top of its body.
    /// </remarks>
    private void SpillAwaits(BoundBlock body) => body.Statements = SpillAll(body.Statements);

    private List<BoundStatement> SpillAll(IEnumerable<BoundStatement> statements)
    {
        var spilled = new List<BoundStatement>();
        foreach (BoundStatement statement in statements)
        {
            spilled.AddRange(Spill(statement));
        }

        return spilled;
    }

    // One statement, as the statements it becomes
    private List<BoundStatement> Spill(BoundStatement statement)
    {
        var before = new List<BoundStatement>();
        switch (statement)
        {
            case BoundBlock block:
                SpillAwaits(block);
                break;

            case BoundExpressionStatement expression when HasAwait(expression.Expression):
                // `await p;` with nothing to keep: the await is the statement
                if (expression.Expression is BoundAwait { Type.IsVoid: true } bare)
                {
                    bare.Promise = SpillValue(bare.Promise, before);
                }
                else
                {
                    expression.Expression = SpillValue(expression.Expression, before);
                }

                break;

            case BoundLocalDeclaration declaration when declaration.Declarations.Any(d => HasAwait(d.Initializer)):
                // One declaration a declarator, so each initialiser's awaits come right before it
                foreach (BoundDeclarator declarator in declaration.Declarations)
                {
                    var one = new BoundLocalDeclaration { Span = declaration.Span };
                    one.Declarations.Add(declarator with
                    {
                        Initializer = declarator.Initializer is null ? null : SpillValue(declarator.Initializer, before),
                    });
                    before.Add(one);
                }

                return before;

            case BoundReturn { Value: { } value } returned when HasAwait(value):
                returned.Value = SpillValue(value, before);
                break;

            case BoundThrow { Value: { } value } thrown when HasAwait(value):
                thrown.Value = SpillValue(value, before);
                break;

            case BoundIf branch:
                if (HasAwait(branch.Condition))
                {
                    branch.Condition = SpillValue(branch.Condition, before);
                }

                branch.ThenBranch = Block(Spill(branch.ThenBranch), branch.ThenBranch.Span);
                if (branch.ElseBranch is { } otherwise)
                {
                    branch.ElseBranch = Block(Spill(otherwise), otherwise.Span);
                }

                break;

            case BoundWhile loop:
                loop.Body = Block(Spill(loop.Body), loop.Body.Span);
                if (HasAwait(loop.Condition))
                {
                    if (loop.IsDoWhile)
                    {
                        Unsupported(loop.Condition.Span);
                        break;
                    }

                    loop.Body = TestedInside(loop.Condition, loop.Body);
                    loop.Condition = True(loop.Condition.Span);
                }

                break;

            case BoundFor loop:
                loop.Body = Block(Spill(loop.Body), loop.Body.Span);
                if (HasAwait(loop.Initializer) || loop.Increments.Any(HasAwait))
                {
                    Unsupported(loop.Span);
                    break;
                }

                if (loop.Condition is { } condition && HasAwait(condition))
                {
                    loop.Body = TestedInside(condition, loop.Body);
                    loop.Condition = null;
                }

                break;

            case BoundForeach loop:
                if (HasAwait(loop.Collection))
                {
                    loop.Collection = SpillValue(loop.Collection, before);
                }

                // The loop's own state outlives an await in its body only as fields
                loop.KeptCollection = Temporary(loop.Collection.Type, loop.Span);
                loop.KeptCursor = Temporary(loop.IteratorType ?? _types.Int, loop.Span);

                loop.Body = Block(Spill(loop.Body), loop.Body.Span);
                break;

            case BoundSwitch selection:
                if (HasAwait(selection.Value))
                {
                    selection.Value = SpillValue(selection.Value, before);
                }

                selection.Sections = [.. selection.Sections.Select(s => s with { Statements = SpillAll(s.Statements) })];
                break;

            case BoundTry attempt:
                SpillAwaits(attempt.Body);
                foreach (BoundCatch handler in attempt.Catches)
                {
                    SpillAwaits(handler.Body);
                }

                if (attempt.FinallyBlock is { } last)
                {
                    SpillAwaits(last);
                }

                break;

            case BoundYieldReturn yielded when HasAwait(yielded.Value):
                Unsupported(yielded.Span);
                break;
        }

        before.Add(statement);
        return before;
    }

    /// <summary>Every <c>foreach</c> in an iterator's body keeps what it walks and where it is in locals, fields of
    /// the machine, as an async function's do: a <c>yield</c> in the loop returns, and a frame does not come back.</summary>
    private void KeepLoops(BoundStatement? statement)
    {
        switch (statement)
        {
            case BoundBlock block:
                foreach (BoundStatement inner in block.Statements) { KeepLoops(inner); }
                break;
            case BoundForeach loop:
                loop.KeptCollection ??= Temporary(loop.Collection.Type, loop.Span);
                loop.KeptCursor ??= Temporary(loop.IteratorType ?? _types.Int, loop.Span);
                KeepLoops(loop.Body);
                break;
            case BoundIf branch:
                KeepLoops(branch.ThenBranch);
                KeepLoops(branch.ElseBranch);
                break;
            case BoundWhile loop:
                KeepLoops(loop.Body);
                break;
            case BoundFor loop:
                KeepLoops(loop.Body);
                break;
            case BoundSwitch selection:
                foreach (BoundSwitchSection section in selection.Sections)
                {
                    foreach (BoundStatement inner in section.Statements) { KeepLoops(inner); }
                }

                break;
            case BoundTry attempt:
                KeepLoops(attempt.Body);
                foreach (BoundCatch handler in attempt.Catches) { KeepLoops(handler.Body); }
                KeepLoops(attempt.FinallyBlock);
                break;
        }
    }

    // `while (await ok()) { ... }` as `while (true) { const t = await ok(); if (t) { } else { break; } ... }`
    private BoundStatement TestedInside(BoundExpression condition, BoundStatement body)
    {
        var test = new List<BoundStatement>();
        BoundExpression value = SpillValue(condition, test);
        test.Add(new BoundIf
        {
            Condition = value,
            ThenBranch = new BoundBlock { Span = condition.Span },
            ElseBranch = new BoundBreak { Span = condition.Span },
            Span = condition.Span,
        });
        test.Add(body);
        return new BoundBlock { Statements = test, Span = body.Span };
    }

    /// <summary>An expression with its awaits moved into <paramref name="before"/>: what is left
    /// awaits nothing, and reads what the statements before it worked out.</summary>
    private BoundExpression SpillValue(BoundExpression expression, List<BoundStatement> before)
    {
        if (!HasAwait(expression))
        {
            return expression;
        }

        switch (expression)
        {
            case BoundAwait await:
                await.Promise = SpillValue(await.Promise, before);
                if (await.Type.IsVoid)
                {
                    before.Add(new BoundExpressionStatement { Expression = await, Span = await.Span });
                    return new BoundLiteral { IsNull = true, Type = _types.Any, Span = await.Span };
                }

                return Keep(await, before);

            case BoundConversion conversion:
                conversion.Operand = SpillValue(conversion.Operand, before);
                return conversion;

            case BoundTypeCast cast:
                cast.Operand = SpillValue(cast.Operand, before);
                return cast;

            case BoundTypeTest test:
                test.Operand = SpillValue(test.Operand, before);
                return test;

            case BoundUnary unary when unary.Operator is not (TokenKind.PlusPlus or TokenKind.MinusMinus):
                unary.Operand = SpillValue(unary.Operand, before);
                return unary;

            case BoundBinary { Operator: TokenKind.AmpersandAmpersand or TokenKind.PipePipe } logical when HasAwait(logical.Right):
            {
                // The right side runs only when the left does not decide
                LocalSymbol result = Temporary(logical.Type, logical.Span);
                before.Add(Declare(result, SpillValue(logical.Left, before), logical.Span));
                var right = new List<BoundStatement>();
                right.Add(Assign(result, SpillValue(logical.Right, right), logical.Span));
                bool and = logical.Operator == TokenKind.AmpersandAmpersand;
                before.Add(new BoundIf
                {
                    Condition = Read(result, logical.Span),
                    ThenBranch = and ? Block(right, logical.Span) : new BoundBlock { Span = logical.Span },
                    ElseBranch = and ? null : Block(right, logical.Span),
                    Span = logical.Span,
                });
                return Read(result, logical.Span);
            }

            case BoundBinary binary:
            {
                BoundExpression[] parts = Ordered([binary.Left, binary.Right], before);
                binary.Left = parts[0];
                binary.Right = parts[1];
                return binary;
            }

            case BoundSequence sequence:
            {
                BoundExpression[] parts = Ordered([.. sequence.Before, sequence.Value], before);
                sequence.Before = parts[..^1];
                sequence.Value = parts[^1];
                return sequence;
            }

            case BoundDynamicMethodCall method:
            {
                BoundExpression[] parts = Ordered([method.Target, method.Arguments], before);
                method.Target = parts[0];
                method.Arguments = parts[1];
                return method;
            }

            case BoundDynamicInvoke invoke:
            {
                BoundExpression[] parts = Ordered([invoke.Callee, invoke.Arguments], before);
                invoke.Callee = parts[0];
                invoke.Arguments = parts[1];
                return invoke;
            }

            case BoundDynamicBinary binary:
            {
                BoundExpression[] parts = Ordered([binary.Left, binary.Right], before);
                binary.Left = parts[0];
                binary.Right = parts[1];
                return binary;
            }

            case BoundConditional choice when HasAwait(choice.WhenTrue) || HasAwait(choice.WhenFalse):
            {
                LocalSymbol result = Temporary(choice.Type, choice.Span);
                before.Add(Declare(result, null, choice.Span));
                BoundExpression condition = SpillValue(choice.Condition, before);
                var whenTrue = new List<BoundStatement>();
                whenTrue.Add(Assign(result, SpillValue(choice.WhenTrue, whenTrue), choice.Span));
                var whenFalse = new List<BoundStatement>();
                whenFalse.Add(Assign(result, SpillValue(choice.WhenFalse, whenFalse), choice.Span));
                before.Add(new BoundIf
                {
                    Condition = condition,
                    ThenBranch = Block(whenTrue, choice.Span),
                    ElseBranch = Block(whenFalse, choice.Span),
                    Span = choice.Span,
                });
                return Read(result, choice.Span);
            }

            case BoundConditional choice:
                choice.Condition = SpillValue(choice.Condition, before);
                return choice;

            case BoundCall call when call.Arguments.All(a => a.Mode == ParameterMode.Value || !HasAwait(a.Value)):
            {
                var parts = new List<BoundExpression>();
                if (call.Target is { } target)
                {
                    parts.Add(target);
                }

                parts.AddRange(call.Arguments.Select(a => a.Value));
                BoundExpression[] spilled = Ordered(parts, before, call.Target is BoundSuper ? 1 : 0);
                int at = 0;
                if (call.Target is not null)
                {
                    call.Target = spilled[at++];
                }

                call.Arguments = [.. call.Arguments.Select(a => a with { Value = spilled[at++] })];
                return call;
            }

            case BoundDelegateCall call:
            {
                BoundExpression[] spilled = Ordered([call.Target, .. call.Arguments.Select(a => a.Value)], before);
                call.Target = spilled[0];
                call.Arguments = [.. call.Arguments.Select((a, i) => a with { Value = spilled[i + 1] })];
                return call;
            }

            case BoundObjectCreation creation:
            {
                BoundExpression[] spilled = Ordered([.. creation.Arguments.Select(a => a.Value)], before);
                creation.Arguments = [.. creation.Arguments.Select((a, i) => a with { Value = spilled[i] })];
                return creation;
            }

            case BoundFieldAccess { Target: { } target } field:
                field.Target = SpillValue(target, before);
                return field;

            case BoundPropertyAccess { Target: { } target, Indices.Count: 0 } property:
                property.Target = SpillValue(target, before);
                return property;

            case BoundArrayLength length:
                length.Target = SpillValue(length.Target, before);
                return length;

            case BoundStringLength length:
                length.Target = SpillValue(length.Target, before);
                return length;

            case BoundDynamicMember member:
                member.Target = SpillValue(member.Target, before);
                return member;

            case BoundDynamicTruthy truthy:
                truthy.Value = SpillValue(truthy.Value, before);
                return truthy;

            case BoundElementAccess element:
            {
                BoundExpression[] spilled = Ordered([element.Target, .. element.Indices], before);
                element.Target = spilled[0];
                element.Indices = spilled[1..];
                return element;
            }

            case BoundStringIndex index:
            {
                BoundExpression[] spilled = Ordered([index.Target, index.Index], before);
                index.Target = spilled[0];
                index.Index = spilled[1];
                return index;
            }

            case BoundDynamicIndex index:
            {
                BoundExpression[] spilled = Ordered([index.Target, index.Index], before);
                index.Target = spilled[0];
                index.Index = spilled[1];
                return index;
            }

            case BoundArrayLiteral array:
                array.Elements = Ordered([.. array.Elements], before);
                return array;

            case BoundObjectLiteral literal when literal.Natural is null:
            {
                BoundExpression[] spilled = Ordered([.. literal.Members.Select(m => m.Value)], before);
                literal.Members = [.. literal.Members.Select((m, i) => (m.Key, spilled[i]))];
                return literal;
            }

            case BoundArrayCreation creation when creation.Length is not null && creation.Elements.Count == 0:
                creation.Length = SpillValue(creation.Length, before);
                return creation;

            case BoundArrayCreation creation when creation.Length is null || !HasAwait(creation.Length):
                creation.Elements = Ordered([.. creation.Elements], before);
                return creation;

            case BoundAssignment assignment when assignment.Target is BoundLocal or BoundParameter:
                assignment.Value = SpillValue(assignment.Value, before);
                return assignment;

            case BoundAssignment { Target: BoundFieldAccess { Target: { } receiver } field } assignment:
            {
                BoundExpression[] spilled = Ordered([receiver, assignment.Value], before);
                field.Target = spilled[0];
                assignment.Value = spilled[1];
                return assignment;
            }

            case BoundAssignment { Target: BoundFieldAccess { Target: null } } assignment:
                assignment.Value = SpillValue(assignment.Value, before);
                return assignment;

            case BoundAssignment { Target: BoundElementAccess element } assignment:
            {
                BoundExpression[] spilled = Ordered([element.Target, .. element.Indices, assignment.Value], before);
                element.Target = spilled[0];
                element.Indices = spilled[1..^1];
                assignment.Value = spilled[^1];
                return assignment;
            }

            default:
                Unsupported(expression.Span);
                return expression;
        }
    }

    // Parts evaluated left to right: each one before the last that awaits is kept in a local, so the
    // await cannot see it change and it survives the stop. The first `fixedCount` are left as they are.
    private BoundExpression[] Ordered(IReadOnlyList<BoundExpression> parts, List<BoundStatement> before, int fixedCount = 0)
    {
        var spilled = parts.ToArray();
        int last = -1;
        for (int i = 0; i < spilled.Length; i++)
        {
            if (HasAwait(spilled[i]))
            {
                last = i;
            }
        }

        for (int i = 0; i < last; i++)
        {
            BoundExpression part = SpillValue(spilled[i], before);
            spilled[i] = i < fixedCount || Stable(part) ? part : Keep(part, before);
        }

        if (last >= 0)
        {
            spilled[last] = SpillValue(spilled[last], before);
        }

        return spilled;
    }

    // What reads the same after an await as before it, and so needs no local
    private static bool Stable(BoundExpression expression)
        => expression is BoundLiteral or BoundSelf or BoundSuper or BoundTypeExpression or BoundEnumMemberAccess
            or BoundTypeof or BoundDefaultValue or BoundAnonymousMethod or BoundDelegateCreation { Receiver: null or BoundSelf };

    // `const t = value;`, and `t` where the value was
    private BoundExpression Keep(BoundExpression value, List<BoundStatement> before)
    {
        LocalSymbol kept = Temporary(value.Type, value.Span);
        before.Add(Declare(kept, value, value.Span));
        return Read(kept, value.Span);
    }

    private LocalSymbol Temporary(ASLType type, Span span)
    {
        var local = new LocalSymbol($"await${_spilled++}", type)
        {
            Container = _method,
            Span = span,
            File = _file.File,
            IsAssigned = true,
        };

        _allLocals.Add(local);
        return local;
    }

    private static BoundLocalDeclaration Declare(LocalSymbol local, BoundExpression? value, Span span)
    {
        var declaration = new BoundLocalDeclaration { Span = span };
        declaration.Declarations.Add(new BoundDeclarator(local, value));
        return declaration;
    }

    private static BoundStatement Assign(LocalSymbol local, BoundExpression value, Span span)
        => new BoundExpressionStatement
        {
            Expression = new BoundAssignment
            {
                Target = new BoundLocal { Local = local, Type = local.Type, Span = span, Category = ValueCategory.Variable },
                Value = value,
                Type = local.Type,
                Span = span,
            },
            Span = span,
        };

    private static BoundLocal Read(LocalSymbol local, Span span)
        => new() { Local = local, Type = local.Type, Span = span, Category = ValueCategory.Variable };

    private BoundLiteral True(Span span) => new() { BoolValue = true, Type = _types.Bool, Span = span };

    private static BoundBlock Block(List<BoundStatement> statements, Span span)
        => statements is [BoundBlock only] ? only : new BoundBlock { Statements = statements, Span = span };

    private void Unsupported(Span span)
        => Report(DiagId.AwaitNotHere, span, "'await' cannot be used here")
            .Add(new Note(default, "await into a 'const' first, and use that here"));

    // ---- finding awaits ---------------------------------------------------------------------------------

    private static bool HasAwait(BoundStatement? statement) => statement switch
    {
        null => false,
        BoundExpressionStatement expression => HasAwait(expression.Expression),
        BoundLocalDeclaration declaration => declaration.Declarations.Any(d => HasAwait(d.Initializer)),
        BoundBlock block => block.Statements.Any(HasAwait),
        _ => false,
    };

    // Not inside a function written in the body: an await there is that function's, and an error
    private static bool HasAwait(BoundExpression? expression) => expression switch
    {
        null => false,
        BoundAwait => true,
        BoundAnonymousMethod => false,
        BoundFieldAccess e => HasAwait(e.Target),
        BoundCall e => HasAwait(e.Target) || e.Arguments.Any(a => HasAwait(a.Value)),
        BoundObjectCreation e => e.Arguments.Any(a => HasAwait(a.Value)),
        BoundArrayCreation e => HasAwait(e.Length) || e.Elements.Any(HasAwait),
        BoundArrayLength e => HasAwait(e.Target),
        BoundDynamicMember e => HasAwait(e.Target),
        BoundDynamicBinary e => HasAwait(e.Left) || HasAwait(e.Right),
        BoundDynamicMethodCall e => HasAwait(e.Target) || HasAwait(e.Arguments),
        BoundDynamicInvoke e => HasAwait(e.Callee) || HasAwait(e.Arguments),
        BoundDynamicIndex e => HasAwait(e.Target) || HasAwait(e.Index),
        BoundObjectSpread e => HasAwait(e.Parts),
        BoundDynamicTruthy e => HasAwait(e.Value),
        BoundStringLength e => HasAwait(e.Target),
        BoundStringIndex e => HasAwait(e.Target) || HasAwait(e.Index),
        BoundElementAccess e => HasAwait(e.Target) || e.Indices.Any(HasAwait),
        BoundConversion e => HasAwait(e.Operand),
        BoundUnary e => HasAwait(e.Operand),
        BoundBinary e => HasAwait(e.Left) || HasAwait(e.Right),
        BoundAssignment e => HasAwait(e.Target) || HasAwait(e.Value),
        BoundConditional e => HasAwait(e.Condition) || HasAwait(e.WhenTrue) || HasAwait(e.WhenFalse),
        BoundConditionalAccess e => HasAwait(e.Target) || HasAwait(e.Access),
        BoundInitializedCreation e => HasAwait(e.Creation) || e.Actions.Any(HasAwait),
        BoundSequence e => e.Before.Any(HasAwait) || HasAwait(e.Value),
        BoundSwitchExpression e => HasAwait(e.Value) || e.Arms.Any(a => HasAwait(a.Condition) || HasAwait(a.Result)),
        BoundTypeTest e => HasAwait(e.Operand),
        BoundTypeCast e => HasAwait(e.Operand),
        BoundPropertyAccess e => HasAwait(e.Target) || e.Indices.Any(HasAwait),
        BoundObjectLiteral e => e.Members.Any(m => HasAwait(m.Value)) || HasAwait(e.Natural),
        BoundArrayLiteral e => HasAwait(e.Natural) || e.Elements.Any(HasAwait),
        BoundMethodReference e => HasAwait(e.Receiver),
        BoundDelegateCreation e => HasAwait(e.Receiver),
        BoundDelegateCall e => HasAwait(e.Target) || e.Arguments.Any(a => HasAwait(a.Value)),
        _ => false,
    };

    private sealed class AsyncContext
    {
        public ASLType Result = null!;
        public TypeSymbol Run = null!;
        public ASLType Like = null!;
        public ASLType Body = null!;
        public MethodSymbol Start = null!;
        public MethodSymbol Suspend = null!;
        public MethodSymbol Resumed = null!;
        public MethodSymbol Finish = null!;
    }
}
