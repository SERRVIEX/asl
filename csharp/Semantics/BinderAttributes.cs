#nullable enable
using System.Collections.Generic;
using System.Linq;

namespace ASL.Semantics;

using ASL.Lexing;
using ASL.Syntax;

/// <summary>
/// Attributes: <c>@Tag("hp", weight: 2)</c> is the <c>new Tag("hp") { weight = 2 }</c> it makes, checked as that is
/// (its type, a constructor taking its arguments, the fields it names), with constants only for arguments. What one
/// declaration's attributes make is the body of its <c>$attributes</c> function, which reflection calls.
/// </summary>
public sealed partial class Binder
{
    /// <summary>Checks the attributes written on one declaration and binds what makes them.</summary>
    /// <param name="attributes">The attributes, as written.</param>
    /// <returns><c>return [new Tag("hp"), ...];</c> (an <c>Attribute[]</c>) with every valid one; null when there is none.</returns>
    public BoundBlock? BindAttributes(IReadOnlyList<AttributeSyntax> attributes)
    {
        var made = new List<Expression>();
        foreach (AttributeSyntax attribute in attributes)
        {
            if (AttributeCreation(attribute) is { } creation)
            {
                made.Add(creation);
            }
        }

        if (made.Count == 0)
        {
            return null;
        }

        Span span = attributes[0].Span;
        var list = new ArrayLiteralExpression { Elements = made, Span = span };
        return BindBody(new BlockStatement { Statements = [new ReturnStatement { Value = list, Span = span }], Span = span });
    }

    // `@Tag("hp", weight: 2)` as `new Tag("hp") { weight = 2 }`; null, reported, when it names no type or its arguments
    // are not what the type takes
    private ObjectCreationExpression? AttributeCreation(AttributeSyntax attribute)
    {
        if (attribute.Type is not { } typeSyntax)
        {
            return null;
        }

        int reported = _compilation.Diagnostics.Count;
        ASLType type = ResolveTypeSyntax(typeSyntax);
        if (type is not AggregateType { Definition: { AggregateKind: AggregateKind.Class } definition })
        {
            _compilation.Diagnostics.TruncateTo(reported);
            Report(DiagId.UnknownAttribute, typeSyntax.Span, $"'{NameOf(typeSyntax)}' is no attribute: no class of that name is in scope");
            return null;
        }

        if (!IsAttribute(definition))
        {
            Report(DiagId.UnknownAttribute, typeSyntax.Span, $"'{NameOf(typeSyntax)}' is no attribute: an attribute is a class that extends Attribute");
            return null;
        }

        var creation = new ObjectCreationExpression
        {
            Type = typeSyntax,
            Arguments = [.. attribute.Arguments.Where(a => a.Name.Length == 0)
                .Select(a => new ArgumentSyntax { Value = a.Value, Span = a.Span })],
            Initializers = [.. attribute.Arguments.Where(a => a.Name.Length > 0)
                .Select(a => (Expression)new AssignmentExpression
                {
                    Target = new MemberAccessExpression
                    {
                        Target = new ConditionalReceiverExpression { Span = a.NameSpan },
                        Name = a.Name,
                        NameSpan = a.NameSpan,
                        Span = a.NameSpan,
                    },
                    Value = a.Value,
                    Span = a.Span,
                })],
            Span = attribute.Span,
        };

        BoundExpression bound = BindExpression(creation);
        if (bound.IsError)
        {
            return null;
        }

        bool constant = true;
        foreach (BoundExpression value in AttributeArguments(bound))
        {
            if (!IsConstant(value))
            {
                Report(DiagId.BadAttributeArgument, value.Span, "an attribute's argument is a constant: a literal, a const or an enum member");
                constant = false;
            }
        }

        return constant ? creation : null;
    }

    // A use of what is marked `@Obsolete` (or of a member of a type that is), warned where it is written with what to use
    // instead; not inside what is obsolete itself, which may still use its own kind
    private BoundExpression WarnObsolete(BoundExpression bound)
    {
        Symbol? used = bound switch
        {
            BoundCall call => call.Method,
            BoundObjectCreation creation => (Symbol?)creation.Constructor ?? (creation.Type as AggregateType)?.Definition,
            BoundFieldAccess access => access.Field,
            BoundPropertyAccess access => access.Getter ?? access.Setter,
            _ => null,
        };

        if (used is null || ObsoleteOf(_method) is not null || ObsoleteOf(_type) is not null)
        {
            return bound;
        }

        if (ObsoleteOf(used) is { } obsolete)
        {
            string instead = obsolete.Arguments.FirstOrDefault()?.Value is LiteralExpression { Literal: TokenKind.StringLiteral } text
                ? ": " + Literals.Text(text.Text)
                : "";
            string name = used is MethodSymbol { Kind: SymbolKind.Constructor } ? used.Container?.Name ?? used.Name : used.Name;
            Report(DiagId.ObsoleteUse, bound.Span, $"'{name}' is obsolete{instead}");
        }

        return bound;
    }

    // The `@Obsolete` on a symbol or on the type holding it
    private static AttributeSyntax? ObsoleteOf(Symbol? symbol)
    {
        for (Symbol? at = symbol; at is not null and not ModuleSymbol; at = at.Container)
        {
            if (at.Attributes.FirstOrDefault(IsObsolete) is { } found)
            {
                return found;
            }
        }

        return null;
    }

    private static bool IsObsolete(AttributeSyntax attribute)
        => attribute.Type is NamedTypeSyntax { Segments.Count: > 0 } named && named.Segments[^1].Name == "Obsolete";

    // What an attribute was given: its constructor's arguments and the values of the fields it named
    private static IEnumerable<BoundExpression> AttributeArguments(BoundExpression bound) => bound switch
    {
        BoundInitializedCreation initialized => AttributeArguments(initialized.Creation)
            .Concat(initialized.Actions.OfType<BoundAssignment>().Select(assignment => assignment.Value)),
        BoundObjectCreation creation => creation.Arguments.Select(argument => argument.Value),
        _ => [],
    };

    // A value known before the program runs
    private static bool IsConstant(BoundExpression value) => value switch
    {
        BoundLiteral or BoundEnumMemberAccess or BoundTypeof => true,
        BoundFieldAccess { Field.IsConstant: true } => true,
        BoundConversion conversion => IsConstant(conversion.Operand),
        BoundUnary { IsPrefix: true } unary => IsConstant(unary.Operand),
        _ => false,
    };

    // Whether a class extends System.Attribute
    private bool IsAttribute(TypeSymbol type)
    {
        TypeSymbol? attribute = _compilation.AttributeType;
        for (TypeSymbol? at = type; at is not null; at = at.BaseSymbol)
        {
            if (ReferenceEquals(at, attribute))
            {
                return true;
            }
        }

        return false;
    }

    // A type's name as written (`Tag`, `System.Obsolete`)
    private static string NameOf(TypeSyntax type)
        => type is NamedTypeSyntax named ? string.Join(".", named.Segments.Select(s => s.Name)) : "?";
}
