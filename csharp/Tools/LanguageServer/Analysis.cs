using System.Collections;
using System.Reflection;
using ASL;
using ASL.Semantics;
using ASL.Syntax;

namespace ASL.LanguageServer;

/// <summary>A name in a file that means a symbol: a use, or the declaration itself.</summary>
internal readonly record struct Reference(string Path, int Start, int End, Symbol Symbol, bool IsDeclaration);

/// <summary>An expression's span and type: what hover shows where no name is.</summary>
internal readonly record struct Typed(string Path, int Start, int End, ASLType Type);

/// <summary>
/// One project compiled: its diagnostics by file, and an index of what every name means (from the bound tree, which
/// knows the symbol each name settled on, and from the syntax for the names of types). Paths are the files' full paths.
/// </summary>
internal sealed class Analysis
{
    private static readonly Dictionary<Type, PropertyInfo[]> Properties = [];
    private Dictionary<string, ParsedFile[]>? _moduleFiles;

    public Compilation? Compilation { get; private set; }

    /// <summary>The project's own files, by path.</summary>
    public Dictionary<string, SourceFile> Files { get; } = new(StringComparer.Ordinal);

    public Dictionary<string, List<Diagnostic>> Diagnostics { get; } = new(StringComparer.Ordinal);

    public List<Reference> References { get; } = [];

    public List<Typed> Types { get; } = [];

    public ObjectNavigation Objects { get; } = new();

    /// <summary>The bodies' methods, with their spans: which method a position is in (for its locals).</summary>
    public List<(string Path, Span Span, MethodSymbol Method, List<LocalSymbol> Locals)> Methods { get; } = [];

    /// <summary>What went wrong in the compiler itself, if anything.</summary>
    public string? Failure { get; private set; }

    /// <summary>Compiles the files (path, text) over the library (null: they are the library).</summary>
    public static Analysis Run(IReadOnlyList<(string Path, string Text)> files, Compilation? library)
    {
        var analysis = new Analysis();
        try
        {
            var compilation = library == null ? new Compilation() : new Compilation(library);
            foreach ((string path, string text) in files)
            {
                var file = new SourceFile(path, text);
                analysis.Files[path] = file;
                analysis.Diagnostics[path] = [];
                compilation.AddSource(file);
            }
            compilation.Declare();
            compilation.BindBodies();
            analysis.Compilation = compilation;
            string first = files.Count > 0 ? files[0].Path : string.Empty;
            foreach (Diagnostic d in compilation.Diagnostics.Items)
            {
                string path = d.File?.Name ?? first;
                if (analysis.Diagnostics.TryGetValue(path, out List<Diagnostic>? list)) list.Add(d);
            }
            analysis.Index(compilation);
        }
        catch (Exception failed)
        {
            // A fault in the compiler: told, and the editor keeps what it had
            analysis.Failure = failed.ToString();
        }
        return analysis;
    }

    /// <summary>Where `name` stands as a whole word in [start, end), outside the covered spans; -1 when nowhere.</summary>
    public static int NameIn(string text, string name, int start, int end, List<Span> covered)
    {
        if (string.IsNullOrEmpty(name) || !char.IsLetter(name[0]) && name[0] != '_') return -1;
        end = Math.Min(end, text.Length);
        int at = start;
        while (at >= 0 && at < end)
        {
            at = text.IndexOf(name, at, end - at, StringComparison.Ordinal);
            if (at < 0) return -1;
            bool whole = (at == 0 || !IsWord(text[at - 1])) && (at + name.Length >= text.Length || !IsWord(text[at + name.Length]));
            bool inside = covered.Any(c => at >= c.Start && at < c.End);
            if (whole && !inside && !InComment(text, at)) return at;
            at += name.Length;
        }
        return -1;
    }

    public static bool IsWord(char c) => char.IsLetterOrDigit(c) || c == '_';

    /// <summary>All declarations of this exact module in the current program and its library.
    /// Use parsed files so empty modules and unsaved changes have the same status as other files.</summary>
    public IReadOnlyList<ParsedFile> ModuleFiles(string name)
    {
        if (Compilation is not { } compilation) return [];
        _moduleFiles ??= compilation.Files.Concat(compilation.Library?.Files ?? [])
            .Where(f => !f.Unit.ModuleSpan.IsEmpty)
            .DistinctBy(f => f.File.Name)
            .GroupBy(f => string.Join('.', f.Unit.ModuleName), StringComparer.Ordinal)
            .ToDictionary(g => g.Key, g => g.OrderBy(f => f.File.Name, StringComparer.Ordinal).ToArray(), StringComparer.Ordinal);
        return _moduleFiles.GetValueOrDefault(name) ?? [];
    }

    // ---- the index ----

    private void Index(Compilation compilation)
    {
        // Every symbol declared in the project's files: its name where it is declared
        foreach (ModuleSymbol module in compilation.Modules.Values)
        {
            foreach (TypeSymbol type in module.Types) Declared(type);
        }

        // Every body: the symbols its names settled on, and the expressions' types
        foreach ((MethodSymbol method, BoundBlock body) in compilation.Bodies)
        {
            if (method.File is not { } file || !Files.ContainsKey(file.Name)) continue;
            var locals = new List<LocalSymbol>();
            Methods.Add((file.Name, body.Span, method, locals));
            foreach (ParameterSymbol parameter in method.Parameters) Declaration(parameter);
            Walk(file, body, locals, []);
        }

        foreach (ModuleSymbol module in compilation.Modules.Values)
        {
            foreach (TypeSymbol type in module.Types)
            {
                foreach (Symbol member in type.Members)
                {
                    if (member is FieldSymbol { InferredInitializer: { } initializer } field && field.File is { } file && Files.ContainsKey(file.Name))
                        Walk(file, initializer, [], []);
                }
            }
        }

        // The syntax: type names, imports and module names, which the bound tree does not keep
        foreach (ParsedFile parsed in compilation.Files)
        {
            if (!Files.ContainsKey(parsed.File.Name)) continue;
            Syntax(compilation, parsed);
        }
        Objects.Bind(References);
    }

    private void Declared(TypeSymbol type)
    {
        Declaration(type);
        foreach (Symbol member in type.Members)
        {
            if (member is TypeSymbol nested) Declared(nested);
            else Declaration(member);
            if (member is MethodSymbol method) foreach (ParameterSymbol parameter in method.Parameters) Declaration(parameter);
        }
    }

    // A symbol's name where it is declared, when that is in the project
    private void Declaration(Symbol symbol)
    {
        if (symbol.File is not { } file || !Files.ContainsKey(file.Name) || symbol.Span.IsEmpty) return;
        int at = NameIn(file.Text, symbol.Name, symbol.Span.Start, symbol.Span.End, []);
        if (at >= 0) References.Add(new Reference(file.Name, at, at + symbol.Name.Length, symbol, true));
    }

    // The bound tree, by its nodes' properties: each node that holds a symbol is a use of it, its name found in the
    // node's span outside its children's (`a.health`: "health", not the "a" of its receiver)
    private void Walk(SourceFile file, object node, List<LocalSymbol> locals, HashSet<object> seen)
    {
        if (!seen.Add(node)) return;
        var children = new List<BoundNode>();
        var symbols = new List<Symbol>();
        foreach (PropertyInfo property in PropertiesOf(node.GetType()))
        {
            object? value;
            try
            {
                value = property.GetValue(node);
            }
            catch (TargetInvocationException)
            {
                continue;
            }
            switch (value)
            {
                case BoundNode child:
                    children.Add(child);
                    break;
                case Symbol symbol when property.Name != "Container":
                    symbols.Add(symbol);
                    break;
                // Markup attributes and children are call arguments. The binder wraps these
                // and local initializers in records, so a walk of BoundNodes alone skips them.
                case IEnumerable<BoundArgument> arguments:
                    foreach (BoundArgument argument in arguments) children.Add(argument.Value);
                    break;
                case IEnumerable<BoundDeclarator> declarations:
                    foreach (BoundDeclarator declaration in declarations)
                    {
                        symbols.Add(declaration.Local);
                        if (declaration.Initializer != null) children.Add(declaration.Initializer);
                    }
                    break;
                case IEnumerable<(string Key, BoundExpression Value)> members:
                    foreach (var member in members) children.Add(member.Value);
                    break;
                case string:
                    break;
                case IEnumerable many:
                    foreach (object? each in many)
                    {
                        if (each is BoundNode child) children.Add(child);
                    }
                    break;
            }
        }

        if (node is BoundNode bound && !bound.Span.IsEmpty && bound.Span.End <= file.Text.Length)
        {
            if (node is BoundExpression { Type: { } type } && !type.IsError) Types.Add(new Typed(file.Name, bound.Span.Start, bound.Span.End, type));
            var covered = children.Where(c => !c.Span.IsEmpty).Select(c => c.Span).ToList();
            foreach (Symbol symbol in symbols)
            {
                if (symbol is LocalSymbol local && node is BoundLocalDeclaration)
                {
                    if (!locals.Contains(local)) locals.Add(local);
                    Declaration(local);
                    continue;
                }
                if (symbol is LocalSymbol own && !locals.Contains(own)) locals.Add(own);
                int at = NameIn(file.Text, symbol.Name, bound.Span.Start, bound.Span.End, covered);
                if (at < 0) continue;
                References.Add(new Reference(file.Name, at, at + symbol.Name.Length, Original(symbol), false));
                // A static member reached through its type (`Game.load()`, `Mood.Calm`): the type's name before the dot,
                // which the tree keeps no node for, is a use of the type
                if (symbol.Container is TypeSymbol owner && !Compilation.IsLooseHolder(owner) && at > 1 && file.Text[at - 1] == '.')
                {
                    int start = at - 1;
                    while (start > 0 && IsWord(file.Text[start - 1])) start--;
                    if (file.Text.AsSpan(start, at - 1 - start).SequenceEqual(owner.Name) && !covered.Any(c => start >= c.Start && start < c.End))
                        References.Add(new Reference(file.Name, start, at - 1, Original(owner), false));
                }
            }
        }

        foreach (BoundNode child in children) Walk(file, child, locals, seen);
    }

    // A generic's instantiation stands for what it was made from
    private static Symbol Original(Symbol symbol) => symbol switch
    {
        MethodSymbol { InstantiatedFrom: { } from } => Original(from),
        TypeSymbol { InstantiatedFrom: { } from } => Original(from),
        _ => symbol,
    };

    private static PropertyInfo[] PropertiesOf(Type type)
    {
        if (!Properties.TryGetValue(type, out PropertyInfo[]? found))
        {
            found = type.GetProperties(BindingFlags.Public | BindingFlags.Instance)
                .Where(p => p.GetIndexParameters().Length == 0 && p.Name is not "Span" and not "Type")
                .ToArray();
            Properties[type] = found;
        }
        return found;
    }

    // ---- syntax ----

    private void Syntax(Compilation compilation, ParsedFile parsed)
    {
        SourceFile file = parsed.File;
        CompilationUnitSyntax unit = parsed.Unit;

        if (!unit.ModuleSpan.IsEmpty && compilation.Modules.TryGetValue(string.Join('.', unit.ModuleName), out ModuleSymbol? declared))
            References.Add(new Reference(file.Name, unit.ModuleSpan.Start, unit.ModuleSpan.End, declared, true));

        foreach (ImportSyntax import in unit.Imports)
        {
            // The module after "from"
            string module = string.Join(".", import.Parts);
            if (compilation.Modules.TryGetValue(module, out ModuleSymbol? symbol) || (compilation.Library?.Modules.TryGetValue(module, out symbol) ?? false))
            {
                // In `import { Menu } from Menu` the first Menu names a symbol, the second its module.
                int start = Math.Max(import.Span.Start, import.NamesSpan.End);
                int from = file.Text.IndexOf(module, start, Math.Max(0, Math.Min(file.Text.Length, import.Span.End) - start), StringComparison.Ordinal);
                if (from >= 0) References.Add(new Reference(file.Name, from, from + module.Length, symbol!, false));
            }
            // Each name imported
            foreach (string name in import.Names)
            {
                int at = NameIn(file.Text, name, import.NamesSpan.Start, Math.Min(file.Text.Length, import.NamesSpan.End), []);
                if (at < 0) continue;
                IReadOnlyList<Symbol> found = compilation.ImportedMembers(parsed, name);
                Symbol? target = found.Count > 0 ? found[0] : compilation.FindType(name);
                if (target != null) References.Add(new Reference(file.Name, at, at + name.Length, Original(target), false));
            }
        }

        WalkSyntax(compilation, file, unit, []);
    }

    // Keep the original key and value spans. The bound tree may have already converted an
    // object literal into a sequence of field assignments on a shared anonymous type.
    private void WalkSyntax(Compilation compilation, SourceFile file, object node, HashSet<object> seen)
    {
        if (!seen.Add(node)) return;
        if (node is MemberAccessExpression access) Objects.Add(file, access);
        if (node is NamedTypeSyntax named)
        {
            NameSegment last = named.Segments[^1];
            TypeSymbol? type = compilation.FindType(string.Join(".", named.Segments.Select(s => s.Name)), last.TypeArguments.Count == 0 ? -1 : last.TypeArguments.Count)
                ?? compilation.FindType(last.Name, last.TypeArguments.Count == 0 ? -1 : last.TypeArguments.Count);
            if (type != null && !last.NameSpan.IsEmpty) References.Add(new Reference(file.Name, last.NameSpan.Start, last.NameSpan.End, Original(type), false));
        }
        foreach (PropertyInfo property in PropertiesOf(node.GetType()))
        {
            object? value;
            try
            {
                value = property.GetValue(node);
            }
            catch (TargetInvocationException)
            {
                continue;
            }
            switch (value)
            {
                case Node child:
                    WalkSyntax(compilation, file, child, seen);
                    break;
                case NameSegment segment:
                    foreach (TypeSyntax argument in segment.TypeArguments) WalkSyntax(compilation, file, argument, seen);
                    break;
                case string:
                    break;
                case IEnumerable many:
                    foreach (object? each in many)
                    {
                        if (each is Node child) WalkSyntax(compilation, file, child, seen);
                        else if (each is VariableDeclarator { Initializer: { } initializer } variable)
                        {
                            Objects.Add(file, variable.NameSpan, initializer);
                            WalkSyntax(compilation, file, initializer, seen);
                        }
                        else if (each is NameSegment part) foreach (TypeSyntax argument in part.TypeArguments) WalkSyntax(compilation, file, argument, seen);
                    }
                    break;
            }
        }
    }

    // ---- text ----

    // Whether a position is after `//` on its line (a comment)
    private static bool InComment(string text, int at)
    {
        int line = text.LastIndexOf('\n', Math.Max(0, at - 1)) + 1;
        int comment = text.IndexOf("//", line, at - line, StringComparison.Ordinal);
        return comment >= 0;
    }
}
