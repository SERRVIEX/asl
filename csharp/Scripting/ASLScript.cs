#nullable enable
using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;

namespace ASL;

using ASL.Bytecode;
using ASL.Runtime;
using ASL.Semantics;

/// <summary>A compiled script, ready to call: what <see cref="ASLScript.Forge(string, ASLOptions?)"/> gives.</summary>
/// <remarks>
/// <para>
/// Values cross by the types the script declares: numbers, <c>bool</c>, <c>char</c>, enums and
/// <c>string</c> are copied; arrays of those are copied both ways; the host's own objects arrive as
/// themselves (the same object, not a copy); one of the script's objects comes back as an
/// <see cref="ASLInstance"/>. An exception the script does not catch is an <see cref="ASLException"/>.
/// </para>
/// <para>
/// The host's functions a script's <c>extern</c> methods call are bound with <see cref="Bind(string, HostFunction)"/>,
/// or all at once for registered types with <see cref="ASLOptions.Foreign"/>.
/// </para>
/// </remarks>
public abstract partial class ASLScript : IDisposable
{
    private readonly HashSet<string> _files;

    // What each name and arity was found to be, so a call by name searches once, not every time
    private readonly Dictionary<(string Name, int Arity), BytecodeFunction?> _found = [];

    /// <summary>What the script runs in: the context its host functions are handed.</summary>
    public abstract ScriptContext Context { get; }

    /// <summary>What the script was compiled from.</summary>
    public Compilation Compilation { get; }

    /// <summary>The script's bytecode.</summary>
    public BytecodeModule Module { get; }

    /// <summary>Where what the script prints goes.</summary>
    public TextWriter Output
    {
        get => Context.Output;
        set => Context.Output = value;
    }

    /// <summary>The host functions the script's <c>extern</c> methods call.</summary>
    public HostFunctions Host => Context.Host;

    /// <summary>A script over what was compiled.</summary>
    /// <param name="compilation">The compilation.</param>
    /// <param name="module">Its bytecode.</param>
    /// <param name="files">The script's own files, where <see cref="Run"/> looks for its entry.</param>
    protected ASLScript(Compilation compilation, BytecodeModule module, IEnumerable<string> files)
    {
        ArgumentNullException.ThrowIfNull(compilation);
        ArgumentNullException.ThrowIfNull(module);
        Compilation = compilation;
        Module = module;
        _files = new HashSet<string>(files ?? [], StringComparer.Ordinal);
    }

    /// <summary>
    /// Where one of the script's shared values (Reanimated's, moved natively) is now: what a host reads each frame for an
    /// element bound to it, with no call into the script. 0 for an id it does not have.
    /// </summary>
    /// <param name="id">The value's id.</param>
    /// <returns>The value.</returns>
    public virtual double SharedValue(int id) => 0;

    /// <summary>
    /// An animation the host ran for the script ended (an entering or exiting animation's <c>withCallback</c>): the
    /// callback the script kept as <paramref name="callback"/> hears <paramref name="finished"/> in its next frame.
    /// </summary>
    /// <param name="callback">The callback's id.</param>
    /// <param name="finished">Whether it finished (false: stopped first).</param>
    public virtual void AnimationEnded(int callback, bool finished) { }

    /// <summary>Binds a host function to an <c>extern</c> method the script declares.</summary>
    /// <param name="qualifiedName">The method's name, module and type included.</param>
    /// <param name="body">What it does.</param>
    /// <returns>This script, to bind more.</returns>
    public ASLScript Bind(string qualifiedName, HostFunction body)
    {
        Host.Bind(qualifiedName, body);
        return this;
    }

    /// <summary>Binds a host function to the <c>extern</c> method of that name taking that many arguments.</summary>
    /// <param name="qualifiedName">The method's name, module and type included.</param>
    /// <param name="arity">How many arguments it takes (a getter and its setter share a name).</param>
    /// <param name="body">What it does.</param>
    /// <returns>This script, to bind more.</returns>
    public ASLScript Bind(string qualifiedName, int arity, HostFunction body)
    {
        Host.Bind(qualifiedName, arity, body);
        return this;
    }

    /// <summary>Binds a synchronous native that borrows its exact-length argument array for this call.</summary>
    /// <remarks>Copy any values you need later. The runtime can clear and reuse the array as soon as the function returns.</remarks>
    public ASLScript BindBorrowed(string qualifiedName, HostFunction body)
    {
        Host.BindBorrowed(qualifiedName, body);
        return this;
    }

    /// <summary>Binds one overload with a borrowed argument array, counting the receiver in the arity.</summary>
    /// <remarks>Copy any values you need later. The runtime can clear and reuse the array as soon as the function returns.</remarks>
    public ASLScript BindBorrowed(string qualifiedName, int arity, HostFunction body)
    {
        Host.BindBorrowed(qualifiedName, arity, body);
        return this;
    }

    /// <summary>Asks the script's running code to stop, from any thread: what is running ends with an
    /// <see cref="ASLLimitException"/> (<see cref="ASLLimit.Cancelled"/>) within a few microseconds.</summary>
    public virtual void Cancel()
    {
    }

    /// <summary>How long one call into the script may run from its next call on (<see cref="ASLOptions.TimeLimit"/>
    /// was the first; zero: no limit). A host gives a longer limit to what it runs while loading (a plugin's setup)
    /// than to what runs every frame. A call already running keeps its deadline.</summary>
    /// <param name="time">The new limit.</param>
    public virtual void SetTimeLimit(TimeSpan time)
    {
    }

    /// <summary>One turn of the script's event loop: its microtasks, then every timer that is due
    /// (<c>setTimeout</c>, <c>setInterval</c>, <c>Promise.delay</c>), each followed by what it queued.
    /// A game calls it once a frame; a tool with nothing else to do may sleep for what it returns.</summary>
    /// <returns>Milliseconds until the next timer is due, or -1 when none is waiting.</returns>
    /// <remarks>Microtasks need no call: they run after every call into the script, before it returns.</remarks>
    public virtual long RunEventLoop() => -1;

    /// <summary>The memory this script holds now (bytes: what the last collection found it keeps, plus what it has made since that the runtime has counted), against its
    /// <see cref="ASLOptions.MemoryLimit"/>; -1 when the backend does not count it.</summary>
    public virtual long MemoryHeld => -1;

    /// <summary>Waits for a promise the script gave back (an async function's, or its top's), running the
    /// event loop until it settles: its value, or its rejection thrown as an <see cref="ASLException"/>.
    /// Anything that is no promise comes back as it is. What a tool does with a script's result; a game
    /// runs <see cref="RunEventLoop"/> once a frame instead.</summary>
    /// <param name="value">What the script returned.</param>
    /// <returns>What it came to.</returns>
    /// <exception cref="InvalidOperationException">It is pending with nothing left to settle it.</exception>
    public object? RunUntilSettled(object? value)
    {
        if (value is not ASLInstance || Find("System.EventLoop.settled", 1) is null)
        {
            return value;
        }

        while (Call("System.EventLoop.settled", value) is false)
        {
            long wait = RunEventLoop();
            if (wait < 0 && Call("System.EventLoop.settled", value) is false)
            {
                throw new InvalidOperationException("the promise never settles: nothing is left to run");
            }

            if (wait > 0)
            {
                System.Threading.Thread.Sleep((int)Math.Min(wait, 50));
            }
        }

        return Call("System.EventLoop.outcome", value);
    }

    /// <summary>Runs the script's top-level statements, else <c>Program.run</c>, <c>Program.main</c>, or its one <c>run</c> or <c>main</c>.</summary>
    /// <param name="arguments">What to pass it.</param>
    /// <returns>What it returned.</returns>
    public object? Run(params object?[] arguments) => Call(Entry((arguments ?? []).Length), arguments ?? []);

    /// <summary>Calls one of the script's static methods.</summary>
    /// <param name="qualifiedName">Its name, module and type included (<c>Game.Rules.Double</c>).</param>
    /// <param name="arguments">What to pass it.</param>
    /// <returns>What it returned.</returns>
    /// <exception cref="ASLException">The script threw.</exception>
    public abstract object? Call(string qualifiedName, params object?[] arguments);

    /// <summary>Calls one of the script's static methods, its result as a host type.</summary>
    /// <typeparam name="T">What it should be.</typeparam>
    /// <param name="qualifiedName">Its name, module and type included.</param>
    /// <param name="arguments">What to pass it.</param>
    /// <returns>What it returned, or the default when it is not one.</returns>
    public T? Call<T>(string qualifiedName, params object?[] arguments) => ASLInstance.As<T>(Call(qualifiedName, arguments));

    /// <summary>A function of the script as a host delegate, looked up once: the fast way to call one
    /// again and again. Numbers and bools (<c>int</c>, <c>long</c>, <c>float</c>, <c>double</c>,
    /// <c>bool</c>) go straight in and out, with nothing allocated per call.</summary>
    /// <typeparam name="TResult">What it returns.</typeparam>
    /// <param name="name">Its name (<c>Rules.Score</c>, or a function outside any class by its name).</param>
    /// <returns>The delegate.</returns>
    public virtual Func<TResult> Function<TResult>(string name) => () => Call<TResult>(name)!;

    /// <inheritdoc cref="Function{TResult}(string)"/>
    /// <typeparam name="T1">Its argument.</typeparam>
    /// <typeparam name="TResult">What it returns.</typeparam>
    public virtual Func<T1, TResult> Function<T1, TResult>(string name) => a => Call<TResult>(name, a)!;

    /// <inheritdoc cref="Function{TResult}(string)"/>
    /// <typeparam name="T1">Its first argument.</typeparam>
    /// <typeparam name="T2">Its second argument.</typeparam>
    /// <typeparam name="TResult">What it returns.</typeparam>
    public virtual Func<T1, T2, TResult> Function<T1, T2, TResult>(string name) => (a, b) => Call<TResult>(name, a, b)!;

    /// <inheritdoc cref="Function{TResult}(string)"/>
    /// <typeparam name="T1">Its first argument.</typeparam>
    /// <typeparam name="T2">Its second argument.</typeparam>
    /// <typeparam name="T3">Its third argument.</typeparam>
    /// <typeparam name="TResult">What it returns.</typeparam>
    public virtual Func<T1, T2, T3, TResult> Function<T1, T2, T3, TResult>(string name)
        => (a, b, c) => Call<TResult>(name, a, b, c)!;

    /// <inheritdoc cref="Function{TResult}(string)"/>
    /// <typeparam name="T1">Its first argument.</typeparam>
    /// <typeparam name="T2">Its second argument.</typeparam>
    /// <typeparam name="T3">Its third argument.</typeparam>
    /// <typeparam name="T4">Its fourth argument.</typeparam>
    /// <typeparam name="TResult">What it returns.</typeparam>
    public virtual Func<T1, T2, T3, T4, TResult> Function<T1, T2, T3, T4, TResult>(string name)
        => (a, b, c, d) => Call<TResult>(name, a, b, c, d)!;

    /// <summary>Gets every function the script's own code reaches ready now, rather than on its first
    /// call: no pause the first time something runs.</summary>
    public virtual void Prepare()
    {
    }

    /// <summary>Makes one of the script's objects, running the constructor that takes these arguments.</summary>
    /// <param name="typeName">Its class, qualified (<c>Game.Player</c>).</param>
    /// <param name="arguments">What to pass the constructor.</param>
    /// <returns>The object.</returns>
    public abstract ASLInstance Create(string typeName, params object?[] arguments);

    /// <inheritdoc/>
    public void Dispose()
    {
        Dispose(true);
        GC.SuppressFinalize(this);
    }

    /// <summary>Whether a file is one of the script's own (rather than the library's or the host's).</summary>
    internal bool IsScriptFile(string name) => _files.Contains(name);

    /// <summary>The script's own files (its entry and the sources compiled with it; a compiled file's, as it records
    /// them), not the library's or the host's.</summary>
    public IReadOnlyCollection<string> Files => _files;

    /// <summary>Lets go of what the script holds.</summary>
    /// <param name="disposing">Whether this is <see cref="Dispose()"/> rather than a finalizer.</param>
    protected virtual void Dispose(bool disposing)
    {
    }

    /// <summary>A function by its name and how many arguments it takes (a method's object counted).</summary>
    /// <param name="qualifiedName">Its name.</param>
    /// <param name="arity">How many arguments.</param>
    /// <returns>The function.</returns>
    /// <exception cref="ArgumentException">The script has no such function.</exception>
    protected BytecodeFunction Function(string qualifiedName, int arity)
        => Find(qualifiedName, arity)
            ?? throw new ArgumentException($"the script has no '{qualifiedName}' taking {arity} argument{(arity == 1 ? "" : "s")}", nameof(qualifiedName));

    /// <summary>A function by its name and arity, or null.</summary>
    /// <param name="qualifiedName">Its name.</param>
    /// <param name="arity">How many arguments (a method's object counted).</param>
    /// <returns>The function, or null.</returns>
    /// <remarks>A function written outside any class is found by its module and name (<c>Shop.Price</c>),
    /// or by its name alone when the script has no module.</remarks>
    protected BytecodeFunction? Find(string qualifiedName, int arity)
    {
        lock (_found)
        {
            if (!_found.TryGetValue((qualifiedName, arity), out BytecodeFunction? function))
            {
                function = Search(qualifiedName, arity);
                _found[(qualifiedName, arity)] = function;
            }

            return function;
        }
    }

    /// <summary>A method of a class or one it extends, by its name and arity (its object counted).</summary>
    /// <param name="type">The object's class.</param>
    /// <param name="member">The method's name.</param>
    /// <param name="arity">How many arguments, its object counted.</param>
    /// <returns>The function, or null.</returns>
    protected BytecodeFunction? Method(TypeSymbol? type, string member, int arity)
    {
        for (TypeSymbol? at = type; at is not null; at = at.BaseSymbol)
        {
            if (Find(at.QualifiedName + "." + member, arity) is { } found)
            {
                return found;
            }
        }

        return null;
    }

    private BytecodeFunction? Search(string qualifiedName, int arity)
        => Module.Functions.FirstOrDefault(f => string.Equals(f.Name, qualifiedName, StringComparison.Ordinal)
            && f.ParameterTypes.Count == arity)
            ?? Module.Functions.FirstOrDefault(f => f.ParameterTypes.Count == arity
                && f.Symbol is { } symbol && (symbol.File is null || _files.Count == 0 || _files.Contains(symbol.File.Name))
                && string.Equals(WithoutHolder(f.Name), qualifiedName, StringComparison.Ordinal));

    // `Shop.$file$shop.Price` as it is written: `Shop.Price`
    private static string WithoutHolder(string name)
    {
        int at = name.IndexOf("$file$", StringComparison.Ordinal);
        if (at < 0)
        {
            return name;
        }

        int end = name.IndexOf('.', at);
        return end < 0 ? name : name[..at] + name[(end + 1)..];
    }

    // The entry Run calls: the script body, Program.run, Program.main, else its one run or main
    private string Entry(int arity)
    {
        BytecodeFunction[] candidates = [.. Module.Functions.Where(f => f.ParameterTypes.Count == arity
            && f.Symbol is { } symbol && (symbol.IsScriptBody || symbol.Name is "run" or "main")
            && (symbol.File is null || _files.Count == 0 || _files.Contains(symbol.File.Name)))];
        // Statements written straight in the file are the script, and run before anything else would
        BytecodeFunction? entry = candidates.FirstOrDefault(f => f.Symbol is { IsScriptBody: true })
            ?? candidates.FirstOrDefault(f => f.Name.EndsWith(".Program.run", StringComparison.Ordinal))
            ?? candidates.FirstOrDefault(f => f.Name.EndsWith(".Program.main", StringComparison.Ordinal))
            ?? (candidates.Length == 1 ? candidates[0] : null);
        return entry?.Name
            ?? throw new InvalidOperationException(candidates.Length == 0
                ? "the script declares no run or main to run"
                : "the script declares several run and main methods: call one by name");
    }
}
