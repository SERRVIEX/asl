#nullable enable
using System;

namespace ASL;

using ASL.Forge;

/// <summary>Settings for every script in the process together.</summary>
public static class ASLRuntime
{
    /// <summary>What <see cref="MemoryLimit"/> is until the host sets it: 1 GB.</summary>
    public const long DefaultMemory = 1L << 30;

    /// <summary>The ceiling <see cref="MemoryLimit"/> never goes above: 64 GB. A server host with the memory
    /// can raise the limit that far; a phone or a desktop app keeps the default.</summary>
    public const long MostMemory = 64L << 30;

    /// <summary>The most memory all scripts together may hold: 1 GB until the host sets it, 64 GB at most.</summary>
    /// <remarks>
    /// A script past its own <see cref="ASLOptions.MemoryLimit"/> is stopped; this is the backstop for
    /// all of them at once, so a runaway script — or a host that set no limit — cannot take the machine
    /// with it.
    /// </remarks>
    public static long MemoryLimit
    {
        get => ForgeLimits.HeapLimit;
        set => ForgeLimits.HeapLimit = Math.Clamp(value, 1L << 20, MostMemory);
    }

    /// <summary>The domains every script's <c>fetch</c> may reach, unless its <see cref="ASLOptions.ApprovedDomains"/>
    /// says otherwise: empty until the host program approves some (<c>ASLRuntime.ApprovedDomains.Approve("api.example.com")</c>).
    /// Read at each request, so a change applies to scripts already running.</summary>
    public static ASLDomains ApprovedDomains { get; } = new();

    /// <summary>The memory all scripts hold now, as of the last collection.</summary>
    public static long Live => Sweeper.Live;

    /// <summary>How many collections have run.</summary>
    public static int Collections => Sweeper.Collections;

    /// <summary>Every byte scripts have allocated since the process started.</summary>
    public static long Allocated => Sweeper.Allocated;

    /// <summary>Time a host function spent on the host's own work (a resource loaded the first time it is used): not
    /// counted against the time limit of the call running on this thread, whose deadline moves on by it. Nothing when
    /// no call is running here or its clock has not started yet (a call's clock starts at its first look, so what came
    /// before is not counted anyway).</summary>
    /// <remarks>Only the host says what is its own: a script cannot excuse its own time. Kept for work done once
    /// (a first load), never for what a script can repeat at will, or a loop over it would never be stopped.</remarks>
    public static unsafe void Excuse(TimeSpan spent)
    {
        if (spent > TimeSpan.Zero)
        {
            ForgeLimits.Excuse((long)(spent.TotalSeconds * System.Diagnostics.Stopwatch.Frequency));
        }
    }

    /// <summary>Collects now, preserving suspended script frames when called from a host callback.</summary>
    public static unsafe void Collect()
    {
        using ForgeGate.Hold gate = ForgeGate.Enter();
        Sweeper.Collect(ForgeStack.Calling, collectShapes: true);
    }
}
