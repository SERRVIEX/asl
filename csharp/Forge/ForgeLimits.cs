#nullable enable
using System;
using System.Collections.Generic;
using System.Threading;

namespace ASL.Forge;

using System.Diagnostics;
using System.Runtime.CompilerServices;

/// <summary>What each script may spend, and what it has: memory and time.</summary>
/// <remarks>
/// <para>
/// Every script (every module) is an owner, numbered from 1: its number rides in the top bits of every
/// heap block it makes (<see cref="Sweeper.OwnerShift"/>), so a collection knows what each one holds,
/// and allocation knows what each one made since. Past its limit a collection runs first, and if that
/// does not bring it under, the script is stopped.
/// </para>
/// <para>
/// Time is counted down on calls and on every jump back to a loop's start; every few thousand ticks the
/// clock and the host's cancel are looked at. A stop is an <see cref="ASLLimitException"/> thrown
/// straight out to the host: the script cannot catch it (a runaway would catch its own stop), and the
/// call that let it in puts Forge's state back as it was.
/// </para>
/// </remarks>
internal static unsafe class ForgeLimits
{
    /// <summary>Ticks between looks at the clock: a few microseconds of script at most.</summary>
    public const int Ticks = 4096;

    /// <summary>The most owners alive at once (16 bits of the header).</summary>
    public const int MostOwners = 65535;

    // Owner IDs remain 16-bit, but a process with a few scripts should not allocate and clear
    // accounting for all 65,536 possible owners. Pages never move: a concurrent Cancel keeps
    // writing the same storage even when another thread creates more scripts.
    private const int PageShift = 8;
    private const int PageSize = 1 << PageShift;
    private const int PageMask = PageSize - 1;
    private sealed class OwnerPage
    {
        public readonly long[] Limit = new long[PageSize];
        public readonly long[] TimeLimit = new long[PageSize];
        public readonly long[] Live = new long[PageSize];
        public readonly long[] Since = new long[PageSize];
        public readonly int[] Cancelled = new int[PageSize];
        public readonly ForgeValues.HostText[]?[] HostText = new ForgeValues.HostText[PageSize][];
    }

    private static readonly OwnerPage?[] Pages = MakePages();
    private static readonly Stack<int> FreeOwners = [];
    private static int _nextOwner = 1;

    private static long _heapLimit = ASLRuntime.DefaultMemory;

    private static OwnerPage?[] MakePages()
    {
        var pages = new OwnerPage?[(MostOwners + 1) / PageSize];
        // Owner zero is used by host allocations even before the first script exists.
        pages[0] = new OwnerPage();
        return pages;
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    private static OwnerPage Page(int owner) => Volatile.Read(ref Pages[owner >> PageShift])!;

    /// <summary>The most all scripts together may hold (see <see cref="ASLRuntime.MemoryLimit"/>).</summary>
    public static long HeapLimit
    {
        get => _heapLimit;
        set
        {
            Sweeper.Rebudget();
            _heapLimit = value;
        }
    }

    /// <summary>A new owner, with its limits: its number.</summary>
    /// <param name="memory">Bytes it may hold, 0 for no limit of its own.</param>
    /// <param name="time">How long one call into it may run, or zero for no limit.</param>
    public static int Take(long memory, TimeSpan time)
    {
        int owner;
        lock (FreeOwners)
        {
            if (FreeOwners.Count == 0 && _nextOwner > MostOwners)
            {
                throw new InvalidOperationException($"more than {MostOwners} scripts alive at once");
            }

            owner = FreeOwners.Count > 0 ? FreeOwners.Pop() : _nextOwner++;
            int page = owner >> PageShift;
            if (Pages[page] is null) Volatile.Write(ref Pages[page], new OwnerPage());
        }

        Sweeper.Rebudget();
        OwnerPage state = Page(owner);
        int index = owner & PageMask;
        state.Limit[index] = memory;
        state.TimeLimit[index] = time <= TimeSpan.Zero ? 0 : (long)(time.TotalSeconds * Stopwatch.Frequency);
        state.Live[index] = 0;
        state.Since[index] = 0;
        state.Cancelled[index] = 0;
        return owner;
    }

    /// <summary>An owner that is gone: its number is free again (what it left is collected as
    /// garbage, and counted against nobody).</summary>
    public static void Give(int owner)
    {
        if (owner <= 0)
        {
            return;
        }

        Sweeper.Rebudget();
        OwnerPage state = Page(owner);
        int index = owner & PageMask;
        state.Limit[index] = 0;
        state.TimeLimit[index] = 0;
        state.Cancelled[index] = 0;
        state.HostText[index] = null;
        lock (FreeOwners)
        {
            FreeOwners.Push(owner);
        }
    }

    /// <summary>Short host strings live only as long as the script that passed them.</summary>
    internal static ref ForgeValues.HostText[]? HostTextFor(int owner) => ref Page(owner).HostText[owner & PageMask];

    /// <summary>Asks an owner's running code to stop at its next tick.</summary>
    public static void Cancel(int owner) => Volatile.Write(ref Page(owner).Cancelled[owner & PageMask], 1);

    /// <summary>How long the owner's calls may run from now on (zero: no limit). A call already running keeps the
    /// deadline it started with.</summary>
    public static void SetTime(int owner, TimeSpan time)
    {
        if (owner > 0)
        {
            Page(owner).TimeLimit[owner & PageMask] = time <= TimeSpan.Zero ? 0 : (long)(time.TotalSeconds * Stopwatch.Frequency);
        }
    }

    /// <summary>What an owner held at the last collection.</summary>
    public static long LiveOf(int owner) => Page(owner).Live[owner & PageMask];

    /// <summary>What an owner holds: kept at its last collection, plus what it made since.</summary>
    public static long HeldBy(int owner) { var state = Page(owner); int index = owner & PageMask; return state.Live[index] + state.Since[index]; }

    // ---- memory -------------------------------------------------------------------------------

    /// <summary>A block an owner is about to make: its bytes counted, and whether that goes past a
    /// limit (the owner's own, or every script's together).</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static bool Over(int owner, long bytes, long heapLive, long heapSince)
    {
        OwnerPage state = Page(owner);
        int index = owner & PageMask;
        state.Since[index] += bytes;
        return (state.Limit[index] > 0 && state.Live[index] + state.Since[index] > state.Limit[index]) || heapLive + heapSince + bytes > HeapLimit;
    }

    /// <summary>Bytes an owner took through Sweeper's budget, counted now.</summary>
    public static void Spent(int owner, long bytes) => Page(owner).Since[owner & PageMask] += bytes;

    /// <summary>What an owner may still take before its own limit (its last count and what it made
    /// since); no end when it has no limit.</summary>
    public static long RoomOf(int owner)
    {
        OwnerPage state = Page(owner);
        int index = owner & PageMask;
        return state.Limit[index] > 0 ? state.Limit[index] - state.Live[index] - state.Since[index] : long.MaxValue;
    }

    /// <summary>Still past a limit after a collection: the owner is stopped.</summary>
    public static void StillOver(int owner, long bytes, long heapLive)
    {
        OwnerPage state = Page(owner);
        int index = owner & PageMask;
        // A little room past the limit before the stop, so a script stopped right at it can still make
        // the small object that lets go of what it holds (a new empty list in place of a full one)
        if (state.Limit[index] > 0 && state.Live[index] + bytes > state.Limit[index] + Slack(state.Limit[index]))
        {
            state.Since[index] = 0;
            throw new ASLLimitException(ASLLimit.Memory,
                $"the script holds {Mb(state.Live[index])} and asked for {Mb(bytes)} more, past its limit of {Mb(state.Limit[index])}");
        }

        if (heapLive + bytes > HeapLimit)
        {
            state.Since[index] = 0;
            throw new ASLLimitException(ASLLimit.Memory,
                $"all scripts together hold {Mb(heapLive)} and one asked for {Mb(bytes)} more, past the runtime's limit of {Mb(HeapLimit)}");
        }
    }

    /// <summary>A collection starts: what each owner holds is counted again, from nothing.</summary>
    public static void Recount()
    {
        foreach (OwnerPage? page in Pages)
        {
            if (page is null) continue;
            Array.Clear(page.Live);
            Array.Clear(page.Since);
        }
    }

    /// <summary>A block a collection kept: counted against its owner.</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static void Kept(int owner, long bytes) => Page(owner).Live[owner & PageMask] += bytes;

    // ---- time -----------------------------------------------------------------------------------

    /// <summary>A call from the host into an owner's code, with no script running: its clock starts.</summary>
    public static void Start(ForgeContext* context, int owner)
    {
        // The clock is read at the first look, not here: a call that ends within its first few thousand
        // ticks (an expression, most callbacks) never pays for reading it. A negative deadline is the
        // limit still to be added to that first reading.
        // (The countdown carries on from the last call: it only says when to look next, never more than
        // Ticks away.)
        if ((uint)(context->Countdown - 1) >= Ticks)
        {
            context->Countdown = Ticks;
        }

        context->Deadline = -Page(owner).TimeLimit[owner & PageMask];
        context->Owner = owner;
    }

    /// <summary>One tick: every <see cref="Ticks"/> of them, the clock and the cancel are looked at.</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static void Tick(ulong* f)
    {
        var context = (ForgeContext*)f[ForgeStack.ContextWord];
        if (--context->Countdown <= 0)
        {
            Look(context, (ForgeCallee*)f[ForgeStack.CalleeWord]);
        }
    }

    /// <summary>Charges a bounded bulk operation for the loop iterations it replaces.</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    internal static void Charge(ulong* f, int ticks)
    {
        var context = (ForgeContext*)f[ForgeStack.ContextWord];
        context->Countdown -= ticks;
        if (context->Countdown <= 0) Look(context, (ForgeCallee*)f[ForgeStack.CalleeWord]);
    }

    /// <summary>A host function came back to a script: the clock is looked at on the next tick (a slow host
    /// function called in a loop would otherwise run Ticks times between looks).</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static void Returned(ulong* f) => ((ForgeContext*)f[ForgeStack.ContextWord])->Countdown = 1;

    /// <summary>Stopwatch ticks the host spent on its own work inside a host function: the running call's deadline
    /// moves on by them (when its clock has started).</summary>
    public static void Excuse(long ticks)
    {
        ForgeContext* context = ForgeStack.Context;
        if (context != null && ForgeStack.Calling != null && context->Deadline > 0 && ticks > 0)
        {
            context->Deadline += ticks;
        }
    }

    // A sixty-fourth of the limit, at least 64 KB
    private static long Slack(long limit) => Math.Max(64L << 10, limit / 64);

    /// <summary>Looks at the clock and the cancel, for the function that is running.</summary>
    internal static void Look(ForgeContext* context, ForgeCallee* callee)
    {
        context->Countdown = Ticks;
        int owner = callee->Owner;
        OwnerPage state = Page(owner);
        OwnerPage caller = Page(context->Owner);
        int index = owner & PageMask;
        int callerIndex = context->Owner & PageMask;
        if (Volatile.Read(ref state.Cancelled[index]) != 0 || Volatile.Read(ref caller.Cancelled[callerIndex]) != 0)
        {
            state.Cancelled[index] = 0;
            caller.Cancelled[callerIndex] = 0;
            throw new ASLLimitException(ASLLimit.Cancelled, "the host stopped the script");
        }

        if (context->Deadline < 0)
        {
            context->Deadline = Stopwatch.GetTimestamp() - context->Deadline;
            context->GcPause = GC.GetTotalPauseDuration().Ticks;
        }
        else if (context->Deadline != 0 && Stopwatch.GetTimestamp() > context->Deadline && !PausedByGC(context))
        {
            double seconds = caller.TimeLimit[callerIndex] / (double)Stopwatch.Frequency;
            throw new ASLLimitException(ASLLimit.Time, $"the script ran longer than its limit of {seconds:0.###} s");
        }
    }

    /// <summary>A deadline passed: the garbage collector's pauses since the clock started (or since the last such
    /// excuse) are not the script's time, so the deadline moves on by them. True when that puts it back ahead.</summary>
    private static bool PausedByGC(ForgeContext* context)
    {
        long pause = GC.GetTotalPauseDuration().Ticks;
        long paused = pause - context->GcPause;
        if (paused <= 0) return false;
        context->GcPause = pause;
        context->Deadline += (long)(paused * (Stopwatch.Frequency / (double)TimeSpan.TicksPerSecond));
        return Stopwatch.GetTimestamp() <= context->Deadline;
    }

    private static string Mb(long bytes) => $"{bytes / 1048576.0:0.#} MB";
}
