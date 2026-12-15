#nullable enable
using System;

namespace ASL.Lexing;

/// <summary>One token: what it is, where it is, and whether a line broke before it.</summary>
/// <remarks>
/// The spelling is not copied. It lives in the source file, which the compiler holds for the whole
/// run, so a token stores a span and reads through it on the rare occasions the text is wanted —
/// identifiers and literals, and nothing else.
/// </remarks>
/// <param name="Kind">What kind of token it is.</param>
/// <param name="Span">Where it sits in the file.</param>
/// <param name="StartsLine">
/// Whether a line terminator sits between this token and the one before it. The parser needs it to
/// report a missing semicolon at the end of the line that lacked one, rather than in front of
/// whatever happened to come next.
/// </param>
public readonly record struct Token(TokenKind Kind, Span Span, bool StartsLine)
{
    /// <summary>The token's text.</summary>
    /// <param name="file">The file it came from.</param>
    /// <returns>The spelling.</returns>
    public ReadOnlySpan<char> TextIn(SourceFile file) => file.TextOf(Span);

    /// <inheritdoc/>
    public override string ToString() => $"{Kind}{Span}";
}
