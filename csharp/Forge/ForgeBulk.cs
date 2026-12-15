#nullable enable
using System;

namespace ASL.Forge;

using ASL.Bytecode;
using ASL.Semantics;

/// <summary>Bulk primitive operations implemented by precompiled interpreter handlers.</summary>
internal static unsafe class ForgeBulk
{
    // CopyItems: A whether the first D items of the array B were copied into the array C. False for structs, each copied
    // as its own, and for arrays too short or of two kinds: the library's loop says what is wrong with them
    internal static ForgeInstruction* CopyItems(ForgeInstruction* ip, ulong* frame)
    {
        var from = (ulong*)frame[ip->B];
        var into = (ulong*)frame[ip->C];
        int count = (int)frame[ip->D];
        bool whole = from != null && into != null && (uint)*from == (uint)*into && count >= 0
            && (ulong)count <= from[1] && (ulong)count <= into[1] && !HoldsStructs(ForgeArrays.Element(from));
        if (whole)
        {
            long width = (uint)*from & 0xFF;
            for (int at = 0; at < count;)
            {
                int some = Math.Min(ForgeLimits.Ticks, count - at);
                ForgeLimits.Charge(frame, some);
                Buffer.MemoryCopy((byte*)(from + 2) + at * width, (byte*)(into + 2) + at * width, some * width, some * width);
                at += some;
            }
        }

        frame[ip->A] = whole ? 1UL : 0UL;
        return ip + 1;
    }

    // A struct, or one that may be null
    private static bool HoldsStructs(ASLType element) =>
        BytecodeType.Of(element is NullableType nullable ? nullable.Element : element).Kind == BytecodeTypeKind.Struct;

    // The standard library's fill loop has no callbacks or allocations. Span.Fill lets the host
    // runtime use its vectorized memory operation without generating any ASL machine code.
    // Work is charged in bounded chunks, so large arrays cannot hide cancellation or a deadline.
    internal static ForgeInstruction* Fill<T>(ForgeInstruction* ip, ulong* frame) where T : unmanaged
    {
        var array = (ulong*)frame[ip->B];
        if (array == null)
            return ForgeExceptions.Raise(ip, frame, "System.NullReferenceException", "the array was null");

        ulong bits = frame[ip->C];
        if (ip->D != 0)
            bits = BitConverter.SingleToUInt32Bits((float)BitConverter.Int64BitsToDouble((long)bits));
        T value = *(T*)&bits;
        int length = (int)array[1];
        var data = (T*)(array + 2);
        ForgeLimits.Tick(frame); // the replaced direct call
        for (int at = 0; at < length;)
        {
            int count = Math.Min(ForgeLimits.Ticks, length - at);
            ForgeLimits.Charge(frame, count);
            new Span<T>(data + at, count).Fill(value);
            at += count;
        }

        frame[ip->A] = (ulong)array;
        return ip + 1;
    }

    // Only the primitive specializations of the library methods reach these handlers. Their
    // reference and struct versions keep the ordinary loops and their element-copy semantics.
    // Table carries the array's declared element metadata as immediate bits, not a table address.
    internal static ForgeInstruction* Slice<TCopy>(ForgeInstruction* ip, ulong* frame)
        where TCopy : struct, IBulkCopy
    {
        ForgeLimits.Tick(frame);
        var array = (ulong*)frame[ip->B];
        if (array == null)
            return ForgeExceptions.Raise(ip, frame, "System.NullReferenceException", "the array was null");

        int length = (int)array[1];
        ForgeLimits.Tick(frame); // the first call to place
        int from = Place((int)frame[ip->C], length);
        // The library's `end = int.maxValue` parameter is any, unlike its literal-default int
        // start. Its body converts end to int only after reading the array and computing from.
        // Match that ordinary Unbox exactly, including null, enum boxes and invalid arguments.
        var boxedEnd = (ulong*)frame[ip->D];
        int end = 0;
        if (boxedEnd != null)
        {
            if (Sweeper.KindOf(*boxedEnd) != Sweeper.KindBox)
                return ForgeExceptions.Raise(ip, frame, "System.InvalidCastException", "the value was not boxed");
            if (((uint)*boxedEnd & ForgeCasts.BoxTag) == ForgeCasts.BoxTag)
            {
                ulong? fitted = ForgeDynamic.FitNumber(boxedEnd, Bytecode.BytecodeTypeKind.I32);
                if (fitted is null)
                    return ForgeExceptions.Raise(ip, frame, "System.InvalidCastException", $"{ForgeDynamic.Describe(boxedEnd)} is not an int");
                end = (int)fitted.Value;
            }
            else end = (int)boxedEnd[1];
        }
        ForgeLimits.Tick(frame); // the second call to place
        int to = Place(end, length);
        int count = Math.Max(to - from, 0);
        ulong* made = Allocate<TCopy>(ip, frame, count);
        Copy<TCopy>(frame, (byte*)(array + 2) + (long)from * TCopy.Size, (byte*)(made + 2), count);
        return ip + 1;
    }

    internal static ForgeInstruction* Concat<TCopy>(ForgeInstruction* ip, ulong* frame)
        where TCopy : struct, IBulkCopy
    {
        ForgeLimits.Tick(frame);
        var array = (ulong*)frame[ip->B];
        var more = (ulong*)frame[ip->C];
        if (array == null || more == null)
            return ForgeExceptions.Raise(ip, frame, "System.NullReferenceException", "the array was null");

        int first = (int)array[1], second = (int)more[1];
        // The library adds two int lengths before ArrayNew checks the result. Keep its wrapping
        // arithmetic and its exception, including when the total exceeds int.MaxValue.
        int length = unchecked(first + second);
        if (length < 0)
            return ForgeExceptions.Raise(ip, frame, "System.OutOfRangeException", "an array cannot be shorter than nothing");

        ulong* made = Allocate<TCopy>(ip, frame, length);
        byte* data = (byte*)(made + 2);
        Copy<TCopy>(frame, (byte*)(array + 2), data, first);
        Copy<TCopy>(frame, (byte*)(more + 2), data + (long)first * TCopy.Size, second);
        return ip + 1;
    }

    private static int Place(int at, int length) => at < 0 ? Math.Max(0, length + at) : Math.Min(at, length);

    private static ulong* Allocate<TCopy>(ForgeInstruction* ip, ulong* frame, int length)
        where TCopy : struct, IBulkCopy
    {
        long words = 2 + (((long)length * TCopy.Size + 7) / sizeof(ulong));
        // Source arguments remain in the caller's traced frame while allocation may collect.
        // Publish the result immediately; copying does not allocate or invoke script callbacks.
        ulong* made = Sweeper.Allocate(frame, words, Sweeper.Header(Sweeper.KindArray, (uint)(nuint)ip->Table));
        made[1] = (ulong)length;
        frame[ip->A] = (ulong)made;
        return made;
    }

    private static void Copy<TCopy>(ulong* frame, byte* source, byte* destination, int length)
        where TCopy : struct, IBulkCopy
    {
        for (int at = 0; at < length;)
        {
            int count = Math.Min(ForgeLimits.Ticks, length - at);
            ForgeLimits.Charge(frame, count);
            TCopy.Copy(source + (long)at * TCopy.Size, destination + (long)at * TCopy.Size, count);
            at += count;
        }
    }
}

internal unsafe interface IBulkCopy
{
    static abstract int Size { get; }
    static abstract void Copy(byte* source, byte* destination, int count);
}

internal unsafe struct BulkByteCopy : IBulkCopy
{
    public static int Size => sizeof(byte);
    public static void Copy(byte* source, byte* destination, int count)
        => new ReadOnlySpan<byte>(source, count).CopyTo(new Span<byte>(destination, count));
}

internal unsafe struct BulkIntCopy : IBulkCopy
{
    public static int Size => sizeof(int);
    public static void Copy(byte* source, byte* destination, int count)
        => new ReadOnlySpan<int>(source, count).CopyTo(new Span<int>(destination, count));
}

internal unsafe struct BulkLongCopy : IBulkCopy
{
    public static int Size => sizeof(long);
    public static void Copy(byte* source, byte* destination, int count)
        => new ReadOnlySpan<long>(source, count).CopyTo(new Span<long>(destination, count));
}

internal unsafe struct BulkSingleCopy : IBulkCopy
{
    public static int Size => sizeof(float);
    public static void Copy(byte* source, byte* destination, int count)
    {
        // ASL loads a float into a double-valued frame slot, then narrows it on store. Use the
        // same conversions, including their treatment of NaN payloads and signed zero.
        for (int i = 0; i < count; i++)
            SingleElement.Store(destination, i, SingleElement.Load(source, i));
    }
}
