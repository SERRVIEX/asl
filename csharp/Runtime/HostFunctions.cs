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
    private readonly Dictionary<string, HostFunction> _bound = new(StringComparer.Ordinal);
    private readonly Dictionary<(string Name, int Arity), HostFunction> _overloads = [];

    /// <summary>Creates a table with the pure functions already in it.</summary>
    public HostFunctions()
    {
        BindStandard();
    }

    /// <summary>Binds one function.</summary>
    /// <param name="qualifiedName">The method's qualified name, as the script declares it.</param>
    /// <param name="implementation">What it does.</param>
    public void Bind(string qualifiedName, HostFunction implementation)
        => _bound[qualifiedName] = implementation;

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
        => _overloads[(qualifiedName, arity)] = implementation;

    /// <summary>Finds a function.</summary>
    /// <param name="qualifiedName">The method's qualified name.</param>
    /// <returns>What it does, or null when nothing bound it.</returns>
    public HostFunction? Find(string qualifiedName) => _bound.GetValueOrDefault(qualifiedName);

    /// <summary>Finds the one of that name taking this many arguments.</summary>
    /// <param name="qualifiedName">The method's qualified name.</param>
    /// <param name="arity">How many arguments the call passed, the receiver counted.</param>
    /// <returns>What it does, or null when nothing bound it.</returns>
    /// <remarks>
    /// The count is tried first and the bare name second, so a host that bound one function under a
    /// name it knows is unique keeps working without saying how many arguments it takes.
    /// </remarks>
    public HostFunction? Find(string qualifiedName, int arity)
        => _overloads.TryGetValue((qualifiedName, arity), out HostFunction? found)
            ? found
            : _bound.GetValueOrDefault(qualifiedName);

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
