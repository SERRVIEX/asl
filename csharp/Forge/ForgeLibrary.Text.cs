#nullable enable
using System;
using System.Collections.Generic;
using System.Globalization;
using System.Text;

namespace ASL.Forge;

/// <summary>Text's externs: <c>Strings</c>, <c>Numbers</c>, <c>Format</c>, <c>Char</c>.</summary>
internal static unsafe partial class ForgeLibrary
{
    // The longest text a call makes: past it the answer is an exception, not a process out of memory
    private const long LongestText = 1 << 30;

    private static delegate*<ForgeInstruction*, ulong*, ForgeInstruction*> TextNamed(string name) => name switch
    {
        "System.Text.Strings.isEmpty" => &StringsIsEmpty,
        "System.Text.Strings.repeat" => &StringsRepeat,
        "System.Text.Strings.padLeft" => &StringsPadLeft,
        "System.Text.Strings.padRight" => &StringsPadRight,
        "System.Text.Strings.lastIndexOf" => &StringsLastIndexOf,
        "System.Text.Strings.trimStart" => &StringsTrimStart,
        "System.Text.Strings.trimEnd" => &StringsTrimEnd,
        "System.Text.Strings.slice" => &StringsSlice,
        "System.Text.Strings.reverse" => &StringsReverse,
        "System.Text.Strings.compare" => &StringsCompare,
        "System.Text.Strings.isBlankText" => &StringsIsBlankText,
        "System.Text.Strings.lines" => &StringsLines,

        "System.Text.Numbers.fixed" => &NumbersFixed,
        "System.Text.Numbers.isWhole" => &NumbersIsWhole,
        "System.Text.Numbers.whole" => &NumbersWhole,
        "System.Text.Numbers.isReal" => &NumbersIsReal,
        "System.Text.Numbers.real" => &NumbersReal,

        "System.Format.ofReal" => &FormatReal,
        "System.Format.ofWhole" => &FormatWhole,
        "System.Format.aligned" => &FormatAligned,

        "System.Char.isLetter" => &CharIsLetter,
        "System.Char.isWhiteSpace" => &CharIsWhiteSpace,
        "System.Char.isUpper" => &CharIsUpper,
        "System.Char.isLower" => &CharIsLower,
        "System.Char.isPunctuation" => &CharIsPunctuation,
        "System.Char.toUpper" => &CharToUpper,
        "System.Char.toLower" => &CharToLower,
        _ => null,
    };

    // ---- Strings --------------------------------------------------------------------------------------

    // White space as `trim()` has it: Unicode's (spaces of every width, tabs, line endings)
    private static bool IsBlank(char c) => char.IsWhiteSpace(c);

    private static ForgeInstruction* TooLong(ForgeInstruction* ip, ulong* f, long units)
        => ForgeExceptions.Raise(ip, f, "System.OutOfRangeException",
            $"a text of {units.ToString(CultureInfo.InvariantCulture)} characters is longer than one can be");

    private static ForgeInstruction* StringsIsEmpty(ForgeInstruction* ip, ulong* f)
    {
        ulong* text = Ref(f, ip->B);
        return Answer(ip, f, text == null || text[1] == 0);
    }

    private static ForgeInstruction* StringsRepeat(ForgeInstruction* ip, ulong* f)
    {
        ReadOnlySpan<char> text = ForgeStrings.Span(Ref(f, ip->B));
        long times = (long)f[ip->C];
        if (times <= 0 || text.Length == 0)
        {
            return Answer(ip, f, ReadOnlySpan<char>.Empty);
        }

        if (times > LongestText / text.Length)
        {
            return TooLong(ip, f, text.Length * Math.Min(times, LongestText));
        }

        var built = new StringBuilder((int)(text.Length * times));
        for (long i = 0; i < times; i++)
        {
            built.Append(text);
        }

        return Answer(ip, f, built.ToString());
    }

    // To exactly the width, in code points: the pad repeated and cut where the width is reached (a pad of "xy" makes
    // "a" four wide as "xyxa"); an empty pad pads nothing
    private static ForgeInstruction* Padded(ForgeInstruction* ip, ulong* f, bool left)
    {
        ulong* text = Ref(f, ip->B);
        if (text == null)
        {
            return NoString(ip, f);
        }

        long width = (long)f[ip->C];
        int length = ForgeStrings.CodePoints(text);
        int[] pad = CodePoints(ForgeStrings.Span(Ref(f, ip->D)));
        if (length >= width || pad.Length == 0)
        {
            return Answer(ip, f, (ulong)text);
        }

        if (width - length > LongestText)
        {
            return TooLong(ip, f, width);
        }

        var fill = new int[width - length];
        for (int i = 0; i < fill.Length; i++)
        {
            fill[i] = pad[i % pad.Length];
        }

        string padding = TextOf(fill);
        string own = ForgeStrings.Span(text).ToString();
        return Answer(ip, f, left ? padding + own : own + padding);
    }

    private static ForgeInstruction* StringsPadLeft(ForgeInstruction* ip, ulong* f) => Padded(ip, f, left: true);

    private static ForgeInstruction* StringsPadRight(ForgeInstruction* ip, ulong* f) => Padded(ip, f, left: false);

    // The last place `part` starts, in code points, or -1 (an empty part is found at the end)
    private static ForgeInstruction* StringsLastIndexOf(ForgeInstruction* ip, ulong* f)
    {
        ulong* text = Ref(f, ip->B);
        ulong* part = Ref(f, ip->C);
        if (text == null || part == null)
        {
            return Answer(ip, f, -1L);
        }

        int[] all = CodePoints(ForgeStrings.Span(text));
        int[] wanted = CodePoints(ForgeStrings.Span(part));
        for (int start = all.Length - wanted.Length; start >= 0; start--)
        {
            if (all.AsSpan(start, wanted.Length).SequenceEqual(wanted))
            {
                return Answer(ip, f, (long)start);
            }
        }

        return Answer(ip, f, -1L);
    }

    private static ForgeInstruction* StringsTrimStart(ForgeInstruction* ip, ulong* f)
    {
        ulong* text = Ref(f, ip->B);
        return text == null ? Answer(ip, f, 0UL) : Answer(ip, f, ForgeStrings.Span(text).TrimStart());
    }

    private static ForgeInstruction* StringsTrimEnd(ForgeInstruction* ip, ulong* f)
    {
        ulong* text = Ref(f, ip->B);
        return text == null ? Answer(ip, f, 0UL) : Answer(ip, f, ForgeStrings.Span(text).TrimEnd());
    }

    // From `start` (from the end when negative), at most `count`, clamped rather than refused; in code points
    private static ForgeInstruction* StringsSlice(ForgeInstruction* ip, ulong* f)
    {
        ulong* text = Ref(f, ip->B);
        if (text == null)
        {
            return Answer(ip, f, 0UL);
        }

        int[] points = CodePoints(ForgeStrings.Span(text));
        long start = (long)f[ip->C];
        long count = (long)f[ip->D];
        if (start < 0)
        {
            start = points.Length + start;
        }

        if (start < 0)
        {
            start = 0;
        }

        if (start >= points.Length || count <= 0)
        {
            return Answer(ip, f, ReadOnlySpan<char>.Empty);
        }

        long take = Math.Min(count, points.Length - start);
        return Answer(ip, f, TextOf(points.AsSpan((int)start, (int)take)));
    }

    // Code point by code point, backwards
    private static ForgeInstruction* StringsReverse(ForgeInstruction* ip, ulong* f)
    {
        ulong* text = Ref(f, ip->B);
        if (text == null)
        {
            return Answer(ip, f, 0UL);
        }

        int[] points = CodePoints(ForgeStrings.Span(text));
        Array.Reverse(points);
        return Answer(ip, f, TextOf(points));
    }

    // The first code points that differ, as a difference; else the lengths'. Null sorts first
    private static ForgeInstruction* StringsCompare(ForgeInstruction* ip, ulong* f)
    {
        ulong* a = Ref(f, ip->B);
        ulong* b = Ref(f, ip->C);
        if (a == null || b == null)
        {
            return Answer(ip, f, (long)(a == null && b == null ? 0 : a == null ? -1 : 1));
        }

        int[] left = CodePoints(ForgeStrings.Span(a));
        int[] right = CodePoints(ForgeStrings.Span(b));
        int shortest = Math.Min(left.Length, right.Length);
        for (int i = 0; i < shortest; i++)
        {
            if (left[i] != right[i])
            {
                return Answer(ip, f, (long)(left[i] - right[i]));
            }
        }

        return Answer(ip, f, (long)(left.Length - right.Length));
    }

    private static ForgeInstruction* StringsIsBlankText(ForgeInstruction* ip, ulong* f)
    {
        foreach (char unit in ForgeStrings.Span(Ref(f, ip->B)))
        {
            if (!IsBlank(unit))
            {
                return Answer(ip, f, false);
            }
        }

        return Answer(ip, f, true);
    }

    // Split on either line ending (a CRLF one ending); a trailing ending makes no last empty line
    private static ForgeInstruction* StringsLines(ForgeInstruction* ip, ulong* f)
    {
        ReadOnlySpan<char> text = ForgeStrings.Span(Ref(f, ip->B));
        var lines = new List<string>();
        int start = 0;
        for (int at = 0; at < text.Length; at++)
        {
            char here = text[at];
            if (here is '\n' or '\r')
            {
                lines.Add(text[start..at].ToString());
                if (here == '\r' && at + 1 < text.Length && text[at + 1] == '\n')
                {
                    at++;
                }

                start = at + 1;
            }
        }

        if (start < text.Length)
        {
            lines.Add(text[start..].ToString());
        }

        return Answer(ip, f, (ulong)NewStrings(f, lines));
    }

    // ---- Numbers ------------------------------------------------------------------------------------------

    // Exactly `places` after the point (0 to 100), rounded from the double's exact value
    // it: 1.995 (a little above, as a double) is 2.00, 9.995 (a little below) 9.99, and an exact half away from zero
    // (0.125 is 0.13, 2.5 is 3). Any size; NaN and the infinities as they are
    // named; a negative zero is 0
    private static ForgeInstruction* NumbersFixed(ForgeInstruction* ip, ulong* f)
    {
        double value = Real(f, ip->B);
        int places = (int)Math.Clamp((long)f[ip->C], 0, 100);
        if (value == 0.0)
        {
            value = 0.0;
        }

        if (!IsHalfAt(value, places))
        {
            return Answer(ip, f, value.ToString("F" + places.ToString(CultureInfo.InvariantCulture), CultureInfo.InvariantCulture));
        }

        // An exact half: its digits one place further end in the 5, and the last kept one goes up, carrying
        string longer = Math.Abs(value).ToString("F" + (places + 1).ToString(CultureInfo.InvariantCulture), CultureInfo.InvariantCulture);
        char[] digits = longer[..^(places == 0 ? 2 : 1)].ToCharArray();
        int at = digits.Length - 1;
        while (at >= 0 && (digits[at] == '9' || digits[at] == '.'))
        {
            if (digits[at] == '9')
            {
                digits[at] = '0';
            }

            at--;
        }

        string rounded = at >= 0 ? new string(digits[..at]) + (char)(digits[at] + 1) + new string(digits[(at + 1)..]) : "1" + new string(digits);
        return Answer(ip, f, value < 0 ? "-" + rounded : rounded);
    }

    // Whether a double is exactly halfway between two numbers of `places` decimals: it is m * 2^e, and m * 10^places *
    // 2^(e + 1) is then a whole number and odd
    private static bool IsHalfAt(double value, int places)
    {
        long bits = BitConverter.DoubleToInt64Bits(value);
        int exponent = (int)((bits >> 52) & 0x7FF);
        long mantissa = bits & 0xFFFFFFFFFFFFFL;
        if (exponent == 0x7FF || (exponent == 0 && mantissa == 0))
        {
            return false;
        }

        if (exponent == 0)
        {
            exponent = 1;
        }
        else
        {
            mantissa |= 1L << 52;
        }

        return System.Numerics.BitOperations.TrailingZeroCount(mantissa) + places + (exponent - 1075) + 1 == 0;
    }

    // Text to numbers, the invariant way and strictly: a sign, digits, and for a real a point and an exponent; no
    // spaces, nothing that does not fit
    private static ReadOnlySpan<char> TextAt(ulong* f, int word) => f[word] == 0 ? default : ForgeStrings.Span((ulong*)f[word]);

    private static bool WholeOf(ReadOnlySpan<char> text, out long value)
        => long.TryParse(text, NumberStyles.AllowLeadingSign, CultureInfo.InvariantCulture, out value);

    private static bool RealOf(ReadOnlySpan<char> text, out double value)
        => double.TryParse(text, NumberStyles.AllowLeadingSign | NumberStyles.AllowDecimalPoint | NumberStyles.AllowExponent,
            CultureInfo.InvariantCulture, out value);

    // `bits`: 8, 32 or 64, the width the whole number must fit
    private static ForgeInstruction* NumbersIsWhole(ForgeInstruction* ip, ulong* f)
    {
        bool ok = WholeOf(TextAt(f, ip->B), out long value) && (long)f[ip->C] switch
        {
            8 => value is >= 0 and <= 255,
            32 => value is >= int.MinValue and <= int.MaxValue,
            _ => true,
        };
        return Answer(ip, f, ok);
    }

    private static ForgeInstruction* NumbersWhole(ForgeInstruction* ip, ulong* f)
    {
        WholeOf(TextAt(f, ip->B), out long value);
        return Answer(ip, f, value);
    }

    private static ForgeInstruction* NumbersIsReal(ForgeInstruction* ip, ulong* f) => Answer(ip, f, RealOf(TextAt(f, ip->B), out _));

    private static ForgeInstruction* NumbersReal(ForgeInstruction* ip, ulong* f)
    {
        RealOf(TextAt(f, ip->B), out double value);
        return Answer(ip, f, value);
    }

    // ---- Format -----------------------------------------------------------------------------------------

    // A number in a format string, the same on every machine; a format the host refuses is a fault
    private static ForgeInstruction* FormatReal(ForgeInstruction* ip, ulong* f) => Formatted(ip, f, Real(f, ip->B));

    private static ForgeInstruction* FormatWhole(ForgeInstruction* ip, ulong* f) => Formatted(ip, f, (long)f[ip->B]);

    // American English numbers, written out: the same on every machine, and there with no culture data too (a small Linux
    // server runs .NET in its invariant mode, where asking for en-US throws)
    private static readonly NumberFormatInfo Numbers = NumberFormatInfo.ReadOnly(new NumberFormatInfo
    {
        CurrencySymbol = "$", CurrencyNegativePattern = 1, PercentPositivePattern = 1, PercentNegativePattern = 1,
        NumberDecimalDigits = 3, PercentDecimalDigits = 3, PositiveInfinitySymbol = "∞", NegativeInfinitySymbol = "-∞",
    });

    private static ForgeInstruction* Formatted<T>(ForgeInstruction* ip, ulong* f, T value)
        where T : IFormattable
    {
        ulong* format = Ref(f, ip->C);
        string text;
        try
        {
            text = value.ToString(format == null ? null : ForgeStrings.Span(format).ToString(), Numbers);
        }
        catch (FormatException)
        {
            return ForgeExceptions.Raise(ip, f, "System.FormatException", $"'{ForgeStrings.Span(format).ToString()}' is not a number format");
        }

        return Answer(ip, f, text);
    }

    // A width as `{x,8}` has it: positive pads on the left, negative on the right; a null is empty
    private static ForgeInstruction* FormatAligned(ForgeInstruction* ip, ulong* f)
    {
        ulong* text = Ref(f, ip->B);
        long width = (long)f[ip->C];
        long wide = Math.Abs(width);
        int length = text == null ? 0 : ForgeStrings.CodePoints(text);
        if (length >= wide)
        {
            return text == null ? Answer(ip, f, ReadOnlySpan<char>.Empty) : Answer(ip, f, (ulong)text);
        }

        string own = ForgeStrings.Span(text).ToString();
        string pad = new(' ', (int)(wide - length));
        return Answer(ip, f, width < 0 ? own + pad : pad + own);
    }

    // ---- Char ---------------------------------------------------------------------------------------------

    // Unicode's answer about a code point; one outside it (or a lone surrogate) as the replacement character
    private static string CharOf(ulong* f, int word)
    {
        int code = (int)Math.Clamp((long)f[word], 0, 0x10FFFF);
        return char.ConvertFromUtf32(code is >= 0xD800 and <= 0xDFFF ? 0xFFFD : code);
    }

    private static ForgeInstruction* CharIsLetter(ForgeInstruction* ip, ulong* f) => Answer(ip, f, char.IsLetter(CharOf(f, ip->B), 0));

    private static ForgeInstruction* CharIsWhiteSpace(ForgeInstruction* ip, ulong* f) => Answer(ip, f, char.IsWhiteSpace(CharOf(f, ip->B), 0));

    private static ForgeInstruction* CharIsUpper(ForgeInstruction* ip, ulong* f) => Answer(ip, f, char.IsUpper(CharOf(f, ip->B), 0));

    private static ForgeInstruction* CharIsLower(ForgeInstruction* ip, ulong* f) => Answer(ip, f, char.IsLower(CharOf(f, ip->B), 0));

    private static ForgeInstruction* CharIsPunctuation(ForgeInstruction* ip, ulong* f) => Answer(ip, f, char.IsPunctuation(CharOf(f, ip->B), 0));

    private static ForgeInstruction* CharToUpper(ForgeInstruction* ip, ulong* f) => CharTo(ip, f, upper: true);

    private static ForgeInstruction* CharToLower(ForgeInstruction* ip, ulong* f) => CharTo(ip, f, upper: false);

    // A character in the other case; a lone surrogate stays as it is
    private static ForgeInstruction* CharTo(ForgeInstruction* ip, ulong* f, bool upper)
    {
        int code = (int)Math.Clamp((long)f[ip->B], 0, 0x10FFFF);
        if (code is >= 0xD800 and <= 0xDFFF)
        {
            return Answer(ip, f, (long)code);
        }

        string c = char.ConvertFromUtf32(code);
        string changed = upper ? c.ToUpperInvariant() : c.ToLowerInvariant();
        return Answer(ip, f, (long)char.ConvertToUtf32(changed, 0));
    }
}
