#nullable enable
using System.Runtime.CompilerServices;

namespace ASL.Forge;

/// <summary>What a value takes where it is kept in memory. Code works with a number as a whole word (a float as a
/// double), and so does everything that is not a plain struct.</summary>
internal enum ForgeCell
{
    /// <summary>A whole word: a long, a double, a reference, or any field of a class.</summary>
    Word,

    /// <summary>A byte or a flag.</summary>
    Byte,

    /// <summary>An int or a char.</summary>
    Int,

    /// <summary>A float.</summary>
    Single,
}

/// <summary>
/// Where a field is in what it belongs to: how many bytes from the object's header, or from the word before a plain
/// struct's first value, and what it takes there. One number, kept as a field's place by everything that looks fields up.
/// </summary>
internal static unsafe class ForgeCells
{
    private const int CellBits = 2;

    /// <summary>Set on the address of a value that takes less than a word: what reads through an address of an int may be
    /// given a local's, a whole word, or a struct's field.</summary>
    public const ulong Narrow = 1UL << 62;

    public static int Place(int offset, ForgeCell cell) => (offset << CellBits) | (int)cell;

    public static int OffsetOf(int place) => place >> CellBits;

    public static ForgeCell CellOf(int place) => (ForgeCell)(place & ((1 << CellBits) - 1));

    /// <summary>The bytes a value takes, what its address is a multiple of too.</summary>
    public static int SizeOf(ForgeCell cell) => cell switch
    {
        ForgeCell.Byte => 1,
        ForgeCell.Int or ForgeCell.Single => 4,
        _ => 8,
    };

    /// <summary>A value as code works with it.</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static ulong Read(ulong* holder, int place)
    {
        byte* at = (byte*)holder + OffsetOf(place);
        return CellOf(place) switch
        {
            ForgeCell.Byte => ByteElement.Load(at, 0),
            ForgeCell.Int => IntElement.Load(at, 0),
            ForgeCell.Single => SingleElement.Load(at, 0),
            _ => *(ulong*)at,
        };
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static void Write(ulong* holder, int place, ulong word)
    {
        byte* at = (byte*)holder + OffsetOf(place);
        switch (CellOf(place))
        {
            case ForgeCell.Byte: ByteElement.Store(at, 0, word); break;
            case ForgeCell.Int: IntElement.Store(at, 0, word); break;
            case ForgeCell.Single: SingleElement.Store(at, 0, word); break;
            default: *(ulong*)at = word; break;
        }
    }

    /// <summary>The plain struct at a place, as code holds one: the word before its first value.</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static ulong* Inside(ulong* holder, int place) => (ulong*)((byte*)holder + OffsetOf(place) - sizeof(ulong));

    /// <summary>The whole words some bytes take.</summary>
    public static int WordsOf(int bytes) => (bytes + sizeof(ulong) - 1) / sizeof(ulong);
}
