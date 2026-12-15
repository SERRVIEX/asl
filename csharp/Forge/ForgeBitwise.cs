#nullable enable
namespace ASL.Forge;

// Common mask operations selected from executed instruction counts. These handlers preserve the
// intermediate's width; they do not introduce a different integer or shift evaluation order.
internal static unsafe class ForgeBitwise
{
    internal static ForgeInstruction* AndNeg<TFit>(ForgeInstruction* ip, ulong* frame)
        where TFit : struct, IFitInt
    {
        ulong negative = TFit.Fit(unchecked(-(long)frame[ip->B]));
        frame[ip->A] = TFit.Fit((long)(frame[ip->C] & negative));
        return ip + 1;
    }

    internal static ForgeInstruction* AndNot<TFit>(ForgeInstruction* ip, ulong* frame)
        where TFit : struct, IFitInt
    {
        ulong complement = TFit.Fit(~(long)frame[ip->B]);
        frame[ip->A] = TFit.Fit((long)(frame[ip->C] & complement));
        return ip + 1;
    }
}
