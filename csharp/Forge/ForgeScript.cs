#nullable enable
using System;
using System.Buffers;
using System.Collections.Generic;

namespace ASL.Forge;

using System.Runtime.CompilerServices;
using ASL.Bytecode;
using ASL.Runtime;
using ASL.Semantics;

/// <summary>A script on Forge: what <see cref="ASLScript.Forge(string, ASLOptions?)"/> gives.</summary>
/// <remarks>
/// Lowered as it is called: a function and everything it reaches the first time it is asked for.
/// The static initializers run when the script is made.
/// </remarks>
internal sealed unsafe class ForgeScript : ASLScript
{
    private readonly ForgeModule _forge;

    private readonly ForgeScriptContext _context;
    private readonly BytecodeFunction? _tick;

    // The program it was made from with others (they share its compilation and bytecode), or null when alone
    private readonly ASLProgram? _program;

    // Shared by this script's instances under ForgeGate. Cache only metadata and omitted literals.
    private Dictionary<(TypeSymbol Type, string Name, int Arity), BytecodeFunction>? _methods;
    private Dictionary<(TypeSymbol? Type, string Name, int Count, int First),
        (BytecodeFunction Function, object?[] Defaults)>? _defaults;

    /// <inheritdoc/>
    public override ScriptContext Context => _context;

    /// <summary>The module the script is lowered in.</summary>
    internal ForgeModule Lowered => _forge;

    /// <summary>The owner its objects are held under, and whether it is gone.</summary>
    internal int Owner => _forge.Owner;

    internal bool IsDisposed => _forge.IsDisposed;

    public ForgeScript(Compilation compilation, BytecodeModule module, IEnumerable<string> files, ASLOptions options, ASLProgram? program = null)
        : base(compilation, module, files)
    {
        _program = program;
        using ForgeGate.Hold gate = ForgeGate.Enter();
        _forge = new ForgeModule(module) { KeepListings = options.Listings };
        _forge.Limit(options.MemoryLimit, options.TimeLimit);

        // Every class the runtime may make by name (an InvalidCastException for a failed cast, a
        // NullReferenceException), whether or not the script's code reaches its constructor
        // A worker may be linking another image and materializing more shared library types.
        // Observe complete declarations under the same lock the catalog uses to publish them.
        lock (compilation.Library ?? compilation)
        {
            foreach (ModuleSymbol declared in compilation.Modules.Values)
            {
                foreach (TypeSymbol type in declared.Types)
                {
                    if (type.AggregateKind == AggregateKind.Class)
                    {
                        ForgeExceptions.Register(_forge.Id, type);

                        // An exception the runtime makes has no `new` for the type scan to find: numbered
                        // now, before any catch or cast table is built, so those tables cover it
                        if (IsException(type))
                        {
                            _forge.TypeId(type);
                        }
                    }
                }
            }
        }

        _context = new ForgeScriptContext(compilation, _forge);
        if (options.Output is { } output)
        {
            _context.Output = output;
        }

        _forge.Context = _context;
        options.Foreign?.BindTo(_context);
        FetchHost.Bind(_context.Host, options.ApprovedDomains);

        // The script's event loop, when it has one: drained after each call into it (ForgeEventLoop),
        // ticked by the host (RunEventLoop). Found before the statics run, which may queue work already
        if (Find("System.EventLoop.drain", 0) is { } drain && _forge.Prepare(drain, out _) is var drainer && drainer != null)
        {
            ForgeEventLoop.Register(_forge.Owner, drainer);
        }

        _tick = Find("System.EventLoop.tick", 0);
        _forge.InitializeStatics(compilation);

        // Made with others: the program lets go of what they share once every one is made
        if (program != null)
        {
            return;
        }

        // The bytecode is made and the statics are set: what only compiling needed can go. And unless a
        // tool wants it, the bytecode too, once Forge has lowered all of it
        compilation.Release();
        if (!options.KeepBytecode)
        {
            _forge.LowerAll();
            foreach (BytecodeFunction function in module.Functions)
            {
                if (!_forge.IsDynamicEntry(function)) function.ReleaseCode();
            }
        }
    }

    /// <inheritdoc/>
    public override double SharedValue(int id) => ForgeLibrary.SharedValueOf(_forge.Owner, id);

    public override long MemoryHeld => ForgeLimits.HeldBy(_forge.Owner);

    /// <inheritdoc/>
    public override void AnimationEnded(int callback, bool finished) => ForgeLibrary.SharedCallbackFor(_forge.Owner, callback, finished);

    /// <inheritdoc/>
    public override void Cancel() => _forge.Cancel();

    /// <inheritdoc/>
    public override void SetTimeLimit(TimeSpan time) => _forge.SetTimeLimit(time);

    /// <inheritdoc/>
    public override long RunEventLoop() => _tick is null ? -1 : Invoke(_tick, null, []) is long wait ? wait : -1;

    /// <inheritdoc/>
    public override object? Call(string qualifiedName, params object?[] arguments)
    {
        using ForgeGate.Hold gate = ForgeGate.Enter();
        object?[] passed = arguments ?? [];
        (BytecodeFunction function, object?[] defaults) = WithDefaults(qualifiedName, passed.Length, 0)
            ?? throw new ArgumentException($"the script has no '{qualifiedName}' taking {passed.Length} argument{(passed.Length == 1 ? "" : "s")}", nameof(qualifiedName));
        return Invoke(function, null, passed, defaults);
    }

    /// <inheritdoc/>
    public override void Prepare()
    {
        foreach (BytecodeFunction function in Module.Functions)
        {
            if (function.Symbol?.File is { } file && IsScriptFile(file.Name))
            {
                _forge.Prepare(function, out _);
            }
        }
    }

    /// <inheritdoc/>
    public override Func<TResult> Function<TResult>(string name)
    {
        if (Typed(name, [], typeof(TResult)) is not { } callee)
        {
            return base.Function<TResult>(name);
        }

        return () => Result<TResult>(Run((ForgeCallee*)callee, []));
    }

    /// <inheritdoc/>
    public override Func<T1, TResult> Function<T1, TResult>(string name)
    {
        if (Typed(name, [typeof(T1)], typeof(TResult)) is not { } callee)
        {
            return base.Function<T1, TResult>(name);
        }

        return a =>
        {
            Span<ulong> words = [Word(a)];
            return Result<TResult>(Run((ForgeCallee*)callee, words));
        };
    }

    /// <inheritdoc/>
    public override Func<T1, T2, TResult> Function<T1, T2, TResult>(string name)
    {
        if (Typed(name, [typeof(T1), typeof(T2)], typeof(TResult)) is not { } callee)
        {
            return base.Function<T1, T2, TResult>(name);
        }

        return (a, b) =>
        {
            Span<ulong> words = [Word(a), Word(b)];
            return Result<TResult>(Run((ForgeCallee*)callee, words));
        };
    }

    /// <inheritdoc/>
    public override Func<T1, T2, T3, TResult> Function<T1, T2, T3, TResult>(string name)
    {
        if (Typed(name, [typeof(T1), typeof(T2), typeof(T3)], typeof(TResult)) is not { } callee)
        {
            return base.Function<T1, T2, T3, TResult>(name);
        }

        return (a, b, c) =>
        {
            Span<ulong> words = [Word(a), Word(b), Word(c)];
            return Result<TResult>(Run((ForgeCallee*)callee, words));
        };
    }

    /// <inheritdoc/>
    public override Func<T1, T2, T3, T4, TResult> Function<T1, T2, T3, T4, TResult>(string name)
    {
        if (Typed(name, [typeof(T1), typeof(T2), typeof(T3), typeof(T4)], typeof(TResult)) is not { } callee)
        {
            return base.Function<T1, T2, T3, T4, TResult>(name);
        }

        return (a, b, c, d) =>
        {
            Span<ulong> words = [Word(a), Word(b), Word(c), Word(d)];
            return Result<TResult>(Run((ForgeCallee*)callee, words));
        };
    }

    /// <inheritdoc/>
    public override ASLInstance Create(string typeName, params object?[] arguments)
    {
        using ForgeGate.Hold gate = ForgeGate.Enter();
        TypeSymbol type = Compilation.FindType(typeName)
            ?? throw new ArgumentException($"the script declares no type '{typeName}'", nameof(typeName));
        if (type.TypeParameters.Count > 0 && type.InstantiatedFrom is null)
        {
            throw new NotSupportedException($"'{typeName}' is generic: the host makes one through a function of the script that names its types");
        }

        object?[] passed = arguments ?? [];
        ulong* made = ForgeStructs.Make(ForgeStack.Calling, type);
        var instance = new ForgeInstance(made, this);

        // The field initialisers, base class first, as `new` runs them: the constructor sees the declared values
        var chain = new List<TypeSymbol>();
        for (TypeSymbol? link = type; link is not null; link = link.BaseSymbol)
        {
            chain.Add(link);
        }

        for (int i = chain.Count - 1; i >= 0; i--)
        {
            if (Find(chain[i].QualifiedName + ".$init", 1) is { } init)
            {
                Invoke(init, instance, []);
            }
        }

        // A constructor is a method named after its type, taking its object first
        if (WithDefaults(type.QualifiedName + "." + type.Name, passed.Length, 1) is var (constructor, defaults))
        {
            Invoke(constructor, instance, passed, defaults);
        }
        else if (passed.Length > 0)
        {
            throw new ArgumentException($"'{typeName}' has no constructor taking {passed.Length} argument{(passed.Length == 1 ? "" : "s")}", nameof(arguments));
        }

        return instance;
    }

    /// <summary>Lowers every function now (a program's scripts, before their bytecode goes).</summary>
    internal void LowerAll() => _forge.LowerAll();

    /// <summary>Whether a function is called by name through an <c>any</c>, so its bytecode stays.</summary>
    internal bool IsDynamicEntry(BytecodeFunction function) => _forge.IsDynamicEntry(function);

    internal BytecodeFunction? FindFunction(string qualifiedName, int arity) => Find(qualifiedName, arity);

    /// <summary>Finds the nearest declaration, matching the full method name even for a generic type.</summary>
    internal BytecodeFunction? FindMethod(TypeSymbol? type, string member, int arity)
    {
        if (type is null)
        {
            return null;
        }

        var key = (type, member, arity);
        if (_methods != null && _methods.TryGetValue(key, out BytecodeFunction? cached))
        {
            return cached;
        }

        for (TypeSymbol? at = type; at is not null; at = at.BaseSymbol)
        {
            // A generic's instantiation keeps its methods under the generic's name, the type's arguments last:
            // `List<int>`'s get is `List.get<int>`
            string name = at.InstantiatedFrom is { } generic && at.QualifiedName.StartsWith(generic.QualifiedName, StringComparison.Ordinal)
                ? generic.QualifiedName + "." + member + at.QualifiedName[generic.QualifiedName.Length..]
                : at.QualifiedName + "." + member;
            foreach (BytecodeFunction function in Module.Functions)
            {
                if (function.Name == name && function.ParameterTypes.Count == arity)
                {
                    (_methods ??= new())[key] = function;
                    return function;
                }
            }
        }

        return null;
    }

    /// <summary>Prefers an exact arity, then the shortest suffix of literal defaults or empty rest arguments.</summary>
    /// <param name="name">The qualified function name or instance member.</param>
    /// <param name="count">Number of arguments supplied by the host.</param>
    /// <param name="first">1 for a method or constructor whose object comes first, otherwise 0.</param>
    /// <param name="type">The type for virtual lookup. Constructors use their qualified name.</param>
    internal (BytecodeFunction Function, object?[] Defaults)? WithDefaults(string name, int count, int first, TypeSymbol? type = null)
    {
        BytecodeFunction? Lookup(int arity) => type is null ? Find(name, arity) : FindMethod(type, name, arity);

        // Remember only successful resolutions. A failed overload search can visit up to 16 arities.
        var key = (type, name, count, first);
        if (_defaults != null && _defaults.TryGetValue(key, out var cached))
        {
            return cached;
        }

        if (Lookup(count + first) is { } exact)
        {
            return (exact, []);
        }

        for (int more = 1; more <= 16; more++)
        {
            if (Lookup(count + first + more) is not { Symbol.Parameters: { } parameters } function || parameters.Count < count + more)
            {
                continue;
            }

            var defaults = new object?[more];
            bool given = true;
            for (int i = 0; i < more && given; i++)
            {
                ParameterSymbol parameter = parameters[count + i];
                if (parameter.IsVarargs)
                {
                    defaults[i] = Array.Empty<object>();
                }
                else
                {
                    given = parameter.DefaultValue is { } fallback && Constant(fallback, out defaults[i]);
                }
            }

            if (given)
            {
                (_defaults ??= new())[key] = (function, defaults);
                return (function, defaults);
            }
        }

        return null;
    }

    /// <summary>Runs a function: its object (for a method) and arguments made into words, its result read back.</summary>
    internal object? Invoke(BytecodeFunction function, ForgeInstance? self, object?[] arguments, ReadOnlySpan<object?> defaults = default)
    {
        using ForgeGate.Hold gate = ForgeGate.Enter();
        ForgeCallee* callee = _forge.Prepare(function, out string? reason);
        if (callee == null)
        {
            throw new NotSupportedException($"Forge cannot run '{function.Name}': {reason}");
        }

        // A generic's body is made for each type it is used with; the host names none, so there is no body to run
        if (function.Symbol is { IsInstantiation: false, TypeParameters.Count: > 0 } generic)
        {
            throw new NotSupportedException($"'{generic.Name}' is generic: the host calls a function of the script that uses it with its types");
        }

        IReadOnlyList<ParameterSymbol> parameters = function.Symbol?.Parameters ?? [];
        int first = self is null ? 0 : 1;
        int count = arguments.Length + defaults.Length;
        int length = count + first;
        ulong[]? rented = null;
        Span<ulong> words = length <= 64
            ? stackalloc ulong[length]
            : (rented = ArrayPool<ulong>.Shared.Rent(length)).AsSpan(0, length);

        // Each argument held while the rest are made: making one can collect
        int held = 0;
        ulong* f = ForgeStack.Calling;
        try
        {
            if (self is not null)
            {
                words[0] = (ulong)self.Block;
            }

            for (int i = 0; i < count; i++)
            {
                object? argument = i < arguments.Length ? arguments[i] : defaults[i - arguments.Length];

                // An object of another script would outlive it here: that script's classes go with it
                if (argument is ForgeInstance { From: { } from } && from != this)
                {
                    throw new ArgumentException($"argument {i + 1} is an object of another script", nameof(arguments));
                }

                ASLType? type = Seen(i < parameters.Count ? parameters[i].Type : null, function.ParameterTypes[first + i]);
                ulong word = ForgeValues.ArgumentOf(f, argument, type, i < parameters.Count ? parameters[i].Name : $"argument {i + 1}");
                words[first + i] = word;
                if (function.ParameterTypes[first + i].Kind is BytecodeTypeKind.Ptr or BytecodeTypeKind.Struct && word != 0)
                {
                    ForgeTemporaries.Hold((ulong*)word);
                    held++;
                }
            }

            ulong* thrown = ForgeCalls.Invoke(callee, words, out ulong result);
            if (thrown != null)
            {
                throw ASLException.Of(thrown, this);
            }

            return ForgeValues.ObjectOf(result, Seen(function.Symbol?.ReturnType, function.ReturnType), this);
        }
        finally
        {
            ForgeTemporaries.Release(held);
            if (rented is not null)
            {
                ArrayPool<ulong>.Shared.Return(rented);
            }
        }
    }

    /// <inheritdoc/>
    protected override void Dispose(bool disposing)
    {
        if (disposing)
        {
            using ForgeGate.Hold gate = ForgeGate.Enter();
            int owner = _forge.Owner;
            _forge.Dispose();

            // What the host still holds of it is let go of: its classes are forgotten next
            ForgeRoots.Drop(owner);

            // Compiled over the shared library: forget everything its tables hold of this script (of a program, once
            // its last script is gone: the others use the same types)
            if ((_program == null || _program.Dropped()) && Compilation.Library is { } library && !Compilation.OwnTypes.IsEmpty)
            {
                lock (library)
                {
                    Owned owned = Compilation.OwnTypes;
                    library.Types.Forget(owned);
                    library.Instantiations.Forget(owned);
                    ForgeTypes.Forget(owned);
                    RuntimeLayout.Forget(owned);
                    ForgeDynamic.Forget(owned);
                    Layout.Forget(owned);
                }
            }
        }

        base.Dispose(disposing);
    }

    private static bool IsException(TypeSymbol type)
    {
        for (TypeSymbol? at = type; at is not null; at = at.BaseSymbol)
        {
            if (at.QualifiedName == "System.Exception")
            {
                return true;
            }
        }

        return false;
    }

    // A default written as a literal (or a negative number)
    private static bool Constant(Syntax.Expression expression, out object? value)
    {
        value = null;
        switch (expression)
        {
            case Syntax.LiteralExpression literal:
                switch (literal.Literal)
                {
                    case Lexing.TokenKind.IntLiteral:
                        IntegerLiteral number = Literals.Integer(literal.Text);
                        value = number.WantsLong ? number.Value : (object)(int)number.Value;
                        return true;
                    case Lexing.TokenKind.FloatLiteral or Lexing.TokenKind.DoubleLiteral:
                        value = Literals.Real(literal.Text);
                        return true;
                    case Lexing.TokenKind.StringLiteral:
                        value = Literals.Text(literal.Text);
                        return true;
                    case Lexing.TokenKind.CharLiteral:
                        value = Literals.Character(literal.Text);
                        return true;
                    case Lexing.TokenKind.True or Lexing.TokenKind.False:
                        value = literal.Literal == Lexing.TokenKind.True;
                        return true;
                    case Lexing.TokenKind.Null:
                        return true;
                    default:
                        return false;
                }

            case Syntax.UnaryExpression { Operator: Lexing.TokenKind.Minus, Operand: { } operand } when Constant(operand, out object? positive):
                value = positive switch
                {
                    int whole => -whole,
                    long whole => -whole,
                    double real => -real,
                    _ => null,
                };
                return value is not null;

            default:
                return false;
        }
    }

    // A type as the host reads and writes it: an instantiation keeps its generic's signature, so a `T` there is the
    // number or bool it was made for when the bytecode keeps one, else any reference
    private ASLType? Seen(ASLType? declared, BytecodeType kept) => declared is not TypeParameterType ? declared : kept.Kind switch
    {
        BytecodeTypeKind.I1 => Compilation.Types.Bool,
        BytecodeTypeKind.I8 => Compilation.Types.PrimitiveOf(TypeKind.Byte),
        BytecodeTypeKind.I32 => Compilation.Types.PrimitiveOf(TypeKind.Int),
        BytecodeTypeKind.I64 => Compilation.Types.PrimitiveOf(TypeKind.Long),
        BytecodeTypeKind.F32 => Compilation.Types.PrimitiveOf(TypeKind.Float),
        BytecodeTypeKind.F64 => Compilation.Types.PrimitiveOf(TypeKind.Double),
        _ => null,
    };

    // The function's prepared code when every argument and the result are a number or a bool of
    // exactly the host types given; null sends the call the general way
    private nint? Typed(string name, Type[] arguments, Type result)
    {
        BytecodeFunction function = Function(name, arguments.Length);
        IReadOnlyList<ParameterSymbol> parameters = function.Symbol?.Parameters ?? [];
        if (parameters.Count != arguments.Length || function.Symbol is not { } symbol || !Fits(symbol.ReturnType, result))
        {
            return null;
        }

        for (int i = 0; i < arguments.Length; i++)
        {
            if (!Fits(parameters[i].Type, arguments[i]))
            {
                return null;
            }
        }

        ForgeCallee* callee = _forge.Prepare(function, out string? reason);
        return callee == null
            ? throw new NotSupportedException($"Forge cannot run '{function.Name}': {reason}")
            : (nint)callee;
    }

    private static bool Fits(ASLType type, Type host) => type.Kind switch
    {
        TypeKind.Int => host == typeof(int),
        TypeKind.Long => host == typeof(long),
        TypeKind.Float => host == typeof(float),
        TypeKind.Double => host == typeof(double),
        TypeKind.Bool => host == typeof(bool),
        _ => false,
    };

    private static ulong Run(ForgeCallee* callee, ReadOnlySpan<ulong> words)
    {
        ulong* thrown = ForgeCalls.Invoke(callee, words, out ulong result);
        return thrown != null ? throw ASLException.Of(thrown, owner: callee->Owner) : result;
    }

    // A number or a bool as its word: the same as WordOf, without the boxing (each branch is a
    // constant once the JIT knows T, so only one is left)
    private static ulong Word<T>(T value)
    {
        if (typeof(T) == typeof(int))
        {
            return (ulong)(long)Unsafe.As<T, int>(ref value);
        }

        if (typeof(T) == typeof(long))
        {
            return (ulong)Unsafe.As<T, long>(ref value);
        }

        if (typeof(T) == typeof(double))
        {
            return (ulong)BitConverter.DoubleToInt64Bits(Unsafe.As<T, double>(ref value));
        }

        if (typeof(T) == typeof(float))
        {
            return (ulong)BitConverter.DoubleToInt64Bits(Unsafe.As<T, float>(ref value));
        }

        return Unsafe.As<T, bool>(ref value) ? 1UL : 0UL;
    }

    // A word as T: the same as ObjectOf, without the boxing
    private static T Result<T>(ulong word)
    {
        if (typeof(T) == typeof(int))
        {
            int number = (int)(long)word;
            return Unsafe.As<int, T>(ref number);
        }

        if (typeof(T) == typeof(long))
        {
            long number = (long)word;
            return Unsafe.As<long, T>(ref number);
        }

        if (typeof(T) == typeof(double))
        {
            double number = BitConverter.UInt64BitsToDouble(word);
            return Unsafe.As<double, T>(ref number);
        }

        if (typeof(T) == typeof(float))
        {
            float number = (float)BitConverter.UInt64BitsToDouble(word);
            return Unsafe.As<float, T>(ref number);
        }

        bool flag = word != 0;
        return Unsafe.As<bool, T>(ref flag);
    }
}
