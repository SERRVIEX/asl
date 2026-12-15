#nullable enable
using System.Collections.Generic;

namespace ASL.Forge;

/// <summary>Each branch with the time limit's tick in it, by the branch: a loop's back edge counts its
/// time with no instruction of its own (ForgeCompiler merges a Tick into the branch after it).</summary>
internal static unsafe class ForgeTicking
{
    private static Dictionary<nint, nint>? _ticking;

    /// <summary>The ticking form of a branch handler, or 0 when it has none.</summary>
    public static nint Of(nint handler) => (_ticking ??= Make()).GetValueOrDefault(handler);

    private static Dictionary<nint, nint> Make() => new()
    {
        [(nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.Jump] = (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.JumpTick,
        [(nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchIf] = (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchIfTick,
        [(nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchInt<LtI>] = (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchIntTick<LtI>,
        [(nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchInt<LeI>] = (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchIntTick<LeI>,
        [(nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchInt<GtI>] = (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchIntTick<GtI>,
        [(nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchInt<GeI>] = (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchIntTick<GeI>,
        [(nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchInt<EqI>] = (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchIntTick<EqI>,
        [(nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchInt<NeI>] = (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchIntTick<NeI>,
        [(nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchReal<LtR>] = (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchRealTick<LtR>,
        [(nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchReal<LeR>] = (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchRealTick<LeR>,
        [(nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchReal<GtR>] = (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchRealTick<GtR>,
        [(nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchReal<GeR>] = (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchRealTick<GeR>,
        [(nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchReal<EqR>] = (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchRealTick<EqR>,
        [(nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchReal<NeR>] = (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchRealTick<NeR>,
        [(nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchIntK<LtI>] = (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchIntKTick<LtI>,
        [(nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchIntK<LeI>] = (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchIntKTick<LeI>,
        [(nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchIntK<GtI>] = (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchIntKTick<GtI>,
        [(nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchIntK<GeI>] = (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchIntKTick<GeI>,
        [(nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchIntK<EqI>] = (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchIntKTick<EqI>,
        [(nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchIntK<NeI>] = (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchIntKTick<NeI>,
        [(nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchRealK<LtR>] = (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchRealKTick<LtR>,
        [(nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchRealK<LeR>] = (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchRealKTick<LeR>,
        [(nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchRealK<GtR>] = (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchRealKTick<GtR>,
        [(nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchRealK<GeR>] = (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchRealKTick<GeR>,
        [(nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchRealK<EqR>] = (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchRealKTick<EqR>,
        [(nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchRealK<NeR>] = (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchRealKTick<NeR>,
    };
}
