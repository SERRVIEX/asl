#nullable enable
using System;
using System.Collections.Concurrent;
using System.Collections.Generic;
using System.Runtime.CompilerServices;

namespace ASL.Forge;

/// <summary>What is known of handlers, by their address.</summary>
/// <remarks>
/// On Android (Mono) a function has two addresses: one until it has first run, another after. A handler lowered to
/// carries whichever it had then, so there a table is filled twice over: once before any handler has run
/// (<see cref="HandlerTables.Start"/>) and again when one it has not got is asked for. Elsewhere an address never moves
/// and the table is filled once.
/// </remarks>
internal sealed class HandlerTable<T>(Action<HandlerTable<T>> fill)
{
    private readonly ConcurrentDictionary<nint, T> _known = new();
    private readonly ConcurrentDictionary<nint, bool> _missed = new();
    private volatile bool _filled;

    public void Add(nint handler, T value) => _known.TryAdd(handler, value);

    /// <summary>What is known of a handler, or nothing.</summary>
    public T? Of(nint handler)
    {
        Fill();
        if (_known.TryGetValue(handler, out T? value)) return value;

        // Not known: asked once more with the addresses as they are now, then remembered as one it has not got
        if (!HandlerTables.Move || !_missed.TryAdd(handler, true)) return default;

        fill(this);
        return _known.GetValueOrDefault(handler);
    }

    public void Fill()
    {
        if (_filled) return;

        lock (_known)
        {
            if (!_filled) fill(this);
            _filled = true;
        }
    }
}

/// <summary>Whether addresses move here, and the filling of every table before they do.</summary>
internal static unsafe class HandlerTables
{
    /// <summary>Whether a function's address changes once it has run.</summary>
    public static bool Move { get; } = Moves();

    /// <summary>Called before a module's code runs: fills the tables while every address is still the first one.</summary>
    public static void Start()
    {
        if (!Move) return;

        ForgeHandlers.Known.Fill();
        ForgeCarrying.Carrying.Fill();
        ForgeTicking.Ticking.Fill();
        ForgeLibrary.MathNames.Fill();
    }

    private static bool Moves()
    {
        delegate*<int, int> before = &Probe;
        before(1);
        delegate*<int, int> after = &Probe;
        return (nint)before != (nint)after;
    }

    [MethodImpl(MethodImplOptions.NoInlining)]
    private static int Probe(int value) => value + 1;
}
