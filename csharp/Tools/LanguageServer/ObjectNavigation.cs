using ASL;
using ASL.Semantics;
using ASL.Syntax;

namespace ASL.LanguageServer;

/// <summary>A property use and the specific key that supplied its value.</summary>
internal readonly record struct ObjectProperty(Span Use, SourceFile File, ObjectMemberSyntax Member)
{
    public Span Key
    {
        get
        {
            Span span = Member.KeySpan;
            // Quoted keys include their delimiters in the syntax tree.
            return span.Length > 1 && File.Text[span.Start] == '"' ? new Span(span.Start + 1, span.End - 1) : span;
        }
    }

    public string Preview()
    {
        // Keep hover small even for a container with many nested styles.
        const int limit = 320;
        ReadOnlySpan<char> source = File.TextOf(Member.Span);
        string preview = source.Length <= limit ? source.ToString() : source[..limit].ToString() + "…";
        if (!preview.Contains('\n')) return preview;
        int indent = File.PositionOf(Member.Span.Start).Column - 1;
        string[] lines = preview.Split('\n');
        for (int i = 1; i < lines.Length; i++)
        {
            int spaces = lines[i].Length - lines[i].TrimStart().Length;
            lines[i] = lines[i][Math.Min(spaces, indent)..].TrimEnd();
        }
        return string.Join("\n", lines);
    }
}

/// <summary>
/// Resolves keys through the receiver's declaration. StyleSheet.create returns its argument as
/// any, and two ordinary objects with identical fields can share one compiler-generated type.
/// Neither type alone identifies the file or the position of a key.
/// </summary>
internal sealed class ObjectNavigation
{
    private readonly Dictionary<(string Path, int Start), MemberAccessExpression> _accesses = [];
    private readonly Dictionary<(string Path, int Start), Expression> _initializers = [];
    private readonly Dictionary<(string Path, int Start), Symbol> _bindings = [];

    public void Add(SourceFile file, MemberAccessExpression access)
    {
        if (!access.NameSpan.IsEmpty) _accesses[(file.Name, access.NameSpan.Start)] = access;
    }

    public void Add(SourceFile file, Span name, Expression initializer)
        => _initializers[(file.Name, name.Start)] = initializer;

    public void Bind(IEnumerable<Reference> references)
    {
        foreach (Reference reference in references)
        {
            if (reference.IsDeclaration || reference.Symbol.Span.IsEmpty) continue;
            if (reference.Symbol is LocalSymbol or FieldSymbol or MethodSymbol { Name: "create" })
                _bindings.TryAdd((reference.Path, reference.Start), reference.Symbol);
        }
    }

    public ObjectProperty? At(SourceFile file, int start)
    {
        if (!_accesses.TryGetValue((file.Name, start), out var access)) return null;
        // An explicitly declared field already has its own type, docs and definition.
        if (_bindings.ContainsKey((file.Name, start))) return null;
        return Find(file, access, []);
    }

    public string? StyleSummary(Symbol symbol)
    {
        if (symbol is not (FieldSymbol or LocalSymbol) || symbol.File is not { } file
            || !_initializers.TryGetValue((file.Name, symbol.Span.Start), out var value)
            || value is not InvocationExpression call || Styles(file, call) is not ObjectLiteralExpression styles) return null;
        const int limit = 8;
        string names = string.Join(", ", styles.Members.Take(limit).Select(m => m.Spread ? "…" : m.Key));
        if (styles.Members.Count > limit) names += ", …";
        return $"StyleSheet.create({{ {names} }})";
    }

    private ObjectProperty? Find(SourceFile file, MemberAccessExpression access, HashSet<Expression> seen)
    {
        if (ObjectOf(file, access.Target, seen) is not { } receiver) return null;
        // Later properties win. A computed key or spread can override an earlier property.
        for (int i = receiver.Literal.Members.Count - 1; i >= 0; i--)
        {
            ObjectMemberSyntax member = receiver.Literal.Members[i];
            if (member.Spread || member.ComputedKey != null) return null;
            if (member.Key == access.Name) return new ObjectProperty(access.NameSpan, receiver.File, member);
        }
        return null;
    }

    private (SourceFile File, ObjectLiteralExpression Literal)? ObjectOf(SourceFile file, Expression? expression, HashSet<Expression> seen)
    {
        if (expression == null || !seen.Add(expression)) return null;
        switch (expression)
        {
            case ObjectLiteralExpression literal:
                return (file, literal);
            case ParenthesizedExpression group:
                return ObjectOf(file, group.Inner, seen);
            case InvocationExpression call:
                return ObjectOf(file, Styles(file, call), seen);
            case NameExpression or MemberAccessExpression:
                int start = expression is MemberAccessExpression member ? member.NameSpan.Start : expression.Span.Start;
                if (_bindings.TryGetValue((file.Name, start), out Symbol? symbol))
                {
                    if (symbol.File is not { } source || symbol is LocalSymbol { WriteCount: > 0 }) return null;
                    return ObjectOf(source, _initializers.GetValueOrDefault((source.Name, symbol.Span.Start)), seen);
                }
                if (expression is MemberAccessExpression access && Find(file, access, seen) is { } key)
                    return ObjectOf(key.File, key.Member.Value, seen);
                break;
        }
        return null;
    }

    private Expression? Styles(SourceFile file, InvocationExpression call)
        => call is { Target: MemberAccessExpression { Name: "create" } method, Arguments: [var argument] }
            && _bindings.GetValueOrDefault((file.Name, method.NameSpan.Start))?.QualifiedName == "React.StyleSheet.create"
                ? argument.Value : null;
}
