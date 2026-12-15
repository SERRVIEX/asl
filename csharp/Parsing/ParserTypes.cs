#nullable enable
using System.Collections.Generic;

namespace ASL.Parsing;

using ASL.Lexing;
using ASL.Syntax;

/// <summary>Types as they are written.</summary>
public sealed partial class Parser
{
    private static bool IsPredefinedType(TokenKind kind) => kind is TokenKind.Any or TokenKind.ObjectKeyword
        or TokenKind.Void or TokenKind.Bool or TokenKind.Char or TokenKind.Byte or TokenKind.Int
        or TokenKind.Long or TokenKind.Float or TokenKind.Double or TokenKind.String;

    // A function type (`() => int`) starts one too, as a type argument: `List<() => int>`
    private bool StartsType() => At(TokenKind.Identifier) || IsPredefinedType(Kind) || FunctionTypeAhead() || ParenthesizedTypeAhead();

    // `((x: int) => int)[]`: a type in parentheses, which is what lets a function type take an array suffix
    private bool ParenthesizedTypeAhead()
        => At(TokenKind.LeftParen) && !_typeInExpression;

    /// <summary>
    /// Reads a type, including its array and nullable suffixes.
    /// </summary>
    /// <remarks>
    /// The suffixes bind left to right, so <c>int[]?</c> is a nullable array and <c>int?[]</c> is an
    /// array of nullables. Reading them in a loop is what keeps that true for any depth without a
    /// rule per combination.
    /// </remarks>
    /// <remarks>
    /// <c>A | B</c> is a union, except right after <c>is</c> or <c>as</c>, where a bar is the operator.
    /// </remarks>
    private TypeSyntax ParseType()
    {
        int start = _index;
        TypeSyntax first = ParseIntersection();
        if (_typeInExpression || !At(TokenKind.Pipe))
        {
            return first;
        }

        var members = new List<TypeSyntax> { first };
        while (Match(TokenKind.Pipe))
        {
            members.Add(ParseIntersection());
        }

        return Finish(new UnionTypeSyntax { Members = members }, start);
    }

    // `A & B`: binds tighter than `|`, as TypeScript's (`A & B | C` is `(A & B) | C`)
    private TypeSyntax ParseIntersection()
    {
        int start = _index;
        TypeSyntax first = ParseTypeCore(allowArraySuffix: true);
        if (_typeInExpression || !At(TokenKind.Ampersand))
        {
            return first;
        }

        var members = new List<TypeSyntax> { first };
        while (Match(TokenKind.Ampersand))
        {
            members.Add(ParseTypeCore(allowArraySuffix: true));
        }

        return Finish(new IntersectionTypeSyntax { Members = members }, start);
    }

    /// <summary>A field's name in an object type: a word (a keyword too), or a string for one no word spells (<c>"aria-label"</c>).</summary>
    private string FieldName(out Token token)
    {
        if (At(TokenKind.StringLiteral))
        {
            token = Advance();
            return Unquote(TextOf(token));
        }

        token = MemberName();
        return TextOf(token);
    }

    /// <summary>Reads a type but leaves any trailing bracket alone.</summary>
    /// <remarks>
    /// For `new`, where the bracket after the element type may hold a length rather than being the
    /// empty pair that makes an array type.
    /// </remarks>
    private TypeSyntax ParseTypeWithoutArraySuffix() => ParseTypeCore(allowArraySuffix: false);

    /// <summary>
    /// <c>(a: T, b?: U) => R</c> where a type is wanted: the library's <c>Func&lt;T, U, R&gt;</c>, or <c>Action&lt;T, U&gt;</c>
    /// when it returns void. The parameters' names say what they are for and nothing more; a parameter written
    /// with no type is an <c>any</c>.
    /// </summary>
    private TypeSyntax ParseInlineFunctionType(int start)
    {
        Expect(TokenKind.LeftParen, "'('");
        var arguments = new List<TypeSyntax>();
        while (!At(TokenKind.RightParen) && !AtEnd)
        {
            int at = _index;
            Token name = Expect(TokenKind.Identifier, "a parameter's name");
            Match(TokenKind.Question);
            arguments.Add(Match(TokenKind.Colon) ? ParseType() : new PredefinedTypeSyntax { Keyword = TokenKind.Any, Span = name.Span });
            if (!Match(TokenKind.Comma) || Stuck(at))
            {
                break;
            }
        }

        Expect(TokenKind.RightParen, "')'");
        Expect(TokenKind.EqualGreater, "'=>'");
        TypeSyntax returns = ParseType();
        bool none = returns is PredefinedTypeSyntax { Keyword: TokenKind.Void };
        if (!none)
        {
            arguments.Add(returns);
        }

        Span span = new(_tokens[start].Span.Start, _tokens[System.Math.Max(start, _index - 1)].Span.End);
        return Finish(new NamedTypeSyntax { Segments = [new NameSegment(none ? "Action" : "Func", span, arguments)] }, start);
    }

    private TypeSyntax ParseTypeCore(bool allowArraySuffix)
    {
        int start = _index;
        TypeSyntax type;

        if (IsPredefinedType(Kind))
        {
            type = Finish(new PredefinedTypeSyntax { Keyword = Advance().Kind }, start);
        }
        else if (At(TokenKind.Identifier) && TextOf(Current) == "keyof" && Peek(1).Kind is TokenKind.Identifier or TokenKind.LeftBrace)
        {
            // `keyof Card`: its fields' names
            Advance();
            type = Finish(new KeyofTypeSyntax { Type = ParseTypeCore(allowArraySuffix: false) }, start);
        }
        else if (!_typeInExpression && FunctionTypeAhead())
        {
            // A function type written in place: `(x: int) => int` is a Func<int, int>, `() => void` an Action
            return ParseInlineFunctionType(start);
        }
        else if (ParenthesizedTypeAhead())
        {
            // A type in parentheses: `((x: int) => int)[]` an array of functions
            Advance();
            type = ParseType();
            Expect(TokenKind.RightParen, "')'");
        }
        else if (Kind is TokenKind.StringLiteral or TokenKind.IntLiteral or TokenKind.DoubleLiteral
                 or TokenKind.True or TokenKind.False or TokenKind.Null)
        {
            // A literal as a type: "row", 12, true, null
            Token literal = Advance();
            type = Finish(new LiteralTypeSyntax { Literal = literal.Kind, Text = TextOf(literal) }, start);
        }
        else if (At(TokenKind.LeftBracket))
        {
            // A tuple: [int, string]
            Advance();
            var items = new List<TypeSyntax>();
            while (!At(TokenKind.RightBracket) && !AtEnd)
            {
                items.Add(ParseType());
                if (!Match(TokenKind.Comma)) break;
            }

            Expect(TokenKind.RightBracket, "']'");
            type = Finish(new TupleTypeSyntax { Items = items }, start);
        }
        else if (At(TokenKind.LeftBrace))
        {
            // An object type: { x: int, label?: string }
            Advance();
            var fields = new List<(string, bool, TypeSyntax)>();
            NamedTypeSyntax? indexed = null;
            while (!At(TokenKind.RightBrace) && !AtEnd)
            {
                // `{ [key: string]: int }`, an index signature: fields named when it runs, each an int, Record<string, int>
                if (At(TokenKind.LeftBracket) && Peek(1).Kind == TokenKind.Identifier && Peek(2).Kind == TokenKind.Colon)
                {
                    int signature = _index;
                    Advance();
                    Advance();
                    Advance();
                    TypeSyntax key = ParseType();
                    Expect(TokenKind.RightBracket, "']'");
                    Expect(TokenKind.Colon, "':' and the type of every field");
                    TypeSyntax value = ParseType();
                    indexed = new NamedTypeSyntax { Segments = [new NameSegment("Record", From(signature), [key, value])] };
                    if (!Match(TokenKind.Comma) && !Match(TokenKind.Semicolon)) break;
                    continue;
                }

                string fieldName = FieldName(out Token field);
                bool optional = Match(TokenKind.Question);
                fields.Add((fieldName, optional, Match(TokenKind.Colon) ? ParseType() : new PredefinedTypeSyntax { Keyword = TokenKind.Any, Span = field.Span }));
                if (!Match(TokenKind.Comma) && !Match(TokenKind.Semicolon))
                {
                    break;
                }
            }

            Expect(TokenKind.RightBrace, "'}'");
            if (indexed is not null && fields.Count > 0)
            {
                Error(DiagId.UnexpectedToken, indexed.Segments[0].NameSpan, "an object type with an index signature has no other fields",
                    "make it 'Record<string, T>' alone, or name every field");
            }

            type = indexed is not null ? Finish(indexed, start) : Finish(new ObjectTypeSyntax { Fields = fields }, start);
        }
        else
        {
            var segments = new List<NameSegment>();
            do
            {
                Token name = Expect(TokenKind.Identifier, "a type name");
                IReadOnlyList<TypeSyntax> arguments = ParseTypeArguments();
                segments.Add(new NameSegment(TextOf(name), name.Span, arguments));
            }
            while (Match(TokenKind.Dot));

            type = Finish(new NamedTypeSyntax { Segments = segments }, start);
        }

        while (true)
        {
            if (At(TokenKind.LeftBracket) && allowArraySuffix)
            {
                Advance();
                int rank = 1;
                while (Match(TokenKind.Comma))
                {
                    rank++;
                }

                Expect(TokenKind.RightBracket, "']'");
                type = Finish(new ArrayTypeSyntax { Element = type, Rank = rank }, start);
                continue;
            }

            // After `is` or `as`, a `?` with an expression after it is the conditional:
            // `x is string ? a : b`
            if (At(TokenKind.Question) && !(_typeInExpression && StartsOperand(Peek(1).Kind)))
            {
                Advance();
                type = Finish(new NullableTypeSyntax { Element = type }, start);
                continue;
            }

            return type;
        }
    }

    /// <summary>
    /// Reads a type argument list, or nothing when the angle bracket turns out to be a comparison.
    /// </summary>
    /// <remarks>
    /// The one place the parser must speculate. <c>a &lt; b</c> and <c>List&lt;int&gt;</c> begin
    /// identically and stay identical for as long as the argument list is valid, so the only way to
    /// decide is to try reading one and rewind if it does not close. Bounded and rare, which is why
    /// backtracking is affordable here and nowhere else.
    /// </remarks>
    private IReadOnlyList<TypeSyntax> ParseTypeArguments()
    {
        if (!At(TokenKind.Less))
        {
            return [];
        }

        int mark = _index;
        Advance();

        var arguments = new List<TypeSyntax>();
        int errorsBefore = _diagnostics.Count;

        while (!At(TokenKind.Greater) && !AtEnd)
        {
            // A literal or an object type is a type argument too: `Omit<ViewProps, "style" | "children">`, `Partial<{ a: int }>`
            if (!StartsType() && !At(TokenKind.StringLiteral) && !At(TokenKind.LeftBrace))
            {
                _index = mark;
                return [];
            }

            arguments.Add(ParseType());

            if (!Match(TokenKind.Comma))
            {
                break;
            }
        }

        if (!At(TokenKind.Greater) || arguments.Count == 0 || _diagnostics.Count != errorsBefore)
        {
            // It did not close, or reading it reported something. Either way this was not a type
            // argument list, so put the tokens back and let the expression parser see the operator.
            _index = mark;
            _diagnostics.TruncateTo(errorsBefore);
            return [];
        }

        Advance();
        return arguments;
    }
}
