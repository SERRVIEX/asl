#nullable enable
using System;

namespace ASL.Forge;

using System.Runtime.CompilerServices;

/// <summary>Calls into Forge from the host: from a host program, or from a host function a script called.</summary>
/// <remarks>
/// The frame goes where the stack is free: at the bottom when no script is running, or right after
/// the frame waiting on the host when one is (a host function calling back into the script), so a call
/// from the host nests like a call from script and the collector walks one stack either way.
/// </remarks>
internal static unsafe class ForgeCalls
{

    /// <summary>Runs a function with its arguments' words; what it threw, or null.</summary>
    public static ulong* Invoke(ForgeCallee* callee, ReadOnlySpan<ulong> arguments, out ulong result)
    {
        bool outermost = ForgeStack.Calling == null;
        using ForgeGate.Hold gate = ForgeGate.Enter();
        ulong* thrown = Run(callee, arguments, out result, outermost);

        // A struct comes out as a copy of its own, which says what it is
        if (callee->ReturnsStruct != 0 && thrown == null && result != 0)
        {
            result = (ulong)ForgeStructs.Boxed(ForgeStack.Calling, (ulong*)result, callee->ReturnsStruct);
        }

        // The call is over: what it queued (a promise's reactions, an async function going on) runs
        // now, before the host hears back. What the call gave back is held while they run, since they
        // can collect.
        if (outermost && ForgeEventLoop.Waiting(callee->Owner))
        {
            int held = 0;
            if (thrown != null)
            {
                ForgeTemporaries.Hold(thrown);
                held++;
            }

            if (callee->Returns == ForgeCallee.ReturnsReference && result != 0)
            {
                ForgeTemporaries.Hold((ulong*)result);
                held++;
            }

            try
            {
                ForgeEventLoop.Drain(callee->Owner);
            }
            finally
            {
                ForgeTemporaries.Release(held);
            }
        }

        return thrown;
    }

    /// <summary>A delegate's callee and its arguments' words: a carried target goes first.</summary>
    public static ForgeCallee* Through(ulong* made, ReadOnlySpan<ulong> arguments, out ulong[] words)
    {
        var callee = (ForgeCallee*)made[2];
        bool carried = made[1] != 0;
        words = new ulong[arguments.Length + (carried ? 1 : 0)];
        if (carried)
        {
            words[0] = made[1];
        }

        arguments.CopyTo(words.AsSpan(carried ? 1 : 0));
        return callee;
    }

    private static ulong* Run(ForgeCallee* callee, ReadOnlySpan<ulong> arguments, out ulong result, bool outermost)
    {
        result = 0;
        ulong* f = ForgeStack.Free;
        ForgeContext* context = ForgeStack.Context;

        // What the host held before the run (the arguments it made) stays held after a stop: only what the frames
        // held since is let go of
        int kept = ForgeTemporaries.All.Count;
        if (outermost)
        {
            context->Depth = 0;
            ForgeLimits.Start(context, callee->Owner);
        }

        // A call from the host with nothing running has the whole host stack; one from a host function the script
        // called is nested in it, and asks
        if (++context->Depth > ForgeStack.MostDepth || f + callee->FrameWords > context->End
            || (!outermost && !RuntimeHelpers.TryEnsureSufficientExecutionStack()))
        {
            context->Depth--;
            if (!outermost)
            {
                return ForgeExceptions.Make(ForgeStack.Calling, "System.StackOverflowException", "calls nested too deep");
            }

            throw new InsufficientExecutionStackException("calls nested too deep");
        }

        ForgeStack.Enter(callee, f);
        f[ForgeStack.ContextWord] = (ulong)context;
        for (int i = 0; i < callee->Parameters; i++)
        {
            f[ForgeStack.FirstParameter + i] = i < arguments.Length ? arguments[i] : 0;
        }

        try
        {
            ForgeStack.Run(callee, f);
        }
        catch (ASLLimitException) when (outermost)
        {
            // Stopped by a limit, from however deep: what the frames in between were holding is let go
            // here, where the run began, so the next call starts clean
            Abandon(context, kept);
            throw;
        }

        context->Depth--;
        result = f[0];
        return (ulong*)f[1];
    }

    // Forge's state after a stop: no frames, nothing held since the run began, no host call open
    private static void Abandon(ForgeContext* context, int kept)
    {
        context->Depth = 0;
        ForgeTemporaries.Truncate(kept);
        ForgeStack.Calling = null;
    }
}
