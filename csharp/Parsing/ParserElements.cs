#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;

namespace ASL.Parsing;

using ASL.Lexing;
using ASL.Syntax;

/// <summary>Element expressions.</summary>
/// <remarks>
/// <para>
/// <c>&lt;View width={200}&gt;hello {name}&lt;/View&gt;</c> becomes a call: the element's name is
/// what is invoked, its attributes are arguments marked as attributes, and its children are one more
/// named argument holding an array of them. Nothing downstream needs a concept of an element — the
/// binder resolves a call, the generator emits a call.
/// </para>
/// <para>
/// The lexer has already decided where the prose is, so this only has to assemble what it produced.
/// That division is the reason the two can disagree about nothing: there is only one place that
/// knows an element is being read.
/// </para>
/// </remarks>
public sealed partial class Parser
{
    private Expression ParseElement()
    {
        int start = _index;
        Expect(TokenKind.Less, "'<'");

        // `<>…</>` is a fragment: several children with no element around them, for a function that
        // must return one value and has more than one thing to say.
        bool fragment = At(TokenKind.Greater);
        Span nameSpan = Current.Span;
        string name = fragment ? string.Empty : ParseElementName();
        if (!fragment)
        {
            nameSpan = new Span(nameSpan.Start, _tokens[_index - 1].Span.End - nameSpan.Start);
        }

        var arguments = new List<ArgumentSyntax>();
        while (!At(TokenKind.Greater) && !At(TokenKind.Slash) && !AtEnd)
        {
            int attributeStart = _index;

            // `{...rest}`: every field of a value given as a prop, in its place among the attributes (a later one wins)
            if (At(TokenKind.LeftBrace) && Peek(1).Kind == TokenKind.Ellipsis)
            {
                Advance();
                Token dots = Advance();
                var spread = new ArgumentSyntax { Placement = ArgumentPlacement.Attribute, IsSpread = true, NameSpan = dots.Span, Value = ParseExpression() };
                Expect(TokenKind.RightBrace, "'}'");
                arguments.Add(Finish(spread, attributeStart));
                continue;
            }

            Token attributeName = ExpectAttributeName();

            if (Stuck(attributeStart))
            {
                break;
            }

            // `border.width={2}` names a member of a labelled group. The group is the part before
            // the dot, which is what lets two groups both have a `width` and stay unambiguous.
            string label = string.Empty;
            if (Match(TokenKind.Dot))
            {
                label = TextOf(attributeName);
                attributeName = ExpectAttributeName();
            }

            var argument = new ArgumentSyntax
            {
                // An attribute, labelled or not. The label narrows which group it means; saying
                // "group" here would fix it to the FIRST one, so `border.width` and `shadow.width`
                // would both land there and read as one name given twice.
                Placement = ArgumentPlacement.Attribute,
                Name = TextOf(attributeName),
                Label = label,
                NameSpan = attributeName.Span,
            };

            if (Match(TokenKind.Equal))
            {
                if (Match(TokenKind.LeftBrace))
                {
                    argument.Value = ParseExpression();
                    Expect(TokenKind.RightBrace, "'}'");
                }
                else
                {
                    Token literal = Advance();
                    argument.Value = new LiteralExpression
                    {
                        Literal = literal.Kind,
                        Text = TextOf(literal),
                        Span = literal.Span,
                    };
                }
            }
            else
            {
                // A bare attribute is true, so `<input disabled>` says what it looks like it says.
                argument.Value = new LiteralExpression
                {
                    Literal = TokenKind.True,
                    Text = "true",
                    Span = attributeName.Span,
                };
            }

            arguments.Add(Finish(argument, attributeStart));
        }

        if (Match(TokenKind.Slash))
        {
            Expect(TokenKind.Greater, "'>'");
            return Finish(MakeElement(name, nameSpan, arguments), start);
        }

        Expect(TokenKind.Greater, "'>'");

        var children = new List<Expression>();

        while (!AtEnd)
        {
            if (At(TokenKind.Less) && Peek(1).Kind == TokenKind.Slash)
            {
                break;
            }

            if (At(TokenKind.TagText))
            {
                Token text = Advance();
                string content = Prose(TextOf(text));

                // Prose that was only spacing carries nothing; keeping it would put a stray text node
                // between every pair of nested elements.
                if (content.Length == 0)
                {
                    continue;
                }

                children.Add(new LiteralExpression
                {
                    Literal = TokenKind.TagText,
                    Text = content,
                    Span = text.Span,
                });
                continue;
            }

            if (Match(TokenKind.LeftBrace))
            {
                // `{/* … */}` holds only a comment, which the lexer has already dropped. An empty
                // embed contributes no child rather than being an error, because it is how a comment
                // is written between an element's children at all.
                if (Match(TokenKind.RightBrace))
                {
                    continue;
                }

                Expression embedded = ParseExpression();
                Expect(TokenKind.RightBrace, "'}'");
                children.Add(embedded);
                continue;
            }

            if (At(TokenKind.Less))
            {
                children.Add(ParseElement());
                continue;
            }

            Error($"expected element content, found {Tokens.NameOf(Kind)}");
            Advance();
        }

        Expect(TokenKind.Less, "'<'");
        Expect(TokenKind.Slash, "'/'");

        if (!At(TokenKind.Greater))
        {
            ParseElementName();
        }

        Token end = Expect(TokenKind.Greater, "'>'");

        // The children become one more named argument, so a widget declares them like any other
        // parameter — and a widget that takes none simply has nowhere to put them, which is a
        // diagnostic rather than a silently dropped subtree.
        if (children.Count > 0)
        {
            arguments.Add(new ArgumentSyntax
            {
                Placement = ArgumentPlacement.Attribute,
                Name = "children",
                Value = new ArrayLiteralExpression
                {
                    Elements = children,

                    // An embedded expression may itself be a list of elements, and it spreads into
                    // this one rather than nesting — which is what makes `{rows}` beside a literal
                    // child mean what it looks like.
                    SplicesArrays = true,
                    Span = new Span(nameSpan.Start, end.Span.End - nameSpan.Start),
                },
            });
        }

        return Finish(MakeElement(name, nameSpan, arguments), start);
    }

    /// <summary>Reads an element's name, which may be dotted.</summary>
    private string ParseElementName()
    {
        var parts = new List<string> { TextOf(Expect(TokenKind.Identifier, "an element name")) };
        while (Match(TokenKind.Dot))
        {
            parts.Add(TextOf(Expect(TokenKind.Identifier, "an element name")));
        }

        return string.Join('.', parts);
    }


    /// <summary>
    /// The name of an attribute, which may be a word the language has taken for itself.
    /// </summary>
    /// <returns>The token holding it.</returns>
    /// <remarks>
    /// <c>class</c> and <c>for</c> are keywords and they are also the two attributes everybody
    /// writing markup reaches for first. There is no ambiguity where they appear — an attribute name
    /// sits between a tag name and either <c>=</c> or the next attribute, and no statement can start
    /// there — so the word is read as a name and the language keeps it everywhere else, and nobody has to
    /// learn another spelling for <c>class</c>.
    /// </remarks>
    private Token ExpectAttributeName()
    {
        Token name = Tokens.IsKeyword(Current.Kind) ? Advance() : Expect(TokenKind.Identifier, "an attribute name");

        // `aria-label`, `data-id`: words joined by dashes with nothing between them are one name, as in markup
        while (At(TokenKind.Minus) && Current.Span.Start == name.Span.End
               && (Peek(1).Kind == TokenKind.Identifier || Tokens.IsKeyword(Peek(1).Kind)) && Peek(1).Span.Start == Current.Span.End)
        {
            Advance();
            Token part = Advance();
            name = new Token(TokenKind.Identifier, name.Span.To(part.Span), name.StartsLine);
        }

        return name;
    }

    /// <summary>What a run of text between tags actually says, with its layout taken back out.</summary>
    /// <param name="raw">The text exactly as it was written.</param>
    /// <returns>The text without the indentation that only put it on its own line.</returns>
    /// <remarks>
    /// An element is indented because that is how nested markup is read, not because the author wanted
    /// those spaces in the output — so spacing that crosses a line break is layout: it vanishes where
    /// it meets either end of the run and collapses to one space anywhere between. Spacing that stayed
    /// on one line was typed on purpose and is kept exactly, which is what leaves the space in
    /// <c>Hello {name}</c>.
    /// </remarks>
    private static string Prose(string raw)
    {
        var text = new System.Text.StringBuilder(raw.Length);

        // A run of spacing is held rather than written, because whether it survives depends on what
        // comes after it — and at the end of the text, nothing does.
        int held = -1;
        bool broke = false;

        for (int at = 0; at <= raw.Length; at++)
        {
            if (at < raw.Length && raw[at] is ' ' or '\t' or '\r' or '\n')
            {
                if (held < 0)
                {
                    held = at;
                    broke = false;
                }

                broke |= raw[at] == '\n';
                continue;
            }

            if (held >= 0)
            {
                if (!broke)
                {
                    text.Append(raw, held, at - held);
                }
                else if (text.Length > 0 && at < raw.Length)
                {
                    text.Append(' ');
                }

                held = -1;
            }

            if (at < raw.Length)
            {
                text.Append(raw[at]);
            }
        }

        return text.ToString();
    }

    // What a tag names: `<Slot/>` the name, `<Editor.Panel/>` a member access, resolved the same way
    // `Editor.Panel(…)` would be
    private static Expression ElementTarget(string name, Span nameSpan)
    {
        Expression target = new NameExpression
        {
            Name = name.Length == 0 ? "Fragment" : name,
            Span = nameSpan,
        };

        if (name.Contains('.', StringComparison.Ordinal))
        {
            string[] parts = name.Split('.');
            target = new NameExpression { Name = parts[0], Span = nameSpan };
            for (int i = 1; i < parts.Length; i++)
            {
                target = new MemberAccessExpression
                {
                    Target = target,
                    Name = parts[i],
                    NameSpan = nameSpan,
                    Span = nameSpan,
                };
            }
        }

        return target;
    }

    private static Expression MakeElement(string name, Span nameSpan, List<ArgumentSyntax> arguments)
    {
        Expression target = ElementTarget(name, nameSpan);
        string last = name.Substring(name.LastIndexOf('.') + 1);
        if (last.Length == 0 || !char.IsUpper(last[0]) || last == "Fragment")
        {
            return new InvocationExpression { Target = target, Arguments = arguments };
        }

        // A capitalized tag is a component: `<Slot item={x} key="s1" />` is
        // `Components.Use("Slot", "s1", () { return Slot(item: x); })`, the call kept for the reconciler
        // to make as the component's own instance, with hooks of its own. `key` is the reconciler's.
        // The same tag as a plain call, for when the name is one of the host's own components
        var native = new InvocationExpression { Target = ElementTarget(name, nameSpan), Arguments = [.. arguments], Span = nameSpan };

        Expression key = new LiteralExpression { Literal = TokenKind.StringLiteral, Text = "\"\"", Span = nameSpan };
        ArgumentSyntax? keyed = arguments.FirstOrDefault(a => a.Name == "key" && a.Label.Length == 0);
        if (keyed is not null)
        {
            arguments.Remove(keyed);
            key = new BinaryExpression
            {
                Operator = TokenKind.Plus,
                Left = new LiteralExpression { Literal = TokenKind.StringLiteral, Text = "\"\"", Span = nameSpan },
                Right = new ParenthesizedExpression { Inner = keyed.Value!, Span = keyed.Span },
                Span = keyed.Span,
            };
        }

        var call = new InvocationExpression { Target = target, Arguments = arguments, Span = nameSpan };
        var make = new AnonymousMethodExpression
        {
            Parameters = [],
            Body = new BlockStatement { Statements = [new ReturnStatement { Value = call, Span = nameSpan }], Span = nameSpan },
            Span = nameSpan,
        };
        Expression use = new NameExpression { Name = "React", Span = nameSpan };
        foreach (string part in new[] { "Components", "use" })
        {
            use = new MemberAccessExpression { Target = use, Name = part, NameSpan = nameSpan, Span = nameSpan };
        }

        return new InvocationExpression
        {
            Native = native,
            Target = use,
            Arguments =
            [
                new ArgumentSyntax { Value = new LiteralExpression { Literal = TokenKind.StringLiteral, Text = "\"" + name + "\"", Span = nameSpan }, Span = nameSpan },
                new ArgumentSyntax { Value = key, Span = nameSpan },
                new ArgumentSyntax { Value = make, Span = nameSpan },
            ],
            Span = nameSpan,
        };
    }

}
