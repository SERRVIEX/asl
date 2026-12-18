#nullable enable
using System;
using System.Collections.Generic;

namespace ASL.Runtime;

using System.Globalization;

/// <summary>What a host function does when a script calls it.</summary>
/// <param name="context">What the script runs in, for output and for making objects.</param>
/// <param name="arguments">What the call passed, receiver first for an instance method.</param>
/// <returns>What it produced.</returns>
public delegate Value HostFunction(ScriptContext context, Value[] arguments);

/// <summary>The methods a script declares <c>extern</c> and the host implements.</summary>
/// <remarks>
/// <para>
/// This is how a script reaches the world. It is deliberately not a foreign-function interface:
/// there is no calling convention to describe, no marshalling to get wrong and no way to hand a
/// script a raw pointer. An extern takes and returns the same values every other method does.
/// </para>
/// <para>
/// Bound by qualified name, and looked up once when a call first reaches it. Nothing here is
/// registered by default beyond the pure ones — arithmetic, a clock, a bit mixer — because a host
/// that wants a script to touch its filesystem should have to say so.
/// </para>
/// </remarks>
public sealed class HostFunctions
{
    private readonly Dictionary<string, int> _bound = new(StringComparer.Ordinal);
    private readonly Dictionary<(string Name, int Arity), int> _overloads = [];
    private readonly List<Entry> _functions = [];
    private object? _identity;

    internal readonly record struct Entry(HostFunction Function, bool Borrowed);

    // The token identifies this table and its set of names and arities. A site keeps neither
    // the context nor a delegate alive when a host replaces its bindings.
    internal readonly record struct Binding(object? Identity, int Slot);

    /// <summary>Creates a table with the pure functions already in it.</summary>
    public HostFunctions()
    {
        BindStandard();
    }

    /// <summary>Binds one function.</summary>
    /// <param name="qualifiedName">The method's qualified name, as the script declares it.</param>
    /// <param name="implementation">What it does.</param>
    public void Bind(string qualifiedName, HostFunction implementation)
        => Bind(_bound, qualifiedName, implementation);

    /// <summary>Binds one of several methods sharing a name.</summary>
    /// <param name="qualifiedName">The method's qualified name.</param>
    /// <param name="arity">How many arguments it takes, the receiver counted.</param>
    /// <param name="implementation">What it does.</param>
    /// <remarks>
    /// A property's getter and its setter are one name: <c>Thing.Value(self)</c> reads and
    /// <c>Thing.Value(self, v)</c> writes. Bound by name alone the second would replace the first and
    /// reading a property would assign to it, so anything with an overload set says how many
    /// arguments it wanted.
    /// </remarks>
    public void Bind(string qualifiedName, int arity, HostFunction implementation)
        => Bind(_overloads, (qualifiedName, arity), implementation);

    /// <summary>Binds a synchronous function that borrows its exact-length argument array for this call.</summary>
    /// <remarks>Copy any values you need later. The runtime can clear and reuse the array as soon as the function returns.</remarks>
    public void BindBorrowed(string qualifiedName, HostFunction implementation)
        => Bind(_bound, qualifiedName, implementation, borrowed: true);

    /// <summary>Binds one overload with a borrowed argument array, counting the receiver in the arity.</summary>
    /// <remarks>Copy any values you need later. The runtime can clear and reuse the array as soon as the function returns.</remarks>
    public void BindBorrowed(string qualifiedName, int arity, HostFunction implementation)
        => Bind(_overloads, (qualifiedName, arity), implementation, borrowed: true);

    /// <summary>Finds a function.</summary>
    /// <param name="qualifiedName">The method's qualified name.</param>
    /// <returns>What it does, or null when nothing bound it.</returns>
    public HostFunction? Find(string qualifiedName)
        => _bound.TryGetValue(qualifiedName, out int slot) ? _functions[slot].Function : null;

    /// <summary>Finds the one of that name taking this many arguments.</summary>
    /// <param name="qualifiedName">The method's qualified name.</param>
    /// <param name="arity">How many arguments the call passed, the receiver counted.</param>
    /// <returns>What it does, or null when nothing bound it.</returns>
    /// <remarks>
    /// The count is tried first and the bare name second, so a host that bound one function under a
    /// name it knows is unique keeps working without saying how many arguments it takes.
    /// </remarks>
    public HostFunction? Find(string qualifiedName, int arity)
        => TrySlot(qualifiedName, arity, out int slot) ? _functions[slot].Function : null;

    /// <summary>Resolves a fixed call site against the current host and overload set.</summary>
    internal Entry? Resolve(string name, int arity, ref Binding binding)
    {
        if (_identity is null || binding.Identity != _identity)
        {
            if (!TrySlot(name, arity, out int slot)) return null;
            binding = new Binding(_identity ??= new object(), slot);
        }
        return _functions[binding.Slot];
    }

    private bool TrySlot(string name, int arity, out int slot)
        => _overloads.TryGetValue((name, arity), out slot) || _bound.TryGetValue(name, out slot);

    private void Bind<TKey>(Dictionary<TKey, int> slots, TKey key, HostFunction implementation, bool borrowed = false) where TKey : notnull
    {
        var entry = new Entry(implementation, borrowed);
        if (slots.TryGetValue(key, out int slot))
        {
            _functions[slot] = entry;
            return;
        }

        // A new overload can take precedence over a name-only binding at an existing site.
        slots.Add(key, _functions.Count);
        _functions.Add(entry);
        _identity = null;
    }

    internal static Value Argument(Value[] arguments, int index)
        => (uint)index < (uint)arguments.Length ? arguments[index] : default;

    /// <summary>
    /// The functions that are the same wherever a script runs.
    /// </summary>
    /// <remarks>
    /// A clock, random bits, a bit mixer, the log. Everything with a side effect outside the process —
    /// files, the network, threads — is left for a host to bind deliberately, so a script that
    /// reaches for one in an environment that did not offer it fails loudly rather than quietly
    /// doing nothing.
    /// </remarks>
    private void BindStandard()
    {
        // The library's own work is not here: every one of its externs is one native instruction (Forge/ForgeLibrary.cs)
        Bind(
            "System.Platform.unixMilliseconds",
            (_, _) => Value.Int(DateTimeOffset.UtcNow.ToUnixTimeMilliseconds()));

        // A seed, not a sequence. What a script does with it is the script's business — and keeping
        // the generator in the language is what makes a run reproducible from a seed it chose.
        Bind("System.Platform.randomBits", (_, _) => Value.Int(System.Random.Shared.NextInt64()));

        Bind("System.Diagnostics.Debug.write", Write);
    }

    private static Value Write(ScriptContext context, Value[] arguments)
    {
        string message = (Argument(arguments, 1).Object as ScriptString)?.Text ?? string.Empty;
        context.Output.WriteLine(
            string.Create(CultureInfo.InvariantCulture, $"[{Argument(arguments, 0).Bits}] {message}"));
        return default;
    }
}
