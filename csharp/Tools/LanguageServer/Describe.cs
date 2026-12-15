using System.Text;
using ASL;
using ASL.Semantics;
using ASL.Syntax;
using AslSymbolKind = ASL.Semantics.SymbolKind;

namespace ASL.LanguageServer;

/// <summary>Symbols as ASL writes them (for hover, completion and the outline), with the comment above them.</summary>
internal static class Describe
{
    /// <summary>The declaration as ASL writes it: <c>function List.add(item: T): void</c>, <c>const count: int</c>.</summary>
    public static string Signature(Symbol symbol) => symbol switch
    {
        LocalSymbol local => $"{(local.IsConst ? "const" : "let")} {local.Name}: {local.Type}",
        ParameterSymbol parameter => "(parameter) " + Parameter(parameter),
        FieldSymbol field => $"{Modifiers(field)}{(field.IsConstant ? "const " : string.Empty)}{Owner(field)}{field.Name}: {field.Type}",
        MethodSymbol { Kind: AslSymbolKind.Constructor } constructor => $"new {constructor.Container?.Name}({Parameters(constructor)})",
        MethodSymbol method => $"{Modifiers(method)}function {Owner(method)}{method.Name}{TypeParameters(method.TypeParameters)}({Parameters(method)}): {method.ReturnType}",
        TypeSymbol type => Type(type),
        ModuleSymbol module => "module " + module.Name,
        EnumMemberSymbol member => $"{member.Container?.Name}.{member.Name} = {member.Value}",
        TypeParameterSymbol parameter => "(type parameter) " + parameter.Name,
        _ => symbol.Name,
    };

    /// <summary>A parameter as written: <c>...rest: int[]</c>, <c>count = 1</c>.</summary>
    public static string Parameter(ParameterSymbol parameter)
        => $"{(parameter.IsVarargs ? "..." : string.Empty)}{parameter.Name}{(parameter.DefaultValue != null ? "?" : string.Empty)}: {parameter.Type}";

    /// <summary>The short form the outline shows beside a name: its type, or its parameters and result.</summary>
    public static string Detail(Symbol symbol) => symbol switch
    {
        FieldSymbol field => field.Type.ToString(),
        MethodSymbol method => $"({Parameters(method)}): {method.ReturnType}",
        TypeSymbol type => type.AggregateKind.ToString().ToLowerInvariant(),
        _ => string.Empty,
    };

    /// <summary>The doc comment above a declaration (TSDoc's /** */, or `//` lines), read from its file as it is now.</summary>
    public static DocComment Doc(Symbol symbol, Func<string, string> textOf)
    {
        DocComment own = Above(symbol, textOf);
        if (!own.IsEmpty || symbol is not MethodSymbol method || method.Container is not TypeSymbol owner) return own;
        // An overload with none of its own: its group's (one doc above overloads written together)
        foreach (MethodSymbol sibling in owner.Members.OfType<MethodSymbol>())
        {
            if (sibling == method || sibling.Name != method.Name) continue;
            DocComment theirs = Above(sibling, textOf);
            if (!theirs.IsEmpty) return theirs;
        }
        return own;
    }

    /// <summary>The doc comment as Markdown, for hover.</summary>
    public static string Comment(Symbol symbol, Func<string, string> textOf)
    {
        // A parameter's text is its method's @param
        if (symbol is ParameterSymbol parameter && parameter.Container is MethodSymbol method)
            return Doc(method, textOf).Parameter(parameter.Name);
        return Doc(symbol, textOf).Markdown();
    }

    /// <summary>LSP's SymbolKind for the outline.</summary>
    public static int SymbolKind(Symbol symbol) => symbol switch
    {
        ModuleSymbol => 2,
        TypeSymbol { AggregateKind: AggregateKind.Interface } => 11,
        TypeSymbol { AggregateKind: AggregateKind.Enum } => 10,
        TypeSymbol { AggregateKind: AggregateKind.Struct } => 23,
        TypeSymbol => 5,
        MethodSymbol { Kind: AslSymbolKind.Constructor } => 9,
        MethodSymbol { Container: TypeSymbol owner } when Compilation.IsLooseHolder(owner) => 12,
        MethodSymbol => 6,
        FieldSymbol { IsConstant: true } => 14,
        FieldSymbol => 8,
        EnumMemberSymbol => 22,
        TypeParameterSymbol => 26,
        _ => 13,
    };

    /// <summary>LSP's CompletionItemKind.</summary>
    public static int CompletionKind(Symbol symbol) => symbol switch
    {
        ModuleSymbol => 9,
        TypeSymbol { AggregateKind: AggregateKind.Interface } => 8,
        TypeSymbol { AggregateKind: AggregateKind.Enum } => 13,
        TypeSymbol { AggregateKind: AggregateKind.Struct } => 22,
        // `type Item = { ... }` and function types: a type written by its shape, not a class
        TypeSymbol { AggregateKind: AggregateKind.Delegate } or TypeSymbol { IsShape: true } => 25,
        TypeSymbol => 7,
        MethodSymbol { Kind: AslSymbolKind.Constructor } => 4,
        MethodSymbol { IsPropertyGet: true } or MethodSymbol { IsPropertySet: true } => 10,
        MethodSymbol { Kind: AslSymbolKind.Operator or AslSymbolKind.Conversion } => 24,
        MethodSymbol { Container: TypeSymbol owner } when Compilation.IsLooseHolder(owner) => 3,
        MethodSymbol => 2,
        FieldSymbol { IsConstant: true } => 21,
        FieldSymbol => 5,
        EnumMemberSymbol => 20,
        TypeParameterSymbol => 25,
        _ => 6,
    };

    private static string Parameters(MethodSymbol method) => string.Join(", ", method.Parameters.Select(Parameter));

    private static string TypeParameters(IReadOnlyList<TypeParameterSymbol> parameters)
        => parameters.Count == 0 ? string.Empty : "<" + string.Join(", ", parameters.Select(p => p.Name)) + ">";

    private static string Type(TypeSymbol type)
    {
        var made = new StringBuilder();
        made.Append(Modifiers(type));
        made.Append(type.AggregateKind switch
        {
            AggregateKind.Struct => "struct ",
            AggregateKind.Interface => "interface ",
            AggregateKind.Enum => "enum ",
            AggregateKind.Delegate => "type ",
            _ => type.IsShape ? "type " : "class ",
        });
        made.Append(type.Name).Append(TypeParameters(type.TypeParameters));
        if (type.BaseType is { } baseType && baseType.ToString() != "any") made.Append(" extends ").Append(baseType);
        if (type.Interfaces.Count > 0) made.Append(" implements ").Append(string.Join(", ", type.Interfaces));
        return made.ToString();
    }

    // "List." for a member of a type (not of a module's own functions)
    private static string Owner(Symbol symbol)
        => symbol.Container is TypeSymbol owner && !Compilation.IsLooseHolder(owner) ? owner.Name + "." : string.Empty;

    private static string Modifiers(Symbol symbol)
    {
        var made = new StringBuilder();
        if ((symbol.Modifiers & Modifier.Static) != 0 && symbol.Container is TypeSymbol owner && !Compilation.IsLooseHolder(owner)) made.Append("static ");
        if ((symbol.Modifiers & Modifier.Async) != 0) made.Append("async ");
        return made.ToString();
    }

    private static DocComment Above(Symbol symbol, Func<string, string> textOf)
    {
        if (symbol.File is not { } file || symbol.Span.IsEmpty) return new DocComment();
        string text = textOf(file.Name);
        if (text.Length == 0) text = file.Text;
        return DocComment.Above(text, symbol.Span.Start);
    }
}
