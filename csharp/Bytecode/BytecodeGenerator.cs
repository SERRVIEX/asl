#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;

namespace ASL.Bytecode;

using ASL.Semantics;
using ASL.Syntax;

/// <summary>Bound tree to bytecode, one method at a time.</summary>
/// <remarks>
/// <para>
/// This is where the language stops being the language. Everything it has that the bytecode does not
/// is expanded here rather than left for whatever executes it: a compound assignment becomes a load,
/// an operation and a store; a <c>foreach</c> becomes a loop over an iterator; a string comparison
/// becomes its own instruction; a short-circuit becomes control flow.
/// </para>
/// <para>
/// So the interpreter sees ONE language, and it is the small one — a hundred opcodes with no
/// properties, no iterators and no overloads left in them. Every construct the language grows costs
/// work here and nothing at all below.
/// </para>
/// </remarks>
public sealed partial class BytecodeGenerator
{
    private readonly Compilation _compilation;
    private readonly BytecodeModule _module;
    private readonly BytecodeBuilder _builder = new();
    private readonly TypeSystem _types;
    private readonly Dictionary<LocalSymbol, BytecodeOperand> _locals = [];

    // A ref local's variable (`ref p = ref items[i];`): where it is, its array and index or its object evaluated once
    private readonly Dictionary<LocalSymbol, Place> _refPlaces = [];
    private readonly Dictionary<BoundConditionalReceiver, BytecodeOperand> _receivers = [];
    private readonly Dictionary<ParameterSymbol, BytecodeOperand> _parameterSlots = [];

    /// <summary>
    /// A local or parameter that lives in a field rather than a frame.
    /// </summary>
    /// <remarks>
    /// A closure's capture, or anything at all inside an iterator: both are values that have to
    /// outlive the frame that declared them.
    /// </remarks>
    private readonly Dictionary<Symbol, FieldSymbol> _capturedFields = [];

    // An extern made into a function value (`Math.floor` as a Func): a function of its own that calls it, by the extern
    private readonly Dictionary<MethodSymbol, MethodSymbol> _externValues = [];
    private readonly Dictionary<MethodSymbol, BoundBlock> _externValueBodies = [];

    private readonly List<BytecodeBlock> _breakTargets = [];
    private readonly List<BytecodeBlock> _continueTargets = [];

    private FieldSymbol? _capturedSelf;

    // While GenerateReachable runs: the functions made since the last batch, optimised together on every core
    // (each pass works on its one function alone) before anything reads them
    private List<BytecodeFunction>? _optimiseLater;

    /// <summary>Creates a generator.</summary>
    /// <param name="compilation">Everything compiled.</param>
    /// <param name="module">Where the functions go.</param>
    public BytecodeGenerator(Compilation compilation, BytecodeModule module)
    {
        _compilation = compilation;
        _module = module;
        _types = compilation.Types;

        // Every load, store and struct copy the builder emits asks what a `T` really is.
        _builder.UseSubstitution(Concrete);
    }

    /// <summary>Generates every body the compilation bound, and every instantiation they asked for.</summary>
    /// <remarks>
    /// The instantiations come after, and drain as a worklist, because the generic being instantiated
    /// may not have been generated yet when the call to it was — and generating one instantiation may
    /// ask for another.
    /// </remarks>
    public void GenerateAll() => GenerateReachable(_ => true);

    /// <summary>Generates what a script can reach, and nothing else.</summary>
    /// <param name="isRoot">Whether a method is one the script starts from: its own files' methods.</param>
    /// <remarks>
    /// <para>
    /// A script uses a handful of the standard library's thirteen hundred functions, and bytecode for all
    /// of them was most of what compiling cost, in time and in memory. So generation starts from the
    /// script's own methods and follows what each generated function calls, makes a delegate of or
    /// constructs, until nothing new is reached.
    /// </para>
    /// <para>
    /// A method an object may run in place of the one named — an override, an interface's
    /// implementation, the ToString, Equals and GetHashCode the runtime calls — is reached only for a class
    /// whose objects are made (or one it extends): a <c>new</c>, a struct value, or an exception, which
    /// the runtime itself makes. A class's static initialiser is reached when its statics, methods or
    /// objects are. Generic instantiations are queued as bodies name them, and generated in the same loop.
    /// </para>
    /// </remarks>
    public void GenerateReachable(Func<MethodSymbol, bool> isRoot)
    {
        ArgumentNullException.ThrowIfNull(isRoot);
        IReadOnlyDictionary<MethodSymbol, BoundBlock> bodies = _compilation.Bodies;
        _optimiseLater = [];

        // The methods an object might run for a name, by the class that declares them
        var byShape = new Dictionary<(string Name, int Arity), List<MethodSymbol>>();
        foreach (MethodSymbol method in bodies.Keys)
        {
            (string, int) shape = (method.Name, method.Parameters.Count);
            if (!byShape.TryGetValue(shape, out List<MethodSymbol>? same))
            {
                same = [];
                byShape[shape] = same;
            }

            same.Add(method);
        }

        var queued = new HashSet<MethodSymbol>();
        var queue = new Queue<MethodSymbol>();
        var touched = new HashSet<TypeSymbol>();
        var made = new HashSet<TypeSymbol>();
        var dispatched = new HashSet<(string Name, int Arity)> { ("toString", 0), ("getHashCode", 0), ("equals", 1), ("compareTo", 1) };

        static TypeSymbol Definition(TypeSymbol type) => type.InstantiatedFrom ?? type;

        void Want(MethodSymbol method)
        {
            MethodSymbol definition = method.InstantiatedFrom ?? method;
            if ((bodies.ContainsKey(definition) || _externValueBodies.ContainsKey(definition)) && queued.Add(definition))
            {
                queue.Enqueue(definition);
            }

            if (definition.Container is TypeSymbol owner)
            {
                Touch(owner);
            }

            // An extern answering a class's objects (TOML.parse's TomlTable, an XmlElement[]) may make them, with no
            // `new` for this scan to find: what they run when dispatched on (toString) is wanted as for one made here
            foreach (TypeSymbol answered in definition.MadeByExtern()) Made(answered);
        }

        void Touch(TypeSymbol type)
        {
            if (!touched.Add(Definition(type)))
            {
                return;
            }

            if (_compilation.StaticInitializerFor(Definition(type)) is { } initializer)
            {
                Want(initializer);
            }

            // The event loop's drain and tick are called by the host, never by script: a script that
            // queues anything gets them
            if (Definition(type).QualifiedName == "System.EventLoop")
            {
                foreach (MethodSymbol method in Definition(type).Members.OfType<MethodSymbol>())
                {
                    Want(method);
                }
            }
        }

        // What an object of a class this made may run, for every name dispatched on so far
        bool Runs(MethodSymbol method)
            => method.Container is TypeSymbol owner && made.Contains(Definition(owner));

        void Made(TypeSymbol type)
        {
            for (TypeSymbol? at = Definition(type); at is not null; at = at.BaseSymbol is { } next ? Definition(next) : null)
            {
                if (!made.Add(at))
                {
                    return;
                }

                Touch(at);
                foreach ((string, int) shape in dispatched)
                {
                    if (byShape.TryGetValue(shape, out List<MethodSymbol>? same))
                    {
                        foreach (MethodSymbol candidate in same.Where(c => c.Container is TypeSymbol owner && Definition(owner) == at))
                        {
                            Want(candidate);
                        }
                    }
                }
            }
        }

        void Dispatch(MethodSymbol method)
        {
            if (dispatched.Add((method.Name, method.Parameters.Count))
                && byShape.TryGetValue((method.Name, method.Parameters.Count), out List<MethodSymbol>? same))
            {
                foreach (MethodSymbol candidate in same.Where(Runs))
                {
                    Want(candidate);
                }
            }
        }

        foreach (MethodSymbol method in bodies.Keys.Where(isRoot))
        {
            Want(method);
        }

        // The runtime makes exceptions itself: a failed cast, a null, an index out of range
        foreach (ModuleSymbol declared in _compilation.Modules.Values)
        {
            foreach (TypeSymbol type in declared.Types)
            {
                for (TypeSymbol? at = type; at is not null; at = at.BaseSymbol)
                {
                    if (at.QualifiedName == "System.Exception")
                    {
                        Made(type);
                        break;
                    }
                }
            }
        }

        int scanned = 0;
        int delegatesScanned = 0;
        bool dynamicFunctions = false;
        while (true)
        {
            while (queue.Count > 0)
            {
                MethodSymbol method = queue.Dequeue();
                GenerateBody(method, bodies.TryGetValue(method, out BoundBlock? body) ? body : _externValueBodies[method]);
            }

            OptimisePending();

            // What the new functions name: called, made into delegates, constructed, read
            for (; scanned < _module.Functions.Count; scanned++)
            {
                foreach (BytecodeBlock block in _module.Functions[scanned].Blocks)
                {
                    foreach (BytecodeInstruction ip in block.Instructions)
                    {
                        if (ip.Op is Op.DynamicCall or Op.DynamicInvoke) dynamicFunctions = true;
                        if (ip.Op == Op.DynamicCall && ip.SiteTarget is string called) _dynamicNames.Add(called);
                        if (ip.Op == Op.DynamicGet && ip.SiteTarget is string read) _dynamicNames.Add("$get$" + read);
                        if (ip.Op == Op.DynamicSet && ip.SiteTarget is string written) _dynamicNames.Add("$set$" + written);
                        if (ip.Op is Op.DynamicIndexGet or Op.DynamicIndexSet) _dynamicIndices = true;

                        switch (ip.Symbol)
                        {
                            case MethodSymbol named:
                                Want(named);
                                ByName reached = ReachedByName(named, _module.Functions[scanned]);
                                if ((reached & ByName.Methods) != 0) InvokableByName();
                                if ((reached & ByName.Statics) != 0 && !_staticsByName)
                                {
                                    _staticsByName = true;
                                    foreach (MethodSymbol method in StaticsByName()) Want(method);
                                }

                                if ((reached & ByName.Classes) != 0 && !_classesByName)
                                {
                                    _classesByName = true;
                                    foreach (MethodSymbol creator in CreatorsByName()) Want(creator);
                                }
                                // Inside a try a call is an invoke, dispatched all the same
                                if (ip.Op is Op.CallVirt or Op.CallIface || ip.Dispatches)
                                {
                                    Dispatch(named.InstantiatedFrom ?? named);
                                    GenericDispatch(named.InstantiatedFrom ?? named, named.TypeArguments);
                                }

                                break;
                            case TypeSymbol type when ip.Op == Op.New:
                                Made(type);
                                break;
                            case TypeSymbol type:
                                Touch(type);
                                break;
                            case FieldSymbol { Container: TypeSymbol owner }:
                                Touch(owner);
                                break;
                        }

                        // A struct's values are made where its locals start, with no `new`
                        if (ip.Type is { Kind: BytecodeTypeKind.Struct, Aggregate: { } value })
                        {
                            Made(value);
                        }

                        foreach (BytecodeOperand operand in ip.Operands)
                        {
                            if (operand.Symbol is MethodSymbol referenced)
                            {
                                Want(referenced);
                            }
                        }
                    }
                }
            }

            foreach (MethodSymbol entry in DynamicMethods()) Want(entry);
            // The delegates made of methods, once anything is called dynamically (every function then, each once)
            for (; dynamicFunctions && delegatesScanned < _module.Functions.Count; delegatesScanned++)
            {
                foreach (BytecodeInstruction instruction in _module.Functions[delegatesScanned].Blocks.SelectMany(b => b.Instructions))
                {
                    if (instruction.Op == Op.DelegateNew && instruction.Symbol is MethodSymbol target
                        && !_module.DynamicFunctions.ContainsKey(target))
                    {
                        ASLType owner = target.Container is TypeSymbol type && type.Name != Builtins.RootName ? _types.SelfType(type) : _types.Any;
                        List<MethodSymbol> entries = _dynamicGroups.TryGetValue(target, out var group)
                            ? [.. group.Select(m => DynamicEntry(m.Method, m.Owner))] : [DynamicEntry(target, owner)];
                        _module.DynamicFunctions[target] = entries;
                        foreach (MethodSymbol entry in entries) Want(entry);
                    }
                }
            }

            if (queue.Count > 0)
            {
                continue;
            }

            if (_pending.Count == 0)
            {
                break;
            }

            GenerateInstantiations();
        }

        OptimisePending();
        _optimiseLater = null;

        // Small callees copied into their callers, once every function is final
        Inline.Run(_module);
        ReturnFacts.Run(_module);
        ScriptLocals.Run(_module);
    }

    /// <summary>Generates one body, however many functions it turns out to be.</summary>
    /// <param name="method">The method.</param>
    /// <param name="body">Its bound body.</param>
    /// <remarks>An iterator is not one function but four, so it has its own path.</remarks>
    public void GenerateBody(MethodSymbol method, BoundBlock body)
    {
        ArgumentNullException.ThrowIfNull(method);

        if (_compilation.IteratorFor(method.InstantiatedFrom ?? method) is { } info)
        {
            GenerateIteratorMethod(method, body, info);
            return;
        }

        if (_compilation.AsyncFor(method.InstantiatedFrom ?? method) is { } running)
        {
            GenerateAsyncMethod(method, body, running);
            return;
        }

        GenerateMethod(method, body);
    }

    /// <summary>Generates one method.</summary>
    /// <param name="method">The method.</param>
    /// <param name="body">Its bound body.</param>
    /// <returns>The function.</returns>
    public BytecodeFunction GenerateMethod(MethodSymbol method, BoundBlock body)
    {
        ArgumentNullException.ThrowIfNull(method);

        _locals.Clear();
        _refPlaces.Clear();
        _parameterSlots.Clear();
        _capturedFields.Clear();
        _capturedSelf = null;
        _breakTargets.Clear();
        _continueTargets.Clear();
        _finallies.Clear();
        _caught.Clear();
        _async = null;

        // A generated invoke generates with its captures mapped to fields of the receiver, which is
        // what makes a captured local readable after the frame that held it has gone.
        BoundAnonymousMethod? closure = _compilation.ClosureFor(method.InstantiatedFrom ?? method);
        if (closure is not null)
        {
            foreach (BoundCapture capture in closure.Captures)
            {
                _capturedFields[capture.Captured] = capture.Field;
            }

            _capturedSelf = closure.SelfField;
        }

        BytecodeFunction function = _module.AddFunction(method, method.QualifiedName);
        _builder.Begin(function);
        function.ReturnType = TypeOf(method.ReturnType);

        // The receiver is parameter 0 rather than an implicit `self`, so nothing below this point
        // needs a special case for instance methods.
        var owner = method.Container as TypeSymbol;
        bool hasReceiver = owner is not null && !method.IsStatic;
        if (hasReceiver)
        {
            // A struct's method receives the struct's ADDRESS, so `self.n = v` writes the caller's
            // struct — which is what a method on a value type means.
            function.ParameterTypes.Add(TypeOf(_compilation.Types.SelfType(owner!)));
            function.ParameterNames.Add("self");
        }

        foreach (ParameterSymbol parameter in method.Parameters)
        {
            function.ParameterTypes.Add(TypeOf(parameter.Type));
            function.ParameterNames.Add(parameter.Name);
        }

        _builder.Block = function.AddBlock("bb0");
        DeclareParameters(method, hasReceiver);

        // A closure's parameter is one variable with two symbols — the parameter it arrives as and
        // the local the body names. Both point at the slot the parameter was given.
        if (closure is not null)
        {
            int shared = System.Math.Min(closure.ParameterLocals.Count, method.Parameters.Count);
            for (int i = 0; i < shared; i++)
            {
                _locals[closure.ParameterLocals[i]] = _parameterSlots[method.Parameters[i]];
            }
        }

        GenerateBlock(body);
        Finish(function);

        // Every local read that can be one becomes a slot operand, every small constant moves into
        // the instruction that uses it, and a comparison and its branch become one. Each deletes the
        // instruction that used to produce the value.
        if (_optimiseLater != null) _optimiseLater.Add(function);
        else Optimise.Run(function);
        return function;
    }

    private void OptimisePending()
    {
        if (_optimiseLater is not { Count: > 0 } pending) return;
        if (pending.Count < 8) foreach (BytecodeFunction function in pending) Optimise.Run(function);
        else System.Threading.Tasks.Parallel.ForEach(pending, function => Optimise.Run(function));
        pending.Clear();
    }

    /// <summary>Gives each parameter the slot the body writes through.</summary>
    /// <remarks>
    /// A parameter gets a slot because it can be assigned — except a <c>ref</c> or <c>out</c> one,
    /// which IS the caller's slot: the argument passed an address, and the parameter names that
    /// address. Giving it a slot of its own and copying into it makes every write land in the callee's
    /// copy, which is the one thing the keyword exists to stop.
    /// </remarks>
    private void DeclareParameters(MethodSymbol method, bool hasReceiver)
    {
        int index = hasReceiver ? 1 : 0;

        foreach (ParameterSymbol parameter in method.Parameters)
        {
            if (parameter.Mode != ParameterMode.Value)
            {
                _parameterSlots[parameter] = BytecodeOperand.Parameter(index++);
                continue;
            }

            BytecodeOperand slot = _builder.EmitAlloca(TypeOf(parameter.Type));

            // A by-value parameter is the callee's own. For a struct that means COPYING the caller's
            // bytes into this frame's slots — the argument arrived as an address, and without the copy
            // every write in the callee would land in the caller's variable.
            _builder.StoreTo(Place.OfSlot(slot), BytecodeOperand.Parameter(index++), parameter.Type);
            _parameterSlots[parameter] = slot;
        }
    }

    /// <summary>
    /// A local or parameter that lives in a field of the receiver rather than in this frame.
    /// </summary>
    /// <param name="symbol">The captured local or parameter.</param>
    /// <param name="type">What it holds.</param>
    /// <param name="wantAddress">Whether the caller is about to write through it.</param>
    /// <returns>The value, or its address, or nothing when the symbol was not captured.</returns>
    private BytecodeOperand HoistedField(Symbol symbol, BytecodeType type, bool wantAddress)
    {
        if (!_capturedFields.TryGetValue(symbol, out FieldSymbol? field))
        {
            return default;
        }

        return wantAddress
            ? _builder.EmitSymbol(Op.FieldAddr, BytecodeType.Pointer, field, BytecodeOperand.Parameter(0))
            : _builder.EmitSymbol(Op.FieldLoad, type, field, BytecodeOperand.Parameter(0));
    }

    /// <summary>Terminates a block that fell off the end.</summary>
    /// <remarks>
    /// The verifier requires a terminator, and running off the end of a block is a fault worth
    /// catching. What that terminator is depends on the return type: a void method really does just
    /// return, and a value method cannot — the binder has already proved every path returns, so the
    /// fallthrough is genuinely unreachable. Saying so is both honest and what lets an optimiser drop
    /// the block.
    /// </remarks>
    private void Finish(BytecodeFunction function)
    {
        if (!_builder.Live)
        {
            return;
        }

        if (function.ReturnType.IsVoid)
        {
            _builder.EmitReturn(default);
            return;
        }

        _builder.Block!.Instructions.Add(new BytecodeInstruction
        {
            Op = Op.Unreachable,
            Span = _builder.CurrentSpan,
        });
    }

    private void GenerateBlock(BoundBlock? block)
    {
        if (block is null)
        {
            return;
        }

        foreach (BoundStatement statement in block.Statements)
        {
            GenerateStatement(statement);
        }
    }

    private void GenerateStatement(BoundStatement? statement)
    {
        if (statement is null)
        {
            return;
        }

        // Everything emitted below is attributed to this statement unless something nested says
        // otherwise, so a fault at run time can name the line that raised it.
        Span previous = _builder.SetSpan(statement.Span);

        switch (statement)
        {
            case BoundBlock block: GenerateBlock(block); break;
            case BoundLocalDeclaration declaration: GenerateLocalDeclaration(declaration); break;
            case BoundExpressionStatement expression: GenerateExpression(expression.Expression); break;
            case BoundIf branch: GenerateIf(branch); break;
            case BoundWhile loop: GenerateWhile(loop); break;
            case BoundFor loop: GenerateFor(loop); break;
            case BoundForeach loop: GenerateForeach(loop); break;
            case BoundSwitch selection: GenerateSwitch(selection); break;
            case BoundReturn returned: GenerateReturn(returned); break;
            case BoundTry attempt: GenerateTry(attempt); break;
            case BoundThrow thrown: GenerateThrow(thrown); break;

            case BoundYieldReturn yielded: GenerateYieldReturn(yielded); break;

            case BoundYieldBreak when _iteratorDone is { } done:
                LeaveThrough(0);
                _builder.EmitBranch(done);
                break;

            case BoundBreak when _breakTargets.Count > 0:
                LeaveForBreak();
                _builder.EmitBranch(_breakTargets[^1]);
                break;

            case BoundContinue when _continueTargets.Count > 0:
                LeaveForContinue();
                _builder.EmitBranch(_continueTargets[^1]);
                break;

            default:
                break;
        }

        _builder.SetSpan(previous);
    }

    private void GenerateLocalDeclaration(BoundLocalDeclaration declaration)
    {
        foreach (BoundDeclarator declarator in declaration.Declarations)
        {
            LocalSymbol local = declarator.Local;
            BytecodeType type = TypeOf(local.Type);

            // A ref local is no slot of its own: the place it names, every read and write going there
            if (local.IsRef)
            {
                _refPlaces[local] = PlaceOf(declarator.Initializer);
                continue;
            }

            // Inside an iterator the local is already a field: it has to survive the return that
            // every yield performs, and a frame does not.
            if (_capturedFields.ContainsKey(local))
            {
                if (declarator.Initializer is { } hoisted)
                {
                    StoreHoisted(local, type, GenerateExpression(hoisted));
                }

                continue;
            }

            BytecodeOperand slot = _builder.EmitAlloca(type);
            _locals[local] = slot;

            if (declarator.Initializer is { } initializer)
            {
                // Through the place: assigning a struct copies its bytes into this local's slots, and
                // assigning anything else writes one value.
                _builder.StoreTo(Place.OfSlot(slot), GenerateExpression(initializer), local.Type);
            }
            else if (Concrete(local.Type) is AggregateType { Definition.AggregateKind: AggregateKind.Struct } structType)
            {
                // Without an initialiser a frame's slot starts zeroed, which is what `int n;` means.
                // A struct is an object of its own, so `Vec v;` makes one, all zero: a zero word
                // would be a null, and `v.X = 1` would fault.

                TypeSymbol? definition = InstantiatedType(structType) ?? structType.Definition;
                _builder.StoreTo(Place.OfSlot(slot), _builder.EmitSymbol(Op.New, type, definition), local.Type);
            }
        }
    }

    private void GenerateIf(BoundIf statement)
    {
        BytecodeOperand condition = GenerateExpression(statement.Condition);
        BytecodeBlock thenBlock = _builder.NewBlock("if.then");
        BytecodeBlock? elseBlock = statement.ElseBranch is null ? null : _builder.NewBlock("if.else");
        BytecodeBlock endBlock = _builder.NewBlock("if.end");

        _builder.EmitBranchIf(condition, thenBlock, elseBlock ?? endBlock);

        _builder.Block = thenBlock;
        GenerateStatement(statement.ThenBranch);
        _builder.EmitBranch(endBlock);

        if (elseBlock is not null)
        {
            _builder.Block = elseBlock;
            GenerateStatement(statement.ElseBranch);
            _builder.EmitBranch(endBlock);
        }

        _builder.Block = endBlock;
    }

    private void GenerateWhile(BoundWhile statement)
    {
        BytecodeBlock conditionBlock = _builder.NewBlock("loop.cond");
        BytecodeBlock bodyBlock = _builder.NewBlock("loop.body");
        BytecodeBlock endBlock = _builder.NewBlock("loop.end");

        // A `do` runs its body before testing; the only difference between the two is which block the
        // entry branch goes to.
        _builder.EmitBranch(statement.IsDoWhile ? bodyBlock : conditionBlock);

        _builder.Block = conditionBlock;
        _builder.EmitBranchIf(GenerateExpression(statement.Condition), bodyBlock, endBlock);

        _builder.Block = bodyBlock;
        GenerateLoopBody(statement.Body, endBlock, conditionBlock);
        _builder.EmitBranch(conditionBlock);

        _builder.Block = endBlock;
    }

    private void GenerateFor(BoundFor statement)
    {
        GenerateStatement(statement.Initializer);

        BytecodeBlock conditionBlock = _builder.NewBlock("for.cond");
        BytecodeBlock bodyBlock = _builder.NewBlock("for.body");
        BytecodeBlock stepBlock = _builder.NewBlock("for.step");
        BytecodeBlock endBlock = _builder.NewBlock("for.end");

        _builder.EmitBranch(conditionBlock);

        _builder.Block = conditionBlock;
        if (statement.Condition is { } condition)
        {
            _builder.EmitBranchIf(GenerateExpression(condition), bodyBlock, endBlock);
        }
        else
        {
            _builder.EmitBranch(bodyBlock);
        }

        _builder.Block = bodyBlock;

        // `continue` in a `for` runs the step, which is why the step is its own block rather than the
        // tail of the body.
        GenerateLoopBody(statement.Body, endBlock, stepBlock);
        _builder.EmitBranch(stepBlock);

        _builder.Block = stepBlock;
        // A pass's shared loop variables into new boxes first: what the pass's functions captured keeps its value
        foreach (BoundExpression renewal in statement.Renewals)
        {
            GenerateExpression(renewal);
        }

        foreach (BoundExpression increment in statement.Increments)
        {
            GenerateExpression(increment);
        }

        _builder.EmitBranch(conditionBlock);
        _builder.Block = endBlock;
    }

    private void GenerateLoopBody(BoundStatement body, BytecodeBlock breakTo, BytecodeBlock continueTo)
    {
        _breakTargets.Add(breakTo);
        _continueTargets.Add(continueTo);
        GenerateStatement(body);
        _breakTargets.RemoveAt(_breakTargets.Count - 1);
        _continueTargets.RemoveAt(_continueTargets.Count - 1);
    }

    // A case label's number: a literal, an enum member (its value, not 0), either converted
    private static long? LabelValue(BoundExpression label) => label switch
    {
        BoundLiteral { IsNull: false } literal when literal.Type.Kind is not (TypeKind.String or TypeKind.Float or TypeKind.Double) => literal.IntValue,
        BoundEnumMemberAccess member => member.Member.Value,
        BoundConversion { Operand: { } inner } => LabelValue(inner),
        _ => null,
    };

    private void GenerateSwitch(BoundSwitch statement)
    {
        BytecodeOperand value = GenerateExpression(statement.Value);
        BytecodeBlock endBlock = _builder.NewBlock("switch.end");

        var sectionBlocks = new List<BytecodeBlock>(statement.Sections.Count);
        BytecodeBlock defaultBlock = endBlock;

        foreach (BoundSwitchSection section in statement.Sections)
        {
            BytecodeBlock block = _builder.NewBlock("case");
            sectionBlocks.Add(block);
            if (section.HasDefault)
            {
                defaultBlock = block;
            }
        }

        // A string or a real is not a jump table's number: each label compared in turn, as an
        // `if`/`else if` chain would (a string label folded to a number matched nothing)
        // So is a label that is not a number known now (a `const` the binder did not fold)
        bool chained = statement.Value.Type.Kind is TypeKind.String or TypeKind.Float or TypeKind.Double
            || statement.Sections.Any(s => s.Labels.Any(l => LabelValue(l) is null));
        if (_builder.Live && chained)
        {
            bool text = statement.Value.Type.Kind == TypeKind.String;
            bool real = statement.Value.Type.Kind is TypeKind.Float or TypeKind.Double;
            if (statement.Receiver is { } receiver)
            {
                _receivers[receiver] = value;
            }

            for (int i = 0; i < statement.Sections.Count; i++)
            {
                foreach (BoundExpression label in statement.Sections[i].Labels)
                {
                    // A pattern (`case int n when n < 0:`): its test, in order with the constants around it
                    if (label is BoundPatternLabel pattern)
                    {
                        if (pattern.Condition is null)
                        {
                            _builder.EmitBranch(sectionBlocks[i]);
                            _builder.Block = _builder.NewBlock("case.unreached");
                            continue;
                        }

                        BytecodeBlock untried = _builder.NewBlock("case.test");
                        _builder.EmitBranchIf(GenerateExpression(pattern.Condition), sectionBlocks[i], untried);
                        _builder.Block = untried;
                        continue;
                    }

                    BytecodeOperand wanted = GenerateExpression(label);
                    var test = new BytecodeInstruction
                    {
                        Op = text ? Op.StrEq : real ? Op.CmpEqReal : Op.CmpEq,
                        Type = text ? BytecodeType.Bool : TypeOf(statement.Value.Type),
                        Span = _builder.CurrentSpan,
                        Result = _builder.Function!.NextRegister(),
                    };
                    test.Operands.Add(value);
                    test.Operands.Add(wanted);
                    _builder.Block!.Instructions.Add(test);
                    BytecodeBlock next = _builder.NewBlock("case.test");
                    _builder.EmitBranchIf(BytecodeOperand.Register(test.Result), sectionBlocks[i], next);
                    _builder.Block = next;
                }
            }

            _builder.EmitBranch(defaultBlock);
        }
        else if (_builder.Live)
        {
            var instruction = new BytecodeInstruction
            {
                Op = Op.Switch,
                Type = TypeOf(statement.Value.Type),
                Span = _builder.CurrentSpan,
            };

            instruction.Operands.Add(value);
            instruction.Operands.Add(BytecodeOperand.ForBlock(defaultBlock));

            for (int i = 0; i < statement.Sections.Count; i++)
            {
                foreach (BoundExpression label in statement.Sections[i].Labels)
                {
                    // Case labels are constants by definition, so they go in the table rather than
                    // being evaluated — which is the whole reason a switch can be a jump table.
                    instruction.CaseValues.Add(LabelValue(label)!.Value);
                    instruction.CaseTargets.Add(sectionBlocks[i]);
                }
            }

            _builder.Block!.Instructions.Add(instruction);
        }

        _breakTargets.Add(endBlock);
        for (int i = 0; i < statement.Sections.Count; i++)
        {
            _builder.Block = sectionBlocks[i];
            foreach (BoundStatement inner in statement.Sections[i].Statements)
            {
                GenerateStatement(inner);
            }

            // Falling out of a section leaves the switch. There is no implicit fall-through to the
            // next one; a section that wants it branches there itself.
            _builder.EmitBranch(endBlock);
        }

        _breakTargets.RemoveAt(_breakTargets.Count - 1);
        _builder.Block = endBlock;
    }

    private void GenerateReturn(BoundReturn statement)
    {
        // A bare `return;` in an iterator ends the sequence rather than the function; the binder has
        // already refused one with a value.
        if (_iterator is not null)
        {
            if (_iteratorDone is { } done)
            {
                LeaveThrough(0);
                _builder.EmitBranch(done);
            }

            return;
        }

        if (GenerateAsyncReturn(statement))
        {
            return;
        }

        // The value first, then every finally the return leaves, then the return
        BytecodeOperand value = statement.Value is null ? default : GenerateExpression(statement.Value);
        LeaveThrough(0);
        _builder.EmitReturn(value);
    }

    private void GenerateThrow(BoundThrow statement)
    {
        BytecodeOperand value = statement.Value is null ? default : GenerateExpression(statement.Value);
        if (!_builder.Live)
        {
            return;
        }

        var instruction = new BytecodeInstruction { Span = _builder.CurrentSpan };

        // Inside a try, the handler is in THIS frame, so the throw branches to it rather than leaving.
        // `throw;` with no value rethrows what the frame is already holding, and that belongs to the
        // enclosing try — so it leaves, which is what a rethrow means.
        BytecodeBlock? landing = value.IsNone ? null : _builder.CurrentUnwind;

        // `throw;` in a handler with a try around it (in this frame): the exception it is handling, to that try
        if (value.IsNone && _caught.Count > 0 && _builder.CurrentUnwind is { } around)
        {
            value = _caught[^1];
            landing = around;
        }

        if (landing is not null)
        {
            instruction.Op = Op.ThrowTo;
            instruction.Operands.Add(value);
            instruction.Operands.Add(BytecodeOperand.ForBlock(landing));
        }
        else
        {
            instruction.Op = Op.Throw;
            if (!value.IsNone)
            {
                instruction.Operands.Add(value);
            }
        }

        _builder.Block!.Instructions.Add(instruction);
    }

    /// <summary>
    /// Carries an exception past a try that did not handle it.
    /// </summary>
    /// <remarks>
    /// To the try around it when there is one, and out of the frame when there is not. A plain resume
    /// leaves the function, which is right at the outermost try and wrong at every nested one — a
    /// nested throw would leave past a handler that wanted it.
    /// </remarks>
    private void EmitUnwindOnward(BytecodeOperand exception, BytecodeBlock? outerUnwind)
    {
        if (!_builder.Live)
        {
            return;
        }

        var instruction = new BytecodeInstruction { Span = _builder.CurrentSpan };
        if (outerUnwind is not null)
        {
            instruction.Op = Op.ThrowTo;
            instruction.Operands.Add(exception);
            instruction.Operands.Add(BytecodeOperand.ForBlock(outerUnwind));
        }
        else
        {
            instruction.Op = Op.Resume;
            instruction.Operands.Add(exception);
        }

        _builder.Block!.Instructions.Add(instruction);
    }

    private void GenerateTry(BoundTry statement)
    {
        // The try around THIS one, if there is one. An exception this try does not handle belongs to
        // it, and it is in the same frame — so carrying on means branching there, not leaving.
        BytecodeBlock? outerUnwind = _builder.CurrentUnwind;
        BytecodeBlock landingBlock = _builder.NewBlock("catch.land");
        BytecodeBlock endBlock = _builder.NewBlock("try.end");

        // The body runs with the landing pad as its unwind target, so every call inside it — at any
        // depth — becomes an invoke that names it.
        EnterFinally(statement.FinallyBlock, _builder.UnwindDepth);
        _builder.PushUnwind(landingBlock);
        GenerateBlock(statement.Body);
        _builder.PopUnwind();
        ExitFinally(statement.FinallyBlock);

        // A finally has to run on the way out of the normal path too, so it is emitted on every path
        // rather than existing once and being jumped to. That duplication is the same one a compiler
        // without funclets makes: a shared block would need to know which path arrived and where to go
        // back to, which is a second control-flow mechanism for one construct.
        GenerateBlock(statement.FinallyBlock);
        _builder.EmitBranch(endBlock);

        _builder.Block = landingBlock;
        BytecodeOperand exception = _builder.Emit(Op.LandingPad, BytecodeType.Pointer);

        foreach (BoundCatch handler in statement.Catches)
        {
            GenerateCatch(statement, handler, exception, endBlock, outerUnwind);
        }

        // Nothing matched: run the finally, then carry the exception onward. A resume is a terminator,
        // so the block it ends is complete and the verifier is satisfied.
        GenerateBlock(statement.FinallyBlock);
        EmitUnwindOnward(exception, outerUnwind);

        _builder.Block = endBlock;
    }

    private void GenerateCatch(
        BoundTry statement,
        BoundCatch handler,
        BytecodeOperand exception,
        BytecodeBlock endBlock,
        BytecodeBlock? outerUnwind)
    {
        BytecodeBlock handlerBlock = _builder.NewBlock("catch.body");
        BytecodeBlock nextTest = _builder.NewBlock("catch.test");

        if (handler.ExceptionType is AggregateType caught)
        {
            BytecodeOperand matches =
                _builder.EmitSymbol(Op.IsInst, BytecodeType.Bool, caught.Definition, exception);
            _builder.EmitBranchIf(matches, handlerBlock, nextTest);
        }
        else
        {
            // `catch { }` with no type takes everything.
            _builder.EmitBranch(handlerBlock);
        }

        _builder.Block = handlerBlock;
        // In an iterator or an async function the name is a field of the machine, as every local is
        if (handler.Local is { } hoisted && StoreHoisted(hoisted, TypeOf(hoisted.Type), exception))
        {
        }
        else if (handler.Local is { } local)
        {
            BytecodeType type = TypeOf(local.Type);
            BytecodeOperand slot = _builder.EmitAlloca(type);
            _locals[local] = slot;
            _builder.EmitVoid(Op.Store, type, null, exception, slot);
        }

        // A handler that throws still has to run the finally on its way out — `finally` means every
        // path, and a handler raising a more meaningful failure is one of them.
        BytecodeBlock? unwindThroughFinally = null;
        int outside = _builder.UnwindDepth;
        if (statement.FinallyBlock is not null)
        {
            unwindThroughFinally = _builder.NewBlock("finally.unwind");
            _builder.PushUnwind(unwindThroughFinally);
        }

        // A return or break in the handler runs the finally too; a `throw;` in it rethrows this exception
        EnterFinally(statement.FinallyBlock, outside);
        _caught.Add(exception);
        GenerateBlock(handler.Body);
        _caught.RemoveAt(_caught.Count - 1);
        ExitFinally(statement.FinallyBlock);

        if (statement.FinallyBlock is not null)
        {
            _builder.PopUnwind();
            GenerateBlock(statement.FinallyBlock);
        }

        _builder.EmitBranch(endBlock);

        if (unwindThroughFinally is not null)
        {
            _builder.Block = unwindThroughFinally;

            // What the HANDLER threw, not what the try did. A handler that catches one failure and
            // raises a more meaningful one has replaced it, and carrying the old one past the finally
            // would hand the caller the exception it already dealt with.
            BytecodeOperand raised = _builder.Emit(Op.LandingPad, BytecodeType.Pointer);
            GenerateBlock(statement.FinallyBlock);
            EmitUnwindOnward(raised, outerUnwind);
        }

        _builder.Block = nextTest;
    }

    // A generic struct as its instantiation (KeyValue<int, int>, not KeyValue): which of its fields hold
    // references depends on the arguments, and a runtime that lays it out or collects it reads that here
    private BytecodeType TypeOf(ASLType? type)
    {
        BytecodeType made = BytecodeType.Of(type is null ? null : Concrete(type));
        return made.Kind == BytecodeTypeKind.Struct && Concrete(type!) is AggregateType { TypeArguments.Count: > 0 }
            && InstantiatedType(type) is { } instantiated
                ? new BytecodeType(BytecodeTypeKind.Struct, instantiated)
                : made;
    }
}
