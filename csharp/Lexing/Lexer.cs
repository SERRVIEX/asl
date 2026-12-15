#nullable enable
using System;
using System.Collections.Generic;

namespace ASL.Lexing;

/// <summary>Turns source text into a flat list of tokens.</summary>
/// <remarks>
/// <para>
/// All at once, not one at a time. The parser looks ahead — a generic argument list and a less-than
/// comparison are not distinguishable until several tokens in — and backtracking over a lazy stream
/// means either buffering it anyway or lexing the same characters twice.
/// </para>
/// <para>
/// The lexer has modes, which is unusual and is entirely because of element syntax:
/// <c>&lt;View width={200}&gt;hello {name}&lt;/View&gt;</c>. Between an element's tags the source is
/// prose, so a run of it becomes one token rather than a stream of identifiers and punctuation. A
/// brace drops back into code for an embedded expression, and the mode stack is what lets those
/// nest.
/// </para>
/// </remarks>
public sealed class Lexer
{
    private readonly SourceFile _file;
    private readonly DiagnosticBag _diagnostics;
    private readonly string _text;
    private readonly List<Mode> _modes = [];
    private readonly List<int> _braceDepth = [];

    private readonly int _end;
    private int _position;
    private TokenKind _previous = TokenKind.EndOfFile;
    private bool _atLineStart = true;

    private Mode CurrentMode => _modes.Count == 0 ? Mode.Code : _modes[^1];

    /// <summary>Creates a lexer over one file.</summary>
    /// <param name="file">The file to read.</param>
    /// <param name="diagnostics">Where to report problems.</param>
    public Lexer(SourceFile file, DiagnosticBag diagnostics)
    {
        _file = file;
        _diagnostics = diagnostics;
        _text = file.Text;
        _end = _text.Length;
    }

    /// <summary>Creates a lexer over part of a file: an interpolated string's hole, its spans the
    /// file's own.</summary>
    /// <param name="file">The file.</param>
    /// <param name="diagnostics">Where to report problems.</param>
    /// <param name="start">Where the part starts.</param>
    /// <param name="end">Where it ends.</param>
    public Lexer(SourceFile file, DiagnosticBag diagnostics, int start, int end)
        : this(file, diagnostics)
    {
        _position = start;
        _end = end;
    }

    /// <summary>Reads the whole file.</summary>
    /// <remarks>
    /// Always ends with exactly one end-of-file token, so every parser lookahead has something to
    /// read without a bounds check.
    /// </remarks>
    /// <returns>The tokens.</returns>
    public List<Token> Tokenize()
    {
        var tokens = new List<Token>((_end - _position) / 4 + 1);

        while (true)
        {
            // Checked before trivia is skipped, and that order is the whole of it. Whitespace between
            // an element's tags is part of the text: a space before `{name}` is spacing somebody
            // typed, and the same characters spanning a line break are indentation. Skipping it here
            // loses the first and keeps nothing of the second, so what to do with it is left to the
            // parser, which is the only thing that can tell them apart.
            if (CurrentMode == Mode.TagChildren && _position < _end
                && Peek() != '<' && Peek() != '{')
            {
                Token text = LexTagText();
                tokens.Add(text);
                UpdateMode(text);
                _previous = text.Kind;
                continue;
            }

            bool crossedLine = SkipTrivia();
            bool startsLine = crossedLine || _atLineStart;
            _atLineStart = false;

            if (_position >= _end)
            {
                tokens.Add(new Token(TokenKind.EndOfFile, new Span(_end, _end), startsLine));
                return tokens;
            }

            Token token = LexToken() with { StartsLine = startsLine };
            tokens.Add(token);

            UpdateMode(token);
            _previous = token.Kind;
        }
    }

    private char Peek(int ahead = 0)
        => _position + ahead < _end ? _text[_position + ahead] : '\0';

    private Token LexToken()
    {
        char c = Peek();

        // A tag's `>` is its own token, whatever follows: `<Text>=</Text>` is the text "=", not a `>=` that leaves
        // the tag open
        if (c == '>' && CurrentMode is Mode.TagHeader or Mode.TagClosing)
        {
            int begin = _position++;
            return Make(TokenKind.Greater, begin);
        }

        if (IsIdentifierStart(c))
        {
            return LexIdentifierOrKeyword();
        }

        if (char.IsAsciiDigit(c))
        {
            return LexNumber();
        }

        if (c == '$' && Peek(1) == '"')
        {
            return LexInterpolated();
        }

        // C#'s verbatim strings: `@"C:\saves"` has no escapes, `""` is a quote, and it may run over lines;
        // `$@"..."` (or `@$"..."`) has holes too
        if (c == '@' && Peek(1) == '"')
        {
            return LexVerbatim(TokenKind.StringLiteral, 2);
        }

        if (((c == '$' && Peek(1) == '@') || (c == '@' && Peek(1) == '$')) && Peek(2) == '"')
        {
            return LexVerbatim(TokenKind.InterpolatedString, 3);
        }

        return c switch
        {
            '"' => LexString(),
            '\'' => LexChar(),
            _ => LexPunctuation(),
        };
    }

    /// <summary>
    /// Skips whitespace and comments, reporting whether a line ended.
    /// </summary>
    /// <returns>True when at least one line terminator was crossed.</returns>
    private bool SkipTrivia()
    {
        bool crossedLine = false;

        while (_position < _end)
        {
            char c = Peek();

            if (c == '\n')
            {
                crossedLine = true;
                _position++;
                continue;
            }

            if (c is ' ' or '\t' or '\r' or '\f' or '\v')
            {
                _position++;
                continue;
            }

            if (c == '/' && Peek(1) == '/')
            {
                while (_position < _end && Peek() != '\n')
                {
                    _position++;
                }

                continue;
            }

            if (c == '/' && Peek(1) == '*')
            {
                int begin = _position;
                _position += 2;

                while (_position < _end && !(Peek() == '*' && Peek(1) == '/'))
                {
                    if (Peek() == '\n')
                    {
                        crossedLine = true;
                    }

                    _position++;
                }

                if (_position >= _end)
                {
                    _diagnostics.Error(
                        DiagId.UnterminatedComment, new Span(begin, _end), "unterminated comment", _file);
                    return crossedLine;
                }

                _position += 2;
                continue;
            }

            break;
        }

        return crossedLine;
    }

    private Token LexIdentifierOrKeyword()
    {
        int begin = _position;
        while (IsIdentifierPart(Peek()))
        {
            _position++;
        }

        // A closing tag's name and an attribute's name are identifiers, but a keyword spelling in
        // those places is still a name — `<Button class={...}>` must not lex `class` as a keyword.
        TokenKind kind = CurrentMode is Mode.TagHeader or Mode.TagClosing
            ? TokenKind.Identifier
            : Tokens.KeywordKind(_text.AsSpan(begin, _position - begin));

        return Make(kind, begin);
    }

    /// <summary>
    /// Reads a numeric literal, including its base prefix, separators, exponent and suffix.
    /// </summary>
    /// <remarks>
    /// Two details decide more than they look like they should. A dot only starts a fraction when a
    /// digit follows, or <c>1.ToString()</c> swallows the member access into the number. And anything
    /// still glued to the literal afterwards is a typo rather than a token, so <c>1two</c> reports a
    /// bad suffix instead of lexing as <c>1</c> and then failing somewhere else about <c>two</c>.
    /// </remarks>
    private Token LexNumber()
    {
        int begin = _position;

        if (Peek() == '0' && (Peek(1) is 'x' or 'X'))
        {
            _position += 2;
            if (!ReadDigits(char.IsAsciiHexDigit))
            {
                _diagnostics.Error(
                    DiagId.MalformedNumber, new Span(begin, _position), "hexadecimal literal has no digits", _file);
            }

            SkipTrailingIdentifier();
            return Make(TokenKind.IntLiteral, begin);
        }

        if (Peek() == '0' && (Peek(1) is 'b' or 'B'))
        {
            _position += 2;
            if (!ReadDigits(static c => c is '0' or '1'))
            {
                _diagnostics.Error(
                    DiagId.MalformedNumber, new Span(begin, _position), "binary literal has no digits", _file);
            }

            SkipTrailingIdentifier();
            return Make(TokenKind.IntLiteral, begin);
        }

        ReadDigits(char.IsAsciiDigit);

        bool isReal = false;
        if (Peek() == '.' && char.IsAsciiDigit(Peek(1)))
        {
            isReal = true;
            _position++;
            ReadDigits(char.IsAsciiDigit);
        }

        if (Peek() is 'e' or 'E')
        {
            int mark = _position;
            _position++;
            if (Peek() is '+' or '-')
            {
                _position++;
            }

            if (ReadDigits(char.IsAsciiDigit))
            {
                isReal = true;
            }
            else
            {
                _diagnostics.Error(DiagId.MalformedNumber, new Span(mark, _position), "exponent has no digits", _file);
                _position = mark;
            }
        }

        TokenKind kind = isReal ? TokenKind.DoubleLiteral : TokenKind.IntLiteral;
        char suffix = Peek();

        if (suffix is 'f' or 'F')
        {
            _position++;
            kind = TokenKind.FloatLiteral;
        }
        else if (suffix is 'd' or 'D')
        {
            _position++;
            kind = TokenKind.DoubleLiteral;
        }
        else if (!isReal && suffix is 'l' or 'L')
        {
            _position++;
        }

        if (IsIdentifierPart(Peek()))
        {
            int bad = _position;
            SkipTrailingIdentifier();
            _diagnostics.Error(
                DiagId.MalformedNumber, new Span(bad, _position), "unknown suffix on a numeric literal", _file);
        }

        return Make(kind, begin);
    }

    /// <summary>Reads digits, allowing underscores between them but not at the end.</summary>
    private bool ReadDigits(Func<char, bool> isDigit)
    {
        bool any = false;
        bool trailingSeparator = false;

        while (isDigit(Peek()) || Peek() == '_')
        {
            trailingSeparator = Peek() == '_';
            if (!trailingSeparator)
            {
                any = true;
            }

            _position++;
        }

        if (trailingSeparator)
        {
            _diagnostics.Error(
                DiagId.MalformedNumber,
                new Span(_position - 1, _position),
                "a numeric literal cannot end with '_'", _file);
        }

        return any;
    }

    private void SkipTrailingIdentifier()
    {
        while (IsIdentifierPart(Peek()))
        {
            _position++;
        }
    }

    private Token LexString()
    {
        int begin = _position;

        // Three quotes open a literal that runs, exactly as written, to the next three. Nothing in
        // it is an escape and a newline is a newline, which is what a stylesheet, a shader or a
        // block of prose needs and what escaping one line at a time has always been a way around.
        if (Peek() == '"' && Peek(1) == '"' && Peek(2) == '"')
        {
            return LexRawString(begin);
        }

        _position++;

        while (_position < _end && Peek() != '"')
        {
            if (Peek() == '\n')
            {
                break;
            }

            if (Peek() == '\\')
            {
                if (!LexEscape())
                {
                    return Make(TokenKind.StringLiteral, begin);
                }

                continue;
            }

            _position++;
        }

        if (_position >= _end || Peek() != '"')
        {
            _diagnostics.Error(
                DiagId.UnterminatedLiteral, new Span(begin, _position), "unterminated string literal", _file);
            return Make(TokenKind.StringLiteral, begin);
        }

        _position++;
        return Make(TokenKind.StringLiteral, begin);
    }

    /// <summary>Reads <c>$"…{expression}…"</c> whole; the parser takes the holes apart.</summary>
    /// <remarks>A hole runs to its matching brace, past strings and braces of its own, so
    /// <c>$"{names["a"]}"</c> and <c>$"{new Point { }}"</c> are one token each.</remarks>
    private Token LexInterpolated()
    {
        int begin = _position;
        _position += 2;

        while (_position < _end && Peek() != '"' && Peek() != '\n')
        {
            char c = Peek();
            if (c == '\\')
            {
                if (!LexEscape())
                {
                    return Make(TokenKind.InterpolatedString, begin);
                }

                continue;
            }

            if (c == '{' && Peek(1) == '{')
            {
                _position += 2;
                continue;
            }

            if (c == '}' && Peek(1) == '}')
            {
                _position += 2;
                continue;
            }

            if (c == '{')
            {
                SkipHole();
                continue;
            }

            _position++;
        }

        if (_position >= _end || Peek() != '"')
        {
            _diagnostics.Error(
                DiagId.UnterminatedLiteral, new Span(begin, _position), "unterminated string literal", _file);
            return Make(TokenKind.InterpolatedString, begin);
        }

        _position++;
        return Make(TokenKind.InterpolatedString, begin);
    }

    // From a hole's '{' to just past its '}', over the strings and characters inside it
    private void SkipHole()
    {
        int depth = 0;
        while (_position < _end && Peek() != '\n')
        {
            char c = Peek();
            if (c == '"' || c == '\'')
            {
                _position++;
                while (_position < _end && Peek() != c && Peek() != '\n')
                {
                    _position += Peek() == '\\' ? 2 : 1;
                }

                _position++;
                continue;
            }

            _position++;
            if (c == '{')
            {
                depth++;
            }
            else if (c == '}' && --depth == 0)
            {
                return;
            }
        }
    }

    private Token LexVerbatim(TokenKind kind, int prefix)
    {
        int begin = _position;
        _position += prefix;
        while (_position < _end)
        {
            char c = Peek();
            if (c == '"')
            {
                _position++;
                if (Peek() != '"')
                {
                    return Make(kind, begin);
                }

                _position++;
                continue;
            }

            if (kind == TokenKind.InterpolatedString && c == '{')
            {
                if (Peek(1) == '{')
                {
                    _position += 2;
                    continue;
                }

                SkipHole();
                continue;
            }

            _position++;
        }

        _diagnostics.Error(
            DiagId.UnterminatedLiteral, new Span(begin, _position), "unterminated string literal", _file);
        return Make(kind, begin);
    }

    private Token LexRawString(int begin)
    {
        _position += 3;

        while (_position < _end)
        {
            if (Peek() == '"' && Peek(1) == '"' && Peek(2) == '"')
            {
                _position += 3;
                CheckRawLines(begin);
                return Make(TokenKind.StringLiteral, begin);
            }

            _position++;
        }

        _diagnostics.Error(
            DiagId.UnterminatedLiteral,
            new Span(begin, _position),
            "unterminated raw string literal: it is closed by three quotes",
            _file);

        return Make(TokenKind.StringLiteral, begin);
    }

    // Over several lines, as in C#: the text starts on the line after the opening quotes, and the closing quotes stand
    // on a line of their own (their indentation is the margin). Text beside either would be lost.
    private void CheckRawLines(int begin)
    {
        string body = _text[(begin + 3)..(_position - 3)];
        int first = body.IndexOf('\n', StringComparison.Ordinal);
        if (first < 0)
        {
            return;
        }

        int last = body.LastIndexOf('\n');
        if (!string.IsNullOrWhiteSpace(body[..first]) || !string.IsNullOrWhiteSpace(body[(last + 1)..]))
        {
            _diagnostics.Error(
                DiagId.RawStringLines,
                new Span(begin, _position),
                "a raw string over several lines starts on the line after its opening quotes, and its closing quotes stand on a line of their own",
                _file);
        }
    }

    private Token LexChar()
    {
        int begin = _position;
        _position++;

        int contentStart = _position;
        while (_position < _end && Peek() != '\'')
        {
            if (Peek() == '\n')
            {
                break;
            }

            if (Peek() == '\\')
            {
                if (!LexEscape())
                {
                    return Make(TokenKind.CharLiteral, begin);
                }

                continue;
            }

            _position++;
        }

        if (_position >= _end || Peek() != '\'')
        {
            _diagnostics.Error(
                DiagId.UnterminatedLiteral, new Span(begin, _position), "unterminated character literal", _file);
            return Make(TokenKind.CharLiteral, begin);
        }

        if (_position == contentStart)
        {
            _diagnostics.Error(
                DiagId.MalformedCharLiteral, new Span(begin, _position + 1), "empty character literal", _file);
        }

        _position++;
        return Make(TokenKind.CharLiteral, begin);
    }

    /// <summary>
    /// Consumes one escape sequence after the backslash.
    /// </summary>
    /// <remarks>
    /// Both <c>\u</c> and <c>\U</c> exist because a character in this language is a full code point, so
    /// four hexadecimal digits cannot spell every character the type can hold. Without the eight-digit
    /// form the language could store a character its own literals could not write.
    /// </remarks>
    /// <returns>False when the sequence is malformed and the caller should stop.</returns>
    private bool LexEscape()
    {
        int begin = _position;
        _position++;
        char c = Peek();

        switch (c)
        {
            case 'n' or 'r' or 't' or '0' or '\\' or '\'' or '"':
                _position++;
                return true;

            case 'u' or 'U':
                {
                    bool wide = c == 'U';
                    int needed = wide ? 8 : 4;
                    _position++;

                    int count = 0;
                    while (count < needed && char.IsAsciiHexDigit(Peek()))
                    {
                        _position++;
                        count++;
                    }

                    if (count != needed)
                    {
                        _diagnostics.Error(
                            DiagId.InvalidEscape,
                            new Span(begin, _position),
                            $"\\{c} needs exactly {(wide ? "eight" : "four")} hexadecimal digits", _file);
                        return false;
                    }

                    return true;
                }

            default:
                if (c is '\0' or '\n')
                {
                    return false;
                }

                _position++;
                _diagnostics.Error(
                    DiagId.InvalidEscape, new Span(begin, _position), $"unknown escape sequence '\\{c}'", _file);
                return true;
        }
    }

    private Token LexPunctuation()
    {
        int begin = _position;
        (TokenKind kind, int length) = Tokens.MatchPunctuation(_text.AsSpan(_position));

        if (length == 0)
        {
            _position++;
            _diagnostics.Error(
                DiagId.UnexpectedCharacter,
                new Span(begin, _position),
                $"unexpected character '{_text[begin]}'", _file);
            return Make(TokenKind.Unknown, begin);
        }

        _position += length;
        return Make(kind, begin);
    }

    /// <summary>Reads a run of an element's prose as one token.</summary>
    /// <remarks>
    /// One token because it is prose, not code: a comma or a full stop inside it means nothing to the
    /// language, and splitting it into tokens would only give the parser something to reassemble.
    /// </remarks>
    private Token LexTagText()
    {
        int begin = _position;
        while (_position < _end && Peek() != '<' && Peek() != '{')
        {
            _position++;
        }

        return Make(TokenKind.TagText, begin);
    }

    /// <summary>
    /// Whether a less-than here opens an element rather than comparing two things.
    /// </summary>
    /// <remarks>
    /// One rule settles it: an element may only begin where a value is expected. After an identifier,
    /// a literal, a closing parenthesis or a closing bracket the source is in the middle of an
    /// expression, so the character is less-than or the start of a type argument list. That is
    /// why <c>List&lt;int&gt;</c> and
    /// <c>&lt;View/&gt;</c> can share a character.
    /// </remarks>
    private bool OpensElement() => _previous switch
    {
        TokenKind.Identifier or TokenKind.IntLiteral or TokenKind.FloatLiteral or TokenKind.DoubleLiteral
            or TokenKind.StringLiteral or TokenKind.CharLiteral or TokenKind.RightParen
            or TokenKind.RightBracket or TokenKind.True or TokenKind.False or TokenKind.Null
            or TokenKind.Self or TokenKind.Super => false,
        _ => true,
    };

    /// <summary>
    /// Moves between modes after each token, which is the whole of the element grammar the lexer
    /// needs to know.
    /// </summary>
    private void UpdateMode(Token token)
    {
        switch (CurrentMode)
        {
            case Mode.Code:
                // Both halves are needed: the first keeps `a < b` a comparison, the second keeps a
                // lone `<` in a run of operators from opening anything. `<>` is the third case, a
                // fragment, which names nothing.
                if (token.Kind == TokenKind.Less && OpensElement()
                    && (IsIdentifierStart(Peek()) || Peek() == '>'))
                {
                    _modes.Add(Mode.TagHeader);
                }
                else if (token.Kind == TokenKind.LeftBrace)
                {
                    if (_braceDepth.Count > 0)
                    {
                        _braceDepth[^1]++;
                    }
                }
                else if (token.Kind == TokenKind.RightBrace && _braceDepth.Count > 0)
                {
                    if (_braceDepth[^1] == 0)
                    {
                        _braceDepth.RemoveAt(_braceDepth.Count - 1);
                        if (_modes.Count > 0)
                        {
                            _modes.RemoveAt(_modes.Count - 1);
                        }
                    }
                    else
                    {
                        _braceDepth[^1]--;
                    }
                }

                return;

            case Mode.TagHeader:
                if (token.Kind == TokenKind.Greater)
                {
                    // The closing angle bracket ends the header either way; the slash before it says
                    // which way. Leaving on the slash would put the bracket outside the header, where
                    // it would read as text.
                    if (_previous == TokenKind.Slash)
                    {
                        _modes.RemoveAt(_modes.Count - 1);
                    }
                    else
                    {
                        _modes[^1] = Mode.TagChildren;
                    }
                }
                else if (token.Kind == TokenKind.LeftBrace)
                {
                    _modes.Add(Mode.Code);
                    _braceDepth.Add(0);
                }

                return;

            case Mode.TagClosing:
                if (token.Kind == TokenKind.Greater)
                {
                    _modes.RemoveAt(_modes.Count - 1);
                }

                return;

            case Mode.TagChildren:
                if (token.Kind == TokenKind.Less)
                {
                    if (Peek() == '/')
                    {
                        // The closing tag has started. Its name must lex as a name, so children mode
                        // ends here rather than at the bracket — but the element itself does not end
                        // until the bracket, or what follows would be read as more children.
                        _modes[^1] = Mode.TagClosing;
                    }
                    else
                    {
                        _modes.Add(Mode.TagHeader);
                    }
                }
                else if (token.Kind == TokenKind.LeftBrace)
                {
                    _modes.Add(Mode.Code);
                    _braceDepth.Add(0);
                }

                return;
        }
    }

    private Token Make(TokenKind kind, int begin) => new(kind, new Span(begin, _position), false);

    private static bool IsIdentifierStart(char c) => char.IsLetter(c) || c == '_';

    private static bool IsIdentifierPart(char c) => char.IsLetterOrDigit(c) || c == '_';

    /// <summary>Where the lexer is in the element grammar.</summary>
    private enum Mode : byte
    {
        /// <summary>Ordinary source.</summary>
        Code,

        /// <summary>Inside an opening tag, between the name and the closing angle bracket.</summary>
        TagHeader,

        /// <summary>Between an element's tags, where the source is prose.</summary>
        TagChildren,

        /// <summary>Inside a closing tag, where the name is code again.</summary>
        TagClosing,
    }
}
