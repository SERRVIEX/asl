#nullable enable
using System;
using System.Runtime.CompilerServices;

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

    // The same of a field that takes less than a word, in a plain struct the object holds: D the bytes to it
    public static ForgeInstruction* LoadCell<TElement, TFit>(ForgeInstruction* ip, ulong* f)
        where TElement : struct, IElement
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

        var target = (byte*)array[2 + index];
        if (target == null)
        {
            return ForgeExceptions.Raise(ip, f, "System.NullReferenceException",
                $"'{ForgeExceptions.NameOf((int)(nint)ip->Table)}' was read through a null");
        }

        f[ip->A] = TFit.Fit((long)TElement.Load(target + ip->D, 0));
        return ip + 1;
    }

    // The same of an array of plain structs: D how many bytes on the field is from the word before the element, Table the
    // bytes of each. An element is never null
    public static ForgeInstruction* LoadInside<TElement, TFit>(ForgeInstruction* ip, ulong* f)
        where TElement : struct, IElement
        where TFit : struct, IFitInt
    {
        byte* at = Inside(ip, f, out ForgeInstruction* fault);
        if (at == null) return fault;
        f[ip->A] = TFit.Fit((long)TElement.Load(at, 0));
        return ip + 1;
    }

    public static ForgeInstruction* LoadInsideReal<TFit>(ForgeInstruction* ip, ulong* f)
        where TFit : struct, IFitReal
    {
        byte* at = Inside(ip, f, out ForgeInstruction* fault);
        if (at == null) return fault;
        f[ip->A] = TFit.Fit(*(double*)at);
        return ip + 1;
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    private static byte* Inside(ForgeInstruction* ip, ulong* f, out ForgeInstruction* fault)
    {
        var array = (ulong*)f[ip->B];
        long index = (long)f[ip->C];
        if (array == null || (ulong)index >= array[1])
        {
            fault = array == null
                ? ForgeExceptions.Raise(ip, f, "System.NullReferenceException", "the array was null")
                : ForgeExceptions.Raise(ip, f, "System.OutOfRangeException", ForgeExceptions.Outside(index, (long)array[1], "an array"));
            return null;
        }

        fault = null;
        return (byte*)(array + 1) + index * (long)ip->Table + ip->D;
    }
}
