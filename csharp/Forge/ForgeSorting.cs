#nullable enable
using System;

namespace ASL.Forge;

using ASL.Semantics;

/// <summary>
/// Sorting what needs no script to compare: numbers and text in their own order (<c>System.Arrays.sortItems</c>), and the
/// order a list's keys give it (<c>System.Collections.Sorting.orderOf</c>). Anything else is sorted by the library (<c>List.sort</c>).
/// </summary>
internal static unsafe class ForgeSorting
{
    // SortItems: A whether the first C items of the array B were sorted, in their own order; false for items only a
    // script can order
    public static ForgeInstruction* SortItems(ForgeInstruction* ip, ulong* f)
    {
        f[ip->A] = Sorted((ulong*)f[ip->B], (int)f[ip->C]) ? 1UL : 0UL;
        return ip + 1;
    }

    private static bool Sorted(ulong* array, int count)
    {
        if (array == null || count < 0 || (ulong)count > array[1]) return false;
        void* items = array + 2;
        switch (ForgeArrays.Element(array).Kind)
        {
            case TypeKind.Int: new Span<int>(items, count).Sort(); return true;
            case TypeKind.Long: new Span<long>(items, count).Sort(); return true;
            case TypeKind.Byte: new Span<byte>(items, count).Sort(); return true;

            // A -0 is equal to a 0 and told from it: left to the library, which keeps equal items in their order
            case TypeKind.Float:
                var floats = new Span<float>(items, count);
                foreach (float item in floats) if (item == 0 && float.IsNegative(item)) return false;
                floats.Sort();
                return true;
            case TypeKind.Double:
                var doubles = new Span<double>(items, count);
                foreach (double item in doubles) if (item == 0 && double.IsNegative(item)) return false;
                doubles.Sort();
                return true;

            // Text by its characters, null first
            case TypeKind.String:
                new Span<nuint>(items, count).Sort(static (a, b) => a == 0 || b == 0
                    ? (a != 0).CompareTo(b != 0)
                    : ForgeStrings.Span((ulong*)a).SequenceCompareTo(ForgeStrings.Span((ulong*)b)));
                return true;
            default: return false;
        }
    }

    // OrderOf: A where each item goes by its key (the double[] B), least first, or greatest first when C: the items'
    // indexes in order, in an int[]. Equal keys keep their order
    public static ForgeInstruction* OrderOf(ForgeInstruction* ip, ulong* f)
    {
        ulong* array = (ulong*)f[ip->B];
        bool descending = (f[ip->C] & 1) != 0;
        if (array == null) return ForgeLibrary.NoArray(ip, f);
        var keys = new ReadOnlySpan<double>(array + 2, (int)array[1]);
        var order = new (double Key, int Index)[keys.Length];
        for (int i = 0; i < order.Length; i++) order[i] = (keys[i], i);
        if (descending) Array.Sort(order, static (a, b) => b.Key.CompareTo(a.Key) is not 0 and var by ? by : a.Index - b.Index);
        else Array.Sort(order, static (a, b) => a.Key.CompareTo(b.Key) is not 0 and var by ? by : a.Index - b.Index);
        var indexes = new int[order.Length];
        for (int i = 0; i < order.Length; i++) indexes[i] = order[i].Index;
        f[ip->A] = (ulong)ForgeLibrary.NewInts(f, indexes);
        return ip + 1;
    }
}
