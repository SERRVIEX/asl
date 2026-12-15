#nullable enable
using System;

namespace ASL.Forge;

using System.ComponentModel;
using System.Runtime.CompilerServices;
using ASL.Bytecode;

/// <summary>What host code compiled ahead of time from a Forge script calls into, and how it is attached.</summary>
/// <remarks>
/// <para>
/// The host code a build generates (<c>ASLScript.AOT</c>) is Forge's own lowered code written out: each function one
/// method, a branch a <c>goto</c>, arithmetic, compares, array and field reads and writes, calls between
/// compiled functions as plain host code, with the operands as constants. What it does not write out — strings,
/// objects by name, exceptions, casts, tasks, the host — it runs with the very handler Forge would, on the same heap,
/// so a compiled script and a lowered one cannot disagree.
/// </para>
/// <para>
/// Compiled functions are attached to a script that was compiled from the same source
/// (<see cref="AttachAll"/>): Forge lowers it as it always does, the lowering is checked against the one the
/// that code was written from, and from then on every call to it runs that code. A function that no longer matches
/// is left to Forge.
/// </para>
/// </remarks>
[EditorBrowsable(EditorBrowsableState.Never)]
public static unsafe class ForgeCompiled
{
    // What FaultType says while a throw waits to be made
    private const string Pending = "\u0001pending throw";

    /// <summary>The fault a frameless function met, waiting for the first caller with a frame to raise
    /// it (its class); null when there is none.</summary>
    public static string? FaultType;

    /// <summary>The waiting fault's message.</summary>
    public static string? FaultMessage;

    /// <summary>A function that only throws, reached by a frameless function: what the first caller with a
    /// frame runs (in a frame of its own) to get the exception it throws. Null when there is none.</summary>
    public static void* PendingThrow;

    /// <summary>The words <see cref="PendingThrow"/> is called with.</summary>
    public static ulong[]? PendingArguments;

    /// <summary>How deep recursive frameless functions are, for the same limit Forge keeps.</summary>
    public static int Depth;

    /// <summary>The size of one instruction, for the generated code's arithmetic on them.</summary>
    public static int InstructionSize => sizeof(ForgeInstruction);

    /// <summary>Attaches a script's compiled functions, all of them or none.</summary>
    /// <param name="script">The script, made by <c>ASLScript.Forge</c> from the source that code was generated from.</param>
    /// <param name="functions">Each function's place in the script's bytecode.</param>
    /// <param name="fingerprints">The lowering each was written from.</param>
    /// <param name="bodies">The compiled functions.</param>
    /// <returns>Whether they were attached: false, and nothing attached, when any one no longer matches
    /// (compiled functions call each other directly, so one stale one would be wrong for all).</returns>
    public static bool AttachAll(ASLScript script, int[] functions, ulong[] fingerprints, nint[] bodies)
    {
        ArgumentNullException.ThrowIfNull(functions);
        ArgumentNullException.ThrowIfNull(fingerprints);
        ArgumentNullException.ThrowIfNull(bodies);
        if (script is not ForgeScript forge || functions.Length != fingerprints.Length || functions.Length != bodies.Length)
        {
            return false;
        }

        var callees = new nint[functions.Length];
        for (int i = 0; i < functions.Length; i++)
        {
            if ((uint)functions[i] >= (uint)script.Module.Functions.Count)
            {
                return false;
            }

            BytecodeFunction function = script.Module.Functions[functions[i]];
            ForgeCallee* callee = forge.Lowered.Prepare(function, out _);
            if (callee == null || Fingerprint(callee, forge.Lowered.CountOf(function)) != fingerprints[i])
            {
                return false;
            }

            callees[i] = (nint)callee;
        }

        for (int i = 0; i < callees.Length; i++)
        {
            ((ForgeCallee*)callees[i])->Compiled = (delegate*<ForgeInstruction*, ulong*, void>)bodies[i];
        }

        return true;
    }

    /// <summary>A function's instructions in a script, for compiled code that reads what they carry
    /// (a static's address).</summary>
    public static ForgeInstruction* CodeOf(ASLScript script, int function)
    {
        ForgeCallee* callee = script is ForgeScript forge ? forge.Lowered.Prepare(script.Module.Functions[function], out _) : null;
        return callee != null ? callee->Code : null;
    }

    /// <summary>A function's descriptor in a script: what a virtual call's table holds for it.</summary>
    public static void* CalleeOf(ASLScript script, int function)
        => script is ForgeScript forge ? forge.Lowered.Prepare(script.Module.Functions[function], out _) : null;

    /// <summary>The function a virtual call runs for an object of this class (null for none).</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static void* Target(ForgeInstruction* ip, long type)
    {
        var site = (ForgeCallSite*)ip->Table;
        return (ulong)type < (ulong)site->TargetCount ? site->Targets[type] : null;
    }

    /// <summary>A virtual call's frame, set up for the callee its table gave (as <see cref="Enter"/> does
    /// for a direct one); null when the stack is too deep.</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static ulong* EnterWith(ForgeInstruction* ip, ulong* f, void* target, out ForgeInstruction* code)
    {
        var site = (ForgeCallSite*)ip->Table;
        var callee = (ForgeCallee*)target;
        ulong* g = f + site->CallerFrameWords;
        var context = (ForgeContext*)f[ForgeStack.ContextWord];
        code = callee->Code;
        if (++context->Depth > ForgeStack.MostDepth || g + callee->FrameWords > context->End
            || !RuntimeHelpers.TryEnsureSufficientExecutionStack())
        {
            context->Depth--;
            return null;
        }

        ForgeStack.Enter(callee, g);
        g[ForgeStack.ContextWord] = (ulong)context;
        int* arguments = ForgeCallSite.Arguments(site);
        for (int i = 0; i < site->ArgumentCount; i++)
        {
            g[ForgeStack.FirstParameter + i] = f[arguments[i]];
        }

        return g;
    }

    /// <summary>A function's constants in a script (a string constant's address differs per run).</summary>
    public static ulong* ConstantsOf(ASLScript script, int function)
    {
        ForgeCallee* callee = script is ForgeScript forge ? forge.Lowered.Prepare(script.Module.Functions[function], out _) : null;
        return callee != null ? callee->Constants : null;
    }

    /// <summary>A frameless function's fault: recorded, for its caller to raise.</summary>
    public static void Fault(string type, string message)
    {
        FaultType = type;
        FaultMessage = message;
    }

    /// <summary>A recursive frameless function going one deeper: false (and a fault recorded) past the
    /// limit Forge keeps, or when the native stack is running out.</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static bool Deeper()
    {
        if (++Depth > ForgeStack.MostDepth || !RuntimeHelpers.TryEnsureSufficientExecutionStack())
        {
            Depth--;
            Fault("System.StackOverflowException", "calls nested too deep");
            return false;
        }

        return true;
    }

    /// <summary>A frameless function reaching a call to a function that only throws (a throw helper, as
    /// the library's collections keep their bounds checks small with): the call waits, as a fault does,
    /// for the first caller with a frame to make it.</summary>
    public static void ThrowLater(void* callee, ulong[] arguments)
    {
        PendingThrow = callee;
        PendingArguments = arguments;
        FaultType = Pending;
        FaultMessage = null;
    }

    /// <summary>The waiting fault raised at a frame's instruction: to its catch, or out of the frame.</summary>
    public static ForgeInstruction* RaiseFault(ForgeInstruction* ip, ulong* f)
    {
        if (PendingThrow != null && ReferenceEquals(FaultType, Pending))
        {
            return ForgeExceptions.Throw(ip, f, MakePending(f));
        }

        string type = FaultType ?? "System.Exception";
        FaultType = null;
        return ForgeExceptions.Raise(ip, f, type, FaultMessage ?? string.Empty);
    }

    /// <summary>The waiting fault raised in a frame with nowhere to catch it: the frame ends with it.</summary>
    public static void RaiseOut(ulong* f)
    {
        if (PendingThrow != null && ReferenceEquals(FaultType, Pending))
        {
            f[1] = (ulong)MakePending(f);
            return;
        }

        string type = FaultType ?? "System.Exception";
        FaultType = null;
        f[1] = (ulong)ForgeExceptions.Make(f, type, FaultMessage ?? string.Empty);
    }

    /// <summary>The words "index 7 is outside an array of 3", as Forge says them.</summary>
    public static string Outside(long index, long length) => ForgeExceptions.Outside(index, length, "an array");

    /// <summary>Runs one instruction with Forge's own handler; the instruction to go on with.</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static ForgeInstruction* Step(ForgeInstruction* ip, ulong* f) => ip->Handler(ip, f);

    /// <summary>A new object: its words (header counted) and its class's id.</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static ulong Allocate(ulong* f, int words, int classId)
        => (ulong)Sweeper.Allocate(f, words, Sweeper.Header(Sweeper.KindObject, (ulong)classId));

    /// <summary>
    /// A direct call's frame, set up as Forge's call sets it up (its arguments copied in), and the
    /// callee's code; null when the stack is too deep (the call is then left to Forge, which raises).
    /// </summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static ulong* Enter(ForgeInstruction* ip, ulong* f, out ForgeInstruction* code)
    {
        var site = (ForgeCallSite*)ip->Table;
        ForgeCallee* callee = site->Callee;
        ulong* g = f + site->CallerFrameWords;
        var context = (ForgeContext*)f[ForgeStack.ContextWord];
        code = callee->Code;
        if (++context->Depth > ForgeStack.MostDepth || g + callee->FrameWords > context->End
            || !RuntimeHelpers.TryEnsureSufficientExecutionStack())
        {
            context->Depth--;
            return null;
        }

        ForgeStack.Enter(callee, g);
        g[ForgeStack.ContextWord] = (ulong)context;
        int* arguments = ForgeCallSite.Arguments(site);
        for (int i = 0; i < site->ArgumentCount; i++)
        {
            g[ForgeStack.FirstParameter + i] = f[arguments[i]];
        }

        return g;
    }

    /// <summary>A direct call's frame gone: one call less deep.</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static void Leave(ulong* f) => ((ForgeContext*)f[ForgeStack.ContextWord])->Depth--;

    /// <summary>What a call threw, thrown on from the calling instruction; where to go on.</summary>
    public static ForgeInstruction* Thrown(ForgeInstruction* ip, ulong* f, ulong* g)
        => ForgeExceptions.Throw(ip, f, (ulong*)g[1]);

    /// <summary>A quotient as Forge divides (the divisor already known not to be zero).</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static long Div(long a, long b) => a == long.MinValue && b == -1 ? a : a / b;

    /// <summary>A remainder as Forge takes one (the divisor already known not to be zero).</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static long Rem(long a, long b) => a == long.MinValue && b == -1 ? 0 : a % b;

    /// <summary>A real to an integer, truncated and wrapped; nothing for NaN or infinity.</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static long RealToInt(double real)
        => Runtime.IntegerConversion.FromReal(real);

    /// <summary>What a function's lowering looks like, as far as compiled code depends on it: how many
    /// instructions, their operand words, and where each one goes.</summary>
    internal static ulong Fingerprint(ForgeCallee* callee, int count)
    {
        ulong hash = 14695981039346656037UL;
        void Mix(long value)
        {
            hash = (hash ^ (ulong)value) * 1099511628211UL;
        }

        ForgeInstruction* code = callee->Code;
        Mix(count);
        Mix(callee->FrameWords);
        for (int i = 0; i < count; i++)
        {
            ForgeInstruction* ip = code + i;
            Mix(ip->A);
            Mix(ip->B);
            Mix(ip->C);
            Mix(ip->Taken == null ? -1 : ip->Taken - code);
            Mix(ip->NotTaken == null ? -1 : ip->NotTaken - code);
        }

        for (int i = 0; i < callee->ConstantCount; i++)
        {
            Mix(callee->ConstantsAt + i);
        }

        return hash;
    }

    // The waiting throw made: the function run in a frame after this one, and what it threw
    private static ulong* MakePending(ulong* f)
    {
        var callee = (ForgeCallee*)PendingThrow;
        ulong[] arguments = PendingArguments ?? [];
        PendingThrow = null;
        PendingArguments = null;
        FaultType = null;
        ulong* g = f + ((ForgeCallee*)f[ForgeStack.CalleeWord])->FrameWords;
        var context = (ForgeContext*)f[ForgeStack.ContextWord];
        if (++context->Depth > ForgeStack.MostDepth || g + callee->FrameWords > context->End
            || !RuntimeHelpers.TryEnsureSufficientExecutionStack())
        {
            context->Depth--;
            return ForgeExceptions.Make(f, "System.StackOverflowException", "calls nested too deep");
        }

        ForgeStack.Enter(callee, g);
        g[ForgeStack.ContextWord] = (ulong)context;
        for (int i = 0; i < arguments.Length && i < callee->Parameters; i++)
        {
            g[ForgeStack.FirstParameter + i] = arguments[i];
        }

        ForgeStack.Run(callee, g);
        context->Depth--;
        return g[1] != 0
            ? (ulong*)g[1]
            : ForgeExceptions.Make(f, "System.InvalidOperationException", "a function that only throws returned");
    }
}
