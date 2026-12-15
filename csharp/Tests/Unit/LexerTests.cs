namespace ASL.Tests.Unit;

using ASL.Lexing;

/// <summary>Reading source into tokens.</summary>
public class LexerTests
{
    private static (List<Token> Tokens, DiagnosticBag Diagnostics, SourceFile File) Lex(string source)
    {
        var file = new SourceFile("test.asl", source);
        var diagnostics = new DiagnosticBag();
        return (new Lexer(file, diagnostics).Tokenize(), diagnostics, file);
    }

    private static TokenKind[] Kinds(string source)
        => [.. Lex(source).Tokens.Select(t => t.Kind)];

    private static string TextOf(Token token, SourceFile file) => token.TextIn(file).ToString();

    [Fact]
    public void EveryStreamEndsWithExactlyOneEndOfFile()
    {
        // So every parser lookahead has something to read without a bounds check.
        List<Token> tokens = Lex("const x = 1;").Tokens;

        Assert.Equal(TokenKind.EndOfFile, tokens[^1].Kind);
        Assert.Single(tokens, t => t.Kind == TokenKind.EndOfFile);
    }

    [Fact]
    public void KeywordsAndIdentifiersAreTold_Apart()
    {
        Assert.Equal(
            [TokenKind.Class, TokenKind.Identifier, TokenKind.LeftBrace, TokenKind.RightBrace, TokenKind.EndOfFile],
            Kinds("class Foo { }"));
    }

    [Fact]
    public void PunctuationTakesTheLongestMatch()
    {
        // The table's order is what makes this work; a shorter operator listed first would shadow
        // every operator starting with it.
        Assert.Equal([TokenKind.LessLessEqual, TokenKind.EndOfFile], Kinds("<<="));
        Assert.Equal([TokenKind.LessLess, TokenKind.EndOfFile], Kinds("<<"));
        Assert.Equal([TokenKind.LessEqual, TokenKind.EndOfFile], Kinds("<="));
        Assert.Equal([TokenKind.Less, TokenKind.EndOfFile], Kinds("<"));
    }

    [Fact]
    public void ThereIsNoRightShiftToken()
    {
        // Map<string, List<int>> closes two type argument lists with what would otherwise lex as one
        // shift. The parser joins two Greater tokens where it knows it is reading an expression,
        // which is the only place that can know.
        Assert.Equal([TokenKind.Greater, TokenKind.Greater, TokenKind.EndOfFile], Kinds(">>"));
    }

    [Fact]
    public void ADotOnlyStartsAFractionWhenADigitFollows()
    {
        // Otherwise `1.ToString()` swallows the member access into the number.
        Assert.Equal(
            [TokenKind.IntLiteral, TokenKind.Dot, TokenKind.Identifier, TokenKind.LeftParen,
             TokenKind.RightParen, TokenKind.EndOfFile],
            Kinds("1.toString()"));

        Assert.Equal([TokenKind.DoubleLiteral, TokenKind.EndOfFile], Kinds("1.5"));
    }

    [Theory]
    [InlineData("42", TokenKind.IntLiteral)]
    [InlineData("0xFF", TokenKind.IntLiteral)]
    [InlineData("0b1010", TokenKind.IntLiteral)]
    [InlineData("42L", TokenKind.IntLiteral)]
    [InlineData("1.5", TokenKind.DoubleLiteral)]
    [InlineData("1.5f", TokenKind.FloatLiteral)]
    [InlineData("1e10", TokenKind.DoubleLiteral)]
    [InlineData("1.5e-3", TokenKind.DoubleLiteral)]
    [InlineData("2d", TokenKind.DoubleLiteral)]
    public void NumericLiteralsTakeTheirKindFromTheirShapeAndSuffix(string source, TokenKind expected)
        => Assert.Equal(expected, Lex(source).Tokens[0].Kind);

    [Fact]
    public void DigitSeparatorsAreAllowedBetweenDigitsButNotAtTheEnd()
    {
        Assert.Empty(Lex("1_000_000").Diagnostics.Items);
        Assert.Contains(Lex("1_000_").Diagnostics.Items, d => d.Id == DiagId.MalformedNumber);
    }

    [Fact]
    public void ATypoGluedToALiteralIsReportedRatherThanSplit()
    {
        // `1two` must not lex as `1` and then `two`, or the error surfaces somewhere else and talks
        // about the wrong thing.
        (List<Token> tokens, DiagnosticBag diagnostics, _) = Lex("1two");

        Assert.Equal(TokenKind.IntLiteral, tokens[0].Kind);
        Assert.Equal(TokenKind.EndOfFile, tokens[1].Kind);
        Assert.Contains(diagnostics.Items, d => d.Id == DiagId.MalformedNumber);
    }

    [Fact]
    public void AnExponentWithNoDigitsBacktracksAndThenReadsAsABadSuffix()
    {
        // The scan rewinds to the marker, and the letter is then picked up by the trailing-identifier
        // check — so `1e` is one malformed literal rather than a number followed by a name.
        (List<Token> tokens, DiagnosticBag diagnostics, SourceFile file) = Lex("1e");

        Assert.Contains(diagnostics.Items, d => d.Id == DiagId.MalformedNumber);
        Assert.Equal("1e", TextOf(tokens[0], file));
        Assert.Equal(TokenKind.EndOfFile, tokens[1].Kind);
    }

    [Fact]
    public void StringsAndCharactersCarryTheirQuotes()
    {
        (List<Token> tokens, _, SourceFile file) = Lex("\"hi\" 'c'");

        Assert.Equal(TokenKind.StringLiteral, tokens[0].Kind);
        Assert.Equal("\"hi\"", TextOf(tokens[0], file));
        Assert.Equal(TokenKind.CharLiteral, tokens[1].Kind);
    }

    [Fact]
    public void AnUnterminatedStringIsReportedAtTheOpeningQuote()
        => Assert.Contains(Lex("\"never closed").Diagnostics.Items, d => d.Id == DiagId.UnterminatedLiteral);

    [Fact]
    public void BothUnicodeEscapeWidthsAreAccepted()
    {
        // The eight-digit form exists because a character here is a full code point, so four digits
        // cannot spell every character the type can hold.
        Assert.Empty(Lex("\"\\u00e9\"").Diagnostics.Items);
        Assert.Empty(Lex("\"\\U0001F600\"").Diagnostics.Items);
        Assert.Contains(Lex("\"\\u12\"").Diagnostics.Items, d => d.Id == DiagId.InvalidEscape);
    }

    [Fact]
    public void AnUnknownEscapeIsReportedButLexingContinues()
    {
        (List<Token> tokens, DiagnosticBag diagnostics, _) = Lex("\"a\\qb\"");

        Assert.Contains(diagnostics.Items, d => d.Id == DiagId.InvalidEscape);
        Assert.Equal(TokenKind.StringLiteral, tokens[0].Kind);
    }

    [Fact]
    public void CommentsAreSkippedAndAnUnterminatedOneIsReported()
    {
        Assert.Equal([TokenKind.Identifier, TokenKind.EndOfFile], Kinds("a // trailing\n"));
        Assert.Equal([TokenKind.Identifier, TokenKind.Identifier, TokenKind.EndOfFile], Kinds("a /* gone */ b"));
        Assert.Contains(Lex("/* never closed").Diagnostics.Items, d => d.Id == DiagId.UnterminatedComment);
    }

    [Fact]
    public void ATokenKnowsWhetherALineBrokeBeforeIt()
    {
        // What lets a missing semicolon be reported at the end of the line that lacked one rather
        // than in front of whatever came next.
        List<Token> tokens = Lex("a\nb c").Tokens;

        // The first token of a file starts a line too — there is nothing before it.
        Assert.True(tokens[0].StartsLine);
        Assert.True(tokens[1].StartsLine);
        Assert.False(tokens[2].StartsLine);
    }

    [Fact]
    public void LessThanAfterAValueIsAComparisonNotAnElement()
    {
        // The rule that lets List<int> and <View/> share a character.
        Assert.Equal(
            [TokenKind.Identifier, TokenKind.Less, TokenKind.Identifier, TokenKind.EndOfFile],
            Kinds("a < b"));

        Assert.Equal(
            [TokenKind.Identifier, TokenKind.Less, TokenKind.Int, TokenKind.Greater, TokenKind.EndOfFile],
            Kinds("List<int>"));
    }

    [Fact]
    public void AnElementsProseBecomesOneToken()
    {
        (List<Token> tokens, _, SourceFile file) = Lex("return <Text>hello there</Text>;");

        Token text = tokens.First(t => t.Kind == TokenKind.TagText);
        Assert.Equal("hello there", TextOf(text, file));
    }

    [Fact]
    public void AnEmbeddedExpressionInsideProseIsCodeAgain()
    {
        (List<Token> tokens, _, SourceFile file) = Lex("return <Text>hi {name} there</Text>;");

        Assert.Equal(
            ["hi ", " there"],
            tokens.Where(t => t.Kind == TokenKind.TagText).Select(t => TextOf(t, file)));
        Assert.Contains(tokens, t => t.Kind == TokenKind.Identifier && TextOf(t, file) == "name");
    }

    [Fact]
    public void ASelfClosingElementLeavesChildrenModeImmediately()
    {
        (List<Token> tokens, _, _) = Lex("return <View/> + 1;");

        Assert.DoesNotContain(tokens, t => t.Kind == TokenKind.TagText);
        Assert.Contains(tokens, t => t.Kind == TokenKind.Plus);
    }

    [Fact]
    public void AKeywordSpellingInsideATagIsAName()
    {
        // `<Button class={...}>` — an attribute called `class` is a name, not the class keyword.
        (List<Token> tokens, _, SourceFile file) = Lex("return <Button class={x}/>;");

        Assert.Contains(tokens, t => t.Kind == TokenKind.Identifier && TextOf(t, file) == "class");
        Assert.DoesNotContain(tokens, t => t.Kind == TokenKind.Class);
    }

    [Fact]
    public void NestedElementsAndBracesUnwindCorrectly()
    {
        (List<Token> tokens, DiagnosticBag diagnostics, SourceFile file) =
            Lex("return <View width={f({a: 1})}><Text>x</Text></View>;");

        Assert.Empty(diagnostics.Items);
        Assert.Equal(["x"], tokens.Where(t => t.Kind == TokenKind.TagText).Select(t => TextOf(t, file)));
    }

    [Fact]
    public void TheWholeCorpusLexesWithoutADiagnostic()
    {
        // The examples are valid programs, so anything reported here is the lexer being wrong rather
        // than the source being wrong.
        string corpus = Path.Combine(AppContext.BaseDirectory, "corpus");
        string[] files = Directory.GetFiles(corpus, "*.asl", SearchOption.AllDirectories);

        Assert.True(files.Length > 20, $"expected the example corpus, found {files.Length} files");

        var failures = new List<string>();
        long tokenCount = 0;

        foreach (string path in files)
        {
            var file = new SourceFile(Path.GetFileName(path), File.ReadAllText(path));
            var diagnostics = new DiagnosticBag();
            List<Token> tokens = new Lexer(file, diagnostics).Tokenize();
            tokenCount += tokens.Count;

            if (diagnostics.Count > 0)
            {
                failures.Add($"{file.Name}: {diagnostics.Items[0].Format(file)}");
            }

            if (tokens.Any(t => t.Kind == TokenKind.Unknown))
            {
                failures.Add($"{file.Name}: produced an unknown token");
            }
        }

        Assert.True(failures.Count == 0, string.Join(Environment.NewLine, failures.Take(10)));
        Assert.True(tokenCount > 10_000, $"only {tokenCount} tokens across the corpus");
    }

    [Fact]
    public void TheTokenSpansCoverTheSourceWithoutOverlapping()
    {
        // A span that is wrong by one is invisible until a diagnostic points at the wrong character,
        // so it is worth checking directly over real source.
        string corpus = Path.Combine(AppContext.BaseDirectory, "corpus");
        foreach (string path in Directory.GetFiles(corpus, "*.asl").Take(10))
        {
            var file = new SourceFile(Path.GetFileName(path), File.ReadAllText(path));
            List<Token> tokens = new Lexer(file, new DiagnosticBag()).Tokenize();

            int previousEnd = 0;
            foreach (Token token in tokens)
            {
                Assert.True(token.Span.Start >= previousEnd,
                    $"{file.Name}: {token.Kind} at {token.Span} overlaps the token before it");
                Assert.True(token.Span.End <= file.Text.Length, $"{file.Name}: {token.Kind} runs past the end");
                previousEnd = token.Span.End;
            }
        }
    }
}
