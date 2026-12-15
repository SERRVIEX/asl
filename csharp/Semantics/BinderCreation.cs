#nullable enable
using System.Collections.Generic;
using System.Linq;

namespace ASL.Semantics;

using ASL.Lexing;
using ASL.Syntax;

/// <summary>
/// Classes made by reflection (C#'s <c>Activator.CreateInstance</c>): a class's <c>$create(arguments)</c> is
/// <c>if (arguments.length == 2) { return new Mob((string)arguments[0], (int)arguments[1]); } ... return null;</c>, one
/// branch for each public constructor (the first written of a count), so what reflection makes is made as
/// <c>new</c> makes it.
/// </summary>
public sealed partial class Binder
{
    /// <summary>The name of a class's function reflection makes its objects with.</summary>
    public const string CreateFunction = "$create";

    /// <summary>The parameter <see cref="CreateFunction"/> takes: the constructor's arguments.</summary>
    public const string CreateArguments = "arguments";

    /// <summary>Binds the body of a class's <see cref="CreateFunction"/>.</summary>
    /// <param name="type">The class.</param>
    /// <returns>The body; null when no public constructor can be called by reflection.</returns>
    public BoundBlock? BindCreation(TypeSymbol type)
    {
        Span span = type.Span;
        var statements = new List<Statement>();
        var counts = new HashSet<int>();
        foreach (IReadOnlyList<ParameterSyntax> parameters in Constructors(type))
        {
            if (!counts.Add(parameters.Count))
            {
                continue;
            }

            var creation = new ObjectCreationExpression
            {
                Type = new NamedTypeSyntax { Segments = [new NameSegment(type.Name, span, [])], Span = span },
                Arguments = [.. parameters.Select((parameter, i) => new ArgumentSyntax
                {
                    Value = new CastExpression { Type = parameter.Type, Operand = Argument(i, span), Span = span },
                    Span = span,
                })],
                Span = span,
            };

            statements.Add(new IfStatement
            {
                Condition = new BinaryExpression
                {
                    Operator = TokenKind.EqualEqual,
                    Left = new MemberAccessExpression { Target = Arguments(span), Name = "length", NameSpan = span, Span = span },
                    Right = new LiteralExpression { Literal = TokenKind.IntLiteral, Text = parameters.Count.ToString(), Span = span },
                    Span = span,
                },
                ThenBranch = new ReturnStatement { Value = creation, Span = span },
                Span = span,
            });
        }

        if (statements.Count == 0)
        {
            return null;
        }

        statements.Add(new ReturnStatement { Value = new LiteralExpression { Literal = TokenKind.Null, Text = "null", Span = span }, Span = span });
        return BindBody(new BlockStatement { Statements = statements, Span = span });
    }

    // The parameters of each public constructor reflection can call (none taking `ref`, `out`, the rest or names); one
    // with none when the class writes no constructor
    private static IEnumerable<IReadOnlyList<ParameterSyntax>> Constructors(TypeSymbol type)
    {
        var written = (type.Syntax as TypeDeclaration)?.Members.OfType<ConstructorDeclaration>()
            .Where(c => (c.Modifiers & Modifier.Static) == 0).ToList() ?? [];
        if (written.Count == 0)
        {
            yield return [];
            yield break;
        }

        foreach (ConstructorDeclaration constructor in written)
        {
            if ((constructor.Modifiers & Modifier.Public) != 0
                && constructor.Parameters.All(p => p.Type is not null && p.Mode == ParameterMode.Value && !p.IsVarargs && !p.IsNamed))
            {
                yield return constructor.Parameters;
            }
        }
    }

    private static NameExpression Arguments(Span span) => new() { Name = CreateArguments, Span = span };

    private static ElementAccessExpression Argument(int index, Span span) => new()
    {
        Target = Arguments(span),
        Indices = [new LiteralExpression { Literal = TokenKind.IntLiteral, Text = index.ToString(), Span = span }],
        Span = span,
    };
}
