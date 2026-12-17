#nullable enable
using System;

namespace ASL.Forge;

using System.ComponentModel;
using System.Runtime.InteropServices;

/// <summary>What a call needs to know about the function it calls: its code and the shape of its frame.</summary>
/// <remarks>
/// Native memory, made before the function's body is lowered, so a function that calls itself (or one
/// that calls back into it) can point at it while it is still being filled in.
/// </remarks>
[EditorBrowsable(EditorBrowsableState.Never)]
[StructLayout(LayoutKind.Sequential)]
public unsafe struct ForgeCallee
{
    public const int ReturnsNothing = 0;
    public const int ReturnsNumber = 1;
    public const int ReturnsReal = 2;
    public const int ReturnsReference = 3;

    public ForgeInstruction* Code;
    public ulong* Constants;
    public int FrameWords;
    public int Parameters;
    public int LocalsAt;
    public int Locals;
    public int ConstantsAt;
    public int ConstantCount;

    /// <summary>The frame words that only ever hold a float, one after another.</summary>
    public int FloatsAt;
    public int Floats;

    /// <summary>The frame words that hold references: what the collector follows, and what a call clears
    /// first (past the parameters) so it never follows what an earlier frame left there.</summary>
    public int* ReferenceWords;
    public int ReferenceCount;

    /// <summary>The first of <see cref="ReferenceWords"/> (they are in order) past the parameters: from it on,
    /// what a call clears.</summary>
    public int ClearedReferencesFrom;

    /// <summary>The module it belongs to (ForgeModule.Id): whose classes a fault in it is made of.</summary>
    public int Module;

    /// <summary>What it gives back: nothing, a number, a real or a reference (the Returns constants).</summary>
    public int Returns;

    /// <summary>The class of the plain struct it gives back, whose pointer alone does not say it; 0 for anything else.</summary>
    public int ReturnsStruct;

    /// <summary>Its code compiled ahead of time to host code (<see cref="ForgeCompiled"/>), run in place of the
    /// instructions when set; given the instructions and the frame.</summary>
    public delegate*<ForgeInstruction*, ulong*, void> Compiled;

    /// <summary>The same code with its arguments and result passed as a host method's are (<see cref="ForgeCompiled"/>),
    /// what compiled code calls: <c>delegate*&lt;ForgeContext*, ForgeCallee*, ulong*, long..., long&gt;</c>, or null.</summary>
    public void* Direct;

    /// <summary>The script (owner, ForgeLimits) whose module this function was lowered in: what it
    /// allocates counts against that one.</summary>
    public int Owner;
}

/// <summary>One call: whom it calls, where the caller's frame ends, and which words are the arguments.</summary>
/// <remarks>The argument word numbers follow the header in the same block (<see cref="Arguments"/>).</remarks>
[EditorBrowsable(EditorBrowsableState.Never)]
[StructLayout(LayoutKind.Sequential)]
public unsafe struct ForgeCallSite
{
    /// <summary>The callee of a direct call; null for a virtual one, which looks it up in <see cref="Targets"/>.</summary>
    public ForgeCallee* Callee;

    /// <summary>A virtual call's callee for each receiver type id; null where the type has none.</summary>
    public ForgeCallee** Targets;
    public int TargetCount;
    public int CallerFrameWords;
    public int ArgumentCount;

    /// <summary>The method's name (ForgeExceptions.Name), for "was called on a null".</summary>
    public int Name;

    public static int* Arguments(ForgeCallSite* site) => (int*)(site + 1);
}

/// <summary>What every frame of one run shares: where the stack ends, and how deep the calls are.</summary>
/// <remarks>Reached through frame word 2, which each call copies from its caller's: a load, where a thread
/// static is a call into the runtime on some platforms.</remarks>
[EditorBrowsable(EditorBrowsableState.Never)]
[StructLayout(LayoutKind.Sequential)]
public unsafe struct ForgeContext
{
    public ulong* End;
    public int Depth;

    /// <summary>Ticks left before the clock and the host's cancel are looked at (ForgeLimits).</summary>
    public int Countdown;

    /// <summary>When the call from the host that is running must stop by (a Stopwatch timestamp), or 0.</summary>
    public long Deadline;

    /// <summary>The owner whose call from the host is running: whose time limit the deadline is.</summary>
    public int Owner;

    /// <summary>The process's total garbage-collector pause (TimeSpan ticks) when the deadline was last set or
    /// moved: a pause since then is the runtime's, not the script's (ForgeLimits.Look).</summary>
    public long GcPause;

    /// <summary>What a function compiled code called threw, until its caller takes it: null when it returned.</summary>
    public ulong* Threw;

    /// <summary>How far down the host's stack is known to have room for compiled code to call (ForgeCompiled): looked
    /// at again below it.</summary>
    public nuint RoomTo;
}

/// <summary>The stack frames live on: one native block per thread, a callee's frame right after its caller's.</summary>
internal static unsafe class ForgeStack
{
    /// <summary>Words in a thread's stack: 8 MB.</summary>
    public const int Words = 1 << 20;

    /// <summary>Words kept past <see cref="ForgeContext.End"/>, for the frame a function without one is given when it
    /// faults.</summary>
    public const int Spare = 1024;

    /// <summary>How deep calls may nest before the call is handed to the interpreter (the host's stack is
    /// also checked as calls go deeper, ForgeOps.Enter).</summary>
    public const int MostDepth = 100000;

    /// <summary>The frame word that holds the run's <see cref="ForgeContext"/>.</summary>
    public const int ContextWord = 2;

    /// <summary>The frame word that holds the function's <see cref="ForgeCallee"/>, for the collector.</summary>
    public const int CalleeWord = 3;

    /// <summary>The frame word that holds the exception a catch in this frame caught (a landing pad
    /// reads it, a rethrow throws it on).</summary>
    public const int ExceptionWord = 4;

    /// <summary>The first parameter's word.</summary>
    public const int FirstParameter = 5;

    [ThreadStatic]
    private static ulong* _base;

    [ThreadStatic]
    private static ForgeContext* _context;

    [ThreadStatic]
    private static ulong* _calling;

    /// <summary>
    /// The frame that called out to the host (a host function) and is waiting for it, or null when no script
    /// is running: what the host allocating on Sweeper walks the stack from, and what a call back into a
    /// script starts after.
    /// </summary>
    public static ulong* Calling
    {
        get => _calling;
        set => _calling = value;
    }

    /// <summary>Where a call made from the host puts its frame: after the frame waiting on the host, else at the bottom.</summary>
    public static ulong* Free
        => _calling == null ? Base : _calling + ((ForgeCallee*)_calling[CalleeWord])->FrameWords;

    /// <summary>This thread's stack, made the first time it is needed.</summary>
    public static ulong* Base
    {
        get
        {
            if (_base == null)
            {
                _base = (ulong*)NativeMemory.AlignedAlloc((nuint)(Words * sizeof(ulong)), 64);
                // Zeroed: native memory comes back with what it held before, and a countdown left in it could be
                // billions of ticks, a first call that runs for seconds before the clock is looked at
                _context = (ForgeContext*)NativeMemory.AlignedAlloc((nuint)sizeof(ForgeContext), 64);
                *_context = default;
                _context->End = _base + Words - Spare;
                _context->RoomTo = nuint.MaxValue;
            }

            return _base;
        }
    }

    /// <summary>This thread's context (after <see cref="Base"/>).</summary>
    public static ForgeContext* Context => _context;

    /// <summary>Sets up a frame for a function: result and fault words, zeroed locals, constants.</summary>
    /// <remarks>Registers are not cleared: the bytecode writes every one before it reads it.</remarks>
    [System.Runtime.CompilerServices.MethodImpl(System.Runtime.CompilerServices.MethodImplOptions.AggressiveInlining)]
    public static void Enter(ForgeCallee* callee, ulong* frame)
    {
        frame[0] = 0;
        frame[1] = 0;
        frame[CalleeWord] = (ulong)callee;
        frame[ExceptionWord] = 0;

        // Each bound read once: the frame's stores could alias the callee as far as the host's compiler
        // knows, so a bound in the loop's test is read again every time round
        ulong* locals = frame + callee->LocalsAt;
        int count = callee->Locals;
        for (int i = 0; i < count; i++)
        {
            locals[i] = 0;
        }

        // Registers are written before they are read, but the collector reads every reference word
        int* words = callee->ReferenceWords;
        count = callee->ReferenceCount;
        for (int i = callee->ClearedReferencesFrom; i < count; i++)
        {
            frame[words[i]] = 0;
        }

        ulong* constants = frame + callee->ConstantsAt;
        ulong* from = callee->Constants;
        count = callee->ConstantCount;
        for (int i = 0; i < count; i++)
        {
            constants[i] = from[i];
        }
    }

    /// <summary>Runs a function's code in a frame already set up.</summary>
    [System.Runtime.CompilerServices.MethodImpl(System.Runtime.CompilerServices.MethodImplOptions.AggressiveInlining)]
    public static void Run(ForgeCallee* callee, ulong* frame)
    {
        if (callee->Compiled != null)
        {
            callee->Compiled(callee->Code, frame);
            return;
        }

        ForgeInstruction* ip = callee->Code;
        while (ip != null)
        {
            ip = ip->Handler(ip, frame);
        }
    }
}
