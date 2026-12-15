#nullable enable
using System;
using System.Runtime.CompilerServices;

namespace ASL.Runtime;

/// <summary>A real truncated toward zero and wrapped to its low 64 bits. Narrower integers keep their low bits.</summary>
internal static class IntegerConversion
{
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    internal static long FromReal(double value)
        => value >= -9223372036854775808.0 && value < 9223372036854775808.0 ? (long)value : Wrapped(value);

    private static long Wrapped(double value)
    {
        ulong bits = BitConverter.DoubleToUInt64Bits(value);
        int exponent = (int)((bits >> 52) & 0x7FF) - 1023;
        // Outside the signed range, all remaining integer bits come from the significand shifted left.
        // At 2^116 even its lowest bit is beyond 64 bits; this includes NaN and both infinities.
        if (exponent >= 116) return 0;
        ulong integer = ((bits & 0xFFFFFFFFFFFFFUL) | 0x10000000000000UL) << (exponent - 52);
        return unchecked((long)(bits >> 63 == 0 ? integer : 0UL - integer));
    }
}
