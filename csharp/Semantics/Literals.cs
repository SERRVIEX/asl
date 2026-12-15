#nullable enable
using System;

namespace ASL.Semantics;

using System.Globalization;
using System.Text;

/// <summary>What an integer literal spelled, once the notation is taken off.</summary>
/// <param name="Value">The number.</param>
/// <param name="Radix">The base it was written in: 10, 16 or 2.</param>
/// <param name="WantsLong">Whether an <c>L</c> suffix asked for 64 bits.</param>
/// <param name="OutOfRange">Whether it does not fit in a <see cref="long"/> at all.</param>
public readonly record struct IntegerLiteral(long Value, int Radix, bool WantsLong, bool OutOfRange);

/// <summary>Turns the source spelling of a literal into the value it stands for.</summary>
/// <remarks>
/// <para>
/// The lexer keeps every token exactly as written, quotes, underscores, suffix and all, so a
/// diagnostic can quote the source back. That means nothing downstream may use a token's text as a
/// value — <c>"a\nb"</c> as text is six characters with a backslash in it — and this is the one place
/// that difference is resolved.
/// </para>
/// <para>
/// It is also used before there is a binder at all: an enum member's value has to be folded during
/// the declaration pass, and <c>red = 0x1</c> must mean one there for the same reason it does later.
/// </para>
/// </remarks>
public static class Literals
{
    /// <summary>Reads an integer literal.</summary>
    /// <param name="text">The token's text, as written.</param>
    /// <returns>What it spelled.</returns>
    /// <remarks>
    /// A hexadecimal or binary literal that fits in 32 <b>bits</b> is an <c>int</c> holding those
    /// bits, even when the number they spell is above <c>int</c>'s range. <c>0x9b05688c</c> is a bit
    /// pattern rather than a quantity — it is written that way precisely because the bits are the
    /// point — and reading it as a <c>long</c> would make every mask and hash constant the wrong
    /// width. Deciding that needs the radix, which is why it is reported rather than discarded.
    /// </remarks>
    public static IntegerLiteral Integer(string text)
    {
        ArgumentNullException.ThrowIfNull(text);

        bool wantsLong = text.Contains('l', StringComparison.Ordinal)
            || text.Contains('L', StringComparison.Ordinal);

        // Separators and the suffix are stripped here rather than in the lexer. Without it,
        // `1_000_000` stops at the first underscore and reads as 1 — silently, because that is a
        // perfectly good number.
        var digits = new StringBuilder(text.Length);
        foreach (char c in text)
        {
            if (c is not ('_' or 'l' or 'L'))
            {
                digits.Append(c);
            }
        }

        string body = digits.ToString();
        int radix = 10;
        if (body.Length > 2 && body[0] == '0')
        {
            if (body[1] is 'x' or 'X')
            {
                radix = 16;
                body = body[2..];
            }
            else if (body[1] is 'b' or 'B')
            {
                radix = 2;
                body = body[2..];
            }
        }

        if (body.Length == 0)
        {
            return new IntegerLiteral(0, radix, wantsLong, false);
        }

        try
        {
            // Unsigned for the non-decimal bases: `0xFFFFFFFFFFFFFFFF` is a bit pattern that a signed
            // parse would call out of range, and it is exactly the sort of constant written in hex.
            long value = radix == 10
                ? long.Parse(body, CultureInfo.InvariantCulture)
                : unchecked((long)Convert.ToUInt64(body, radix));
            return new IntegerLiteral(value, radix, wantsLong, false);
        }
        catch (Exception e) when (e is FormatException or OverflowException)
        {
            return new IntegerLiteral(0, radix, wantsLong, true);
        }
    }

    /// <summary>Reads a floating-point literal.</summary>
    /// <param name="text">The token's text, as written.</param>
    /// <returns>Its value.</returns>
    public static double Real(string text)
    {
        ArgumentNullException.ThrowIfNull(text);

        var digits = new StringBuilder(text.Length);
        foreach (char c in text)
        {
            if (c is not ('_' or 'f' or 'F' or 'd' or 'D'))
            {
                digits.Append(c);
            }
        }

        return double.TryParse(digits.ToString(), NumberStyles.Float, CultureInfo.InvariantCulture, out double value)
            ? value
            : 0.0;
    }

    /// <summary>Reads a string literal, quotes off and escapes decoded.</summary>
    /// <param name="text">The token's text, as written.</param>
    /// <returns>The characters it stands for.</returns>
    public static string Text(string text)
    {
        ArgumentNullException.ThrowIfNull(text);

        if (text.StartsWith("\"\"\"", StringComparison.Ordinal))
        {
            return RawText(text);
        }

        // `@"..."`: as written, `""` a quote
        if (text.StartsWith("@\"", StringComparison.Ordinal))
        {
            return (text.Length >= 3 ? text[2..^1] : string.Empty).Replace("\"\"", "\"", StringComparison.Ordinal);
        }

        ReadOnlySpan<char> raw = text;
        if (raw.Length >= 2)
        {
            raw = raw[1..^1];
        }

        if (raw.IndexOf('\\') < 0)
        {
            return raw.ToString();
        }

        var decoded = new StringBuilder(raw.Length);
        for (int i = 0; i < raw.Length; i++)
        {
            if (raw[i] != '\\' || i + 1 >= raw.Length)
            {
                decoded.Append(raw[i]);
                continue;
            }

            char escape = raw[++i];
            switch (escape)
            {
                case 'n': decoded.Append('\n'); break;
                case 'r': decoded.Append('\r'); break;
                case 't': decoded.Append('\t'); break;
                case '0': decoded.Append('\0'); break;
                case '\\': decoded.Append('\\'); break;
                case '\'': decoded.Append('\''); break;
                case '"': decoded.Append('"'); break;

                case 'u':
                case 'U':
                    {
                        // The lexer has already checked the digit count, so the only question here is how
                        // many to take.
                        int width = escape == 'U' ? 8 : 4;
                        int code = 0;
                        for (int digit = 0; digit < width && i + 1 < raw.Length; digit++)
                        {
                            code = (code * 16) + HexValue(raw[++i]);
                        }

                        // Above the basic plane this is two UTF-16 characters, which is the half of
                        // Unicode a single `char` cannot hold either here or in the language. A surrogate
                        // is the one unit it names, so "😀" written in halves is the pair "😀".
                        decoded.Append(code is >= 0xD800 and <= 0xDFFF ? ((char)code).ToString()
                            : code is >= 0 and <= 0x10FFFF ? char.ConvertFromUtf32(code) : "�");
                        break;
                    }

                default:
                    decoded.Append(escape);
                    break;
            }
        }

        return decoded.ToString();
    }

    /// <summary>Reads a character literal.</summary>
    /// <param name="text">The token's text, as written.</param>
    /// <returns>The code point it stands for.</returns>
    /// <remarks>
    /// A code point rather than a UTF-16 unit, because <c>char</c> in this language is twenty-one
    /// bits wide: <c>'😀'</c> is one character, not a surrogate pair somebody has to reassemble.
    /// </remarks>
    public static int Character(string text)
    {
        ArgumentNullException.ThrowIfNull(text);

        ReadOnlySpan<char> raw = text;
        if (raw.Length >= 2 && raw[0] == '\'' && raw[^1] == '\'')
        {
            raw = raw[1..^1];
        }

        if (raw.IsEmpty)
        {
            return 0;
        }

        if (raw[0] != '\\' || raw.Length < 2)
        {
            return char.IsHighSurrogate(raw[0]) && raw.Length >= 2
                ? char.ConvertToUtf32(raw[0], raw[1])
                : raw[0];
        }

        switch (raw[1])
        {
            case 'n': return '\n';
            case 'r': return '\r';
            case 't': return '\t';
            case '0': return 0;
            case '\\': return '\\';
            case '\'': return '\'';
            case '"': return '"';

            case 'u':
            case 'U':
                {
                    int code = 0;
                    for (int i = 2; i < raw.Length; i++)
                    {
                        code = (code * 16) + HexValue(raw[i]);
                    }

                    return code;
                }

            default:
                return raw[1];
        }
    }

    /// <summary>Reads a raw string literal: the fences off, and the indentation with them.</summary>
    /// <param name="text">The token's text, as written.</param>
    /// <returns>The characters it stands for.</returns>
    /// <remarks>
    /// <para>
    /// A raw literal is written indented, because the code around it is, and almost never means that
    /// indentation — a stylesheet written four levels in does not want sixteen spaces before every
    /// rule. So the closing fence says where the left margin is: whatever it is indented by comes
    /// off every line.
    /// </para>
    /// <para>
    /// The newline after the opening fence and the one before the closing fence are the fences'
    /// own, not the text's, and go with them. A literal written entirely on one line keeps every
    /// character between the fences and nothing is taken off.
    /// </para>
    /// </remarks>
    private static string RawText(string text)
    {
        string body = text.Length >= 6 ? text[3..^3] : string.Empty;
        int firstBreak = body.IndexOf('\n', StringComparison.Ordinal);
        if (firstBreak < 0)
        {
            return body;
        }

        // Everything before the first newline is whitespace the author left after the fence.
        string[] lines = body[(firstBreak + 1)..].Split('\n');
        if (lines.Length == 0)
        {
            return string.Empty;
        }

        // The last line holds what came before the closing fence, and its indentation is the margin.
        string closing = lines[^1];
        int margin = 0;
        while (margin < closing.Length && (closing[margin] == ' ' || closing[margin] == '\t'))
        {
            margin++;
        }

        var text2 = new StringBuilder(body.Length);
        for (int i = 0; i < lines.Length - 1; i++)
        {
            string line = lines[i].TrimEnd('\r');
            int take = 0;
            while (take < margin && take < line.Length && (line[take] == ' ' || line[take] == '\t'))
            {
                take++;
            }

            text2.Append(line[take..]);
            if (i < lines.Length - 2)
            {
                text2.Append('\n');
            }
        }

        return text2.ToString();
    }

    private static int HexValue(char c) => c switch
    {
        >= '0' and <= '9' => c - '0',
        >= 'A' and <= 'F' => c - 'A' + 10,
        >= 'a' and <= 'f' => c - 'a' + 10,
        _ => 0,
    };
}
