#nullable enable
using System;

namespace ASL.Forge;

/// <summary>A checked array element followed by a numeric field read, without an intermediate frame word.</summary>
internal static unsafe class ForgeArrayFields
{
    // B is the array, C its index, D the field word; Table keeps the original field's fault name.
    public static ForgeInstruction* Load<TFit>(ForgeInstruction* ip, ulong* f)
        where TFit : struct, IFitInt
    {
        var array = (ulong*)f[ip->B];
        long index = (long)f[ip->C];
        if (array == null || (ulong)index >= array[1])
        {
            return array == null
                ? ForgeExceptions.Raise(ip, f, "System.NullReferenceException", "the array was null")
                : ForgeExceptions.Raise(ip, f, "System.OutOfRangeException", ForgeExceptions.Outside(index, (long)array[1], "an array"));
        }

        var target = (ulong*)array[2 + index];
        if (target == null)
        {
            return ForgeExceptions.Raise(ip, f, "System.NullReferenceException",
                $"'{ForgeExceptions.NameOf((int)(nint)ip->Table)}' was read through a null");
        }

        f[ip->A] = TFit.Fit((long)target[ip->D]);
        return ip + 1;
    }

    public static ForgeInstruction* LoadReal<TFit>(ForgeInstruction* ip, ulong* f)
        where TFit : struct, IFitReal
    {
        var array = (ulong*)f[ip->B];
        long index = (long)f[ip->C];
        if (array == null || (ulong)index >= array[1])
        {
            return array == null
                ? ForgeExceptions.Raise(ip, f, "System.NullReferenceException", "the array was null")
                : ForgeExceptions.Raise(ip, f, "System.OutOfRangeException", ForgeExceptions.Outside(index, (long)array[1], "an array"));
        }

        var target = (ulong*)array[2 + index];
        if (target == null)
        {
            return ForgeExceptions.Raise(ip, f, "System.NullReferenceException",
                $"'{ForgeExceptions.NameOf((int)(nint)ip->Table)}' was read through a null");
        }

        f[ip->A] = TFit.Fit(BitConverter.Int64BitsToDouble((long)target[ip->D]));
        return ip + 1;
    }
}
