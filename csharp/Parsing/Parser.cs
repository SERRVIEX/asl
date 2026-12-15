#nullable enable
using System.Collections.Generic;
using System.Linq;

namespace ASL.Parsing;

using ASL.Lexing;
using ASL.Syntax;

/// <summary>Turns tokens into a syntax tree.</summary>
/// <remarks>
/// <para>
/// Recursive descent, one method per level of the grammar. A table-driven parser is smaller and
/// produces diagnostics nobody can act on, because the state it fails in has no name a person would
/// recognise. Here a failure happens inside a method called <c>ParseForStatement</c>, and it can say
/// so.
/// </para>
/// <para>
/// Errors do not stop the parse. A construct that cannot be read is abandoned and the parser
/// resynchronises, so one missing brace reports one error rather than turning the rest of the file
/// into noise.
/// </para>
/// </remarks>
public sealed partial class Parser
{
    private readonly SourceFile _file;
    private readonly DiagnosticBag _diagnostics;
    private readonly List<Token> _tokens;
    private int _index;

    private Token Current => _tokens[_index];

    private TokenKind Kind => _tokens[_index].Kind;

    private bool AtEnd => Kind == TokenKind.EndOfFile;

    /// <summary>Creates a parser over an already-lexed file.</summary>
    /// <param name="file">The file.</param>
    /// <param name="tokens">Its tokens.</param>
    /// <param name="diagnostics">Where to report problems.</param>
    public Parser(SourceFile file, List<Token> tokens, DiagnosticBag diagnostics)
    {
        _file = file;
        _tokens = tokens;
        _diagnostics = diagnostics;
        Contextual(tokens);
    }

    /// <summary>Lexes and parses a file in one step.</summary>
    /// <param name="file">The file.</param>
    /// <param name="diagnostics">Where to report problems.</param>
    /// <returns>The parsed unit.</returns>
    public static CompilationUnitSyntax Parse(SourceFile file, DiagnosticBag diagnostics) => Parse(file, diagnostics, lint: false);

    /// <summary>Lexes and parses a file in one step, linting it or not.</summary>
    /// <param name="file">The file.</param>
    /// <param name="diagnostics">Where to report problems.</param>
    /// <param name="lint">Whether the language's lint judges it (not the standard library: it is what implements the hooks).</param>
    /// <returns>The parsed unit.</returns>
    public static CompilationUnitSyntax Parse(SourceFile file, DiagnosticBag diagnostics, bool lint)
    {
        List<Token> tokens = new Lexer(file, diagnostics).Tokenize();
        CompilationUnitSyntax unit = new Parser(file, tokens, diagnostics).ParseCompilationUnit();
        // The language's lint (bad code that runs): every file, as it is parsed
        if (lint) Semantics.Linter.Check(file, tokens, unit, diagnostics);
        return unit;
    }

    /// <summary>Reads a whole file.</summary>
    /// <returns>The compilation unit.</returns>
    public CompilationUnitSyntax ParseCompilationUnit()
    {
        int start = _index;
        var unit = new CompilationUnitSyntax();

        if (Match(TokenKind.Module))
        {
            (IReadOnlyList<string> parts, Span span) = ParseDottedName();
            unit.ModuleName = parts;
            unit.ModuleSpan = span;
            Match(TokenKind.Semicolon);
        }

        var imports = new List<ImportSyntax>();

        while (At(TokenKind.Import) || IsUsingAlias())
        {
            if (At(TokenKind.Import))
            {
                imports.Add(ParseImport());
            }
            else
            {
                RefuseUsingAlias();
            }
        }

        unit.Imports = imports;

        // A module's body may be braced or may simply run to the end of the file. Both spellings are
        // in the examples, and neither changes what the members mean.
        bool braced = Match(TokenKind.LeftBrace);

        var types = new List<MemberDeclaration>();
        var script = new List<Statement>();
        int scriptStart = _index;
        while (!AtEnd && !(braced && At(TokenKind.RightBrace)))
        {
            int before = _index;

            // Imports may also appear inside a braced module body, which is where most of the
            // examples put them.
            if (At(TokenKind.Import))
            {
                imports.Add(ParseImport());
                continue;
            }

            if (IsUsingAlias())
            {
                RefuseUsingAlias();
                continue;
            }

            // A statement straight in the file is the script itself: `const a = 2; return a * 3;`. In a
            // module, a variable is the module's own field instead (`const days = count(150);`),
            // set when the module loads, as one written with `public` or `private` is.
            if (StartsScriptStatement())
            {
                Statement statement = ParseStatement();
                // `let` and `const` with no type written: the field's type is its value's
                if (unit.ModuleName.Count > 0 && statement is LocalDeclarationStatement { IsRef: false } local
                    && (local is { IsAuto: false, Type: not null } || local.Declarators.All(d => d.Initializer is not null)))
                {
                    types.Add(new FieldDeclaration
                    {
                        Type = local.Type,
                        Inferred = local.Type is null,
                        Declarators = local.Declarators,
                        // A `const` is read once set (final), whatever its value
                        Modifiers = !local.IsConst ? Modifier.None : local.IsLetOrConst ? Modifier.Final : Modifier.Const,
                        ModuleName = unit.ModuleName,
                        Name = local.Declarators[0].Name,
                        NameSpan = local.Declarators[0].NameSpan,
                        Span = local.Span,
                    });
                    continue;
                }

                script.Add(statement);
                if (_index == before)
                {
                    Advance();
                }

                continue;
            }

            ParseMemberDeclaration(unit.ModuleName, types);

            if (_index == before)
            {
                // Nothing was consumed, so this token can start no declaration. Skipping it is what
                // stops the loop spinning on it and reporting the same thing forever.
                Error($"expected a declaration, found {Tokens.NameOf(Kind)}");
                Advance();
            }
        }

        if (braced)
        {
            Expect(TokenKind.RightBrace, "'}'");
        }

        if (script.Count > 0)
        {
            types.Add(ScriptBody(unit.ModuleName, script, scriptStart, types));
        }

        unit.Types = types;
        return Finish(unit, start);
    }

    /// <summary>The keywords that only start a declaration (<c>flags</c>, <c>module</c>,
    /// <c>implicit</c>, <c>explicit</c>), and the parameter modifiers <c>ref</c> and <c>out</c>, are names everywhere
    /// else: <c>const flags = new bool[2];</c>, <c>let out = "";</c>.</summary>
    /// <remarks>Each declares only when the token after it is what its declaration goes on with — a name (<c>operator</c> for a conversion) — which a name used as a value is never followed by.</remarks>
    private static void Contextual(List<Token> tokens)
    {
        for (int i = 0; i < tokens.Count; i++)
        {
            TokenKind next = i + 1 < tokens.Count ? tokens[i + 1].Kind : TokenKind.EndOfFile;
            bool declares = tokens[i].Kind switch
            {
                TokenKind.Flags or TokenKind.Module => next == TokenKind.Identifier,
                TokenKind.Implicit or TokenKind.Explicit => next == TokenKind.Operator,

                // `out a: int`, `ref total`, `ref final p`, `out const made` (and `ref 3`, to be told it is no variable): a modifier has
                // on its line what it modifies, where a name has an operator, punctuation or nothing
                TokenKind.Ref or TokenKind.Out => i + 1 < tokens.Count && !tokens[i + 1].StartsLine
                    && next is TokenKind.Identifier or TokenKind.Self or TokenKind.Super or TokenKind.Let or TokenKind.Const or TokenKind.Final
                        or TokenKind.IntLiteral or TokenKind.FloatLiteral or TokenKind.DoubleLiteral or TokenKind.StringLiteral
                        or TokenKind.CharLiteral or TokenKind.True or TokenKind.False or TokenKind.Null or TokenKind.LeftParen
                        or TokenKind.New,
                _ => true,
            };

            if (!declares)
            {
                tokens[i] = tokens[i] with { Kind = TokenKind.Identifier };
            }
        }
    }

    private Token Peek(int ahead) => _tokens[System.Math.Min(_index + ahead, _tokens.Count - 1)];

    private bool At(TokenKind kind) => Kind == kind;

    private Token Advance()
    {
        Token token = _tokens[_index];
        if (_index < _tokens.Count - 1)
        {
            _index++;
        }

        return token;
    }

    private bool Match(TokenKind kind)
    {
        if (!At(kind))
        {
            return false;
        }

        Advance();
        return true;
    }

    private string TextOf(Token token) => token.TextIn(_file).ToString();

    /// <summary>
    /// Consumes the expected token, or reports its absence without consuming anything.
    /// </summary>
    /// <remarks>
    /// Not consuming on failure is what makes recovery work. The token actually there is usually the
    /// start of the next construct, and eating it takes the parser further from where it can
    /// resynchronise rather than closer.
    /// </remarks>
    private Token Expect(TokenKind kind, string what)
    {
        if (At(kind))
        {
            return Advance();
        }

        Error($"expected {what}, found {Tokens.NameOf(Kind)}");
        return new Token(kind, Current.Span, false);
    }

    /// <summary>
    /// Reports that a loop consumed nothing, and consumes a token so it cannot spin.
    /// </summary>
    /// <remarks>
    /// <see cref="Expect"/> reports without consuming, which is what lets the next construct start
    /// at the token actually there. The cost is that every loop calling it must guarantee its own
    /// progress: a loop whose exit condition is a token it never reaches, calling something that
    /// never advances, is an infinite loop rather than a parse error. Routing that through one
    /// helper is what stops it being rediscovered once per loop.
    /// </remarks>
    /// <param name="before">The index the iteration started at.</param>
    /// <returns>True when the loop should stop.</returns>
    private bool Stuck(int before)
    {
        if (_index != before)
        {
            return false;
        }

        if (AtEnd)
        {
            return true;
        }

        Advance();
        return false;
    }

    /// <summary>Reports a named problem at a given place, with one line of advice.</summary>
    private void Error(DiagId id, Span span, string message, string advice)
        => _diagnostics.Error(id, span, message, _file).Add(new Note(default, advice));

    private void Error(string message)
        => _diagnostics.Error(DiagId.UnexpectedToken, Current.Span, message, _file);

    private Span From(int start)
        => new(_tokens[start].Span.Start, _tokens[System.Math.Max(_index - 1, start)].Span.End);

    private T Finish<T>(T node, int start)
        where T : Node
    {
        node.Span = From(start);
        return node;
    }

    /// <summary>Whether the file goes on with a statement rather than a declaration.</summary>
    /// <remarks>
    /// A declaration starts with an attribute, a modifier or a declaring keyword, or is a type and a
    /// name followed by <c>(</c>, <c>&lt;</c> or <c>{</c> (a function or a property). Everything else —
    /// <c>const a = 2;</c>, <c>add(2, 3);</c>, <c>if</c>, <c>return</c> — is a statement.
    /// </remarks>
    private bool StartsScriptStatement()
    {
        // A shape: `type Card = { ... };`
        if (StartsShape())
        {
            return false;
        }

        // `const name = value;` / `const name: Type = value;`
        if (At(TokenKind.Const) && Peek(1).Kind == TokenKind.Identifier && Peek(2).Kind is TokenKind.Equal or TokenKind.Colon)
        {
            return true;
        }

        // `const { a, b } = o;` / `const [x, y] = xs;`
        if (At(TokenKind.Const) && Peek(1).Kind is TokenKind.LeftBrace or TokenKind.LeftBracket)
        {
            return true;
        }

        switch (Kind)
        {
            case TokenKind.At or TokenKind.Class or TokenKind.Struct or TokenKind.Interface or TokenKind.Enum
                or TokenKind.Flags or TokenKind.Operator
                or TokenKind.Implicit or TokenKind.Explicit or TokenKind.Public or TokenKind.Private
                or TokenKind.Protected or TokenKind.Internal or TokenKind.Static or TokenKind.Abstract
                or TokenKind.Virtual or TokenKind.Override or TokenKind.Final or TokenKind.Const
                or TokenKind.Extern or TokenKind.Async or TokenKind.Import:
                return false;
        }

        return !(At(TokenKind.Identifier) && TextOf(Current) == "function");
    }

    /// <summary>The script's statements as its <c>Main</c>, which hands back what it returns.</summary>
    /// <remarks>
    /// <para>
    /// It returns <c>any</c>: a script says what it gives back with <c>return</c>, and one that runs off
    /// its end gives back nothing.
    /// </para>
    /// <para>
    /// A variable the script declares at its top is the FILE's, not the body's: <c>let count = 0;</c> is
    /// a variable every function in the file reads and writes, set to 0 where the line stands. So
    /// <c>function bump() { count = count + 1; }</c> changes the very <c>count</c> the script then prints —
    /// the closure a script's functions have over it. One declared inside a block, a loop or a function
    /// stays that block's own.
    /// </para>
    /// </remarks>
    private MethodDeclaration ScriptBody(
        IReadOnlyList<string> moduleName, List<Statement> statements, int start, List<MemberDeclaration> types)
    {
        for (int i = 0; i < statements.Count; i++)
        {
            // a `let` or a `const` is the file's own variable, set where its line stands as the script runs (its
            // value says its type); a `const` read-only after that
            // (a ref local stays the script's own: it names a variable, and is none a field could hold)
            if (statements[i] is LocalDeclarationStatement { IsLetOrConst: true, IsRef: false } declared)
            {
                bool constant = declared.IsConst;
                types.Add(new FieldDeclaration
                {
                    Type = declared.Type,
                    Inferred = declared.Type is null,
                    SetByScript = true,
                    Declarators = declared.Declarators,
                    Modifiers = constant ? Modifier.Final : Modifier.None,
                    ModuleName = moduleName,
                    Name = declared.Declarators[0].Name,
                    NameSpan = declared.Declarators[0].NameSpan,
                    Span = declared.Span,
                });

                var assigned = new List<Statement>();
                foreach (VariableDeclarator declarator in declared.Declarators)
                {
                    if (declarator.Initializer is { } value)
                    {
                        assigned.Add(new ExpressionStatement
                        {
                            Expression = new AssignmentExpression
                            {
                                Target = new NameExpression { Name = declarator.Name, Span = declarator.NameSpan },
                                Value = value,
                                Span = declared.Span,
                                Initializes = constant,
                            },
                            Span = declared.Span,
                        });
                    }
                }

                statements.RemoveAt(i);
                statements.InsertRange(i, assigned);
                i += assigned.Count - 1;
                continue;
            }

            if (statements[i] is not LocalDeclarationStatement { IsAuto: false, Type: { } type } local)
            {
                continue;
            }

            types.Add(new FieldDeclaration
            {
                Type = type,
                Declarators = local.IsConst
                    ? local.Declarators
                    : [.. local.Declarators.Select(d => d with { Initializer = null })],
                Modifiers = local.IsConst ? Modifier.Const : Modifier.None,
                ModuleName = moduleName,
                Name = local.Declarators[0].Name,
                NameSpan = local.Declarators[0].NameSpan,
                Span = local.Span,
            });

            // Set where the line stands, in the order the script runs
            var sets = new List<Statement>();
            foreach (VariableDeclarator declarator in local.Declarators)
            {
                if (!local.IsConst && declarator.Initializer is { } value)
                {
                    sets.Add(new ExpressionStatement
                    {
                        Expression = new AssignmentExpression
                        {
                            Target = new NameExpression { Name = declarator.Name, Span = declarator.NameSpan },
                            Value = value,
                            Span = local.Span,
                        },
                        Span = local.Span,
                    });
                }
            }

            statements.RemoveAt(i);
            statements.InsertRange(i, sets);
            i += sets.Count - 1;
        }

        if (statements.Count == 0 || statements[^1] is not ReturnStatement)
        {
            Span last = statements.Count > 0 ? statements[^1].Span : From(start);
            statements.Add(new ReturnStatement
            {
                Value = new LiteralExpression { Literal = TokenKind.Null, Text = "null", Span = last },
                Span = last,
            });
        }

        Span span = From(start);
        string name = "main";
        for (int suffix = 1; _tokens.Any(t => t.Kind == TokenKind.Identifier && TextOf(t) == name); suffix++)
        {
            name = "main" + suffix;
        }

        return new MethodDeclaration
        {
            Name = name,
            IsScriptBody = true,
            NameSpan = statements[0].Span,
            ReturnType = new PredefinedTypeSyntax { Keyword = TokenKind.Any, Span = statements[0].Span },
            Body = new BlockStatement { Statements = statements, Span = span },
            ModuleName = moduleName,
            Span = span,
        };
    }

    private ImportSyntax ParseImport()
    {
        int start = _index;
        Expect(TokenKind.Import, "'import'");

        var import = new ImportSyntax();
        var names = new List<string>();

        // Two spellings: `import M.N;` brings in a module, `import { A, B } from M.N;` brings in
        // names. The brace is what tells them apart, and it is the first token either way.
        if (At(TokenKind.LeftBrace))
        {
            int namesStart = _index;
            Advance();

            while (!At(TokenKind.RightBrace) && !AtEnd)
            {
                names.Add(TextOf(Expect(TokenKind.Identifier, "a name")));
                if (!Match(TokenKind.Comma))
                {
                    break;
                }
            }

            Expect(TokenKind.RightBrace, "'}'");
            import.NamesSpan = From(namesStart);
            Expect(TokenKind.Identifier, "'from'");
        }

        (IReadOnlyList<string> parts, _) = ParseDottedName();
        Match(TokenKind.Semicolon);
        import.Parts = parts;
        import.Names = names;
        return Finish(import, start);
    }

    // `using Name = Some.Type;`, and not the statement `using (resource) { }`
    private bool IsUsingAlias()
        => At(TokenKind.Using) && Peek(1).Kind == TokenKind.Identifier && Peek(2).Kind == TokenKind.Equal;

    // `using Clock = System.DateTime;` is C#'s; a type is named with `type`, which also reaches past the file
    private void RefuseUsingAlias()
    {
        Expect(TokenKind.Using, "'using'");
        Token name = Expect(TokenKind.Identifier, "an alias name");
        Error(DiagId.UnexpectedToken, name.Span, "a type is named with 'type'", $"write 'type {TextOf(name)} = ...;'");
        Expect(TokenKind.Equal, "'='");
        ParseType();
        Match(TokenKind.Semicolon);
    }

    private (IReadOnlyList<string> Parts, Span Span) ParseDottedName()
    {
        int start = _index;
        var parts = new List<string> { TextOf(Expect(TokenKind.Identifier, "a name")) };

        while (Match(TokenKind.Dot))
        {
            parts.Add(TextOf(Expect(TokenKind.Identifier, "a name")));
        }

        return (parts, From(start));
    }
}
