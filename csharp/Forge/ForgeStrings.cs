#nullable enable
using System;
using System.Collections.Generic;
using System.Numerics;

namespace ASL.Forge;

using System.Runtime.CompilerServices;
using System.Text;
using ASL.Runtime;

/// <summary>Strings on ASL's heap: immutable UTF-16, as the interpreter's are, so every rule matches.</summary>
/// <remarks>
/// <para>
/// A string is its header (kind string, and how many code points it holds — what <c>Length</c> answers),
/// a word with its length in UTF-16 units, then the units. UTF-16 rather than code points because the
/// interpreter's strings are host strings: <c>Length</c> and indexing count code points, while
/// <c>Substring</c>, <c>IndexOf</c> and the rest count units, and keeping the same units keeps every one
/// of those answers the same — and lets the host's span routines run straight over this memory. The length is the
/// low half of its word; the high half keeps the text's hash once something asked for it.
/// </para>
/// <para>
/// A null string reads as empty where the interpreter reads it so (joining, comparing to text), and is a
/// fault where it faults (its length, an index into it).
/// </para>
/// </remarks>
internal static unsafe class ForgeStrings
{
    /// <summary>A string of these units, on the heap (may collect first).</summary>
    public static ulong* Make(ulong* frame, ReadOnlySpan<char> text)
    {
        ulong* made = Reserve(frame, text.Length);
        text.CopyTo(new Span<char>(made + 2, text.Length));
        Finish(made);
        return made;
    }

    /// <summary>A string with room for this many units, to be filled and then <see cref="Finish"/>ed.</summary>
    public static ulong* Reserve(ulong* frame, int units)
    {
        ulong* made = Sweeper.Allocate(frame, 2 + (((units * 2L) + 7) / 8), Sweeper.Header(Sweeper.KindString, 0));
        made[1] = (ulong)units;
        return made;
    }

    /// <summary>Counts the code points of a filled string into its header.</summary>
    public static void Finish(ulong* text)
    {
        ReadOnlySpan<char> units = Span(text);
        int count = 0;
        for (int i = 0; i < units.Length; i += i + 1 < units.Length && char.IsSurrogatePair(units[i], units[i + 1]) ? 2 : 1)
        {
            count++;
        }

        Finish(text, count);
    }

    /// <summary>Records an already known code point count without rescanning the payload.</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static void Finish(ulong* text, int count)
    {
        // Only the kind and the count: what Sweeper keeps above them (the owner, the size class) stays
        text[0] = (text[0] & ~0xFFFFFFFFFFUL) | Sweeper.Header(Sweeper.KindString, (uint)count);
    }

    /// <summary>A string kept for as long as its module: a function's constant.</summary>
    public static ulong* Constant(ForgeModule module, string text)
    {
        var made = (ulong*)module.Allocate((int)(2 + (((text.Length * 2L) + 7) / 8)) * sizeof(ulong));
        made[0] = Sweeper.ImmortalBit | Sweeper.Header(Sweeper.KindString, 0);
        made[1] = (ulong)text.Length;
        text.AsSpan().CopyTo(new Span<char>(made + 2, text.Length));
        Finish(made);
        return made;
    }

    /// <summary>Its units; empty for null.</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static ReadOnlySpan<char> Span(ulong* text)
        => text == null ? default : new ReadOnlySpan<char>(text + 2, (int)(uint)text[1]);

    /// <summary>How many code points it holds.</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static int CodePoints(ulong* text) => (int)(text[0] & 0xFFFFFFFF);

    /// <summary>Whether a reference is a string (rather than an object or an array).</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static bool IsString(ulong* block) => block != null && Sweeper.KindOf(*block) == Sweeper.KindString;

    /// <summary>The code point at a code-point index (in range).</summary>
    public static int CharAt(ulong* text, int index)
    {
        ReadOnlySpan<char> units = Span(text);
        if (CodePoints(text) == units.Length)
        {
            return units[index];
        }

        int at = 0;
        for (int i = 0; i < units.Length; i += i + 1 < units.Length && char.IsSurrogatePair(units[i], units[i + 1]) ? 2 : 1)
        {
            if (at++ == index)
            {
                return i + 1 < units.Length && char.IsSurrogatePair(units[i], units[i + 1])
                    ? char.ConvertToUtf32(units[i], units[i + 1])
                    : units[i];
            }
        }

        return 0;
    }

    /// <summary>Decimal width including the sign. Unsigned magnitude also covers long.MinValue.</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static int DecimalLength(long value)
    {
        ulong n = value < 0 ? unchecked((ulong)-value) : (ulong)value;
        int width = value < 0 ? 2 : 1;
        while (n >= 10_000)
        {
            n /= 10_000;
            width += 4;
        }
        return width + (n >= 1000 ? 3 : n >= 100 ? 2 : n >= 10 ? 1 : 0);
    }

    /// <summary>Writes the number at the end of the available span and returns its start.</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static int WriteDecimal(Span<char> digits, long value)
    {
        ulong n = value < 0 ? unchecked((ulong)-value) : (ulong)value;
        int index = digits.Length;
        do
        {
            digits[--index] = (char)('0' + n % 10);
            n /= 10;
        } while (n != 0);
        if (value < 0) digits[--index] = '-';
        return index;
    }

    public static ulong* OfLong(ulong* frame, long value)
    {
        int width = DecimalLength(value);
        ulong* made = Reserve(frame, width);
        WriteDecimal(new Span<char>(made + 2, width), value);
        Finish(made, width);
        return made;
    }

    /// <summary>Writes a real to the Forge heap without an intermediate managed string.</summary>
    public static ulong* OfReal<T>(ulong* frame, T value) where T : struct, IFloatingPointIeee754<T>
    {
        // Up to 17 significant digits plus the sign, decimal point, exponent or trailing .0.
        Span<char> buffer = stackalloc char[32];
        ReadOnlySpan<char> text = RuntimeRules.FormatReal(value, buffer);
        ulong* made = Reserve(frame, text.Length);
        text.CopyTo(new Span<char>(made + 2, text.Length));
        Finish(made, text.Length);
        return made;
    }

    /// <summary>A code point as text.</summary>
    public static ulong* OfChar(ulong* frame, long code)
    {
        Span<char> pair = stackalloc char[2];
        int units = new Rune((int)code).EncodeToUtf16(pair);
        return Make(frame, pair[..units]);
    }

    /// <summary>The ordinal hash the host gives the same text, so a map hashes as it does in the interpreter.</summary>
    public static int Hash(ulong* text)
    {
        // FNV-1a over the UTF-16 units: the same text hashes the same in every process (the runtime's
        // own string hash is randomized per process, so a hash kept anywhere would not survive a restart)
        // Worked out once for a string: kept above its length (0 for not yet)
        uint hash = (uint)(text[1] >> 32);
        if (hash != 0) return unchecked((int)hash);
        hash = 2166136261;
        foreach (char unit in Span(text))
        {
            hash = (hash ^ unit) * 16777619;
        }

        text[1] |= (ulong)hash << 32;
        return unchecked((int)hash);
    }

    /// <summary>Whether two strings (neither null) hold the same text.</summary>
    public static bool Same(ulong* left, ulong* right)
    {
        if (left == right) return true;
        ulong a = left[1];
        ulong b = right[1];
        if ((uint)a != (uint)b || (a >> 32 != b >> 32 && a >> 32 != 0 && b >> 32 != 0)) return false;

        // A word at a time (a name is two or three), the last one's units only
        int units = (int)a;
        if (units > 64) return Span(left).SequenceEqual(Span(right));
        ulong* end = left + 2 + (units >> 2);
        for (left += 2, right += 2; left < end; left++, right++)
            if (*left != *right) return false;
        int rest = units & 3;
        return rest == 0 || (*left ^ *right) << (64 - rest * 16) == 0;
    }
}

/// <summary>References held only by a handler between two allocations, kept alive by the collector.</summary>
internal static unsafe class ForgeTemporaries
{
    private static readonly List<nint> Held = [];

    /// <summary>Everything held now.</summary>
    public static List<nint> All => Held;

    public static void Hold(ulong* block) => Held.Add((nint)block);

    public static void Release(int count) => Held.RemoveRange(Held.Count - count, count);

    /// <summary>Lets go of everything held after the first <paramref name="count"/>.</summary>
    public static void Truncate(int count)
    {
        if (Held.Count > count)
        {
            Held.RemoveRange(count, Held.Count - count);
        }
    }
}
