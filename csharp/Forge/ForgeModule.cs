#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;
using System.Threading;

namespace ASL.Forge;

using System.Runtime.InteropServices;
using ASL.Bytecode;
using ASL.Runtime;
using ASL.Semantics;

/// <summary>Lowers a module's functions for Forge, each with everything it calls.</summary>
/// <remarks>
/// <para>
/// Forge is ASL's native core: bytecode lowered once into native instructions (a handler, its operands
/// and where it goes next), run over a stack of plain words, with every object on Sweeper, its own
/// heap and collector — nothing of it on the host's heap. The interpreter is what it is checked against:
/// the same program prints the same text and throws the same exceptions on both.
/// </para>
/// <para>
/// A function is lowered the first time it is asked for, and the functions it calls with it: a call is
/// a pointer to the callee's descriptor, reserved before the callee's body is lowered so recursion
/// works. When anything a function reaches cannot be lowered, neither can it, and whatever was lowered
/// on the way is forgotten, so nothing is left pointing at a function that never got its code.
/// </para>
/// <para>
/// Generic methods need nothing of their own: the compiler makes one function per set of type
/// arguments, and each is lowered like any other.
/// </para>
/// <para>
/// Owns every native block it made — code, constants, switch tables, call sites, descriptors — and
/// frees them all when disposed.
/// </para>
/// </remarks>
public sealed unsafe class ForgeModule : IDisposable
{
    // Every module not yet gone, by its number: what a function's descriptor (ForgeCallee.Module) leads back to
    private static readonly Dictionary<int, ForgeModule> Live = [];
    private static int _nextId;

    private readonly Dictionary<MethodSymbol, BytecodeFunction> _bySymbol = [];
    private readonly Dictionary<BytecodeFunction, nint> _callees = [];
    private readonly Dictionary<BytecodeFunction, string> _failed = [];
    private readonly Dictionary<BytecodeFunction, (int Count, string Listing)> _listings = [];
    private readonly List<BytecodeFunction> _order = [];
    private readonly List<nint> _owned = [];
    private readonly BytecodeModule? _module;
    private readonly List<TypeSymbol> _types = [];
    private readonly Dictionary<MethodSymbol, nint> _dispatch = [];
    private readonly Dictionary<MethodSymbol, int> _dispatchCounts = [];
    private readonly Dictionary<TypeSymbol, nint> _places = [];
    // Each type's static fields: a block of words owned by the module, its references the collector's roots
    private readonly Dictionary<TypeSymbol, (nint Words, Dictionary<FieldSymbol, int> Indices, FieldShape[] Shapes, int[] Places)> _statics = [];
    private readonly HashSet<TypeSymbol> _uninitialized = [];
    // Each function by its generic definition and its own name, which carries the type arguments it was
    // made for, each in brackets (BytecodeGenerator.Instantiated): Get in a List<int> is Get<int>. A
    // class's members are its definition's, shared by every instantiation, so this is how an override
    // found in them becomes the function made for the object's own type arguments.
    private readonly Dictionary<(MethodSymbol Definition, string Name), BytecodeFunction> _byName = [];
    // The instantiated classes the module makes objects of, by name and type arguments (for a base)
    private readonly Dictionary<string, TypeSymbol> _instantiations = [];
    private ScriptContext? _context;
    private nint _toStrings;
    private int _toStringCount;
    private bool _typesFound;
    private bool _disposed;
    private readonly Dictionary<nint, BytecodeFunction> _found = [];
    private readonly Dictionary<(string Name, int Arity), BytecodeFunction> _named = [];
    // Each iterator class's $close (null: it has none), by type id: a foreach's end asks it every time
    private readonly Dictionary<int, BytecodeFunction?> _closers = [];
    // The types the module's code knows, by qualified name: what reflection reads a Type's members from
    private readonly Dictionary<string, TypeSymbol> _typesByName = new(StringComparer.Ordinal);
    // The types `typeof` names in the module's code: what reflection knows besides the ones it makes and calls
    private readonly List<TypeSymbol> _typesAsked = [];

    internal List<ArrayType> ArrayCasts { get; } = [];

    /// <summary>
    /// What the module's scripts run in: the host functions their <c>extern</c> calls go to, and where
    /// they print. Made over the compilation by <see cref="InitializeStatics"/> when none was given.
    /// </summary>
    public ScriptContext? Context
    {
        get => _context;
        set
        {
            _context = value;
            ForgeHostCalls.Attach(Id, value);
        }
    }

    /// <summary>Whether each function's lowering is kept as text, for <c>ForgeListing</c>: off unless a
    /// tool asks (<see cref="ASLOptions.Listings"/>), since every script would carry it.</summary>
    public bool KeepListings { get; set; }

    /// <summary>Its owner number (ForgeLimits): what its functions allocate counts against it.</summary>
    internal int Owner { get; private set; }

    /// <summary>Whether it is gone.</summary>
    internal bool IsDisposed => _disposed;

    /// <summary>Its number, which its functions carry (ForgeCallee.Module).</summary>
    internal int Id { get; }

    /// <summary>Lowers functions of a module; calls are resolved against its functions.</summary>
    /// <param name="module">The module, or null to lower single functions that call nothing.</param>
    public ForgeModule(BytecodeModule? module)
    {
        HandlerTables.Start();
        _module = module;
        Id = Interlocked.Increment(ref _nextId);
        Owner = ForgeLimits.Take(0, TimeSpan.Zero);
        lock (Live)
        {
            Live[Id] = this;
        }

        if (module is null)
        {
            return;
        }

        foreach (BytecodeFunction function in module.Functions)
        {
            if (function.Symbol is { } symbol)
            {
                _bySymbol[symbol] = function;
                _byName[(Root(symbol), symbol.Name)] = function;
                if (symbol.Container is TypeSymbol owner)
                {
                    ForgeExceptions.Register(Id, owner);
                }
            }
        }
    }

    /// <summary>Gives back the native memory of a module that was not disposed.</summary>
    ~ForgeModule() => Free();

    /// <summary>Lowers a function, and everything it calls.</summary>
    /// <param name="function">The function.</param>
    /// <param name="reason">Why not, when it is not lowered.</param>
    /// <returns>The function, ready to run, or null.</returns>
    public ForgeFunction? Compile(BytecodeFunction function, out string? reason)
    {
        ArgumentNullException.ThrowIfNull(function);
        ForgeCallee* callee = Prepare(function, out reason);
        if (callee == null)
        {
            return null;
        }

        (int count, string listing) = _listings.GetValueOrDefault(function, (0, string.Empty));
        bool takesNumbers = function.ParameterTypes.All(t => t.IsNumeric);
        bool numbers = takesNumbers
            && (function.ReturnType.IsNumeric || function.ReturnType.Kind == BytecodeTypeKind.Void);
        return new ForgeFunction(this, callee, count, numbers, takesNumbers) { Listing = listing };
    }

    /// <summary>Runs the program's static initializers on Forge, in the compilation's order.</summary>
    /// <param name="compilation">The compilation the module was generated from.</param>
    /// <returns>The types whose initializer could not run here (it uses what the core does not do yet):
    /// code touching their statics is not lowered, so it never reads them uninitialized.</returns>
    public IReadOnlyList<string> InitializeStatics(Compilation compilation)
    {
        ArgumentNullException.ThrowIfNull(compilation);
        Context ??= new ForgeScriptContext(compilation, this);

        if (compilation.BuiltInTypes.TryGetValue(Builtins.TypeHandleName, out TypeSymbol? handle))
        {
            ForgeHandles.Register(this, handle);
        }

        var skipped = new List<string>();
        foreach (MethodSymbol initializer in compilation.StaticInitializers)
        {
            if (Resolve(initializer) is not { } function)
            {
                continue;
            }

            if (Compile(function, out string? reason) is not { } lowered || !lowered.TryRun([], out _))
            {
                if (initializer.Container is TypeSymbol owner)
                {
                    _uninitialized.Add(owner);
                }

                skipped.Add($"{function.Name}: {reason ?? "faulted"}");
            }
        }

        // Then each generic type's, made for the arguments this module uses it with
        foreach (MethodSymbol initializer in _module?.GenericStaticInitializers ?? [])
        {
            if (Resolve(initializer) is { } function && (Compile(function, out string? reason) is not { } lowered || !lowered.TryRun([], out _)))
            {
                skipped.Add($"{function.Name}: {reason ?? "faulted"}");
            }
        }

        return skipped;
    }

    /// <inheritdoc/>
    public void Dispose()
    {
        Free();
        GC.SuppressFinalize(this);
    }

    /// <summary>Every function lowered so far, by name, with its native listing.</summary>
    public IEnumerable<(string Name, string Listing)> Listings()
        => _listings.Select(l => (l.Key.Name, l.Value.Listing));

    /// <summary>Lowers every function of the module now, rather than as each is first called: what lets
    /// a script drop its bytecode, which is far bigger than what Forge runs.</summary>
    /// <param name="dynamicEntries">The ones calls through <c>any</c> enter too, otherwise lowered when one is first made.</param>
    internal void LowerAll(bool dynamicEntries = false)
    {
        if (_module is null)
        {
            return;
        }

        FindTypes();
        foreach (BytecodeFunction function in _module.Functions.ToList())
        {
            if (dynamicEntries || !IsDynamicEntry(function)) Prepare(function, out _);
        }
    }

    internal bool IsDynamicEntry(BytecodeFunction function)
        => function.Symbol is { } symbol && _module?.DynamicParameters.ContainsKey(symbol) == true;

    /// <summary>The module of this number, while it is not gone.</summary>
    internal static ForgeModule? Of(int id)
    {
        lock (Live)
        {
            return Live.GetValueOrDefault(id);
        }
    }

    /// <summary>Sets what the module's script may spend.</summary>
    /// <param name="memory">Bytes it may hold, 0 for none of its own.</param>
    /// <param name="time">How long one call into it may run, zero for no limit.</param>
    internal void Limit(long memory, TimeSpan time)
    {
        ForgeEventLoop.Forget(Owner);
        ForgeLibrary.ForgetSharedValues(Owner);
        ForgeLimits.Give(Owner);
        Owner = ForgeLimits.Take(memory, time);
    }

    /// <summary>Asks the module's running code to stop.</summary>
    internal void Cancel() => ForgeLimits.Cancel(Owner);

    /// <summary>How long a call into the module may run from its next call on.</summary>
    internal void SetTimeLimit(TimeSpan time) => ForgeLimits.SetTime(Owner, time);

    internal BytecodeFunction? DynamicFunction(MethodSymbol method, ulong* given)
        => _module?.DynamicFunctions.TryGetValue(method, out List<MethodSymbol>? entries) == true ? DynamicOverload(entries, given) : null;

    internal bool IsDynamicDelegate(BytecodeFunction function)
        => function.Symbol is { } method && _module?.DynamicDelegates.Contains(method) == true;

    internal BytecodeFunction? DynamicMethod(TypeSymbol type, string name, ulong* given)
        => _module?.DynamicMethods.TryGetValue((type, name), out List<MethodSymbol>? entries) == true ? DynamicOverload(entries, given) : null;

    /// <summary>System.Arrays's function of a name for an array held in an any; <paramref name="given"/> the array first,
    /// then the arguments.</summary>
    internal BytecodeFunction? DynamicArrayMethod(string name, ulong* given)
        => _module?.DynamicArrayMethods.TryGetValue(name, out List<MethodSymbol>? entries) == true ? DynamicOverload(entries, given) : null;

    /// <summary>System.Types's function of a name for a Type held in an any; <paramref name="given"/> the type first, then
    /// the arguments.</summary>
    internal BytecodeFunction? DynamicTypeMethod(string name, ulong* given)
        => _module?.DynamicTypeMethods.TryGetValue(name, out List<MethodSymbol>? entries) == true ? DynamicOverload(entries, given) : null;

    /// <summary>Where a static field lives (a plain struct: the first of its values), and the width it is stored at; null
    /// when the type has no such field.</summary>
    /// <remarks>
    /// One block per declaring type: statics are not inherited,
    /// and a generic type's are its definition's.
    /// </remarks>
    internal ulong* StaticWord(FieldSymbol field, out FieldShape shape)
    {
        shape = FieldShape.Full;
        if (field.Container is not TypeSymbol owner || _uninitialized.Contains(owner))
        {
            return null;
        }

        if (!_statics.TryGetValue(owner, out var block))
        {
            var indices = new Dictionary<FieldSymbol, int>();
            var shapes = new List<FieldShape>();
            var references = new List<int>();
            var places = new List<int>();

            // A word before them all: a pointer to a struct is to the word before its values
            int size = 1;
            foreach (FieldSymbol member in owner.Members.OfType<FieldSymbol>())
            {
                if (!member.IsStatic)
                {
                    continue;
                }

                // What holds a reference is a root: an object, a string, an array, a box, what a plain struct's own words
                // hold, and any other struct, whose static word is its object on the heap
                BytecodeType type = BytecodeType.Of(member.Type);
                TypeSymbol? plain = RuntimeLayout.PlainStruct(member.Type);
                if (plain is not null)
                {
                    references.AddRange(ForgeStructStorage.Of(plain).References.Select(r => size + r - 1));
                }
                else if (type.Kind is BytecodeTypeKind.Ptr or BytecodeTypeKind.Struct)
                {
                    references.Add(size);
                }

                indices[member] = shapes.Count;
                shapes.Add(Widths.ShapeOf(type));
                places.Add(size);
                size += plain is null ? 1 : ForgeCells.WordsOf(RuntimeLayout.Of(plain).Bytes);
            }

            var words = (ulong*)Allocate(size * sizeof(ulong));
            var referenceIndices = (int*)Allocate(Math.Max(references.Count, 1) * sizeof(int));
            for (int i = 0; i < references.Count; i++)
            {
                referenceIndices[i] = references[i];
            }

            Sweeper.AddRoots(words, referenceIndices, references.Count);
            block = ((nint)words, indices, [.. shapes], [.. places]);
            _statics[owner] = block;
        }

        if (!block.Indices.TryGetValue(field, out int index))
        {
            return null;
        }

        shape = block.Shapes[index];
        return (ulong*)block.Words + block.Places[index];
    }

    /// <summary>The place of each value of a plain struct in memory (<see cref="RuntimeLayout.Values"/>), for code that keeps
    /// them a word each.</summary>
    internal int* PlacesOf(TypeSymbol plain)
    {
        if (_places.TryGetValue(plain, out nint known)) return (int*)known;
        int[] places = [.. RuntimeLayout.Of(plain).Values()];
        var made = (int*)Allocate(places.Length * sizeof(int));
        for (int i = 0; i < places.Length; i++) made[i] = places[i];
        _places[plain] = (nint)made;
        return made;
    }

    /// <summary>The function a call names, or null when it has none here (an intrinsic, an extern).</summary>
    internal BytecodeFunction? Resolve(MethodSymbol symbol) => _bySymbol.GetValueOrDefault(symbol);

    /// <summary>A function's descriptor, lowering it first when it has not been; null when it cannot be.</summary>
    internal ForgeCallee* Prepare(BytecodeFunction function, out string? reason)
    {
        ObjectDisposedException.ThrowIf(_disposed, this);
        if (_failed.TryGetValue(function, out string? failed))
        {
            reason = failed;
            return null;
        }

        // Lowered already, or being lowered further up this call (recursion): its descriptor
        if (_callees.TryGetValue(function, out nint existing))
        {
            reason = null;
            return (ForgeCallee*)existing;
        }

        var callee = (ForgeCallee*)Allocate(sizeof(ForgeCallee));
        _callees[function] = (nint)callee;
        int started = _order.Count;
        _order.Add(function);

        if (!ForgeCompiler.Lower(function, this, callee, out reason, out int count, out string listing))
        {
            // Everything lowered since this one began may point at it: forget them too
            for (int i = _order.Count - 1; i >= started; i--)
            {
                _callees.Remove(_order[i]);
                _listings.Remove(_order[i]);
            }

            _order.RemoveRange(started, _order.Count - started);
            _failed[function] = reason ?? "cannot be lowered";
            return null;
        }

        _listings[function] = (count, listing);
        ForgeCompiled.Attach(this, callee, count);
        return callee;
    }

    /// <summary>Whether a value is the address of something the module made (a string constant, a type
    /// handle): a reference, never to be read as a number.</summary>
    internal bool Owns(ulong value) => _owned.Contains((nint)value);

    /// <summary>How many instructions a lowered function has (0 when it is not lowered).</summary>
    internal int CountOf(BytecodeFunction function) => _listings.TryGetValue(function, out var listed) ? listed.Count : 0;

    /// <summary>Every function lowered so far, with its descriptor.</summary>
    internal IEnumerable<(BytecodeFunction Function, nint Callee)> Lowered() => _order.Select(f => (f, _callees[f]));

    /// <summary>The function a descriptor was lowered from, or null.</summary>
    internal BytecodeFunction? FunctionOf(ForgeCallee* callee)
    {
        // Found once a descriptor: a function held in an `any` is called through here again and again
        lock (_found)
        {
            if (_found.TryGetValue((nint)callee, out BytecodeFunction? known))
            {
                return known;
            }

            foreach ((BytecodeFunction function, nint descriptor) in _callees)
            {
                if (descriptor == (nint)callee)
                {
                    _found[descriptor] = function;
                    return function;
                }
            }

            return null;
        }
    }

    /// <summary>A type by its qualified name, as a <c>Type</c> names it: one the module makes objects of, one its functions
    /// belong to, or a base or interface of either; null when the module knows none.</summary>
    internal TypeSymbol? TypeNamed(string qualifiedName)
    {
        lock (_typesByName)
        {
            if (_typesByName.Count == 0)
            {
                FindTypes();
                foreach (TypeSymbol type in _types.ToArray()) Know(type);
                foreach (TypeSymbol type in _typesAsked) Know(type);
                foreach (BytecodeFunction function in _module?.Functions ?? [])
                {
                    if (function.Symbol?.Container is TypeSymbol owner) Know(owner);
                }
            }

            return _typesByName.GetValueOrDefault(qualifiedName);
        }

        void Know(TypeSymbol type)
        {
            TypeSymbol definition = type.InstantiatedFrom ?? type;
            if (!_typesByName.TryAdd(definition.QualifiedName, definition)) return;
            if (definition.BaseType is AggregateType { Definition: { } parent }) Know(parent);
            foreach (ASLType implemented in definition.Interfaces)
            {
                if (implemented is AggregateType { Definition: { } contract }) Know(contract);
            }
        }
    }

    /// <summary>The classes reflection can make: those whose <c>$create</c> the module has.</summary>
    internal IEnumerable<TypeSymbol> Creatable()
        => (_module?.Functions ?? []).Where(function => function.Symbol is { Name: Binder.CreateFunction, IsStatic: true })
            .Select(function => function.Symbol!.Container).OfType<TypeSymbol>();

    /// <summary>The <c>$close</c> of an iterator of this class (its type id), or null when it has none.</summary>
    internal BytecodeFunction? CloserOf(int type)
    {
        lock (_closers)
        {
            if (!_closers.TryGetValue(type, out BytecodeFunction? closer))
            {
                // A generic's instantiation keeps its methods under the generic's name, the type's arguments last
                TypeSymbol symbol = ForgeTypes.TypeOf(type);
                string qualified = symbol.QualifiedName;
                string name = symbol.InstantiatedFrom is { } generic && qualified.StartsWith(generic.QualifiedName, StringComparison.Ordinal)
                    ? generic.QualifiedName + ".$close" + qualified[generic.QualifiedName.Length..]
                    : qualified + ".$close";
                _closers[type] = closer = FunctionNamed(name, 1);
            }

            return closer;
        }
    }

    /// <summary>A function by its qualified name and how many it takes (an object counted): what a method called on an
    /// <c>any</c> is found as; null when this module has none.</summary>
    internal BytecodeFunction? FunctionNamed(string name, int arity)
    {
        lock (_named)
        {
            if (_named.Count == 0 && _module is not null)
            {
                foreach (BytecodeFunction function in _module.Functions)
                {
                    _named.TryAdd((function.Name, function.ParameterTypes.Count), function);
                }
            }

            return _named.GetValueOrDefault((name, arity));
        }
    }

    /// <summary>A class's id, carried in each of its objects' headers (ForgeTypes).</summary>
    internal int TypeId(TypeSymbol type)
    {
        int id = ForgeTypes.Id(type);
        if (!_types.Contains(type))
        {
            _types.Add(type);
            _instantiations.TryAdd(Key(type), type);
        }

        return id;
    }

    /// <summary>
    /// A virtual or interface method's callee for each class the module makes objects of, indexed by
    /// type id (null where a class has none, or its override cannot be lowered): what a virtual call
    /// looks its callee up in.
    /// </summary>
    /// <remarks>
    /// Found as the interpreter finds it (Interpreter.ResolveVirtual): up from the object's class, the
    /// first method of the same name and signature that has a body. Every class any function creates
    /// with `new` is a type an object can have, so the table is complete for anything a run makes.
    /// </remarks>
    internal ForgeCallee** DispatchTable(MethodSymbol declared, out int count)
    {
        FindTypes();
        if (_dispatch.TryGetValue(declared, out nint made))
        {
            count = _dispatchCounts[declared];
            return (ForgeCallee**)made;
        }

        count = ForgeTypes.Count;
        var table = (ForgeCallee**)Allocate(count * sizeof(nint));
        _dispatch[declared] = (nint)table;
        _dispatchCounts[declared] = count;
        foreach (TypeSymbol type in _types.ToArray())
        {
            int id = ForgeTypes.Id(type);
            if (id < count && Override(type, declared) is { } function)
            {
                table[id] = Prepare(function, out _);
            }
        }

        return table;
    }

    /// <summary>
    /// Each class's own ToString (a method of that name with no parameters and a body, up the class's
    /// chain, as the interpreter's FindToString finds it), by class id: what turning an object into
    /// text calls before describing it as json.
    /// </summary>
    internal ForgeCallee** ToStringTable(out int count)
    {
        FindTypes();
        count = ForgeTypes.Count;
        if (_toStrings != 0)
        {
            count = _toStringCount;
            return (ForgeCallee**)_toStrings;
        }

        var table = (ForgeCallee**)Allocate(count * sizeof(nint));
        _toStrings = (nint)table;
        _toStringCount = count;
        foreach (TypeSymbol type in _types.ToArray())
        {
            int id = ForgeTypes.Id(type);
            if (id < count && OwnToString(type) is { } function)
            {
                table[id] = Prepare(function, out _);
            }
        }

        return table;
    }

    /// <summary>A zeroed native block, freed with the module.</summary>
    internal void* Allocate(int bytes)
    {
        void* block = NativeMemory.AlignedAlloc((nuint)Math.Max(bytes, 8), 64);
        NativeMemory.Clear(block, (nuint)Math.Max(bytes, 8));
        _owned.Add((nint)block);
        return block;
    }

    private BytecodeFunction? DynamicOverload(List<MethodSymbol> entries, ulong* given)
    {
        MethodSymbol found = entries[0];
        int best = int.MaxValue;
        foreach (MethodSymbol entry in entries)
        {
            int score = ForgeDynamicCalls.Applicability(_module!.DynamicParameters[entry], given);
            if (score < best) { best = score; found = entry; }
        }
        return Resolve(found);
    }

    private BytecodeFunction? OwnToString(TypeSymbol type)
    {
        for (TypeSymbol? current = type; current is not null; current = current.BaseSymbol)
        {
            foreach (Symbol member in (current.InstantiatedFrom ?? current).Members)
            {
                if (member is MethodSymbol { Parameters.Count: 0, Intrinsic: Intrinsic.None } candidate
                    && string.Equals(candidate.Name, "toString", StringComparison.Ordinal))
                {
                    string name = candidate.Name + string.Concat(current.TypeArguments.Select(a => "<" + a + ">"));
                    return _byName.GetValueOrDefault((Root(candidate), name)) ?? Resolve(candidate);
                }
            }
        }

        return null;
    }

    // The function an object of this class runs for a virtual call, found as the interpreter finds it
    // (up from the class, the first method of the same name and signature with a body), then taken in
    // the instantiation made for the class's own type arguments
    internal BytecodeFunction? Override(TypeSymbol type, MethodSymbol declared)
    {
        MethodSymbol wanted = Root(declared);
        TypeSymbol? current = type;
        for (int depth = 0; current is not null && depth < 64; depth++)
        {
            TypeSymbol definition = current.InstantiatedFrom ?? current;
            foreach (Symbol member in definition.Members)
            {
                // A class's own `CompareTo(Pet other)` is its natural order, whatever it names its type
                if (member is not MethodSymbol candidate
                    || !string.Equals(candidate.Name, wanted.Name, StringComparison.Ordinal)
                    || (!Implementations.Writes(Root(candidate), wanted, definition)
                        && !(wanted.Intrinsic == Intrinsic.CompareTo && candidate.Parameters.Count == 1
                            && candidate.Parameters[0].Type.IsReferenceType && !candidate.IsStatic)))
                {
                    continue;
                }

                string name = candidate.Name + string.Concat(current.TypeArguments.Concat(declared.TypeArguments).Select(a => "<" + a + ">"));
                if (_byName.TryGetValue((Root(candidate), name), out BytecodeFunction? made))
                {
                    return made;
                }

                if (current.TypeArguments.Count == 0 && Resolve(candidate) is { } plain)
                {
                    return plain;
                }
            }

            current = current.BaseType is AggregateType parent
                ? _instantiations.GetValueOrDefault(Key(parent)) ?? (parent.TypeArguments.Count == 0 ? parent.Definition : null)
                : null;
        }

        return null;
    }

    private static MethodSymbol Root(MethodSymbol method)
    {
        while (method.InstantiatedFrom is { } from)
        {
            method = from;
        }

        return method;
    }

    private static string Key(TypeSymbol type)
        => (type.InstantiatedFrom ?? type).QualifiedName + "<" + string.Join(",", type.TypeArguments) + ">";

    private static string Key(AggregateType type)
        => type.Definition.QualifiedName + "<" + string.Join(",", type.TypeArguments) + ">";

    // Every class the module's code makes objects of, given ids up front so dispatch tables cover them all
    private void FindTypes()
    {
        if (_typesFound || _module is null)
        {
            _typesFound = true;
            return;
        }

        _typesFound = true;
        // A constructed base supplies inherited dispatch targets even when only its subclass is allocated.
        foreach (TypeSymbol type in _module.ConstructedBases) TypeId(type);
        foreach (BytecodeFunction function in _module.Functions)
        {
            foreach (BytecodeBlock block in function.Blocks)
            {
                if (block is { Code.Length: 0, Instructions.Count: > 0 })
                {
                    block.Freeze();
                }

                foreach (BytecodeInstruction ip in block.Code)
                {
                    // A delegate can reuse a type ID released by an earlier script. Register it before
                    // any cast table snapshots that vacant slot as a failed type check.
                    if (ip.Op == Op.DelegateNew && ip.DeclaredType is AggregateType { Definition: { AggregateKind: AggregateKind.Delegate } handler })
                    {
                        TypeId(handler);
                    }

                    if (ip.Op == Op.New && ip.Symbol is TypeSymbol { AggregateKind: AggregateKind.Class or AggregateKind.Struct } type)
                    {
                        TypeId(type);
                    }
                    else if (ip.Type is { Kind: BytecodeTypeKind.Struct, Aggregate: { } structType })
                    {
                        // A struct's values are objects too, made where its locals start
                        TypeId(structType);
                    }
                    else if (ip.Op == Op.TypeHandle && ip.Symbol is TypeSymbol asked)
                    {
                        // A type only asked about (`typeof(Spot).isStruct()`): known by name for reflection
                        _typesAsked.Add(asked);
                    }
                    else if (ip.Symbol is MethodSymbol called)
                    {
                        // An extern's answer may be an object it made (TOML.parse's TomlTable): numbered now, so the
                        // tables built from these ids (its own toString) cover it
                        foreach (TypeSymbol made in called.MadeByExtern()) TypeId(made);
                    }
                }
            }
        }
    }

    private void Free()
    {
        if (_disposed)
        {
            return;
        }

        _disposed = true;
        lock (Live)
        {
            Live.Remove(Id);
        }


        ForgeEventLoop.Forget(Owner);
        ForgeLibrary.ForgetSharedValues(Owner);
        ForgeLimits.Give(Owner);
        Owner = 0;
        ForgeExceptions.Forget(Id);
        ForgeCasts.Forget(Id);
        ForgeHandles.Forget(Id);
        ForgeHostCalls.Forget(Id);
        ForgeDynamic.Forget(Id);
        ForgeDynamicCalls.Forget(Id);
        foreach (var block in _statics.Values)
        {
            Sweeper.RemoveRoots((ulong*)block.Words);
        }

        foreach (nint block in _owned)
        {
            NativeMemory.AlignedFree((void*)block);
        }

        _owned.Clear();
    }
}
