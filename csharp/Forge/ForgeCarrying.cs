#nullable enable
using System.Collections.Generic;

namespace ASL.Forge;

/// <summary>Each arithmetic, compare and branch handler's form with its second operand a constant the
/// instruction carries (ForgeOps' IntK, RealK...): what ForgeCompiler lowers <c>n - 1</c> and <c>n &lt;= 0</c> to.</summary>
internal static unsafe class ForgeCarrying
{
    private static Dictionary<nint, (nint Carrying, bool Real)>? _carrying;
    private static HashSet<nint>? _real;

    /// <summary>The carrying form of a handler and whether its constant is a real, or 0 when it has none.</summary>
    public static (nint Carrying, bool Real) Of(nint handler)
    {
        Make();
        return _carrying!.GetValueOrDefault(handler);
    }

    /// <summary>Whether a carrying handler's constant is a real (its bits in Table) rather than an integer (in D).</summary>
    public static bool IsReal(nint carrying)
    {
        Make();
        return _real!.Contains(carrying);
    }

    private static void Make()
    {
        if (_carrying is not null)
        {
            return;
        }

        _carrying = [];
        _real = [];
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.Int<AddI, Int32Wide>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.IntK<AddI, Int32Wide>, false);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.Int<AddI, ByteWide>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.IntK<AddI, ByteWide>, false);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.Int<AddI, Whole>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.IntK<AddI, Whole>, false);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.Int<SubI, Int32Wide>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.IntK<SubI, Int32Wide>, false);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.Int<SubI, ByteWide>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.IntK<SubI, ByteWide>, false);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.Int<SubI, Whole>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.IntK<SubI, Whole>, false);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.Int<MulI, Int32Wide>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.IntK<MulI, Int32Wide>, false);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.Int<MulI, ByteWide>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.IntK<MulI, ByteWide>, false);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.Int<MulI, Whole>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.IntK<MulI, Whole>, false);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.Int<AndI, Int32Wide>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.IntK<AndI, Int32Wide>, false);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.Int<AndI, ByteWide>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.IntK<AndI, ByteWide>, false);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.Int<AndI, Whole>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.IntK<AndI, Whole>, false);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.Int<OrI, Int32Wide>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.IntK<OrI, Int32Wide>, false);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.Int<OrI, ByteWide>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.IntK<OrI, ByteWide>, false);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.Int<OrI, Whole>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.IntK<OrI, Whole>, false);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.Int<XorI, Int32Wide>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.IntK<XorI, Int32Wide>, false);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.Int<XorI, ByteWide>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.IntK<XorI, ByteWide>, false);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.Int<XorI, Whole>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.IntK<XorI, Whole>, false);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.Int<ShlI, Int32Wide>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.IntK<ShlI, Int32Wide>, false);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.Int<ShlI, ByteWide>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.IntK<ShlI, ByteWide>, false);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.Int<ShlI, Whole>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.IntK<ShlI, Whole>, false);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.Int<Shl32, Int32Wide>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.IntK<Shl32, Int32Wide>, false);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.Int<Shl32, ByteWide>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.IntK<Shl32, ByteWide>, false);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.Int<Shl32, Whole>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.IntK<Shl32, Whole>, false);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.Int<ShrI, Int32Wide>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.IntK<ShrI, Int32Wide>, false);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.Int<ShrI, ByteWide>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.IntK<ShrI, ByteWide>, false);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.Int<ShrI, Whole>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.IntK<ShrI, Whole>, false);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.Int<Shr32, Int32Wide>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.IntK<Shr32, Int32Wide>, false);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.Int<Shr32, ByteWide>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.IntK<Shr32, ByteWide>, false);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.Int<Shr32, Whole>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.IntK<Shr32, Whole>, false);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.Int<UshrI, Int32Wide>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.IntK<UshrI, Int32Wide>, false);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.Int<UshrI, ByteWide>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.IntK<UshrI, ByteWide>, false);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.Int<UshrI, Whole>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.IntK<UshrI, Whole>, false);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.Int<Ushr32, Int32Wide>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.IntK<Ushr32, Int32Wide>, false);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.Int<Ushr32, ByteWide>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.IntK<Ushr32, ByteWide>, false);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.Int<Ushr32, Whole>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.IntK<Ushr32, Whole>, false);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.Real<AddR, Single32>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.RealK<AddR, Single32>, true);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.Real<AddR, Double64>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.RealK<AddR, Double64>, true);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.Real<SubR, Single32>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.RealK<SubR, Single32>, true);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.Real<SubR, Double64>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.RealK<SubR, Double64>, true);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.Real<MulR, Single32>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.RealK<MulR, Single32>, true);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.Real<MulR, Double64>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.RealK<MulR, Double64>, true);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.Real<DivR, Single32>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.RealK<DivR, Single32>, true);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.Real<DivR, Double64>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.RealK<DivR, Double64>, true);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.Real<RemR, Single32>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.RealK<RemR, Single32>, true);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.Real<RemR, Double64>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.RealK<RemR, Double64>, true);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.CompareInt<LtI, Int32Wide>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.CompareIntK<LtI, Int32Wide>, false);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.CompareInt<LtI, ByteWide>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.CompareIntK<LtI, ByteWide>, false);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.CompareInt<LtI, Whole>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.CompareIntK<LtI, Whole>, false);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchInt<LtI>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchIntK<LtI>, false);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.CompareInt<LeI, Int32Wide>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.CompareIntK<LeI, Int32Wide>, false);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.CompareInt<LeI, ByteWide>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.CompareIntK<LeI, ByteWide>, false);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.CompareInt<LeI, Whole>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.CompareIntK<LeI, Whole>, false);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchInt<LeI>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchIntK<LeI>, false);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.CompareInt<GtI, Int32Wide>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.CompareIntK<GtI, Int32Wide>, false);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.CompareInt<GtI, ByteWide>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.CompareIntK<GtI, ByteWide>, false);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.CompareInt<GtI, Whole>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.CompareIntK<GtI, Whole>, false);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchInt<GtI>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchIntK<GtI>, false);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.CompareInt<GeI, Int32Wide>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.CompareIntK<GeI, Int32Wide>, false);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.CompareInt<GeI, ByteWide>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.CompareIntK<GeI, ByteWide>, false);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.CompareInt<GeI, Whole>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.CompareIntK<GeI, Whole>, false);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchInt<GeI>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchIntK<GeI>, false);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.CompareInt<EqI, Int32Wide>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.CompareIntK<EqI, Int32Wide>, false);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.CompareInt<EqI, ByteWide>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.CompareIntK<EqI, ByteWide>, false);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.CompareInt<EqI, Whole>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.CompareIntK<EqI, Whole>, false);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchInt<EqI>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchIntK<EqI>, false);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.CompareInt<NeI, Int32Wide>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.CompareIntK<NeI, Int32Wide>, false);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.CompareInt<NeI, ByteWide>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.CompareIntK<NeI, ByteWide>, false);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.CompareInt<NeI, Whole>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.CompareIntK<NeI, Whole>, false);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchInt<NeI>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchIntK<NeI>, false);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.CompareReal<LtR, Int32Wide>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.CompareRealK<LtR, Int32Wide>, true);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.CompareReal<LtR, ByteWide>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.CompareRealK<LtR, ByteWide>, true);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.CompareReal<LtR, Whole>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.CompareRealK<LtR, Whole>, true);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchReal<LtR>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchRealK<LtR>, true);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.CompareReal<LeR, Int32Wide>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.CompareRealK<LeR, Int32Wide>, true);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.CompareReal<LeR, ByteWide>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.CompareRealK<LeR, ByteWide>, true);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.CompareReal<LeR, Whole>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.CompareRealK<LeR, Whole>, true);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchReal<LeR>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchRealK<LeR>, true);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.CompareReal<GtR, Int32Wide>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.CompareRealK<GtR, Int32Wide>, true);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.CompareReal<GtR, ByteWide>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.CompareRealK<GtR, ByteWide>, true);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.CompareReal<GtR, Whole>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.CompareRealK<GtR, Whole>, true);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchReal<GtR>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchRealK<GtR>, true);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.CompareReal<GeR, Int32Wide>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.CompareRealK<GeR, Int32Wide>, true);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.CompareReal<GeR, ByteWide>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.CompareRealK<GeR, ByteWide>, true);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.CompareReal<GeR, Whole>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.CompareRealK<GeR, Whole>, true);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchReal<GeR>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchRealK<GeR>, true);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.CompareReal<EqR, Int32Wide>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.CompareRealK<EqR, Int32Wide>, true);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.CompareReal<EqR, ByteWide>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.CompareRealK<EqR, ByteWide>, true);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.CompareReal<EqR, Whole>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.CompareRealK<EqR, Whole>, true);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchReal<EqR>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchRealK<EqR>, true);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.CompareReal<NeR, Int32Wide>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.CompareRealK<NeR, Int32Wide>, true);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.CompareReal<NeR, ByteWide>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.CompareRealK<NeR, ByteWide>, true);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.CompareReal<NeR, Whole>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.CompareRealK<NeR, Whole>, true);
        Add((nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchReal<NeR>, (nint)(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)&ForgeOps.BranchRealK<NeR>, true);
    }

    private static void Add(nint handler, nint carrying, bool real)
    {
        _carrying![handler] = (carrying, real);
        if (real)
        {
            _real!.Add(carrying);
        }
    }
}
