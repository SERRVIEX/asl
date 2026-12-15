using ASL;
using ASL.Semantics;

namespace ASL.LanguageServer;

/// <summary>A prop or an option field found: where it is declared, its type as written, and its doc comment.</summary>
internal readonly record struct Prop(string Name, string Type, bool Optional, string Path, int Start, DocComment Doc, ParameterSymbol? Parameter);

/// <summary>
/// The props of markup (<c>&lt;ActivityIndicator size="large" /&gt;</c>) and the fields of an object passed to a call
/// (<c>launchImageLibraryAsync({ quality: 0.8 })</c>): which component or call they belong to, and the parameter or the
/// field of its props type they name, read from the declarations' text (the compiler keeps no symbol for them).
/// </summary>
internal static class Props
{
    /// <summary>The prop or option field the word at <paramref name="offset"/> names, if it is one.</summary>
    public static Prop? At(Analysis analysis, string path, string text, int offset, Func<string, string> textOf, IEnumerable<string> libraryFiles)
    {
        int start = offset, end = offset;
        while (start > 0 && Analysis.IsWord(text[start - 1])) start--;
        while (end < text.Length && Analysis.IsWord(text[end])) end++;
        if (end <= start) return null;
        string word = text[start..end];
        int after = end;
        while (after < text.Length && text[after] == ' ') after++;
        if (after >= text.Length) return null;

        // A markup attribute: `word=` inside `<Tag ...`
        if (text[after] == '=' && (after + 1 >= text.Length || text[after + 1] != '=') && TagBefore(text, start) is { } tag)
        {
            if (MethodAt(analysis, path, tag.Start) is not { } component) return null;
            return Find(component, word, -1, textOf, libraryFiles);
        }

        // An object literal's field: `word:` inside `{ ... }`, the object an argument of a call
        if (text[after] == ':' && CallAround(text, start) is { } call)
        {
            if (MethodAt(analysis, path, call.NameStart) is not { } method) return null;
            return Find(method, word, call.Argument, textOf, libraryFiles);
        }
        return null;
    }

    /// <summary>Every prop a component takes (its own parameters, then its props type's fields), or every field of a
    /// call's option at <paramref name="argument"/>: for completion.</summary>
    public static List<Prop> All(MethodSymbol method, int argument, Func<string, string> textOf, IEnumerable<string> libraryFiles)
    {
        var made = new List<Prop>();
        DocComment methodDoc = Describe.Doc(method, textOf);
        if (argument < 0)
        {
            foreach (ParameterSymbol own in method.Parameters.Take(Math.Max(0, method.Parameters.Count - 1)))
                made.Add(new Prop(own.Name, own.Type.ToString(), own.DefaultValue != null, own.File?.Name ?? string.Empty, own.Span.Start, DocComment.FromText(methodDoc.Parameter(own.Name)), own));
        }
        IReadOnlyList<ParameterSymbol> parameters = method.Parameters;
        ParameterSymbol? holder = argument >= 0 ? (argument < parameters.Count ? parameters[argument] : null) : parameters.LastOrDefault();
        if (holder == null || method.File is not { } file) return made;
        string methodText = textOf(file.Name);
        if (methodText.Length == 0) methodText = file.Text;
        string? typeName = TypeNameOf(methodText, holder);
        if (typeName == null)
        {
            // Not an object of props: the last parameter is a prop of its own (`function Card(title: string, price: int)`)
            if (argument < 0 && parameters.Count > 0) made.Add(new Prop(holder.Name, holder.Type.ToString(), holder.DefaultValue != null, file.Name, holder.Span.Start, DocComment.FromText(methodDoc.Parameter(holder.Name)), holder));
            return made;
        }
        foreach (string candidate in new[] { file.Name }.Concat(libraryFiles))
        {
            string text = candidate == file.Name ? methodText : textOf(candidate);
            List<(int Start, string Name, string Type, bool Optional)> fields = FieldsIn(text, typeName);
            if (fields.Count == 0) continue;
            foreach (var field in fields) made.Add(new Prop(field.Name, field.Type, field.Optional, candidate, field.Start, DocComment.Above(text, field.Start), null));
            return made;
        }
        if (argument < 0 && parameters.Count > 0) made.Add(new Prop(holder.Name, holder.Type.ToString(), holder.DefaultValue != null, file.Name, holder.Span.Start, DocComment.FromText(methodDoc.Parameter(holder.Name)), holder));
        return made;
    }

    // The tag the position is inside: the name after the "<" that opens it, no ">" between at brace depth 0
    internal static (int Start, string Name)? TagBefore(string text, int at)
    {
        int depth = 0;
        for (int i = at - 1; i >= 0; i--)
        {
            char c = text[i];
            if (c == '}') depth++;
            else if (c == '{') depth--;
            else if (depth == 0 && c == '>') return null;
            else if (depth == 0 && c == '<' && i + 1 < text.Length && char.IsUpper(text[i + 1]))
            {
                int end = i + 1;
                while (end < text.Length && (Analysis.IsWord(text[end]) || text[end] == '.')) end++;
                string name = text[(i + 1)..end];
                int last = name.LastIndexOf('.');
                return (i + 1 + last + 1, name[(last + 1)..]);
            }
            if (depth < 0) return null;
        }
        return null;
    }

    // The call an object literal is an argument of: its name's start, and which argument the object is
    internal static (int NameStart, int Argument)? CallAround(string text, int at)
    {
        // The "{" the field is in
        int depth = 0, open = -1;
        for (int i = at - 1; i >= 0; i--)
        {
            char c = text[i];
            if (c is '}' or ')' or ']') depth++;
            else if (c is '(' or '[') { if (depth == 0) return null; depth--; }
            else if (c == '{') { if (depth == 0) { open = i; break; } depth--; }
            else if (c == ';') return null;
        }
        if (open < 0) return null;
        // Before it, at its depth: commas (the argument's index) up to the call's "("
        depth = 0;
        int commas = 0;
        for (int i = open - 1; i >= 0; i--)
        {
            char c = text[i];
            if (c is '}' or ')' or ']') depth++;
            else if (c is '{' or '[') { if (depth == 0) return null; depth--; }
            else if (c == '(')
            {
                if (depth > 0) { depth--; continue; }
                int end = i;
                while (end > 0 && char.IsWhiteSpace(text[end - 1])) end--;
                int name = end;
                while (name > 0 && Analysis.IsWord(text[name - 1])) name--;
                return name < end ? (name, commas) : null;
            }
            else if (c == ',' && depth == 0) commas++;
            else if (c == ';') return null;
        }
        return null;
    }

    // The method (a component is one) named at a position: the index's, else what the same name meant before
    internal static MethodSymbol? MethodAt(Analysis analysis, string path, int at)
    {
        Reference? found = analysis.References.Where(r => r.Path == path && r.Start <= at && at < r.End && r.Symbol is MethodSymbol).Cast<Reference?>().FirstOrDefault();
        if (found is { Symbol: MethodSymbol method }) return method;
        if (!analysis.Files.TryGetValue(path, out SourceFile? file)) return null;
        int end = at;
        while (end < file.Text.Length && Analysis.IsWord(file.Text[end])) end++;
        string name = file.Text[at..end];
        MethodSymbol? used = analysis.References.Where(r => r.Symbol is MethodSymbol && r.Symbol.Name == name).Select(r => (MethodSymbol)r.Symbol).FirstOrDefault();
        if (used != null || analysis.Compilation is not { } compilation) return used;
        // The file does not parse (being written): a module's function of that name, the program's or the library's
        return compilation.Modules.Values.Concat(compilation.Library?.Modules.Values ?? [])
            .SelectMany(m => m.Types).Where(Compilation.IsLooseHolder)
            .SelectMany(t => t.Members).OfType<MethodSymbol>().FirstOrDefault(m => m.Name == name);
    }

    // A parameter of that name (markup only), else the field of that name in the props or options type
    private static Prop? Find(MethodSymbol method, string name, int argument, Func<string, string> textOf, IEnumerable<string> libraryFiles)
    {
        if (argument < 0 && method.Parameters.FirstOrDefault(p => p.Name == name) is { } own)
        {
            DocComment methodDoc = Describe.Doc(method, textOf);
            var doc = new DocComment();
            return new Prop(name, own.Type.ToString(), own.DefaultValue != null, own.File?.Name ?? string.Empty, own.Span.Start,
                DocComment.FromText(methodDoc.Parameter(name)), own);
        }

        // Which parameter holds the props (markup: the destructured one, the last) or the option (a call: its index)
        IReadOnlyList<ParameterSymbol> parameters = method.Parameters;
        ParameterSymbol? holder = argument >= 0 ? (argument < parameters.Count ? parameters[argument] : null) : parameters.LastOrDefault();
        if (holder == null || method.File is not { } file) return null;
        string methodText = textOf(file.Name);
        if (methodText.Length == 0) methodText = file.Text;
        string? typeName = TypeNameOf(methodText, holder);
        if (typeName == null) return null;

        foreach (string candidate in new[] { file.Name }.Concat(libraryFiles))
        {
            string text = candidate == file.Name ? methodText : textOf(candidate);
            if (FieldIn(text, typeName, name) is { } field)
            {
                return new Prop(name, field.Type, field.Optional, candidate, field.Start, DocComment.Above(text, field.Start), null);
            }
        }
        return null;
    }

    // The props parameter's type as written: `}: CardProps` or `options: ImagePickerOptions`
    private static string? TypeNameOf(string text, ParameterSymbol parameter)
    {
        if (parameter.Span.IsEmpty || parameter.Span.End > text.Length) return null;
        // The span may stop before the type: read on to the ")" or "," that ends the parameter
        int end = parameter.Span.End;
        int depth = 0;
        while (end < text.Length)
        {
            char c = text[end];
            if (c is '{' or '(' or '<' or '[') depth++;
            else if (c is '}' or ']' or '>') depth--;
            else if (c == ')' && depth-- == 0) break;
            else if (c == ',' && depth == 0) break;
            end++;
        }
        string written = text[parameter.Span.Start..Math.Min(end, text.Length)];
        int colon = written.LastIndexOf(':');
        if (colon < 0) return null;
        string type = written[(colon + 1)..].Trim().TrimEnd('?');
        int generic = type.IndexOf('<');
        if (generic > 0) type = type[..generic];
        return type.Length > 0 && char.IsLetter(type[0]) ? type : null;
    }

    // The text with its comments turned to spaces (lines and lengths kept): what the code alone is
    private static string Blank(string text)
    {
        char[] made = text.ToCharArray();
        for (int i = 0; i + 1 < made.Length; i++)
        {
            if (made[i] == '"') { i++; while (i < made.Length && made[i] != '"' && made[i] != '\n') { if (made[i] == '\\') i++; i++; } continue; }
            if (made[i] == '/' && made[i + 1] == '/') { while (i < made.Length && made[i] != '\n') made[i++] = ' '; continue; }
            if (made[i] == '/' && made[i + 1] == '*')
            {
                while (i + 1 < made.Length && !(made[i] == '*' && made[i + 1] == '/')) { if (made[i] != '\n') made[i] = ' '; i++; }
                if (i + 1 < made.Length) { made[i] = ' '; made[i + 1] = ' '; i++; }
            }
        }
        return new string(made);
    }

    // Every field of `type TypeName = { ... }` in a text
    private static List<(int Start, string Name, string Type, bool Optional)> FieldsIn(string original, string typeName)
    {
        string text = Blank(original);
        var made = new List<(int, string, string, bool)>();
        int declared = 0;
        while ((declared = text.IndexOf("type " + typeName, declared, StringComparison.Ordinal)) >= 0)
        {
            int after = declared + 5 + typeName.Length;
            if (after < text.Length && Analysis.IsWord(text[after])) { declared = after; continue; }
            int open = text.IndexOf('{', after), equals = text.IndexOf('=', after);
            if (open < 0 || equals < 0 || equals > open) { declared = after; continue; }
            int depth = 0;
            for (int i = open; i < text.Length; i++)
            {
                char c = text[i];
                if (c == '/' && i + 1 < text.Length && text[i + 1] == '*') { int close = text.IndexOf("*/", i + 2, StringComparison.Ordinal); if (close < 0) break; i = close + 1; continue; }
                if (c == '/' && i + 1 < text.Length && text[i + 1] == '/') { i = text.IndexOf('\n', i); if (i < 0) break; continue; }
                if (c is '{' or '(' or '[' or '<') { depth++; continue; }
                if (c is '}' or ')' or ']' or '>') { depth--; if (depth == 0) break; continue; }
                // A field starts a line or follows "{" or ","
                if (depth != 1 || !(char.IsLetter(c) || c == '_') || (i > 0 && Analysis.IsWord(text[i - 1]))) continue;
                int back = i - 1;
                while (back >= 0 && text[back] is ' ' or '\t' or '\r' or '\n') back--;
                if (back >= 0 && text[back] is not ('{' or ',')) continue;
                int end = i;
                while (end < text.Length && Analysis.IsWord(text[end])) end++;
                string name = text[i..end];
                if (FieldIn(text[declared..], typeName, name) is { } field) made.Add((declared + field.Start, name, field.Type, field.Optional));
                i = end - 1;
            }
            return made;
        }
        return made;
    }

    // `type TypeName = { ... field?: Type, ... }` in a text: the field's place, its type as written, whether optional
    private static (int Start, string Type, bool Optional)? FieldIn(string text, string typeName, string field)
    {
        int declared = 0;
        while (true)
        {
            declared = text.IndexOf("type " + typeName, declared, StringComparison.Ordinal);
            if (declared < 0) return null;
            int after = declared + 5 + typeName.Length;
            if (after < text.Length && Analysis.IsWord(text[after])) { declared = after; continue; }
            int open = text.IndexOf('{', after);
            int equals = text.IndexOf('=', after);
            if (open < 0 || equals < 0 || equals > open) { declared = after; continue; }
            // The fields at depth 1 of the braces
            int depth = 0;
            for (int i = open; i < text.Length; i++)
            {
                char c = text[i];
                if (c == '/' && i + 1 < text.Length && text[i + 1] == '*') { int close = text.IndexOf("*/", i + 2, StringComparison.Ordinal); if (close < 0) break; i = close + 1; continue; }
                if (c == '/' && i + 1 < text.Length && text[i + 1] == '/') { i = text.IndexOf('\n', i); if (i < 0) break; continue; }
                if (c is '{' or '(' or '[' or '<') depth++;
                else if (c is '}' or ')' or ']' or '>') { depth--; if (depth == 0) break; }
                else if (depth == 1 && text.AsSpan(i).StartsWith(field) && (i == 0 || !Analysis.IsWord(text[i - 1])))
                {
                    int j = i + field.Length;
                    bool optional = j < text.Length && text[j] == '?';
                    if (optional) j++;
                    while (j < text.Length && text[j] == ' ') j++;
                    if (j >= text.Length) break;
                    if (text[j] is ',' or '}' or '\n') return (i, "any", optional);
                    if (text[j] != ':') continue;
                    // Its type, to the "," or "}" at its own depth
                    int typeStart = j + 1, k = typeStart, inner = 0;
                    while (k < text.Length && !(inner == 0 && (text[k] == ',' || text[k] == '}' || text[k] == '\n')))
                    {
                        if (text[k] is '{' or '(' or '[' or '<') inner++;
                        else if (text[k] is '}' or ')' or ']' or '>') inner--;
                        k++;
                    }
                    return (i, text[typeStart..k].Trim(), optional);
                }
            }
            return null;
        }
    }
}
