#nullable enable
using System;
using System.Runtime.CompilerServices;

namespace ASL.Forge;

using System.Text;

/// <summary>The string instructions and intrinsics, each as the interpreter answers it (InterpreterStep, Intrinsics).</summary>
/// <remarks>
/// Operands as everywhere: A the destination word, B, C and D the sources (receiver, then arguments).
/// A fault (a null where the interpreter faults, an index outside a string) marks the frame and stops.
/// </remarks>
internal static unsafe class ForgeStringOps
{
    // ---- instructions ------------------------------------------------------------------------

    // Joined: a null reads as empty
    public static ForgeInstruction* Concat(ForgeInstruction* ip, ulong* f)
    {
        ulong* left = S(f, ip->B);
        ulong* right = S(f, ip->C);
        int a = left == null ? 0 : (int)left[1];
        int b = right == null ? 0 : (int)right[1];
        if (a > int.MaxValue - b) return TooLong(ip, f);
        ulong* made = ForgeStrings.Reserve(f, a + b);
        var units = new Span<char>(made + 2, a + b);
        int start = units.Length;
        int count = Prepend(S(f, ip->C), units, ref start);
        count += Prepend(S(f, ip->B), units, ref start);
        ForgeStrings.Finish(made, count);
        f[ip->A] = (ulong)made;
        return ip + 1;
    }

    /// <summary>Builds a concatenation in one allocation, formatting integers directly into the result.</summary>
    [MethodImpl(MethodImplOptions.AggressiveOptimization)]
    public static ForgeInstruction* ConcatMany(ForgeInstruction* ip, ulong* f)
    {
        var pieces = new ReadOnlySpan<int>(ip->Table, ip->B);
        long length = 0;
        foreach (int part in pieces)
        {
            length += part < 0
                ? ForgeStrings.DecimalLength((long)f[~part])
                : ForgeStrings.Span(S(f, part)).Length;
        }

        if (length > int.MaxValue) return TooLong(ip, f);
        ulong* made = ForgeStrings.Reserve(f, (int)length);
        var units = new Span<char>(made + 2, (int)length);
        int start = units.Length;
        int count = 0;
        // Work backwards so integer digits can be written from the least significant one.
        // Reserve may collect. Re-read sources and delay overwriting any aliased destination.
        for (int i = pieces.Length - 1; i >= 0; i--)
        {
            int part = pieces[i];
            if (part < 0)
            {
                int end = start;
                start = ForgeStrings.WriteDecimal(units[..end], (long)f[~part]);
                count += end - start;
            }
            else
            {
                count += Prepend(S(f, part), units, ref start);
            }
        }
        ForgeStrings.Finish(made, count);
        f[ip->A] = (ulong)made;
        return ip + 1;
    }

    // Only a surrogate pair spanning the join can change the sum of the stored counts.
    // Empty or null pieces leave the boundary in place for the next nonempty piece.
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    private static int Prepend(ulong* text, Span<char> units, ref int start)
    {
        ReadOnlySpan<char> part = ForgeStrings.Span(text);
        if (part.IsEmpty) return 0;
        int count = ForgeStrings.CodePoints(text);
        if (start < units.Length && char.IsSurrogatePair(part[^1], units[start])) count--;
        start -= part.Length;
        part.CopyTo(units[start..]);
        return count;
    }

    private static ForgeInstruction* TooLong(ForgeInstruction* ip, ulong* f)
        => Fault(ip, f, "System.OutOfRangeException", "the string is too long");

    // Equal as text; two nulls are equal, a null and any text (even empty) are not
    public static ForgeInstruction* Equal(ForgeInstruction* ip, ulong* f)
    {
        f[ip->A] = Same(S(f, ip->B), S(f, ip->C)) ? 1UL : 0UL;
        return ip + 1;
    }

    public static ForgeInstruction* NotEqual(ForgeInstruction* ip, ulong* f)
    {
        f[ip->A] = Same(S(f, ip->B), S(f, ip->C)) ? 0UL : 1UL;
        return ip + 1;
    }

    public static ForgeInstruction* Length(ForgeInstruction* ip, ulong* f)
    {
        ulong* text = S(f, ip->B);
        if (text == null)
        {
            return Fault(ip, f, "System.NullReferenceException", "the string was null");
        }

        f[ip->A] = (ulong)ForgeStrings.CodePoints(text);
        return ip + 1;
    }

    public static ForgeInstruction* Index(ForgeInstruction* ip, ulong* f)
    {
        ulong* text = S(f, ip->B);
        long index = (long)f[ip->C];
        if (text == null || index < 0 || index >= ForgeStrings.CodePoints(text))
        {
            return text == null
                ? Fault(ip, f, "System.NullReferenceException", "the string was null")
                : Fault(ip, f, "System.OutOfRangeException", ForgeExceptions.Outside(index, ForgeStrings.CodePoints(text), "a string"));
        }

        f[ip->A] = (ulong)ForgeStrings.CharAt(text, (int)index);
        return ip + 1;
    }

    // The code points of a string, as an int array; a null gives an empty one
    public static ForgeInstruction* ToChars(ForgeInstruction* ip, ulong* f)
    {
        ulong* text = S(f, ip->B);
        int count = text == null ? 0 : ForgeStrings.CodePoints(text);
        ulong* array = Sweeper.Allocate(f, 2 + (((count * 4L) + 7) / 8), Sweeper.Header(Sweeper.KindArray, ForgeArrays.Info(Semantics.TypeKind.Char)));
        array[1] = (ulong)count;
        var points = (int*)(array + 2);
        ReadOnlySpan<char> units = ForgeStrings.Span(text);
        int at = 0;
        for (int i = 0; i < units.Length; i++)
        {
            if (i + 1 < units.Length && char.IsSurrogatePair(units[i], units[i + 1]))
            {
                points[at++] = char.ConvertToUtf32(units[i], units[i + 1]);
                i++;
            }
            else
            {
                points[at++] = units[i];
            }
        }

        f[ip->A] = (ulong)array;
        return ip + 1;
    }

    // A string of an int array's code points; one outside Unicode reads as the replacement character
    public static ForgeInstruction* FromChars(ForgeInstruction* ip, ulong* f)
    {
        var array = (ulong*)f[ip->B];
        var text = new StringBuilder();
        if (array != null)
        {
            var points = (int*)(array + 2);
            for (long i = 0; i < (long)array[1]; i++)
            {
                int code = points[i];
                if (code is >= 0xD800 and <= 0xDFFF)
                {
                    return Unsupported(ip, f, "a surrogate code point made text");
                }

                text.Append(code is >= 0 and <= 0x10FFFF ? char.ConvertFromUtf32(code) : "\uFFFD");
            }
        }

        f[ip->A] = (ulong)ForgeStrings.Make(f, text.ToString());
        return ip + 1;
    }

    // ---- text of a value (StringOf) -----------------------------------------------------------

    public static ForgeInstruction* OfLong(ForgeInstruction* ip, ulong* f)
    {
        f[ip->A] = (ulong)ForgeStrings.OfLong(f, (long)f[ip->B]);
        return ip + 1;
    }

    public static ForgeInstruction* OfBool(ForgeInstruction* ip, ulong* f)
    {
        // The two answers are constants: C and D are their words
        f[ip->A] = f[ip->B] != 0 ? f[ip->C] : f[ip->D];
        return ip + 1;
    }

    // A string as itself; none reads as "null" (C is that constant's word)
    public static ForgeInstruction* OfString(ForgeInstruction* ip, ulong* f)
    {
        f[ip->A] = f[ip->B] != 0 ? f[ip->B] : f[ip->C];
        return ip + 1;
    }

    // ToString of a reference: a string is itself, none is "null" (D); an object's own text is not
    // made here yet, so it is the interpreter's
    public static ForgeInstruction* ToStringOfReference(ForgeInstruction* ip, ulong* f)
    {
        ulong* block = S(f, ip->B);
        if (block == null)
        {
            f[ip->A] = f[ip->D];
            return ip + 1;
        }

        if (Sweeper.KindOf(*block) == Sweeper.KindBox)
        {
            f[ip->A] = (ulong)ForgeDynamic.TextOfBox(f, block);
            return ip + 1;
        }

        if (!ForgeStrings.IsString(block))
        {
            // An object's fields, an array's items, as JSON
            return ForgeJSONObjects.Describe(ip, f);
        }

        f[ip->A] = (ulong)block;
        return ip + 1;
    }

    public static ForgeInstruction* OfChar(ForgeInstruction* ip, ulong* f)
    {
        long code = (long)f[ip->B];
        if (code is < 0 or > 0x10FFFF or (>= 0xD800 and <= 0xDFFF))
        {
            return Unsupported(ip, f, "a code point outside Unicode made text");
        }

        f[ip->A] = (ulong)ForgeStrings.OfChar(f, code);
        return ip + 1;
    }

    public static ForgeInstruction* OfReal(ForgeInstruction* ip, ulong* f)
    {
        f[ip->A] = (ulong)ForgeStrings.OfReal(f, BitConverter.Int64BitsToDouble((long)f[ip->B]));
        return ip + 1;
    }

    public static ForgeInstruction* OfSingle(ForgeInstruction* ip, ulong* f)
    {
        f[ip->A] = (ulong)ForgeStrings.OfReal(f, (float)BitConverter.Int64BitsToDouble((long)f[ip->B]));
        return ip + 1;
    }

    // An enum's member name, from a table of [count][value, name]..., or its number
    public static ForgeInstruction* OfEnum(ForgeInstruction* ip, ulong* f)
    {
        long value = (long)f[ip->B];
        long* table = ip->Table;
        for (long i = 0; i < table[0]; i++)
        {
            if (table[1 + (i * 2)] == value)
            {
                f[ip->A] = (ulong)table[2 + (i * 2)];
                return ip + 1;
            }
        }

        f[ip->A] = (ulong)ForgeStrings.OfLong(f, value);
        return ip + 1;
    }

    // ---- intrinsics -----------------------------------------------------------------------------

    public static ForgeInstruction* ToUpper(ForgeInstruction* ip, ulong* f)
    {
        ReadOnlySpan<char> text = ForgeStrings.Span(S(f, ip->B));
        ulong* made = ForgeStrings.Reserve(f, text.Length);
        ForgeStrings.Span(S(f, ip->B)).ToUpperInvariant(new Span<char>(made + 2, text.Length));
        ForgeStrings.Finish(made);
        f[ip->A] = (ulong)made;
        return ip + 1;
    }

    public static ForgeInstruction* ToLower(ForgeInstruction* ip, ulong* f)
    {
        ReadOnlySpan<char> text = ForgeStrings.Span(S(f, ip->B));
        ulong* made = ForgeStrings.Reserve(f, text.Length);
        ForgeStrings.Span(S(f, ip->B)).ToLowerInvariant(new Span<char>(made + 2, text.Length));
        ForgeStrings.Finish(made);
        f[ip->A] = (ulong)made;
        return ip + 1;
    }

    public static ForgeInstruction* Trim(ForgeInstruction* ip, ulong* f)
    {
        f[ip->A] = (ulong)ForgeStrings.Make(f, ForgeStrings.Span(S(f, ip->B)).Trim());
        return ip + 1;
    }

    // Counted in UTF-16 units, clamped as the interpreter clamps
    // Indices are code points, as Length and CharAt count them: "🌾x".Substring(1, 1) is "x"
    public static ForgeInstruction* Substring(ForgeInstruction* ip, ulong* f)
    {
        ulong* source = S(f, ip->B);
        ReadOnlySpan<char> text = ForgeStrings.Span(source);
        long start = (long)f[ip->C];
        long count = (long)f[ip->D];
        int points = source == null ? 0 : ForgeStrings.CodePoints(source);
        ReadOnlySpan<char> part = default;
        if (start >= 0 && start < points && count > 0)
        {
            int from = Units(source, text, start);
            int to = Units(source, text, start + Math.Min(count, points - start));
            part = text[from..to];
        }

        f[ip->A] = (ulong)ForgeStrings.Make(f, part);
        return ip + 1;
    }

    public static ForgeInstruction* IndexOf(ForgeInstruction* ip, ulong* f)
    {
        ulong* source = S(f, ip->B);
        ReadOnlySpan<char> text = ForgeStrings.Span(source);
        int unit = text.IndexOf(ForgeStrings.Span(S(f, ip->C)), StringComparison.Ordinal);
        f[ip->A] = (ulong)(unit < 0 ? -1L : Points(source, text, unit));
        return ip + 1;
    }

    public static ForgeInstruction* Contains(ForgeInstruction* ip, ulong* f)
    {
        f[ip->A] = ForgeStrings.Span(S(f, ip->B)).Contains(ForgeStrings.Span(S(f, ip->C)), StringComparison.Ordinal) ? 1UL : 0UL;
        return ip + 1;
    }

    public static ForgeInstruction* StartsWith(ForgeInstruction* ip, ulong* f)
    {
        f[ip->A] = ForgeStrings.Span(S(f, ip->B)).StartsWith(ForgeStrings.Span(S(f, ip->C)), StringComparison.Ordinal) ? 1UL : 0UL;
        return ip + 1;
    }

    public static ForgeInstruction* EndsWith(ForgeInstruction* ip, ulong* f)
    {
        f[ip->A] = ForgeStrings.Span(S(f, ip->B)).EndsWith(ForgeStrings.Span(S(f, ip->C)), StringComparison.Ordinal) ? 1UL : 0UL;
        return ip + 1;
    }

    public static ForgeInstruction* Replace(ForgeInstruction* ip, ulong* f)
    {
        ReadOnlySpan<char> text = ForgeStrings.Span(S(f, ip->B));
        ReadOnlySpan<char> old = ForgeStrings.Span(S(f, ip->C));
        ReadOnlySpan<char> with = ForgeStrings.Span(S(f, ip->D));
        if (old.IsEmpty)
        {
            return Unsupported(ip, f, "replacing the empty string");
        }

        var built = new StringBuilder(text.Length);
        while (true)
        {
            int at = text.IndexOf(old, StringComparison.Ordinal);
            if (at < 0)
            {
                built.Append(text);
                break;
            }

            built.Append(text[..at]).Append(with);
            text = text[(at + old.Length)..];
        }

        f[ip->A] = (ulong)ForgeStrings.Make(f, built.ToString());
        return ip + 1;
    }

    // separator.Join(parts): the receiver is the separator, the argument an array of strings
    public static ForgeInstruction* Join(ForgeInstruction* ip, ulong* f)
    {
        ReadOnlySpan<char> separator = ForgeStrings.Span(S(f, ip->B));
        var parts = (ulong*)f[ip->C];
        var built = new StringBuilder();
        if (parts != null)
        {
            for (long i = 0; i < (long)parts[1]; i++)
            {
                if (i > 0)
                {
                    built.Append(separator);
                }

                ulong* part = (ulong*)parts[2 + i];
                built.Append(ForgeStrings.IsString(part) ? ForgeStrings.Span(part) : default);
            }
        }

        f[ip->A] = (ulong)ForgeStrings.Make(f, built.ToString());
        return ip + 1;
    }

    public static ForgeInstruction* Split(ForgeInstruction* ip, ulong* f)
    {
        // Count non-overlapping matches first so the result array needs no intermediate storage.
        ReadOnlySpan<char> text = ForgeStrings.Span(S(f, ip->B));
        ReadOnlySpan<char> separator = ForgeStrings.Span(S(f, ip->C));
        int matches = separator.IsEmpty ? 0 : text.Count(separator);
        ulong* array = Sweeper.Allocate(
            f, 3L + matches, Sweeper.Header(Sweeper.KindArray, ForgeArrays.Info(Semantics.TypeKind.String)));
        array[1] = 1UL + (ulong)matches;

        // The inputs remain rooted in the frame. Keep the partially filled array alive too,
        // since creating any piece can trigger collection.
        ForgeTemporaries.Hold(array);
        try
        {
            ulong* parts = array + 2;
            for (int i = 0; i < matches; i++)
            {
                int end = text.IndexOf(separator);
                parts[i] = (ulong)ForgeStrings.Make(f, text[..end]);
                text = text[(end + separator.Length)..];
            }

            // Keep the final piece even after a trailing separator or for empty input.
            parts[matches] = (ulong)ForgeStrings.Make(f, text);
        }
        finally
        {
            ForgeTemporaries.Release(1);
        }

        f[ip->A] = (ulong)array;
        return ip + 1;
    }

    // By code point; outside the string (or a null) it is 0, as in the interpreter
    public static ForgeInstruction* CharAt(ForgeInstruction* ip, ulong* f)
    {
        ulong* text = S(f, ip->B);
        long index = (long)f[ip->C];
        f[ip->A] = text != null && index >= 0 && index < ForgeStrings.CodePoints(text)
            ? (ulong)ForgeStrings.CharAt(text, (int)index)
            : 0UL;
        return ip + 1;
    }

    // ToString of a string is the string; of a number, its digits
    public static ForgeInstruction* Identity(ForgeInstruction* ip, ulong* f)
    {
        f[ip->A] = f[ip->B];
        return ip + 1;
    }

    // Equals and GetHashCode of a reference: as text for strings, by identity for anything else
    public static ForgeInstruction* ReferenceEquals(ForgeInstruction* ip, ulong* f)
    {
        f[ip->A] = SameValue(S(f, ip->B), S(f, ip->C)) ? 1UL : 0UL;
        return ip + 1;
    }

    internal static bool SameValue(ulong* left, ulong* right)
        => ForgeStrings.IsString(left) && ForgeStrings.IsString(right) ? ForgeStrings.Same(left, right)
            : IsBox(left) && IsBox(right) ? left[1] == right[1]
            : left == right;

    // `7.equals(other)` with `other` an `any`: a number is equal to a box of the same value, as two boxes are
    public static ForgeInstruction* NumberEqualsBox(ForgeInstruction* ip, ulong* f)
    {
        ulong* right = S(f, ip->C);
        f[ip->A] = IsBox(right) && right[1] == f[ip->B] ? 1UL : 0UL;
        return ip + 1;
    }

    public static ForgeInstruction* ReferenceHash(ForgeInstruction* ip, ulong* f)
    {
        f[ip->A] = (ulong)HashOf(S(f, ip->B));
        return ip + 1;
    }

    internal static long HashOf(ulong* block)
        => block == null ? 0L.GetHashCode()
            : ForgeStrings.IsString(block) ? ForgeStrings.Hash(block)
            : IsBox(block) ? ((long)block[1]).GetHashCode()
            : ((ulong)block).GetHashCode();

    // CompareTo of a reference: strings by their characters, boxed numbers by value, null first; an
    // object with no CompareTo of its own cannot be ordered
    public static ForgeInstruction* ReferenceCompare(ForgeInstruction* ip, ulong* f)
    {
        ulong* left = S(f, ip->B);
        ulong* right = S(f, ip->C);
        int order;
        if (left == null || right == null)
        {
            order = left == right ? 0 : left == null ? -1 : 1;
        }
        else if (ForgeStrings.IsString(left) && ForgeStrings.IsString(right))
        {
            order = ForgeStrings.Span(left).SequenceCompareTo(ForgeStrings.Span(right));
        }
        else if (IsBox(left) && IsBox(right))
        {
            if (!ForgeDynamic.Number(left, out long a, out double realA, out bool floatA)) realA = a = (long)left[1];
            if (!ForgeDynamic.Number(right, out long b, out double realB, out bool floatB)) realB = b = (long)right[1];
            order = floatA || floatB ? realA.CompareTo(realB) : a.CompareTo(b);
        }
        else
        {
            return ForgeExceptions.Raise(ip, f, "System.InvalidOperationException",
                "these cannot be ordered: give the class a 'public function compareTo(other: T): int', or pass an ordering");
        }

        f[ip->A] = (ulong)(long)Math.Sign(order);
        return ip + 1;
    }

    public static ForgeInstruction* NumberCompare(ForgeInstruction* ip, ulong* f)
    {
        long a = (long)f[ip->B];
        long b = (long)f[ip->C];
        f[ip->A] = (ulong)(long)a.CompareTo(b);
        return ip + 1;
    }

    public static ForgeInstruction* NumberEquals(ForgeInstruction* ip, ulong* f)
    {
        f[ip->A] = f[ip->B] == f[ip->C] ? 1UL : 0UL;
        return ip + 1;
    }

    public static ForgeInstruction* NumberHash(ForgeInstruction* ip, ulong* f)
    {
        f[ip->A] = (ulong)(long)((long)f[ip->B]).GetHashCode();
        return ip + 1;
    }

    private static ulong* S(ulong* f, int word) => (ulong*)f[word];

    private static ForgeInstruction* Fault(ForgeInstruction* ip, ulong* f, string type, string message)
        => ForgeExceptions.Raise(ip, f, type, message);

    private static ForgeInstruction* Unsupported(ForgeInstruction* ip, ulong* f, string what)
        => ForgeExceptions.Raise(ip, f, "System.NotImplementedException", ForgeExceptions.Unsupported + what);

    internal static bool Same(ulong* left, ulong* right)
        => left == right || (left != null && right != null && ForgeStrings.Same(left, right));

    // A code-point index as a UTF-16 offset: the same number when the text has no surrogate pairs
    private static int Units(ulong* source, ReadOnlySpan<char> text, long points)
    {
        if (source == null || ForgeStrings.CodePoints(source) == text.Length)
        {
            return (int)Math.Clamp(points, 0, text.Length);
        }

        int unit = 0;
        for (long p = 0; p < points && unit < text.Length; p++)
        {
            unit += char.IsHighSurrogate(text[unit]) && unit + 1 < text.Length && char.IsLowSurrogate(text[unit + 1]) ? 2 : 1;
        }

        return unit;
    }

    // A UTF-16 offset as a code-point index
    private static long Points(ulong* source, ReadOnlySpan<char> text, int units)
    {
        if (source == null || ForgeStrings.CodePoints(source) == text.Length)
        {
            return units;
        }

        long points = 0;
        for (int unit = 0; unit < units; points++)
        {
            unit += char.IsHighSurrogate(text[unit]) && unit + 1 < text.Length && char.IsLowSurrogate(text[unit + 1]) ? 2 : 1;
        }

        return points;
    }

    private static bool IsBox(ulong* block) => block != null && Sweeper.KindOf(*block) == Sweeper.KindBox;
}
