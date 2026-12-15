#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;

namespace ASL.Parsing;

using ASL.Lexing;
using ASL.Syntax;

/// <summary>Expressions, in precedence order.</summary>
/// <remarks>
/// One method per level, each calling the level above it and looping while its own operator is
/// present. That shape gives left associativity for free and puts the precedence table in the call
/// graph, where it can be read, rather than in an array of numbers that has to be trusted.
/// </remarks>
public sealed partial class Parser
{
    private bool _typeInExpression;

    // Inside a switch arm's pattern, `Name =>` is the pattern and its arrow, not a function
    private bool _noArrows;

    private Expression ParseExpression() => ParseAssignment();

    private Expression ParseAssignment()
    {
        int start = _index;
        Expression left = ParseConditional();

        if (!IsAssignmentOperator(Kind))
        {
            return left;
        }

        TokenKind op = Advance().Kind;

        // Right associative, so `a = b = c` assigns c to b and then b to a. Recursing on this level
        // rather than the one above is the whole of that rule.
        Expression value = ParseAssignment();
        return Finish(new AssignmentExpression { Operator = op, Target = left, Value = value }, start);
    }

    private static bool IsAssignmentOperator(TokenKind kind) => kind is TokenKind.Equal
        or TokenKind.PlusEqual or TokenKind.MinusEqual or TokenKind.StarEqual or TokenKind.SlashEqual
        or TokenKind.PercentEqual or TokenKind.AmpersandEqual or TokenKind.PipeEqual
        or TokenKind.CaretEqual or TokenKind.LessLessEqual or TokenKind.GreaterGreaterEqual
        or TokenKind.GreaterGreaterGreaterEqual or TokenKind.QuestionQuestionEqual;

    private Expression ParseConditional()
    {
        int start = _index;
        Expression condition = ParseCoalesce();

        if (!Match(TokenKind.Question))
        {
            return condition;
        }

        Expression whenTrue = ParseAssignment();
        Expect(TokenKind.Colon, "':'");
        Expression whenFalse = ParseAssignment();

        return Finish(
            new ConditionalExpression { Condition = condition, WhenTrue = whenTrue, WhenFalse = whenFalse },
            start);
    }

    private Expression ParseCoalesce() => ParseBinaryLevel(ParseOrElse, TokenKind.QuestionQuestion);

    private Expression ParseOrElse() => ParseBinaryLevel(ParseAndAlso, TokenKind.PipePipe);

    private Expression ParseAndAlso() => ParseBinaryLevel(ParseBitwiseOr, TokenKind.AmpersandAmpersand);

    private Expression ParseBitwiseOr() => ParseBinaryLevel(ParseBitwiseXor, TokenKind.Pipe);

    private Expression ParseBitwiseXor() => ParseBinaryLevel(ParseBitwiseAnd, TokenKind.Caret);

    private Expression ParseBitwiseAnd() => ParseBinaryLevel(ParseEquality, TokenKind.Ampersand);

    private Expression ParseEquality()
        => ParseBinaryLevel(ParseRelational, TokenKind.EqualEqual, TokenKind.BangEqual);

    private Expression ParseAdditive()
        => ParseBinaryLevel(ParseMultiplicative, TokenKind.Plus, TokenKind.Minus);

    private Expression ParseMultiplicative()
        => ParseBinaryLevel(ParseUnary, TokenKind.Star, TokenKind.Slash, TokenKind.Percent);

    private Expression ParseBinaryLevel(Func<Expression> next, params TokenKind[] operators)
    {
        int start = _index;
        Expression left = next();

        while (Array.IndexOf(operators, Kind) >= 0)
        {
            TokenKind op = Advance().Kind;
            Expression right = next();
            left = Finish(new BinaryExpression { Operator = op, Left = left, Right = right }, start);
        }

        return left;
    }

    private Expression ParseRelational()
    {
        int start = _index;
        Expression left = ParseShift();

        while (true)
        {
            if (At(TokenKind.Is) || At(TokenKind.As))
            {
                bool isTest = At(TokenKind.Is);
                Advance();
                _typeInExpression = true;
                TypeSyntax type = ParseType();
                _typeInExpression = false;

                // `x is Dog d`: a name straight after the type holds it
                string? designation = null;
                Span designationSpan = default;
                if (isTest && At(TokenKind.Identifier))
                {
                    Token named = Advance();
                    designation = TextOf(named);
                    designationSpan = named.Span;
                }

                left = isTest
                    ? Finish(new TypeTestExpression { Operand = left, Type = type, Designation = designation, DesignationSpan = designationSpan }, start)
                    : Finish(new TypeCastExpression { Operand = left, Type = type }, start);
                continue;
            }

            if (At(TokenKind.Less) || At(TokenKind.Greater)
                || At(TokenKind.LessEqual) || At(TokenKind.GreaterEqual))
            {
                TokenKind op = Advance().Kind;
                Expression right = ParseShift();
                left = Finish(new BinaryExpression { Operator = op, Left = left, Right = right }, start);
                continue;
            }

            return left;
        }
    }

    private Expression ParseShift()
    {
        int start = _index;
        Expression left = ParseAdditive();

        while (true)
        {
            if (At(TokenKind.LessLess))
            {
                Advance();
                Expression right = ParseAdditive();
                left = Finish(
                    new BinaryExpression { Operator = TokenKind.LessLess, Left = left, Right = right },
                    start);
                continue;
            }

            // An unsigned right shift is three, the same way
            if (At(TokenKind.Greater) && Peek(1).Kind == TokenKind.Greater && Peek(2).Kind == TokenKind.Greater
                && Current.Span.End == Peek(1).Span.Start && Peek(1).Span.End == Peek(2).Span.Start)
            {
                Advance();
                Advance();
                Advance();
                Expression right = ParseAdditive();
                left = Finish(
                    new BinaryExpression { Operator = TokenKind.GreaterGreaterGreater, Left = left, Right = right },
                    start);
                continue;
            }

            // A right shift is two Greater tokens with nothing between them. The lexer cannot join
            // them, because `List<List<int>>` ends in the same two characters and closes two type
            // argument lists — only here, where an expression is being read, is the answer knowable.
            // The adjacency test is what tells `a >> b` from `Foo<Bar<int> > x`.
            if (At(TokenKind.Greater) && Peek(1).Kind == TokenKind.Greater
                && Current.Span.End == Peek(1).Span.Start)
            {
                Advance();
                Advance();
                Expression right = ParseAdditive();

                // There is no `>>` token to name, so the compound form stands for it. The bytecode
                // generator has to agree, and it does; it is a wart, and it is the source language's.
                left = Finish(
                    new BinaryExpression
                    {
                        Operator = TokenKind.GreaterGreaterEqual,
                        Left = left,
                        Right = right,
                    },
                    start);
                continue;
            }

            return left;
        }
    }

    private Expression ParseUnary()
    {
        int start = _index;

        if (At(TokenKind.Await))
        {
            Advance();
            return Finish(new AwaitExpression { Operand = ParseUnary() }, start);
        }

        if (At(TokenKind.Minus) || At(TokenKind.Plus) || At(TokenKind.Bang) || At(TokenKind.Tilde)
            || At(TokenKind.PlusPlus) || At(TokenKind.MinusMinus))
        {
            TokenKind op = Advance().Kind;
            return Finish(new UnaryExpression { Operator = op, Operand = ParseUnary() }, start);
        }

        // A parenthesised cast and a parenthesised expression begin identically, so the contents are
        // read as a type and kept only if what follows could be an operand. `(a) + b` is addition;
        // `(int) + b` is a cast of a unary plus.
        // `(int value) { … }` — a parameter list with a block after it and no keyword in front.
        // Telling it from a parenthesised expression needs a scan to the matching bracket, which is
        // bounded and happens only at a '('.
        // `x => x * 2`, `(a, b) => a - b`, `(a: int) => { … }`
        if (!_noArrows && LooksLikeArrow())
        {
            return ParseArrow(start);
        }

        // `async () => { await ... }`, `async x => ...`
        if (!_noArrows && At(TokenKind.Async) && Peek(1).Kind is TokenKind.LeftParen or TokenKind.Identifier)
        {
            Advance();
            if (LooksLikeArrow())
            {
                Expression arrow = ParseArrow(start);
                if (arrow is AnonymousMethodExpression made) made.IsAsync = true;
                return arrow;
            }

            _index--;
        }

        // `(x: int) { ... }`: a function written in place takes `=>`; read on as one, so its body is checked
        if (At(TokenKind.LeftParen) && LooksLikeAnonymousMethod())
        {
            Span at = Current.Span;
            var lambda = new AnonymousMethodExpression { Parameters = ParseFunctionParameters() };
            Error(DiagId.UnexpectedToken, at, "a function written in place takes '=>'", "write '(x: int) => { ... }'");
            lambda.Body = ParseBlock();
            return Finish(lambda, start);
        }

        if (At(TokenKind.LeftParen) && LooksLikeCast())
        {
            Advance();
            TypeSyntax type = ParseType();
            Expect(TokenKind.RightParen, "')'");
            return Finish(new CastExpression { Type = type, Operand = ParseUnary() }, start);
        }

        return ParsePostfix();
    }

    private static bool StartsOperand(TokenKind kind) => kind is TokenKind.Identifier or TokenKind.IntLiteral
        or TokenKind.FloatLiteral or TokenKind.DoubleLiteral or TokenKind.StringLiteral or TokenKind.CharLiteral
        or TokenKind.InterpolatedString or TokenKind.LeftParen or TokenKind.Self or TokenKind.New
        or TokenKind.True or TokenKind.False or TokenKind.Null or TokenKind.Bang or TokenKind.Minus
        or TokenKind.Tilde;

    /// <summary>Whether an arrow function starts here: a name, or a bracketed list, then <c>=&gt;</c>.</summary>
    private bool LooksLikeArrow()
    {
        if (At(TokenKind.Identifier))
        {
            return Peek(1).Kind == TokenKind.EqualGreater;
        }

        if (!At(TokenKind.LeftParen))
        {
            return false;
        }

        // Braces may sit inside the parentheses: a parameter destructured, `({ width, pad }: Size) => ...`
        int depth = 0, braces = 0;
        for (int i = _index; i < _tokens.Count; i++)
        {
            TokenKind kind = _tokens[i].Kind;
            if (kind == TokenKind.LeftParen)
            {
                depth++;
            }
            else if (kind == TokenKind.RightParen && --depth == 0)
            {
                TokenKind after = _tokens[System.Math.Min(i + 1, _tokens.Count - 1)].Kind;
                return after == TokenKind.EqualGreater || after == TokenKind.Colon && ReturnTypeThenArrow(i + 2);
            }
            else if (kind == TokenKind.LeftBrace)
            {
                braces++;
            }
            else if (kind is TokenKind.EndOfFile or TokenKind.Semicolon || kind == TokenKind.RightBrace && --braces < 0)
            {
                return false;
            }
        }

        return false;
    }

    // `(x: int): string => ...`: after the colon, a type and then the arrow (not `c ? (a) : b;`)
    private bool ReturnTypeThenArrow(int from)
    {
        int depth = 0;
        for (int i = from; i < _tokens.Count; i++)
        {
            switch (_tokens[i].Kind)
            {
                case TokenKind.LeftParen or TokenKind.LeftBracket: depth++; break;
                case TokenKind.RightParen or TokenKind.RightBracket:
                    if (--depth < 0) return false;
                    break;
                case TokenKind.EqualGreater when depth == 0: return true;
                case TokenKind.Semicolon or TokenKind.LeftBrace or TokenKind.RightBrace or TokenKind.EndOfFile
                    or TokenKind.Equal: return false;
                case TokenKind.Comma when depth == 0: return false;
            }
        }

        return false;
    }

    private Expression ParseArrow(int start)
    {
        var parameters = new List<ParameterSyntax>();
        if (At(TokenKind.Identifier))
        {
            parameters.Add(Untyped(Advance()));
        }
        else if (Peek(1).Kind == TokenKind.Identifier && Peek(2).Kind is TokenKind.Comma or TokenKind.RightParen)
        {
            // Names alone: their types come from the delegate the function is given to
            Advance();
            while (At(TokenKind.Identifier))
            {
                parameters.Add(Untyped(Advance()));
                if (!Match(TokenKind.Comma))
                {
                    break;
                }
            }

            Expect(TokenKind.RightParen, "')'");
        }
        else
        {
            parameters.AddRange(ParseFunctionParameters());
        }

        TypeSyntax? returns = Match(TokenKind.Colon) ? ParseType() : null;
        Expect(TokenKind.EqualGreater, "'=>'");
        var lambda = new AnonymousMethodExpression { Parameters = parameters, ReturnType = returns };
        if (At(TokenKind.LeftBrace))
        {
            lambda.Body = ParseBlock();
        }
        else
        {
            int bodyStart = _index;
            Expression value = ParseAssignment();
            lambda.Body = Finish(new BlockStatement { Statements = [Finish(new ReturnStatement { Value = value }, bodyStart)] }, bodyStart);
            lambda.IsArrow = true;
        }

        return Finish(lambda, start);
    }

    // A function written in place's parameters: one with no type written takes the delegate's
    private IReadOnlyList<ParameterSyntax> ParseFunctionParameters()
    {
        bool outer = _inFunctionParameters;
        _inFunctionParameters = true;
        IReadOnlyList<ParameterSyntax> parameters = ParseParameterList();
        _inFunctionParameters = outer;
        return parameters;
    }

    private ParameterSyntax Untyped(Token name)
        => new() { Name = TextOf(name), NameSpan = name.Span, Span = name.Span };

    /// <summary>Whether a parenthesised run is a parameter list with a body after it.</summary>
    private bool LooksLikeAnonymousMethod()
    {
        int depth = 0;
        for (int i = _index; i < _tokens.Count; i++)
        {
            TokenKind kind = _tokens[i].Kind;

            if (kind == TokenKind.LeftParen)
            {
                depth++;
            }
            else if (kind == TokenKind.RightParen)
            {
                depth--;
                if (depth == 0)
                {
                    return _tokens[System.Math.Min(i + 1, _tokens.Count - 1)].Kind == TokenKind.LeftBrace;
                }
            }
            else if (kind == TokenKind.EndOfFile)
            {
                return false;
            }
        }

        return false;
    }

    private bool LooksLikeCast()
    {
        int mark = _index;
        int errorsBefore = _diagnostics.Count;

        Advance();
        if (!StartsType())
        {
            _index = mark;
            return false;
        }

        bool keyword = IsPredefinedType(Kind);
        ParseType();
        bool closed = At(TokenKind.RightParen);
        TokenKind following = Peek(1).Kind;

        _index = mark;
        _diagnostics.TruncateTo(errorsBefore);

        if (!closed)
        {
            return false;
        }

        // `(int)-3.99`: a type's keyword in parentheses is never a value, so the sign is the operand's
        if (keyword && following is TokenKind.Minus or TokenKind.Plus or TokenKind.MinusMinus or TokenKind.PlusPlus)
        {
            return true;
        }

        return following is TokenKind.Identifier or TokenKind.IntLiteral or TokenKind.FloatLiteral
            or TokenKind.DoubleLiteral or TokenKind.StringLiteral or TokenKind.CharLiteral
            or TokenKind.InterpolatedString or TokenKind.LeftParen or TokenKind.Self or TokenKind.Super or TokenKind.New
            or TokenKind.Typeof or TokenKind.True or TokenKind.False or TokenKind.Null or TokenKind.Bang or TokenKind.Tilde;
    }

    private Expression ParsePostfix()
    {
        int start = _index;
        return ParsePostfixOn(ParsePrimary(), start);
    }

    // The member accesses, indexes, calls and `++`/`--` after an operand. A `?.` takes the rest of
    // the chain as its access, so `a?.B.C()` is skipped whole when `a` is null.
    private Expression ParsePostfixOn(Expression expression, int start)
    {
        while (true)
        {
            if (At(TokenKind.Switch) && Peek(1).Kind == TokenKind.LeftBrace)
            {
                expression = ParseSwitchExpression(expression, start);
                continue;
            }

            if (At(TokenKind.QuestionDot))
            {
                int restStart = _index;
                Advance();
                Token name = MemberName();
                Expression first = Finish(
                    new MemberAccessExpression
                    {
                        Target = new ConditionalReceiverExpression { Span = expression.Span },
                        Name = TextOf(name),
                        NameSpan = name.Span,
                        TypeArguments = ParseTypeArguments(),
                    },
                    restStart);
                Expression access = ParsePostfixOn(first, restStart);
                return Finish(new ConditionalAccessExpression { Target = expression, Access = access }, start);
            }

            if (At(TokenKind.Dot))
            {
                Advance();
                Token name = MemberName();
                expression = Finish(
                    new MemberAccessExpression
                    {
                        Target = expression,
                        Name = TextOf(name),
                        NameSpan = name.Span,
                        TypeArguments = ParseTypeArguments(),
                    },
                    start);
                continue;
            }

            if (At(TokenKind.LeftBracket))
            {
                Advance();
                var indices = new List<Expression>();
                while (!At(TokenKind.RightBracket) && !AtEnd)
                {
                    indices.Add(ParseExpression());
                    if (!Match(TokenKind.Comma))
                    {
                        break;
                    }
                }

                Expect(TokenKind.RightBracket, "']'");
                expression = Finish(
                    new ElementAccessExpression { Target = expression, Indices = indices }, start);
                continue;
            }

            if (At(TokenKind.LeftParen))
            {
                expression = Finish(
                    new InvocationExpression { Target = expression, Arguments = ParseArguments() }, start);
                continue;
            }

            if (At(TokenKind.PlusPlus) || At(TokenKind.MinusMinus))
            {
                TokenKind op = Advance().Kind;
                expression = Finish(new PostfixExpression { Operator = op, Operand = expression }, start);
                continue;
            }

            // `value!`: the non-null assertion (not followed by what would start another value)
            if (At(TokenKind.Bang) && Peek(1).Kind is not (TokenKind.Identifier or TokenKind.IntLiteral or TokenKind.DoubleLiteral
                or TokenKind.FloatLiteral or TokenKind.StringLiteral or TokenKind.CharLiteral or TokenKind.True or TokenKind.False
                or TokenKind.Null or TokenKind.Bang or TokenKind.Self or TokenKind.New or TokenKind.Equal))
            {
                Advance();
                expression = Finish(new PostfixExpression { Operator = TokenKind.Bang, Operand = expression }, start);
                continue;
            }

            return expression;
        }
    }

    private IReadOnlyList<ArgumentSyntax> ParseArguments()
    {
        Expect(TokenKind.LeftParen, "'('");
        var arguments = new List<ArgumentSyntax>();

        while (!At(TokenKind.RightParen) && !AtEnd)
        {
            int start = _index;
            var argument = new ArgumentSyntax();

            // `f(...items)`: its items, each an argument
            if (Match(TokenKind.Ellipsis))
            {
                argument.IsSpread = true;
            }
            else if (Match(TokenKind.Ref))
            {
                argument.Mode = ParameterMode.Ref;
            }
            else if (Match(TokenKind.Out))
            {
                argument.Mode = ParameterMode.Out;
            }
            else if (Match(TokenKind.In))
            {
                argument.Mode = ParameterMode.In;
            }

            if (At(TokenKind.Identifier) && Peek(1).Kind == TokenKind.Colon)
            {
                Token name = Advance();
                argument.Name = TextOf(name);
                argument.NameSpan = name.Span;
                Advance();
            }

            argument.Value = ParseExpression();
            arguments.Add(Finish(argument, start));

            if (!Match(TokenKind.Comma) || Stuck(start))
            {
                break;
            }
        }

        Expect(TokenKind.RightParen, "')'");
        return arguments;
    }

    private Expression ParsePrimary()
    {
        int start = _index;

        switch (Kind)
        {
            case TokenKind.IntLiteral or TokenKind.FloatLiteral or TokenKind.DoubleLiteral
                or TokenKind.StringLiteral or TokenKind.CharLiteral or TokenKind.True
                or TokenKind.False or TokenKind.Null:
                {
                    Token token = Advance();
                    return Finish(
                        new LiteralExpression { Literal = token.Kind, Text = TextOf(token) }, start);
                }

            case TokenKind.InterpolatedString:
                return ParseInterpolated(start);

            case TokenKind.Self:
                Advance();
                return Finish(new SelfExpression(), start);

            case TokenKind.Super:
                Advance();
                return Finish(new SuperExpression(), start);

            case TokenKind.New:
                return ParseNew(start);

            case TokenKind.Typeof:
                {
                    Advance();
                    Expect(TokenKind.LeftParen, "'('");
                    TypeSyntax type = ParseType();
                    Expect(TokenKind.RightParen, "')'");
                    return Finish(new TypeofExpression { Type = type }, start);
                }

            case TokenKind.LeftParen:
                {
                    Advance();
                    Expression inner = ParseExpression();
                    Expect(TokenKind.RightParen, "')'");
                    return Finish(new ParenthesizedExpression { Inner = inner }, start);
                }

            case TokenKind.LeftBrace:
                return ParseObjectLiteral(start);

            case TokenKind.LeftBracket:
                return ParseArrayLiteral(start);

            case TokenKind.Less:
                return ParseElement();

            case TokenKind.Identifier:
                {
                    Token name = Advance();
                    return Finish(
                        new NameExpression { Name = TextOf(name), TypeArguments = ParseTypeArguments() },
                        start);
                }

            default:
                if (IsPredefinedType(Kind))
                {
                    // A built-in type's name where a value is expected: `int.Parse(...)`.
                    Token keyword = Advance();
                    return Finish(new NameExpression { Name = TextOf(keyword) }, start);
                }

                Error($"expected an expression, found {Tokens.NameOf(Kind)}");
                return Finish(new LiteralExpression { Literal = TokenKind.Null, Text = "null" }, start);
        }
    }

    private Expression ParseNew(int start)
    {
        Advance();

        // `new int[8]` puts a length where the type parser expects an empty bracket pair, so the
        // element type is read without its array suffix and the bracket handled here.
        TypeSyntax type = ParseTypeWithoutArraySuffix();

        if (At(TokenKind.LeftBracket) && Peek(1).Kind != TokenKind.RightBracket)
        {
            Advance();
            Expression length = ParseExpression();
            Expect(TokenKind.RightBracket, "']'");

            // `new int[5][]` makes five int ARRAYS. Only the first bracket pair carries a length —
            // a jagged array's rows are made one at a time, which is the whole difference between it
            // and a rectangular one — so every pair after it deepens the element type.
            while (At(TokenKind.LeftBracket) && Peek(1).Kind == TokenKind.RightBracket)
            {
                Advance();
                Advance();
                type = new ArrayTypeSyntax { Element = type, Rank = 1 };
            }

            return Finish(new ArrayCreationExpression { ElementType = type, Length = length }, start);
        }

        if (At(TokenKind.LeftBracket))
        {
            Advance();
            Expect(TokenKind.RightBracket, "']'");
            var listed = new ArrayCreationExpression { ElementType = type };

            if (Match(TokenKind.LeftBrace))
            {
                var elements = new List<Expression>();
                while (!At(TokenKind.RightBrace) && !AtEnd)
                {
                    elements.Add(ParseExpression());
                    if (!Match(TokenKind.Comma))
                    {
                        break;
                    }
                }

                Expect(TokenKind.RightBrace, "'}'");
                listed.Elements = elements;
                listed.HasElements = true;
            }

            return Finish(listed, start);
        }


        // `new int[8]` and `new int[] { … }` both parse the brackets as part of the type, so the
        // array case is recognised by what the type came back as rather than by lookahead.
        var creation = new ObjectCreationExpression
        {
            Type = type,
            Arguments = At(TokenKind.LeftParen) ? ParseArguments() : [],
        };

        if (At(TokenKind.LeftBrace))
        {
            creation.Initializers = ParseObjectInitializer();
        }

        return Finish(creation, start);
    }

    // `{ Name = "rex", [key] = value, 1, { "a", 2 } }`: each an assignment to the new object or an
    // `Add` on it
    private IReadOnlyList<Expression> ParseObjectInitializer()
    {
        Expect(TokenKind.LeftBrace, "'{'");
        var actions = new List<Expression>();
        while (!At(TokenKind.RightBrace) && !AtEnd)
        {
            int start = _index;
            Expression made = new ConditionalReceiverExpression { Span = Current.Span };
            if (At(TokenKind.Identifier) && Peek(1).Kind == TokenKind.Equal)
            {
                Token name = Advance();
                Advance();
                var target = new MemberAccessExpression { Target = made, Name = TextOf(name), NameSpan = name.Span, Span = name.Span };
                actions.Add(Finish(new AssignmentExpression { Operator = TokenKind.Equal, Target = target, Value = ParseExpression() }, start));
            }
            else if (At(TokenKind.LeftBracket))
            {
                Advance();
                var indices = new List<Expression> { ParseExpression() };
                while (Match(TokenKind.Comma))
                {
                    indices.Add(ParseExpression());
                }

                Expect(TokenKind.RightBracket, "']'");
                Expect(TokenKind.Equal, "'='");
                var target = new ElementAccessExpression { Target = made, Indices = indices, Span = From(start) };
                actions.Add(Finish(new AssignmentExpression { Operator = TokenKind.Equal, Target = target, Value = ParseExpression() }, start));
            }
            else
            {
                // `{ a, b }` is one Add with two arguments, as a map's entries are written
                var values = new List<ArgumentSyntax>();
                if (At(TokenKind.LeftBrace))
                {
                    Advance();
                    while (!At(TokenKind.RightBrace) && !AtEnd)
                    {
                        int at = _index;
                        values.Add(Finish(new ArgumentSyntax { Value = ParseExpression() }, at));
                        if (!Match(TokenKind.Comma) || Stuck(at))
                        {
                            break;
                        }
                    }

                    Expect(TokenKind.RightBrace, "'}'");
                }
                else
                {
                    values.Add(Finish(new ArgumentSyntax { Value = ParseExpression() }, start));
                }

                var add = new MemberAccessExpression { Target = made, Name = "add", NameSpan = From(start), Span = From(start) };
                actions.Add(Finish(new InvocationExpression { Target = add, Arguments = values }, start));
            }

            if (!Match(TokenKind.Comma) || Stuck(start))
            {
                break;
            }
        }

        Expect(TokenKind.RightBrace, "'}'");
        return actions;
    }

    // `value switch { pattern => result, ... }`. A pattern is a constant (`1`, `"a"`, `Color.Red`,
    // `null`), a comparison (`< 0`, `>= 10`), `_`, several joined with `or`, and an optional
    // `when condition`; each becomes a test on the value
    private Expression ParseSwitchExpression(Expression value, int start)
    {
        Advance();
        Expect(TokenKind.LeftBrace, "'{'");
        var arms = new List<SwitchArm>();
        while (!At(TokenKind.RightBrace) && !AtEnd)
        {
            int armStart = _index;
            Expression? condition = ParsePattern();
            if (At(TokenKind.Identifier) && TextOf(Current) == "when")
            {
                Advance();

                // `_ when boss => "boss"`: the guard is a value, and `boss => ...` after it the arm's arrow, not a function
                bool arrowsBefore = _noArrows;
                _noArrows = true;
                Expression guard = ParseCoalesce();
                _noArrows = arrowsBefore;
                condition = condition is null ? guard
                    : new BinaryExpression { Operator = TokenKind.AmpersandAmpersand, Left = condition, Right = guard, Span = From(armStart) };
            }

            Expect(TokenKind.EqualGreater, "'=>'");
            Expression result = ParseExpression();
            arms.Add(Finish(new SwitchArm { Condition = condition, Result = result }, armStart));
            if (!Match(TokenKind.Comma) || Stuck(armStart))
            {
                break;
            }
        }

        Expect(TokenKind.RightBrace, "'}'");
        return Finish(new SwitchExpression { Value = value, Arms = arms }, start);
    }

    // A pattern as a test on the matched value, null for one that matches anything (`_`): patterns joined by `or`, those
    // by `and` (`> 90 and < 100`), each maybe `not` (`not null`)
    private Expression? ParsePattern()
    {
        int start = _index;
        Expression? either = ParsePatternBoth();
        while (At(TokenKind.Identifier) && TextOf(Current) == "or")
        {
            Advance();
            Expression? other = ParsePatternBoth();
            either = either is null || other is null ? null
                : new BinaryExpression { Operator = TokenKind.PipePipe, Left = either, Right = other, Span = From(start) };
        }

        return either;
    }

    private Expression? ParsePatternBoth()
    {
        int start = _index;
        Expression? both = ParsePatternTest();
        while (At(TokenKind.Identifier) && TextOf(Current) == "and")
        {
            Advance();
            Expression? other = ParsePatternTest();
            both = both is null ? other : other is null ? both
                : new BinaryExpression { Operator = TokenKind.AmpersandAmpersand, Left = both, Right = other, Span = From(start) };
        }

        return both;
    }

    // One pattern as a test on the matched value; null for `_`
    private Expression? ParsePatternTest()
    {
        int start = _index;
        if (At(TokenKind.Identifier) && TextOf(Current) == "_")
        {
            Advance();
            return null;
        }

        // `not pattern`: the value is not that (`not null`, `not string`); `not _` matches nothing
        if (At(TokenKind.Identifier) && TextOf(Current) == "not" && Peek(1).Kind is not (TokenKind.EqualGreater or TokenKind.Colon))
        {
            Advance();
            Expression inner = ParsePatternTest() ?? new LiteralExpression { Literal = TokenKind.True, Text = "true", Span = From(start) };
            return Finish(new UnaryExpression { Operator = TokenKind.Bang, Operand = inner }, start);
        }

        // A built-in type alone (`int =>`, `string or double =>`): the value tested as one
        if (IsPredefinedType(Kind) && (Peek(1).Kind is TokenKind.EqualGreater or TokenKind.Colon or TokenKind.RightParen
            || Peek(1).Kind == TokenKind.Identifier && TextOf(Peek(1)) is "when" or "or" or "and"))
        {
            TypeSyntax alone = ParseType();
            return Finish(new TypeTestExpression { Operand = new ConditionalReceiverExpression { Span = From(start) }, Type = alone }, start);
        }

        // A type and a name (`int n => ...`, `Dog d when d.big => ...`): the value tested as that type, named as one
        if ((IsPredefinedType(Kind) || At(TokenKind.Identifier)) && TypePatternAhead())
        {
            TypeSyntax type = ParseType();
            Token name = Advance();
            return Finish(new TypeTestExpression
            {
                Operand = new ConditionalReceiverExpression { Span = From(start) },
                Type = type,
                Designation = TextOf(name),
                DesignationSpan = name.Span,
            }, start);
        }

        TokenKind op = TokenKind.EqualEqual;
        if (At(TokenKind.Less) || At(TokenKind.LessEqual) || At(TokenKind.Greater) || At(TokenKind.GreaterEqual))
        {
            op = Advance().Kind;
        }
        else if (At(TokenKind.Bang) && Peek(1).Kind == TokenKind.Equal)
        {
            Advance();
            Advance();
            op = TokenKind.BangEqual;
        }

        bool arrows = _noArrows;
        _noArrows = true;
        Expression constant = ParseShift();
        _noArrows = arrows;
        return Finish(new BinaryExpression
        {
            Operator = op,
            Left = new ConditionalReceiverExpression { Span = From(start) },
            Right = constant,
        }, start);
    }

    // A type then a name then what follows an arm's pattern (`=>`, `when`, `or`): `string s =>`, not a constant
    private bool TypePatternAhead()
    {
        int mark = _index;
        int errorsBefore = _diagnostics.Count;
        bool typePattern = false;
        if (StartsType())
        {
            ParseType();
            typePattern = At(TokenKind.Identifier) && TextOf(Current) is not ("when" or "or" or "and")
                && (Peek(1).Kind is TokenKind.EqualGreater or TokenKind.Colon
                    || Peek(1).Kind == TokenKind.Identifier && TextOf(Peek(1)) is "when" or "or" or "and");
        }

        _index = mark;
        _diagnostics.TruncateTo(errorsBefore);
        return typePattern;
    }

    // A member's name after a dot: any word, a keyword too
    private Token MemberName() => Tokens.IsKeyword(Kind) ? Advance() : Expect(TokenKind.Identifier, "a member name");

    private Expression ParseObjectLiteral(int start)
    {
        Advance();
        var members = new List<ObjectMemberSyntax>();

        while (!At(TokenKind.RightBrace) && !AtEnd)
        {
            int memberStart = _index;

            // `...other`: its fields spread in
            if (At(TokenKind.Ellipsis))
            {
                Token dots = Advance();
                members.Add(Finish(new ObjectMemberSyntax { Spread = true, KeySpan = dots.Span, Value = ParseExpression() }, memberStart));
                if (!Match(TokenKind.Comma))
                {
                    break;
                }

                continue;
            }

            // `[key]: value`: a key worked out when it runs
            if (At(TokenKind.LeftBracket))
            {
                Token open = Advance();
                Expression computed = ParseExpression();
                Expect(TokenKind.RightBracket, "']'");
                Expect(TokenKind.Colon, "':'");
                members.Add(Finish(new ObjectMemberSyntax { ComputedKey = computed, KeySpan = open.Span, Value = ParseExpression() }, memberStart));
                if (!Match(TokenKind.Comma))
                {
                    break;
                }

                continue;
            }

            // `async load() { ... }`
            bool isAsync = At(TokenKind.Async) && Peek(2).Kind == TokenKind.LeftParen && Match(TokenKind.Async);
            Token key = Advance();

            var member = new ObjectMemberSyntax
            {
                Key = key.Kind == TokenKind.StringLiteral ? Unquote(TextOf(key)) : TextOf(key),
                KeySpan = key.Span,
            };

            // `{ greet(name: string): string { ... } }`: a method, a function held by its key
            if (At(TokenKind.LeftParen))
            {
                IReadOnlyList<ParameterSyntax> parameters = ParseFunctionParameters();
                TypeSyntax? returns = Match(TokenKind.Colon) ? ParseType() : null;
                BlockStatement body = ParseBlock();
                member.Value = Finish(new AnonymousMethodExpression { Parameters = parameters, Body = body, IsAsync = isAsync, ReturnType = returns }, memberStart);
            }
            // `{ title, price }`: a name for itself, as `{ title: title, price: price }`
            else if (key.Kind == TokenKind.Identifier && (At(TokenKind.Comma) || At(TokenKind.RightBrace)))
            {
                member.Value = Finish(new NameExpression { Name = member.Key }, memberStart);
            }
            else
            {
                Expect(TokenKind.Colon, "':'");
                member.Value = ParseExpression();
            }

            members.Add(Finish(member, memberStart));

            if (!Match(TokenKind.Comma))
            {
                break;
            }
        }

        Expect(TokenKind.RightBrace, "'}'");
        return Finish(new ObjectLiteralExpression { Members = members }, start);
    }

    private Expression ParseArrayLiteral(int start)
    {
        Advance();
        var elements = new List<Expression>();
        var spreads = new List<bool>();

        while (!At(TokenKind.RightBracket) && !AtEnd)
        {
            spreads.Add(Match(TokenKind.Ellipsis));
            elements.Add(ParseExpression());

            if (!Match(TokenKind.Comma))
            {
                break;
            }
        }

        Expect(TokenKind.RightBracket, "']'");
        return Finish(new ArrayLiteralExpression { Elements = elements, Spreads = spreads.Contains(true) ? spreads : [] }, start);
    }

    /// <summary><c>$"hp {hp} of {max}"</c>: the pieces joined, as <c>"hp " + hp + " of " + max</c> would
    /// be, each hole an expression of its own.</summary>
    private Expression ParseInterpolated(int start)
    {
        Token token = Advance();
        string text = _file.Text;
        int end = token.Span.End - 1;
        Expression? joined = null;
        var piece = new System.Text.StringBuilder();
        bool verbatim = text[token.Span.Start] == '@' || text[token.Span.Start + 1] == '@';
        int at = token.Span.Start + (verbatim ? 3 : 2);

        void Join(Expression part)
        {
            joined = joined is null ? part : new BinaryExpression { Operator = TokenKind.Plus, Left = joined, Right = part, Span = token.Span };
        }

        void Flush(bool always)
        {
            if (piece.Length > 0 || always)
            {
                Join(new LiteralExpression { Literal = TokenKind.StringLiteral, Text = "\"" + piece + "\"", Span = token.Span });
                piece.Clear();
            }
        }

        while (at < end)
        {
            char c = text[at];
            if (verbatim && c is '\\' or '"' or '\n' or '\r')
            {
                // `$@"..."`'s text as written: each piece is a plain literal, so what it holds is escaped for one
                piece.Append(c switch { '\\' => "\\\\", '"' => "\\\"", '\n' => "\\n", _ => "\\r" });
                at += c == '"' ? 2 : 1;
                continue;
            }

            if (c == '\\' && at + 1 < end)
            {
                piece.Append(c).Append(text[at + 1]);
                at += 2;
                continue;
            }

            if ((c == '{' || c == '}') && at + 1 < end && text[at + 1] == c)
            {
                piece.Append(c);
                at += 2;
                continue;
            }

            if (c != '{')
            {
                piece.Append(c);
                at++;
                continue;
            }

            // The hole: from after its '{' to its matching '}'. The text before it goes first, and
            // the very first piece is always text, so `+` joins text rather than adding numbers.
            Flush(joined is null);
            int holeStart = at + 1;
            int holeEnd = HoleEnd(text, holeStart, end);

            // `{value,width:format}`: both after the expression, outside its brackets
            int valueEnd = HoleSplit(text, holeStart, holeEnd);
            string? width = null;
            string? format = null;
            if (valueEnd < holeEnd)
            {
                int colon = text[valueEnd] == ':' ? valueEnd : text.IndexOf(':', valueEnd, holeEnd - valueEnd);
                if (text[valueEnd] == ',')
                {
                    width = text[(valueEnd + 1)..(colon < 0 ? holeEnd : colon)].Trim();
                }

                if (colon >= 0)
                {
                    format = text[(colon + 1)..holeEnd];
                }
            }

            List<Token> tokens = new Lexer(_file, _diagnostics, holeStart, valueEnd).Tokenize();
            var parser = new Parser(_file, tokens, _diagnostics);
            if (parser.AtEnd)
            {
                _diagnostics.Error(DiagId.UnexpectedToken, new Span(at, holeEnd + 1), "an empty '{}' in an interpolated string", _file);
            }
            else
            {
                Expression hole = parser.ParseExpression();
                if (!parser.AtEnd)
                {
                    parser.Error($"expected '}}' to close the hole, found {Tokens.NameOf(parser.Kind)}");
                }

                Join(Shaped(hole, width, format, new Span(holeStart, holeEnd)));
            }

            at = holeEnd + 1;
        }

        Flush(joined is null);
        return Finish(new ParenthesizedExpression { Inner = joined!, Span = token.Span }, start);
    }

    // A hole's value, given its width and format: `System.Format.Of(value, "0.00")`, then
    // `System.Format.Aligned(text, 8)`
    private Expression Shaped(Expression value, string? width, string? format, Span span)
    {
        Expression Format(string member, Expression first, Expression second) => new InvocationExpression
        {
            Target = new MemberAccessExpression
            {
                Target = new MemberAccessExpression { Target = new NameExpression { Name = "System", Span = span }, Name = "Format", NameSpan = span, Span = span },
                Name = member,
                NameSpan = span,
                Span = span,
            },
            Arguments = [new ArgumentSyntax { Value = first, Span = span }, new ArgumentSyntax { Value = second, Span = span }],
            Span = span,
        };

        Expression shaped = new ParenthesizedExpression { Inner = value, Span = value.Span };
        if (format is not null)
        {
            string quoted = "\"" + format.Replace("\\", "\\\\", StringComparison.Ordinal).Replace("\"", "\\\"", StringComparison.Ordinal) + "\"";
            shaped = Format("of", shaped, new LiteralExpression { Literal = TokenKind.StringLiteral, Text = quoted, Span = span });
        }

        if (width is not null)
        {
            bool negative = width.StartsWith('-');
            string digits = negative ? width[1..].Trim() : width;
            if (digits.Length == 0 || !digits.All(char.IsAsciiDigit))
            {
                _diagnostics.Error(DiagId.UnexpectedToken, span, $"a hole's width is a whole number, not '{width}'", _file);
                return shaped;
            }

            Expression amount = new LiteralExpression { Literal = TokenKind.IntLiteral, Text = digits, Span = span };
            if (negative)
            {
                amount = new UnaryExpression { Operator = TokenKind.Minus, Operand = amount, Span = span };
            }

            Expression text = format is null
                ? new BinaryExpression { Operator = TokenKind.Plus, Left = new LiteralExpression { Literal = TokenKind.StringLiteral, Text = "\"\"", Span = span }, Right = shaped, Span = span }
                : shaped;
            shaped = Format("aligned", text, amount);
        }

        return shaped;
    }

    // Where a hole's value ends: at its first ',' or ':' outside brackets and strings, else at its end
    private static int HoleSplit(string text, int at, int end)
    {
        int depth = 0;
        while (at < end)
        {
            char c = text[at];
            if (c is '"' or '\'')
            {
                at++;
                while (at < end && text[at] != c)
                {
                    at += text[at] == '\\' ? 2 : 1;
                }

                at++;
                continue;
            }

            if (c is '(' or '[' or '{')
            {
                depth++;
            }
            else if (c is ')' or ']' or '}')
            {
                depth = System.Math.Max(0, depth - 1);
            }
            else if (depth == 0 && (c == ',' || (c == ':' && (at + 1 >= end || text[at + 1] != ':'))))
            {
                return at;
            }

            at++;
        }

        return end;
    }

    // Where a hole that starts here ends: its matching '}', past strings inside it
    private static int HoleEnd(string text, int at, int end)
    {
        int depth = 1;
        while (at < end)
        {
            char c = text[at];
            if (c is '"' or '\'')
            {
                at++;
                while (at < end && text[at] != c)
                {
                    at += text[at] == '\\' ? 2 : 1;
                }

                at++;
                continue;
            }

            if (c == '{')
            {
                depth++;
            }
            else if (c == '}' && --depth == 0)
            {
                return at;
            }

            at++;
        }

        return end;
    }

    private static string Unquote(string text)
        => text.StartsWith('@') ? Semantics.Literals.Text(text) : text.Length >= 2 ? text[1..^1] : text;
}
