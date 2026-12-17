#nullable enable

namespace ASL.Forge;

/// <summary>Each branch with the time limit's tick in it, by the branch: a loop's back edge counts its
/// time with no instruction of its own (ForgeCompiler merges a Tick into the branch after it).</summary>
internal static unsafe class ForgeTicking
{
    internal static readonly HandlerTable<nint> Ticking = new(Fill);

    /// <summary>The ticking form of a branch handler, or 0 when it has none.</summary>
    public static nint Of(nint handler) => Ticking.Of(handler);

    private static void Fill(HandlerTable<nint> table)
    {
        table.Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.Jump, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.JumpTick);
        table.Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchIf, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchIfTick);
        table.Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchInt<LtI>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchIntTick<LtI>);
        table.Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchInt<LeI>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchIntTick<LeI>);
        table.Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchInt<GtI>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchIntTick<GtI>);
        table.Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchInt<GeI>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchIntTick<GeI>);
        table.Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchInt<EqI>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchIntTick<EqI>);
        table.Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchInt<NeI>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchIntTick<NeI>);
        table.Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchReal<LtR>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchRealTick<LtR>);
        table.Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchReal<LeR>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchRealTick<LeR>);
        table.Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchReal<GtR>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchRealTick<GtR>);
        table.Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchReal<GeR>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchRealTick<GeR>);
        table.Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchReal<EqR>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchRealTick<EqR>);
        table.Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchReal<NeR>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchRealTick<NeR>);
        table.Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchIntK<LtI>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchIntKTick<LtI>);
        table.Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchIntK<LeI>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchIntKTick<LeI>);
        table.Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchIntK<GtI>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchIntKTick<GtI>);
        table.Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchIntK<GeI>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchIntKTick<GeI>);
        table.Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchIntK<EqI>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchIntKTick<EqI>);
        table.Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchIntK<NeI>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchIntKTick<NeI>);
        table.Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchRealK<LtR>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchRealKTick<LtR>);
        table.Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchRealK<LeR>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchRealKTick<LeR>);
        table.Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchRealK<GtR>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchRealKTick<GtR>);
        table.Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchRealK<GeR>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchRealKTick<GeR>);
        table.Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchRealK<EqR>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchRealKTick<EqR>);
        table.Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchRealK<NeR>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchRealKTick<NeR>);
    }
}
