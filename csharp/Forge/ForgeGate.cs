#nullable enable
using System;
using System.Threading;

namespace ASL.Forge;

/// <summary>One thread at a time in Forge: the heap and the runtime's tables are one for every script.</summary>
/// <remarks>
/// Held for everything a host does that touches them — a call, making an object, reading a field,
/// setting a script up or letting it go — and taken again freely by the thread holding it (a host
/// function the script called, calling back in). Another thread waits its turn. Taking it when nobody
/// holds it is one compare-and-swap.
/// </remarks>
internal static class ForgeGate
{
    [ThreadStatic]
    private static int _depth;

    private static int _holder;

    /// <summary>Takes the gate (or goes deeper in it, on the thread that holds it).</summary>
    public static Hold Enter()
    {
        if (_depth++ == 0)
        {
            int me = Environment.CurrentManagedThreadId;
            var spin = default(SpinWait);
            while (Interlocked.CompareExchange(ref _holder, me, 0) != 0)
            {
                spin.SpinOnce();
            }
        }

        return default;
    }

    /// <summary>The gate held, until disposed.</summary>
    public readonly struct Hold : IDisposable
    {
        /// <inheritdoc/>
        public void Dispose()
        {
            if (--_depth == 0)
            {
                Volatile.Write(ref _holder, 0);
            }
        }
    }
}
