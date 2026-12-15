#nullable enable
using System.Collections.Generic;

namespace ASL.Bytecode;

using ASL.Semantics;

/// <summary>Leaving a <c>try</c> early: its <c>finally</c> runs on the way out.</summary>
/// <remarks>
/// A <c>return</c>, <c>break</c>, <c>continue</c> or <c>yield break</c> inside a <c>try</c> (or its <c>catch</c>) leaves
/// it without reaching the end of the body, where the finally is generated for the normal path. So it generates every
/// finally it leaves, innermost first, before it jumps — the same copying the normal and the exceptional paths do.
/// Each copy runs outside its own try: what it throws goes to the try around it.
/// </remarks>
public sealed partial class BytecodeGenerator
{
    // The finally blocks around the code being generated, outermost first
    private readonly List<FinallyFrame> _finallies = [];

    // The exception each catch around the code being generated is handling, innermost last: what `throw;` rethrows
    private readonly List<BytecodeOperand> _caught = [];

    private void EnterFinally(BoundBlock? block, int unwindDepth)
    {
        if (block is not null)
        {
            _finallies.Add(new FinallyFrame(() => GenerateBlock(block), _breakTargets.Count, _continueTargets.Count, unwindDepth));
        }
    }

    private void ExitFinally(BoundBlock? block)
    {
        if (block is not null)
        {
            _finallies.RemoveAt(_finallies.Count - 1);
        }
    }

    /// <summary>Generates the finally blocks from <paramref name="keep"/> inward, innermost first: what leaving them runs.</summary>
    private void LeaveThrough(int keep)
    {
        if (keep < 0 || keep >= _finallies.Count)
        {
            return;
        }

        List<FinallyFrame> all = [.. _finallies];
        for (int i = all.Count - 1; i >= keep && _builder.Live; i--)
        {
            // While one is generated, it and the ones inside it are not around it
            _finallies.RemoveRange(i, _finallies.Count - i);
            List<BytecodeBlock> cut = _builder.CutUnwind(all[i].UnwindDepth);
            all[i].Generate();
            _builder.RestoreUnwind(cut);
        }

        _finallies.Clear();
        _finallies.AddRange(all);
    }

    /// <summary>The finally blocks a <c>break</c> leaves: those of the tries inside the loop or switch it ends.</summary>
    private void LeaveForBreak() => LeaveThrough(_finallies.FindIndex(f => f.Breaks >= _breakTargets.Count));

    /// <summary>The finally blocks a <c>continue</c> leaves: those of the tries inside the loop it goes on with.</summary>
    private void LeaveForContinue() => LeaveThrough(_finallies.FindIndex(f => f.Continues >= _continueTargets.Count));

    /// <summary>One finally: its block, how many loops and switches were open at its try (a break past them leaves
    /// it), and how many handlers were pushed outside it (where what it throws goes).</summary>
    private sealed record FinallyFrame(System.Action Generate, int Breaks, int Continues, int UnwindDepth);
}
