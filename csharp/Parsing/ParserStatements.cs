#nullable enable
using System.Collections.Generic;
using System.Linq;

namespace ASL.Parsing;

using ASL.Lexing;
using ASL.Syntax;

/// <summary>Statements.</summary>
public sealed partial class Parser
{
    // The statement that goes right after the one just parsed, in the same block
    private Statement? _following;

    // The names a destructuring declaration has made for the values it holds, numbered through the file
    private int _destructured;

    private BlockStatement ParseBlock()
    {
        int start = _index;
        Expect(TokenKind.LeftBrace, "'{'");

        var statements = new List<Statement>();
        while (!At(TokenKind.RightBrace) && !AtEnd)
        {
            int before = _index;
            statements.Add(ParseStatement());

            // A statement that is two (a function that calls itself: its variable, then the function put in it)
            if (_following is { } following)
            {
                statements.Add(following);
                _following = null;
            }

            if (_index == before)
            {
                // Nothing consumed: skip the token so the block cannot loop on it forever. The
                // statement parser has already reported why.
                Advance();
            }
        }

        Expect(TokenKind.RightBrace, "'}'");
        return Finish(new BlockStatement { Statements = statements }, start);
    }

    private Statement ParseStatement() => Kind switch
    {
        TokenKind.LeftBrace => ParseBlock(),
        TokenKind.If => ParseIf(),
        TokenKind.While => ParseWhile(),
        TokenKind.Do => ParseDoWhile(),
        TokenKind.For => ParseFor(),
        TokenKind.Foreach => ParseForeach(),
        TokenKind.Switch => ParseSwitch(),
        TokenKind.Return => ParseReturn(),
        TokenKind.Yield => ParseYield(),
        TokenKind.Break => ParseSimple<BreakStatement>(),
        TokenKind.Continue => ParseSimple<ContinueStatement>(),
        TokenKind.Throw => ParseThrow(),
        TokenKind.Try => ParseTry(),
        TokenKind.Using => ParseUsingStatement(),
        TokenKind.Semicolon => ParseEmpty(),
        _ => ParseDeclarationOrExpression(),
    };

    private Statement ParseSimple<T>()
        where T : Statement, new()
    {
        int start = _index;
        Advance();
        Match(TokenKind.Semicolon);
        return Finish(new T(), start);
    }

    private Statement ParseEmpty()
    {
        int start = _index;
        Advance();
        return Finish(new EmptyStatement(), start);
    }

    private Statement ParseIf()
    {
        int start = _index;
        Advance();
        Expect(TokenKind.LeftParen, "'('");
        Expression condition = ParseExpression();
        Expect(TokenKind.RightParen, "')'");

        var statement = new IfStatement { Condition = condition, ThenBranch = ParseStatement() };
        if (Match(TokenKind.Else))
        {
            statement.ElseBranch = ParseStatement();
        }

        return Finish(statement, start);
    }

    private Statement ParseWhile()
    {
        int start = _index;
        Advance();
        Expect(TokenKind.LeftParen, "'('");
        Expression condition = ParseExpression();
        Expect(TokenKind.RightParen, "')'");
        return Finish(new WhileStatement { Condition = condition, Body = ParseStatement() }, start);
    }

    private Statement ParseDoWhile()
    {
        int start = _index;
        Advance();
        Statement body = ParseStatement();
        Expect(TokenKind.While, "'while'");
        Expect(TokenKind.LeftParen, "'('");
        Expression condition = ParseExpression();
        Expect(TokenKind.RightParen, "')'");
        Match(TokenKind.Semicolon);
        return Finish(new DoWhileStatement { Body = body, Condition = condition }, start);
    }

    private Statement ParseFor()
    {
        int start = _index;
        Advance();
        Expect(TokenKind.LeftParen, "'('");

        var statement = new ForStatement();
        if (!At(TokenKind.Semicolon))
        {
            statement.Initializer = ParseDeclarationOrExpression();
        }
        else
        {
            Advance();
        }

        if (!At(TokenKind.Semicolon))
        {
            statement.Condition = ParseExpression();
        }

        Expect(TokenKind.Semicolon, "';'");

        var increments = new List<Expression>();
        while (!At(TokenKind.RightParen) && !AtEnd)
        {
            increments.Add(ParseExpression());
            if (!Match(TokenKind.Comma))
            {
                break;
            }
        }

        Expect(TokenKind.RightParen, "')'");
        statement.Increments = increments;
        statement.Body = ParseStatement();
        return Finish(statement, start);
    }

    private Statement ParseForeach()
    {
        int start = _index;
        Advance();
        Expect(TokenKind.LeftParen, "'('");

        var statement = new ForeachStatement();
        var names = new List<VariableDeclarator>();

        // `foreach (const [key, value] in map)` unpacks each element; `let` and `const` infer its type
        if (!Match(TokenKind.Let)) Expect(TokenKind.Const, "'const' or 'let'");

        // `foreach (const [key, value] in map)` unpacks each element. Brackets rather than
        // parentheses, so the pattern cannot be mistaken for a parenthesised expression.
        if (Match(TokenKind.LeftBracket))
        {
            statement.IsDestructuring = true;
            while (!At(TokenKind.RightBracket) && !AtEnd)
            {
                Token name = Expect(TokenKind.Identifier, "a name");
                names.Add(new VariableDeclarator(TextOf(name), name.Span, null));
                if (!Match(TokenKind.Comma))
                {
                    break;
                }
            }

            Expect(TokenKind.RightBracket, "']'");
        }
        else
        {
            Token name = Expect(TokenKind.Identifier, "a name");
            names.Add(new VariableDeclarator(TextOf(name), name.Span, null));
        }

        Expect(TokenKind.In, "'in'");
        statement.Names = names;
        statement.Collection = ParseExpression();
        Expect(TokenKind.RightParen, "')'");
        statement.Body = ParseStatement();
        return Finish(statement, start);
    }

    // `case 3:`, `case "a":`, `case Mood.Calm:` stay constants (a jump table where they are numbers); anything else a
    // switch expression's arm takes is a pattern: `case int n when n < 0:`, `case > 10 and < 20:`, `case string:`
    private Expression ParseCaseLabel()
    {
        int start = _index;
        Expression? condition = ParsePattern();
        if (At(TokenKind.Identifier) && TextOf(Current) == "when")
        {
            Advance();
            Expression guard = ParseExpression();
            condition = condition is null ? guard
                : new BinaryExpression { Operator = TokenKind.AmpersandAmpersand, Left = condition, Right = guard, Span = From(start) };
        }
        else if (condition is BinaryExpression { Operator: TokenKind.EqualEqual, Left: ConditionalReceiverExpression, Right: { } constant })
        {
            return constant;
        }

        return Finish(new PatternLabelExpression { Condition = condition }, start);
    }

    private Statement ParseSwitch()
    {
        int start = _index;
        Advance();
        Expect(TokenKind.LeftParen, "'('");
        Expression value = ParseExpression();
        Expect(TokenKind.RightParen, "')'");
        Expect(TokenKind.LeftBrace, "'{'");

        var sections = new List<SwitchSection>();
        while (!At(TokenKind.RightBrace) && !AtEnd)
        {
            int sectionStart = _index;
            var section = new SwitchSection();
            var labels = new List<Expression>();

            // Labels stack up until a statement appears, so several cases can share one body without
            // a rule about falling through.
            while (At(TokenKind.Case) || At(TokenKind.Default))
            {
                if (Match(TokenKind.Default))
                {
                    section.HasDefault = true;
                }
                else
                {
                    Advance();
                    labels.Add(ParseCaseLabel());
                }

                Expect(TokenKind.Colon, "':'");
            }

            var statements = new List<Statement>();
            while (!At(TokenKind.Case) && !At(TokenKind.Default) && !At(TokenKind.RightBrace) && !AtEnd)
            {
                int before = _index;
                statements.Add(ParseStatement());
                if (_index == before)
                {
                    Advance();
                }
            }

            section.Labels = labels;
            section.Statements = statements;
            sections.Add(Finish(section, sectionStart));
        }

        Expect(TokenKind.RightBrace, "'}'");
        return Finish(new SwitchStatement { Value = value, Sections = sections }, start);
    }

    private Statement ParseReturn()
    {
        int start = _index;
        Advance();
        Expression? value = At(TokenKind.Semicolon) ? null : ParseExpression();
        Match(TokenKind.Semicolon);
        return Finish(new ReturnStatement { Value = value }, start);
    }

    private Statement ParseYield()
    {
        int start = _index;
        Advance();

        if (Match(TokenKind.Break))
        {
            Match(TokenKind.Semicolon);
            return Finish(new YieldBreakStatement(), start);
        }

        Match(TokenKind.Return);
        Expression value = ParseExpression();
        Match(TokenKind.Semicolon);
        return Finish(new YieldReturnStatement { Value = value }, start);
    }

    private Statement ParseThrow()
    {
        int start = _index;
        Advance();
        Expression? value = At(TokenKind.Semicolon) ? null : ParseExpression();
        Match(TokenKind.Semicolon);
        return Finish(new ThrowStatement { Value = value }, start);
    }

    private Statement ParseTry()
    {
        int start = _index;
        Advance();

        var statement = new TryStatement { Body = ParseBlock() };
        var catches = new List<CatchClause>();

        while (At(TokenKind.Catch))
        {
            int catchStart = _index;
            Advance();
            var clause = new CatchClause();

            if (Match(TokenKind.LeftParen))
            {
                clause.ExceptionType = ParseType();
                if (At(TokenKind.Identifier))
                {
                    Token name = Advance();
                    clause.Name = TextOf(name);
                    clause.NameSpan = name.Span;
                }

                Expect(TokenKind.RightParen, "')'");
            }

            clause.Body = ParseBlock();
            catches.Add(Finish(clause, catchStart));
        }

        if (Match(TokenKind.Finally))
        {
            statement.FinallyBlock = ParseBlock();
        }

        statement.Catches = catches;
        return Finish(statement, start);
    }

    private Statement ParseUsingStatement()
    {
        int start = _index;
        Advance();
        Expect(TokenKind.LeftParen, "'('");

        var statement = new UsingStatement();
        int mark = _index;

        // `using (Stream s = open())` declares; `using (existing)` does not. Telling them apart needs
        // only a look for a name followed by '=' after a type.
        if (Match(TokenKind.Let) || Match(TokenKind.Const))
        {
            statement.Declares = true;
        }
        else if (StartsType())
        {
            ParseType();
            if (At(TokenKind.Identifier) && Peek(1).Kind == TokenKind.Equal)
            {
                statement.Declares = true;
            }

            _index = mark;
            if (statement.Declares)
            {
                statement.Type = ParseType();
            }
        }

        if (statement.Declares)
        {
            Token name = Expect(TokenKind.Identifier, "a name");
            statement.Name = TextOf(name);
            statement.NameSpan = name.Span;
            Expect(TokenKind.Equal, "'='");
        }

        statement.Resource = ParseExpression();
        Expect(TokenKind.RightParen, "')'");
        statement.Body = ParseStatement();
        return Finish(statement, start);
    }

    /// <summary>
    /// Reads either a local declaration or an expression statement.
    /// </summary>
    /// <remarks>
    /// The two begin identically — <c>Foo bar</c> declares, <c>foo.bar</c> does not — so the
    /// declaration is attempted first and abandoned if what follows the type is not a name. The
    /// speculation is bounded to a type and one identifier, which is why it is affordable.
    /// </remarks>
    private Statement ParseDeclarationOrExpression()
    {
        int start = _index;

        // `function name(a: int): Type { ... }` inside a function: a function of its own, its locals in reach
        if (At(TokenKind.Identifier) && TextOf(Current) == "function" && Peek(1).Kind == TokenKind.Identifier
                && Peek(2).Kind is TokenKind.LeftParen or TokenKind.Less
            || At(TokenKind.Async) && Peek(1).Kind == TokenKind.Identifier && TextOf(Peek(1)) == "function" && Peek(2).Kind == TokenKind.Identifier)
        {
            return ParseLocalFunction(start);
        }

        if (At(TokenKind.Const) || At(TokenKind.Let))
        {
            return ParseLocalDeclaration(start);
        }

        if (At(TokenKind.Ref))
        {
            return ParseRefLocal(start);
        }

        Expression expression = ParseExpression();
        Match(TokenKind.Semicolon);
        return Finish(new ExpressionStatement { Expression = expression }, start);
    }

    /// <summary>
    /// A function declared inside another: <c>const name = (a: int): Type =&gt; { ... };</c>, its locals captured as an
    /// arrow's are. One that calls itself is a variable of its function type first, the arrow put in it after
    /// (<c>let name: (a: int) =&gt; Type; name = ...;</c>), so the arrow has the name to call.
    /// </summary>
    private Statement ParseLocalFunction(int start)
    {
        bool isAsync = Match(TokenKind.Async);
        Advance();
        Token name = Advance();
        string named = TextOf(name);
        if (At(TokenKind.Less))
        {
            Error(DiagId.UnexpectedToken, Current.Span, "a function declared inside another is not generic",
                "declare it in the module, beside the function it is in");
            ParseTypeParameters();
        }

        IReadOnlyList<ParameterSyntax> parameters = ParseFunctionParameters();
        TypeSyntax? returns = Match(TokenKind.Colon) ? ParseType() : null;
        int bodyStart = _index;
        BlockStatement body = ParseBlock();
        var arrow = Finish(new AnonymousMethodExpression { Parameters = parameters, Body = body, IsAsync = isAsync, ReturnType = returns }, start);

        bool callsItself = false;
        bool givesValue = false;
        for (int i = bodyStart; i < _index; i++)
        {
            if (_tokens[i].Kind == TokenKind.Identifier && TextOf(_tokens[i]) == named && _tokens[i - 1].Kind != TokenKind.Dot) callsItself = true;
            if (_tokens[i].Kind == TokenKind.Return && _tokens[i + 1].Kind != TokenKind.Semicolon) givesValue = true;
        }

        if (!callsItself)
        {
            return Finish(new LocalDeclarationStatement
            {
                IsConst = true,
                IsLetOrConst = true,
                IsAuto = true,
                Declarators = [new VariableDeclarator(named, name.Span, arrow)],
            }, start);
        }

        // Its type, for the variable it is put in: what it takes and what it gives
        if (returns is null && (givesValue || isAsync) || parameters.Any(p => p.IsVarargs || p.DefaultValue is not null))
        {
            Error(DiagId.UnexpectedToken, name.Span, $"'{named}' calls itself, so its type is written in full",
                parameters.Any(p => p.IsVarargs || p.DefaultValue is not null)
                    ? "a function declared inside another that calls itself takes no '...' and no defaults"
                    : $"write what it returns: 'function {named}(...): Type'");
        }

        var types = parameters.Select(p => p.Type ?? new PredefinedTypeSyntax { Keyword = TokenKind.Any, Span = p.Span }).ToList();
        bool none = returns is null or PredefinedTypeSyntax { Keyword: TokenKind.Void };
        if (!none) types.Add(returns!);
        var type = new NamedTypeSyntax { Segments = [new NameSegment(none ? "Action" : "Func", name.Span, types)], Span = name.Span };

        _following = Finish(new ExpressionStatement
        {
            Expression = Finish(new AssignmentExpression { Target = new NameExpression { Name = named, Span = name.Span }, Value = arrow }, start),
        }, start);
        return Finish(new LocalDeclarationStatement
        {
            IsLetOrConst = true,
            Type = type,
            Declarators = [new VariableDeclarator(named, name.Span, null)],
        }, start);
    }

    /// <summary>
    /// <c>ref p = ref items[i];</c>, <c>ref final p: Point = ref items[i];</c>: a ref local, C#'s <c>ref var</c>. One name,
    /// and what it names after <c>= ref</c>.
    /// </summary>
    private Statement ParseRefLocal(int start)
    {
        Advance();
        var statement = new LocalDeclarationStatement { IsRef = true, IsLetOrConst = true };
        if (Match(TokenKind.Final))
        {
            statement.IsRefFinal = true;
        }

        Token name = Expect(TokenKind.Identifier, "a variable name");
        if (Match(TokenKind.Colon))
        {
            statement.Type = ParseType();
        }

        Expect(TokenKind.Equal, "'= ref' and the variable it names");
        Expect(TokenKind.Ref, "'ref' and the variable it names");
        Expression value = ParseExpression();
        statement.IsAuto = statement.Type is null;
        statement.Declarators = [new VariableDeclarator(TextOf(name), name.Span, value)];
        Match(TokenKind.Semicolon);
        return Finish(statement, start);
    }

    private Statement ParseLocalDeclaration(int start)
    {
        bool readOnly = At(TokenKind.Const);
        Advance();
        return ParseLetOrConst(new LocalDeclarationStatement(), start, readOnly);
    }

    /// <summary>
    /// <c>let</c> / <c>const</c> declarators after the keyword: <c>name = value</c>, or <c>name: Type = value</c>, separated
    /// by commas. Inferred unless a type is written; the first written type is the declaration's.
    /// </summary>
    private Statement ParseLetOrConst(LocalDeclarationStatement statement, int start, bool readOnly)
    {
        statement.IsConst = readOnly;
        statement.IsLetOrConst = true;
        var declarators = new List<VariableDeclarator>();
        do
        {
            // `const { a, b } = o;`, `const [x, y] = xs;`: a name for the value, and one for each name the pattern takes
            if (At(TokenKind.LeftBrace) || At(TokenKind.LeftBracket))
            {
                int patternStart = _index;
                Pattern pattern = ParseDestructuring();
                if (Match(TokenKind.Colon))
                {
                    pattern.Type = ParseType();
                }

                Expect(TokenKind.Equal, "'=' and the value it takes apart");
                Expression value = ParseExpression();
                string held = $"$destructured{_destructured++}";
                Span where = From(patternStart);
                declarators.Add(new VariableDeclarator(held, where,
                    pattern.Type is null ? value : new DestructuredExpression { Source = value, WholeAs = pattern.Type, Span = where }));
                Lower(pattern, held, where, declarators);
                continue;
            }

            Token name = Expect(TokenKind.Identifier, "a variable name");
            if (Match(TokenKind.Colon))
            {
                TypeSyntax type = ParseType();
                statement.Type ??= type;
            }

            Expression? initializer = Match(TokenKind.Equal) ? ParseExpression() : null;
            // `let x;` says nothing of what x is: C#'s `var x;` is refused too (`let x: int;` is C#'s `int x;`)
            if (initializer is null && statement.Type is null && name.Kind == TokenKind.Identifier)
            {
                Error(DiagId.UnexpectedToken, name.Span, $"'{TextOf(name)}' has no type and no value",
                    $"write its type ('let {TextOf(name)}: int;') or give it a value");
            }

            declarators.Add(new VariableDeclarator(TextOf(name), name.Span, initializer));
        }
        while (Match(TokenKind.Comma));

        statement.IsAuto = statement.Type is null;
        Match(TokenKind.Semicolon);
        statement.Declarators = declarators;
        return Finish(statement, start);
    }

    private Pattern ParseDestructuring()
    {
        var pattern = new Pattern { IsArray = At(TokenKind.LeftBracket) };
        TokenKind close = pattern.IsArray ? TokenKind.RightBracket : TokenKind.RightBrace;
        Advance();
        int index = 0;
        while (!At(close) && !AtEnd)
        {
            // `[a, , b]`: an item left out
            if (pattern.IsArray && At(TokenKind.Comma))
            {
                Advance();
                index++;
                continue;
            }

            if (Match(TokenKind.Ellipsis))
            {
                Token rest = Expect(TokenKind.Identifier, "the name the rest is given");
                pattern.Entries.Add(new PatternEntry(null, index, TextOf(rest), rest.Span, null, null, true));
                break;
            }

            string? key = null;
            if (!pattern.IsArray)
            {
                Token written = At(TokenKind.StringLiteral) ? Advance() : MemberName();
                key = written.Kind == TokenKind.StringLiteral ? Unquote(TextOf(written)) : TextOf(written);
                // `{ title }` gives the field's name; `{ title: heading }` another; `{ "aria-label": label }` has to
                if (!Match(TokenKind.Colon))
                {
                    if (written.Kind == TokenKind.StringLiteral) Expect(TokenKind.Colon, "':' and the name it is given");
                    Expression? given = Match(TokenKind.Equal) ? ParseExpression() : null;
                    pattern.Entries.Add(new PatternEntry(key, index, key, written.Span, null, given, false));
                    if (!Match(TokenKind.Comma)) break;
                    continue;
                }
            }

            Pattern? nested = null;
            Token name = default;
            if (At(TokenKind.LeftBrace) || At(TokenKind.LeftBracket))
            {
                nested = ParseDestructuring();
            }
            else
            {
                name = Expect(TokenKind.Identifier, "a variable name");
            }

            Expression? fallback = Match(TokenKind.Equal) ? ParseExpression() : null;
            pattern.Entries.Add(new PatternEntry(key, index, nested is null ? TextOf(name) : "", name.Span, nested, fallback, false));
            index++;
            if (!Match(TokenKind.Comma)) break;
        }

        Expect(close, pattern.IsArray ? "']'" : "'}'");
        return pattern;
    }

    // A pattern as declarators: each name read from the value held by `source`, a nested pattern from a name of its own
    private void Lower(Pattern pattern, string source, Span where, List<VariableDeclarator> into)
    {
        List<string> taken = [.. pattern.Entries.Where(e => !e.IsRest && e.Key is not null).Select(e => e.Key!)];
        foreach (PatternEntry entry in pattern.Entries)
        {
            Span at = entry.Nested is null ? entry.NameSpan : where;
            var read = new DestructuredExpression
            {
                Source = new NameExpression { Name = source, Span = at },
                Key = entry.Key, Index = entry.Index, IsItem = pattern.IsArray, IsRest = entry.IsRest, Taken = entry.IsRest ? taken : [],
                Default = entry.Default, Span = at,
            };

            if (entry.Nested is null)
            {
                into.Add(new VariableDeclarator(entry.Name, entry.NameSpan, read));
                continue;
            }

            string held = $"$destructured{_destructured++}";
            into.Add(new VariableDeclarator(held, at, read));
            Lower(entry.Nested, held, at, into);
        }
    }

    /// <summary>A destructuring pattern: <c>{ a, b: c, d = 1, "aria-label": label, e: { f }, ...rest }</c> or
    /// <c>[x, , y = 2, [z], ...more]</c>.</summary>
    private sealed class Pattern
    {
        public bool IsArray;
        public List<PatternEntry> Entries = [];
        public TypeSyntax? Type;
    }

    // One entry: the field (or the item's index) it takes, the name it gives or the pattern it is taken apart by, its default
    private sealed record PatternEntry(string? Key, int Index, string Name, Span NameSpan, Pattern? Nested, Expression? Default, bool IsRest);
}
