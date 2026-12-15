#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;

namespace ASL.Lexing;

/// <summary>The spellings behind <see cref="TokenKind"/>.</summary>
/// <remarks>
/// Generated alongside the enum from the same table, so the two cannot fall out of step. The
/// punctuation list keeps its declaration order, because the lexer takes the longest match by
/// walking it in order and a shorter operator placed first would shadow every operator starting
/// with it.
/// </remarks>
public static class Tokens
{
    private const TokenKind FirstKeyword = TokenKind.Module;
    private const TokenKind LastKeyword = TokenKind.String;
    private const TokenKind FirstPunctuation = TokenKind.LessLessEqual;

    private static readonly (TokenKind Kind, string Text)[] PunctuationTable =
    [
        (TokenKind.GreaterGreaterGreaterEqual, ">>>="),
        (TokenKind.LessLessEqual, "<<="),
        (TokenKind.GreaterGreaterEqual, ">>="),
        (TokenKind.Ellipsis, "..."),
        (TokenKind.QuestionQuestionEqual, "??="),
        (TokenKind.PlusEqual, "+="),
        (TokenKind.MinusEqual, "-="),
        (TokenKind.StarEqual, "*="),
        (TokenKind.SlashEqual, "/="),
        (TokenKind.PercentEqual, "%="),
        (TokenKind.AmpersandEqual, "&="),
        (TokenKind.PipeEqual, "|="),
        (TokenKind.CaretEqual, "^="),
        (TokenKind.PlusPlus, "++"),
        (TokenKind.MinusMinus, "--"),
        (TokenKind.AmpersandAmpersand, "&&"),
        (TokenKind.PipePipe, "||"),
        (TokenKind.EqualEqual, "=="),
        (TokenKind.EqualGreater, "=>"),
        (TokenKind.BangEqual, "!="),
        (TokenKind.LessEqual, "<="),
        (TokenKind.GreaterEqual, ">="),
        (TokenKind.LessLess, "<<"),
        (TokenKind.QuestionQuestion, "??"),
        (TokenKind.ColonColon, "::"),
        (TokenKind.LeftParen, "("),
        (TokenKind.RightParen, ")"),
        (TokenKind.LeftBracket, "["),
        (TokenKind.RightBracket, "]"),
        (TokenKind.LeftBrace, "{"),
        (TokenKind.RightBrace, "}"),
        (TokenKind.Semicolon, ";"),
        (TokenKind.Comma, ","),
        (TokenKind.Dot, "."),
        (TokenKind.Colon, ":"),
        (TokenKind.QuestionDot, "?."),
        (TokenKind.Question, "?"),
        (TokenKind.At, "@"),
        (TokenKind.Plus, "+"),
        (TokenKind.Minus, "-"),
        (TokenKind.Star, "*"),
        (TokenKind.Slash, "/"),
        (TokenKind.Percent, "%"),
        (TokenKind.Equal, "="),
        (TokenKind.Bang, "!"),
        (TokenKind.Ampersand, "&"),
        (TokenKind.Pipe, "|"),
        (TokenKind.Caret, "^"),
        (TokenKind.Tilde, "~"),
        (TokenKind.Less, "<"),
        (TokenKind.Greater, ">"),
    ];

    private static readonly Dictionary<string, TokenKind> Keywords = new(StringComparer.Ordinal)
    {
        ["module"] = TokenKind.Module,
        ["import"] = TokenKind.Import,
        ["class"] = TokenKind.Class,
        ["struct"] = TokenKind.Struct,
        ["interface"] = TokenKind.Interface,
        ["enum"] = TokenKind.Enum,
        ["flags"] = TokenKind.Flags,
        ["extends"] = TokenKind.Extends,
        ["implements"] = TokenKind.Implements,
        ["operator"] = TokenKind.Operator,
        ["implicit"] = TokenKind.Implicit,
        ["explicit"] = TokenKind.Explicit,
        ["public"] = TokenKind.Public,
        ["private"] = TokenKind.Private,
        ["protected"] = TokenKind.Protected,
        ["internal"] = TokenKind.Internal,
        ["static"] = TokenKind.Static,
        ["abstract"] = TokenKind.Abstract,
        ["extern"] = TokenKind.Extern,
        ["virtual"] = TokenKind.Virtual,
        ["override"] = TokenKind.Override,
        ["final"] = TokenKind.Final,
        ["const"] = TokenKind.Const,
        ["ref"] = TokenKind.Ref,
        ["out"] = TokenKind.Out,
        ["if"] = TokenKind.If,
        ["else"] = TokenKind.Else,
        ["for"] = TokenKind.For,
        ["foreach"] = TokenKind.Foreach,
        ["in"] = TokenKind.In,
        ["while"] = TokenKind.While,
        ["do"] = TokenKind.Do,
        ["switch"] = TokenKind.Switch,
        ["case"] = TokenKind.Case,
        ["default"] = TokenKind.Default,
        ["break"] = TokenKind.Break,
        ["continue"] = TokenKind.Continue,
        ["return"] = TokenKind.Return,
        ["yield"] = TokenKind.Yield,
        ["async"] = TokenKind.Async,
        ["await"] = TokenKind.Await,
        ["try"] = TokenKind.Try,
        ["catch"] = TokenKind.Catch,
        ["finally"] = TokenKind.Finally,
        ["throw"] = TokenKind.Throw,
        ["using"] = TokenKind.Using,
        ["self"] = TokenKind.Self,
        ["super"] = TokenKind.Super,
        ["new"] = TokenKind.New,
        ["null"] = TokenKind.Null,
        ["true"] = TokenKind.True,
        ["false"] = TokenKind.False,
        ["is"] = TokenKind.Is,
        ["typeof"] = TokenKind.Typeof,
        ["as"] = TokenKind.As,
        ["let"] = TokenKind.Let,
        ["any"] = TokenKind.Any,
        ["object"] = TokenKind.ObjectKeyword,
        ["void"] = TokenKind.Void,
        ["bool"] = TokenKind.Bool,
        ["char"] = TokenKind.Char,
        ["byte"] = TokenKind.Byte,
        ["int"] = TokenKind.Int,
        ["long"] = TokenKind.Long,
        ["float"] = TokenKind.Float,
        ["double"] = TokenKind.Double,
        ["string"] = TokenKind.String,
    };

    private static readonly string[] Names = BuildNames();

    private static readonly Dictionary<int, (string Text, TokenKind Kind)[]> KeywordsByShape = Keywords
        .GroupBy(k => (k.Key.Length << 16) | k.Key[0])
        .ToDictionary(g => g.Key, g => g.Select(k => (k.Key, k.Value)).ToArray());

    /// <summary>The punctuation spellings, longest-prefix-first within a shared prefix.</summary>
    public static IReadOnlyList<(TokenKind Kind, string Text)> Punctuation => PunctuationTable;

    /// <summary>What a diagnostic calls this kind.</summary>
    /// <param name="kind">The kind.</param>
    /// <returns>Its name.</returns>
    public static string NameOf(TokenKind kind) => Names[(int)kind];

    /// <summary>The reserved word an identifier spells, or <see cref="TokenKind.Identifier"/>.</summary>
    /// <param name="text">The identifier's spelling.</param>
    /// <returns>The keyword kind, or Identifier.</returns>
    public static TokenKind KeywordKind(ReadOnlySpan<char> text)
    {
        // By length and first letter, then compared: no string made for the lookup
        if (text.Length == 0 || text.Length > 15 || !KeywordsByShape.TryGetValue((text.Length << 16) | text[0], out (string Text, TokenKind Kind)[]? same))
        {
            return TokenKind.Identifier;
        }

        foreach ((string spelling, TokenKind kind) in same)
        {
            if (text.SequenceEqual(spelling))
            {
                return kind;
            }
        }

        return TokenKind.Identifier;
    }

    /// <summary>Whether a kind is a reserved word.</summary>
    /// <param name="kind">The kind.</param>
    /// <returns>Whether it is a keyword.</returns>
    public static bool IsKeyword(TokenKind kind) => kind >= FirstKeyword && kind <= LastKeyword;

    /// <summary>Whether a kind is an operator or punctuation.</summary>
    /// <param name="kind">The kind.</param>
    /// <returns>Whether it is punctuation.</returns>
    public static bool IsPunctuation(TokenKind kind) => kind >= FirstPunctuation && kind < TokenKind.Count;

    /// <summary>Whether a kind carries a literal value.</summary>
    /// <param name="kind">The kind.</param>
    /// <returns>Whether it is a literal.</returns>
    public static bool IsLiteral(TokenKind kind) => kind is TokenKind.IntLiteral or TokenKind.FloatLiteral
        or TokenKind.DoubleLiteral or TokenKind.StringLiteral or TokenKind.CharLiteral;

    /// <summary>
    /// The longest punctuation token starting here, or a zero length when nothing matches.
    /// </summary>
    /// <remarks>
    /// Walks the table in order and takes the first that fits, which is why the table's order is
    /// load-bearing: <c>&lt;&lt;=</c> has to be tried before <c>&lt;&lt;</c>, and that before
    /// <c>&lt;</c>.
    /// </remarks>
    /// <param name="text">The remaining source.</param>
    /// <returns>The kind and how many characters it took, or a length of zero.</returns>
    public static (TokenKind Kind, int Length) MatchPunctuation(ReadOnlySpan<char> text)
    {
        foreach ((TokenKind kind, string spelling) in PunctuationTable)
        {
            if (text.StartsWith(spelling, StringComparison.Ordinal)
                && !(kind == TokenKind.QuestionDot && text.Length > 2 && char.IsAsciiDigit(text[2])))
            {
                return (kind, spelling.Length);
            }
        }

        return (TokenKind.Unknown, 0);
    }

    private static string[] BuildNames()
    {
        var names = new string[(int)TokenKind.Count + 1];
        names[(int)TokenKind.EndOfFile] = "end of file";
        names[(int)TokenKind.Unknown] = "unknown token";
        names[(int)TokenKind.Identifier] = "identifier";
        names[(int)TokenKind.IntLiteral] = "integer literal";
        names[(int)TokenKind.FloatLiteral] = "float literal";
        names[(int)TokenKind.DoubleLiteral] = "double literal";
        names[(int)TokenKind.StringLiteral] = "string literal";
        names[(int)TokenKind.InterpolatedString] = "interpolated string";
        names[(int)TokenKind.CharLiteral] = "character literal";
        names[(int)TokenKind.TagText] = "element text";
        names[(int)TokenKind.Module] = "module";
        names[(int)TokenKind.Import] = "import";
        names[(int)TokenKind.Class] = "class";
        names[(int)TokenKind.Struct] = "struct";
        names[(int)TokenKind.Interface] = "interface";
        names[(int)TokenKind.Enum] = "enum";
        names[(int)TokenKind.Flags] = "flags";
        names[(int)TokenKind.Extends] = "extends";
        names[(int)TokenKind.Implements] = "implements";
        names[(int)TokenKind.Operator] = "operator";
        names[(int)TokenKind.Implicit] = "implicit";
        names[(int)TokenKind.Explicit] = "explicit";
        names[(int)TokenKind.Public] = "public";
        names[(int)TokenKind.Private] = "private";
        names[(int)TokenKind.Protected] = "protected";
        names[(int)TokenKind.Internal] = "internal";
        names[(int)TokenKind.Static] = "static";
        names[(int)TokenKind.Abstract] = "abstract";
        names[(int)TokenKind.Extern] = "extern";
        names[(int)TokenKind.Virtual] = "virtual";
        names[(int)TokenKind.Override] = "override";
        names[(int)TokenKind.Final] = "final";
        names[(int)TokenKind.Const] = "const";
        names[(int)TokenKind.Ref] = "ref";
        names[(int)TokenKind.Out] = "out";
        names[(int)TokenKind.If] = "if";
        names[(int)TokenKind.Else] = "else";
        names[(int)TokenKind.For] = "for";
        names[(int)TokenKind.Foreach] = "foreach";
        names[(int)TokenKind.In] = "in";
        names[(int)TokenKind.While] = "while";
        names[(int)TokenKind.Do] = "do";
        names[(int)TokenKind.Switch] = "switch";
        names[(int)TokenKind.Case] = "case";
        names[(int)TokenKind.Default] = "default";
        names[(int)TokenKind.Break] = "break";
        names[(int)TokenKind.Continue] = "continue";
        names[(int)TokenKind.Return] = "return";
        names[(int)TokenKind.Yield] = "yield";
        names[(int)TokenKind.Async] = "async";
        names[(int)TokenKind.Await] = "await";
        names[(int)TokenKind.Try] = "try";
        names[(int)TokenKind.Catch] = "catch";
        names[(int)TokenKind.Finally] = "finally";
        names[(int)TokenKind.Throw] = "throw";
        names[(int)TokenKind.Using] = "using";
        names[(int)TokenKind.Self] = "self";
        names[(int)TokenKind.Super] = "super";
        names[(int)TokenKind.New] = "new";
        names[(int)TokenKind.Null] = "null";
        names[(int)TokenKind.True] = "true";
        names[(int)TokenKind.False] = "false";
        names[(int)TokenKind.Is] = "is";
        names[(int)TokenKind.Typeof] = "typeof";
        names[(int)TokenKind.As] = "as";
        names[(int)TokenKind.Let] = "let";
        names[(int)TokenKind.Any] = "any";
        names[(int)TokenKind.ObjectKeyword] = "object";
        names[(int)TokenKind.Void] = "void";
        names[(int)TokenKind.Bool] = "bool";
        names[(int)TokenKind.Char] = "char";
        names[(int)TokenKind.Byte] = "byte";
        names[(int)TokenKind.Int] = "int";
        names[(int)TokenKind.Long] = "long";
        names[(int)TokenKind.Float] = "float";
        names[(int)TokenKind.Double] = "double";
        names[(int)TokenKind.String] = "string";
        names[(int)TokenKind.LessLessEqual] = "'<<='";
        names[(int)TokenKind.GreaterGreaterEqual] = "'>>='";
        names[(int)TokenKind.GreaterGreaterGreaterEqual] = "'>>>='";
        names[(int)TokenKind.GreaterGreaterGreater] = "'>>>'";
        names[(int)TokenKind.Ellipsis] = "'...'";
        names[(int)TokenKind.QuestionQuestionEqual] = "'??='";
        names[(int)TokenKind.PlusEqual] = "'+='";
        names[(int)TokenKind.MinusEqual] = "'-='";
        names[(int)TokenKind.StarEqual] = "'*='";
        names[(int)TokenKind.SlashEqual] = "'/='";
        names[(int)TokenKind.PercentEqual] = "'%='";
        names[(int)TokenKind.AmpersandEqual] = "'&='";
        names[(int)TokenKind.PipeEqual] = "'|='";
        names[(int)TokenKind.CaretEqual] = "'^='";
        names[(int)TokenKind.PlusPlus] = "'++'";
        names[(int)TokenKind.MinusMinus] = "'--'";
        names[(int)TokenKind.AmpersandAmpersand] = "'&&'";
        names[(int)TokenKind.PipePipe] = "'||'";
        names[(int)TokenKind.EqualEqual] = "'=='";
        names[(int)TokenKind.BangEqual] = "'!='";
        names[(int)TokenKind.LessEqual] = "'<='";
        names[(int)TokenKind.GreaterEqual] = "'>='";
        names[(int)TokenKind.LessLess] = "'<<'";
        names[(int)TokenKind.QuestionQuestion] = "'??'";
        names[(int)TokenKind.ColonColon] = "'::'";
        names[(int)TokenKind.LeftParen] = "'('";
        names[(int)TokenKind.RightParen] = "')'";
        names[(int)TokenKind.LeftBracket] = "'['";
        names[(int)TokenKind.RightBracket] = "']'";
        names[(int)TokenKind.LeftBrace] = "'{'";
        names[(int)TokenKind.RightBrace] = "'}'";
        names[(int)TokenKind.Semicolon] = "';'";
        names[(int)TokenKind.Comma] = "','";
        names[(int)TokenKind.Dot] = "'.'";
        names[(int)TokenKind.Colon] = "':'";
        names[(int)TokenKind.Question] = "'?'";
        names[(int)TokenKind.QuestionDot] = "'?.'";
        names[(int)TokenKind.EqualGreater] = "'=>'";
        names[(int)TokenKind.At] = "'@'";
        names[(int)TokenKind.Plus] = "'+'";
        names[(int)TokenKind.Minus] = "'-'";
        names[(int)TokenKind.Star] = "'*'";
        names[(int)TokenKind.Slash] = "'/'";
        names[(int)TokenKind.Percent] = "'%'";
        names[(int)TokenKind.Equal] = "'='";
        names[(int)TokenKind.Bang] = "'!'";
        names[(int)TokenKind.Ampersand] = "'&'";
        names[(int)TokenKind.Pipe] = "'|'";
        names[(int)TokenKind.Caret] = "'^'";
        names[(int)TokenKind.Tilde] = "'~'";
        names[(int)TokenKind.Less] = "'<'";
        names[(int)TokenKind.Greater] = "'>'";
        names[(int)TokenKind.Count] = "count";
        return names;
    }
}
