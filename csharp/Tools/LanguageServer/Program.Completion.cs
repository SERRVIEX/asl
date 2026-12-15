using System.Text.Json.Nodes;
using System.Text.RegularExpressions;
using ASL;
using ASL.Semantics;
using ASL.Syntax;

namespace ASL.LanguageServer;

/// <summary>
/// Completion, by where the cursor is: an import's names and modules; after a dot, members, statics, enum members and a
/// module's contents; a type's place (`x: `, `extends`, `new`); markup's components, a tag's props and their values; an
/// option object's fields and values; what fits where a value of a known type is wanted (an enum's members, a union's
/// literals); and elsewhere what is in scope, the library's functions (imported as they are chosen), types, modules,
/// keywords and snippets. Each item's doc comment comes when it is shown (completionItem/resolve).
/// </summary>
internal static partial class Program
{
    // The last list's doc comments, by the index each item carries
    private static readonly List<Func<string>> CompletionDocs = [];

    private static readonly string[] BuiltInTypes = ["int", "long", "float", "double", "bool", "string", "char", "byte", "any", "object", "void"];

    private static readonly (string Label, string Body, string Detail)[] Snippets =
    [
        ("if", "if (${1:condition})\n{\n\t$0\n}", "if statement"),
        ("ifelse", "if (${1:condition})\n{\n\t$2\n}\nelse\n{\n\t$0\n}", "if / else"),
        ("for", "for (let ${1:i} = 0; ${1:i} < ${2:count}; ${1:i}++)\n{\n\t$0\n}", "for loop"),
        ("foreach", "foreach (const ${1:item} in ${2:items})\n{\n\t$0\n}", "foreach loop"),
        ("while", "while (${1:condition})\n{\n\t$0\n}", "while loop"),
        ("switch", "switch (${1:value})\n{\n\tcase ${2:value}:\n\t\t$0\n\t\tbreak;\n\tdefault:\n\t\tbreak;\n}", "switch statement"),
        ("try", "try\n{\n\t$0\n}\ncatch (Exception ${1:e})\n{\n\t\n}", "try / catch"),
        ("function", "function ${1:name}(${2}): ${3:void}\n{\n\t$0\n}", "function"),
        ("asyncfunction", "async function ${1:name}(${2}): Promise<${3:bool}>\n{\n\t$0\n}", "async function"),
        ("component", "function ${1:Name}(): Tag\n{\n\treturn <View>\n\t\t$0\n\t</View>;\n}", "UI component"),
        ("class", "public class ${1:Name}\n{\n\t$0\n}", "class"),
        ("interface", "public interface ${1:IName}\n{\n\t$0\n}", "interface"),
        ("enum", "public enum ${1:Name} { ${2:First}, ${3:Second} }", "enum"),
        ("type", "public type ${1:Name} = { ${2:field}: ${3:string} };", "object type"),
        ("module", "module ${1:Name}\n{\n\t$0\n}", "module"),
        ("import", "import { $2 } from ${1:Module};", "import"),
        ("useState", "const ${1:value} = useState(${2:initial});", "React hook: state"),
        ("useEffect", "useEffect(() => {\n\t$0\n}, [$1]);", "React hook: effect"),
        ("useCallback", "const ${1:handler} = useCallback(() => {\n\t$0\n}, [$2]);", "React hook: callback"),
        ("useMemo", "const ${1:value} = useMemo(() => ${2:compute}, [$3]);", "React hook: memo"),
    ];

    private static JsonNode Completion(JsonObject p)
    {
        CompletionDocs.Clear();
        string path = PathOf(p["textDocument"]!["uri"]!);
        string text = Workspace.Text(path);
        int offset = Lines.Of(text).Offset(p["position"]!);
        // A space asks only after `new` (`= new ` offers the type wanted); anywhere else it is just a space
        if (p["context"]?["triggerCharacter"]?.GetValue<string>() == " "
            && !System.Text.RegularExpressions.Regex.IsMatch(text[..offset], @"\bnew\s$"))
            return new JsonObject { ["isIncomplete"] = false, ["items"] = new JsonArray() };
        Analysis analysis = Workspace.AnalysisOf(path);
        var items = new Items(Lines.Of(text));

        int start = offset;
        while (start > 0 && Analysis.IsWord(text[start - 1])) start--;
        string prefix = text[start..offset];
        int lineStart = text.LastIndexOf('\n', Math.Max(0, offset - 1)) + 1;
        string lineBefore = text[lineStart..offset];
        int lineEnd = text.IndexOf('\n', offset);
        string line = text[lineStart..(lineEnd < 0 ? text.Length : lineEnd)];

        if (InComment(text, lineBefore, offset)) return items.Result(false);
        // A space or a colon asks only inside Tailwind's classes
        if (p["context"]?["triggerCharacter"]?.GetValue<string>() is " " or ":" && CountQuotes(lineBefore) % 2 == 0) return items.Result(false);

        // ---- an import ----
        Match importFrom = Regex.Match(lineBefore, @"^\s*import\s*\{[^}]*\}\s*from\s+([\w.]*)$");
        if (importFrom.Success)
        {
            string written = importFrom.Groups[1].Value;
            int from = offset - written.Length;
            foreach (string module in AllModules(analysis).Where(m => m.StartsWith(written, StringComparison.Ordinal)))
                items.Add(module, 9, "module", null, replace: (from, offset));
            return items.Result(false);
        }
        Match importNames = Regex.Match(lineBefore, @"^\s*import\s*\{[^}]*$");
        if (importNames.Success)
        {
            Match module = Regex.Match(line, @"from\s+([\w.]+)");
            if (module.Success) foreach (Symbol symbol in Importable(analysis, module.Groups[1].Value)) items.Symbol(symbol, sort: symbol.Name.StartsWith("use", StringComparison.Ordinal) || char.IsUpper(symbol.Name[0]) ? "0" : "1");
            return items.Result(false);
        }

        // ---- after a dot ----
        if (start > 0 && text[start - 1] == '.')
        {
            // `Debug.` where Debug is not imported yet: each member chosen brings the import
            (string Module, (int Start, int End, string Text)? Edit)? typeImport = null;
            (int ws, int we) = WordAt(text, start - 1);
            if (we == start - 1 && we > ws && (ws == 0 || text[ws - 1] != '.') && char.IsUpper(text[ws])
                && !analysis.References.Any(r => r.Path == path && r.End == we) && TypeNamed(analysis, text[ws..we]) is { } owner)
                typeImport = TypeImport(text, owner);
            foreach (Symbol member in MembersBefore(analysis, path, start - 1)) items.Symbol(member, import: typeImport);
            return items.Result(false);
        }

        // ---- in a string: the literals the value may be ----
        bool inString = CountQuotes(lineBefore) % 2 == 1;
        string? trigger = p["context"]?["triggerCharacter"]?.GetValue<string>();
        if (inString)
        {
            int quote = lineBefore.LastIndexOf('"');
            if (Tailwind.IsClassString(text, lineStart + quote))
            {
                TailwindClasses(text, lineStart + quote + 1, offset, items);
                return items.Result(false);
            }
            if (trigger is " " or ":") return items.Result(false);
            ExpectedLiterals(analysis, path, text, lineStart + quote + 1, items, quoted: false);
            return items.Result(false);
        }

        // ---- markup ----
        if (start > 0 && text[start - 1] == '<' && (start < 2 || !Analysis.IsWord(text[start - 2])))
        {
            Components(analysis, path, text, items, prefix);
            return items.Result(true);
        }
        if (Props.TagBefore(text, start) is { } tag && !InsideBraces(text, tag.Start, start))
        {
            char before = start > 0 ? text[start - 1] : ' ';
            if (char.IsWhiteSpace(before) && Props.MethodAt(analysis, path, tag.Start) is { } component)
            {
                string written = text[tag.Start..start];
                foreach (Prop prop in Props.All(component, -1, Workspace.Text, LibraryFiles(analysis)))
                {
                    if (Regex.IsMatch(written, @"\b" + Regex.Escape(prop.Name) + @"\s*=")) continue;
                    bool quoted = prop.Type == "string" || prop.Type.StartsWith('"');
                    items.Add(prop.Name + (prop.Optional ? "?" : string.Empty), 10, prop.Type, () => prop.Doc.Markdown(),
                        insert: quoted ? prop.Name + "=\"$1\"" : prop.Name + "={$1}", snippet: true, filter: prop.Name);
                }
                return items.Result(false);
            }
        }

        // ---- where a value is wanted: after "prop={", "field: ", "x == ", "x = ", an argument ----
        ExpectedLiterals(analysis, path, text, start, items, quoted: true);

        // ---- an option object's fields: `fn({ ` ----
        if (Props.CallAround(text, start) is { } call && FieldPosition(text, start)
            && Props.MethodAt(analysis, path, call.NameStart) is { } found && Overload(found, call.Argument) is { } method)
        {
            string written = text[call.NameStart..start];
            foreach (Prop field in Props.All(method, call.Argument, Workspace.Text, LibraryFiles(analysis)))
            {
                if (Regex.IsMatch(written, @"\b" + Regex.Escape(field.Name) + @"\s*:")) continue;
                items.Add(field.Name + (field.Optional ? "?" : string.Empty), 5, field.Type, () => field.Doc.Markdown(), insert: field.Name + ": ", filter: field.Name, sort: "0");
            }
            if (items.Count > 0) return items.Result(false);
        }

        // ---- a type's place ----
        if (TypePosition(text, start, out bool constructing))
        {
            // `let enemies: List<Enemy> = new |`: the type wanted, first and chosen, as an IDE offers it
            if (constructing && WantedType(analysis, path, text, start) is { } wanted && !IsBuiltIn(wanted))
            {
                string bare = Regex.Match(wanted, @"^[\w.]+").Value;
                string shown = wanted.TrimEnd('?');
                JsonObject? first = items.Add(shown + "()", 4, "new " + shown, null, insert: shown + "($1)", snippet: true, filter: bare.Split('.')[^1], sort: "0");
                if (first != null)
                {
                    first["preselect"] = true;
                    if (Types(analysis).FirstOrDefault(t => t.Name == bare.Split('.')[^1]) is { } named && TypeImport(text, named) is { Edit: { } edit })
                        first["additionalTextEdits"] = new JsonArray(new JsonObject { ["range"] = Lines.Of(text).Range(edit.Start, edit.End), ["newText"] = edit.Text });
                }
            }
            foreach (TypeSymbol type in Types(analysis))
            {
                // After `new`, only what can be made: no interfaces, enums, delegates, object types, static or abstract classes
                if (constructing && (type.AggregateKind is AggregateKind.Interface or AggregateKind.Enum or AggregateKind.Delegate || type.IsShape
                    || (type.Modifiers & (Modifier.Static | Modifier.Abstract)) != 0)) continue;
                if (constructing)
                {
                    JsonObject? made = items.Add(type.Name, 4, Describe.Signature(type), () => Describe.Comment(type, Workspace.Text), insert: type.Name + "($1)", snippet: true, filter: type.Name);
                    if (made != null && TypeImport(text, type) is { Edit: { } edit }) made["additionalTextEdits"] = new JsonArray(new JsonObject { ["range"] = Lines.Of(text).Range(edit.Start, edit.End), ["newText"] = edit.Text });
                }
                else items.Symbol(type, import: TypeImport(text, type));
            }
            if (!constructing) foreach (string builtin in BuiltInTypes) items.Add(builtin, 14, "built-in type", null);
            return items.Result(false);
        }

        // ---- everything in scope ----
        Scope(analysis, path, text, offset, items);
        foreach (TypeSymbol type in Types(analysis)) items.Symbol(type, import: TypeImport(text, type));
        if (prefix.Length > 0) Library(analysis, path, text, items, prefix);
        foreach (string module in AllModules(analysis).Select(m => m.Split('.')[0]).Where(m => m.Length > 0).Distinct()) items.Add(module, 9, "module", null);
        foreach (string keyword in Keywords.Where(k => !SnippetKeywords.Contains(k))) items.Add(keyword, 14, "keyword", null);
        foreach ((string label, string body, string detail) in Snippets.Where(s => !SnippetKeywords.Contains(s.Label))) items.Add(label, 15, detail, null, insert: body, snippet: true);
        return items.Result(prefix.Length < 2);
    }

    // Tailwind's classes in a className string: the word being written (after its variants) completed, each with what it
    // sets; a colour with its swatch. The variants too, to put before a class.
    private static void TailwindClasses(string text, int stringStart, int offset, Items items)
    {
        int wordStart = offset;
        while (wordStart > stringStart && !char.IsWhiteSpace(text[wordStart - 1])) wordStart--;
        string word = text[wordStart..offset];
        int colon = word.LastIndexOf(':');
        int from = colon < 0 ? wordStart : wordStart + colon + 1;
        string written = word[(colon + 1)..];
        bool negative = written.StartsWith('-');
        if (negative) from++;
        foreach (Tailwind.Utility utility in Tailwind.All(Workspace.LibraryFolder))
        {
            if (written.Length > (negative ? 1 : 0) && utility.Name[0] != written[negative ? 1 : 0]) continue;
            JsonObject? item = items.Add(utility.Name, utility.Color != null ? 16 : 21, utility.Color ?? utility.Sets,
                utility.Color != null ? () => utility.Color : () => "`" + utility.Sets + "`", replace: (from, offset), sort: "1");
            if (item != null && utility.Color != null) item["documentation"] = utility.Color;
        }
        if (negative) return;
        foreach ((string name, string means) in Tailwind.Variants)
        {
            JsonObject? item = items.Add(name + ":", 14, means, null, replace: (from, offset), sort: "2");
            if (item != null) item["command"] = new JsonObject { ["title"] = "classes", ["command"] = "editor.action.triggerSuggest" };
        }
    }

    private static JsonNode? ResolveCompletion(JsonObject given)
    {
        // The answer is a copy: the item is part of the request, and a node is in one tree at a time
        var item = (JsonObject)given.DeepClone();
        if (item["data"] is JsonValue data && data.TryGetValue(out int index) && index >= 0 && index < CompletionDocs.Count)
        {
            string doc = CompletionDocs[index]();
            if (doc.Length > 0) item["documentation"] = new JsonObject { ["kind"] = "markdown", ["value"] = doc };
        }
        return item;
    }

    // ---- what is in scope ----

    private static void Scope(Analysis analysis, string path, string text, int offset, Items items)
    {
        // The method's locals and parameters, and its type's members
        if (analysis.Methods.Where(m => m.Path == path && m.Span.Start <= offset && offset <= m.Span.End).OrderBy(m => m.Span.Length).FirstOrDefault() is { Method: not null } inside)
        {
            foreach (LocalSymbol local in inside.Locals) items.Symbol(local, sort: "0");
            foreach (ParameterSymbol parameter in inside.Method.Parameters) items.Symbol(parameter, sort: "0");
            // What the body declared before the cursor, as written: a const folded to its value leaves no local behind,
            // and a line being typed may not bind
            foreach (Match declared in Regex.Matches(text[inside.Span.Start..offset], @"\b(?:const|let)\s+(\w+)|\bcatch\s*\(\s*\w+\s+(\w+)"))
            {
                string name = declared.Groups[1].Success ? declared.Groups[1].Value : declared.Groups[2].Value;
                if (inside.Span.Start + declared.Index + declared.Length < offset) items.Add(name, 6, "local", null, sort: "0");
            }
            if (inside.Method.Container is TypeSymbol owner && !Compilation.IsLooseHolder(owner))
            {
                foreach (Symbol member in MembersOf(owner, statics: false, owner)) items.Symbol(member, sort: "1");
                foreach (Symbol member in MembersOf(owner, statics: true, owner)) items.Symbol(member, sort: "1");
            }
        }
        // This file's own first (a script's variables and functions), then what it imports and its module's other files'
        string module = ModuleOfFile(text);
        foreach (Reference r in analysis.References.Where(r => r.IsDeclaration && r.Path == path && r.Symbol.Container is TypeSymbol holder && Compilation.IsLooseHolder(holder)))
            items.Symbol(r.Symbol, sort: "0");
        foreach (Reference r in analysis.References.Where(r => r.Path == path && r.Symbol is MethodSymbol or FieldSymbol && r.Symbol.Container is TypeSymbol holder && Compilation.IsLooseHolder(holder)))
            items.Symbol(r.Symbol, sort: "1");
        foreach (Reference r in analysis.References.Where(r => r.IsDeclaration && r.Symbol.Container is TypeSymbol holder && Compilation.IsLooseHolder(holder) && Reachable(r.Symbol, holder, null, module)))
            items.Symbol(r.Symbol, sort: "1");
    }

    // The library's functions and values not in scope yet: chosen, the import is added
    private static void Library(Analysis analysis, string path, string text, Items items, string prefix)
    {
        foreach ((string module, Symbol symbol) in LibraryNames(analysis))
        {
            if (!symbol.Name.StartsWith(prefix, StringComparison.OrdinalIgnoreCase) || items.Has(symbol.Name)) continue;
            items.Symbol(symbol, sort: "2", import: (module, ImportEdit(text, module, symbol.Name)));
        }
    }

    // Components: functions that make a Tag, in scope or imported as chosen
    private static void Components(Analysis analysis, string path, string text, Items items, string prefix)
    {
        foreach (Reference r in analysis.References.Where(r => r.Symbol is MethodSymbol m && IsComponent(m)).DistinctBy(r => r.Symbol))
            items.Symbol(r.Symbol, sort: "0");
        foreach ((string module, Symbol symbol) in LibraryNames(analysis))
        {
            if (symbol is not MethodSymbol method || !IsComponent(method) || items.Has(symbol.Name)) continue;
            if (prefix.Length > 0 && !symbol.Name.StartsWith(prefix, StringComparison.OrdinalIgnoreCase)) continue;
            items.Symbol(symbol, sort: "1", import: (module, ImportEdit(text, module, symbol.Name)));
        }
    }

    private static bool IsComponent(MethodSymbol method) => method.ReturnType.ToString() == "Tag" && method.Name.Length > 0 && char.IsUpper(method.Name[0]);

    // ---- what fits where a value is wanted ----

    // The literals (and enum members, true/false) of the type wanted at `at`: a prop's ("prop={"), a field's ("field: "),
    // an argument's, the left side's of "==", "!=" or "="
    private static void ExpectedLiterals(Analysis analysis, string path, string text, int at, Items items, bool quoted)
    {
        string? type = ExpectedType(analysis, path, text, at);
        if (type == null) return;
        foreach (Match literal in Regex.Matches(type, "\"([^\"]*)\""))
            items.Add(quoted ? literal.Value : literal.Groups[1].Value, 12, type, null, sort: "0");
        if (!quoted) return;
        string bare = type.TrimEnd('?');
        if (bare == "bool") { items.Add("true", 14, "bool", null, sort: "0"); items.Add("false", 14, "bool", null, sort: "0"); }
        if (analysis.Compilation?.FindType(bare) is { AggregateKind: AggregateKind.Enum } enumType)
        {
            foreach (EnumMemberSymbol member in enumType.Members.OfType<EnumMemberSymbol>())
                items.Add(enumType.Name + "." + member.Name, 20, Describe.Signature(member), () => Describe.Comment(member, Workspace.Text), sort: "0", filter: member.Name);
        }
    }

    // The type a `new` makes: the declared one (`let x: List<Enemy> = new`, `field: Map<string, int> = new`), else the
    // one wanted where it stands (`x = new`, an argument)
    private static string? WantedType(Analysis analysis, string path, string text, int start)
    {
        string before = text[Math.Max(0, start - 300)..start];
        Match declared = Regex.Match(before, @":\s*([\w.]+(?:<[^=;{}()]*>)?(?:\[\])*\??)\s*=\s*new\s+$");
        if (declared.Success) return declared.Groups[1].Value.Trim();
        int at = before.LastIndexOf("new", StringComparison.Ordinal);
        if (at < 0) return null;
        string? expected = ExpectedType(analysis, path, text, start - before.Length + at);
        return expected != null && Regex.IsMatch(expected, @"^[A-Z][\w.]*(<.*>)?\??$") ? expected : null;
    }

    private static bool IsBuiltIn(string type) => BuiltInTypes.Contains(type.TrimEnd('?'));

    // The type wanted at a position, as written ("\"row\" | \"column\"", "Mood", "bool")
    private static string? ExpectedType(Analysis analysis, string path, string text, int at)
    {
        int i = at - 1;
        while (i >= 0 && text[i] is ' ' or '\t') i--;
        if (i < 0) return null;

        // prop={  /  prop="
        if ((text[i] == '{' || text[i] == '"') && i > 0 && text[i - 1] == '=' && Props.TagBefore(text, i) is { } tag
            && Props.MethodAt(analysis, path, tag.Start) is { } component)
        {
            int nameEnd = i - 1, nameStart = nameEnd;
            while (nameStart > 0 && Analysis.IsWord(text[nameStart - 1])) nameStart--;
            string name = text[nameStart..nameEnd];
            return Props.All(component, -1, Workspace.Text, LibraryFiles(analysis)).FirstOrDefault(p => p.Name == name).Type;
        }
        if (text[i] == '"') i--;
        while (i >= 0 && text[i] is ' ' or '\t') i--;
        if (i < 0) return null;

        // field: (in an option object passed to a call)
        if (text[i] == ':' && Props.CallAround(text, i) is { } call && Props.MethodAt(analysis, path, call.NameStart) is { } found
            && Overload(found, call.Argument) is { } method)
        {
            int nameEnd = i, nameStart = nameEnd;
            while (nameStart > 0 && Analysis.IsWord(text[nameStart - 1])) nameStart--;
            string name = text[nameStart..nameEnd];
            return Props.All(method, call.Argument, Workspace.Text, LibraryFiles(analysis)).FirstOrDefault(p => p.Name == name).Type;
        }

        // x == / x != / x =
        if (text[i] == '=')
        {
            int op = i;
            while (op > 0 && text[op - 1] is '=' or '!') op--;
            int end = op;
            while (end > 0 && text[end - 1] == ' ') end--;
            Typed? left = analysis.Types.Where(t => t.Path == path && t.End == end).OrderByDescending(t => t.End - t.Start).Cast<Typed?>().FirstOrDefault();
            if (left is { } typed) return typed.Type.ToString();
            (int ws, int we) = WordAt(text, Math.Max(0, end - 1));
            if (we > ws && SameNameBefore(analysis, path, text[ws..we], ws) is { } known) return ValueTypeOf(known.Symbol)?.ToString();
            return null;
        }

        // An argument: `fn(` or `fn(a, `
        if (text[i] is '(' or ',')
        {
            int depth = 0, commas = 0;
            for (int k = i; k >= 0; k--)
            {
                char c = text[k];
                if (c is ')' or ']' or '}') depth++;
                else if (c is '[' or '{') { if (depth == 0) return null; depth--; }
                else if (c == '(')
                {
                    if (depth > 0) { depth--; continue; }
                    int nameEnd = k;
                    while (nameEnd > 0 && text[nameEnd - 1] == ' ') nameEnd--;
                    if (Props.MethodAt(analysis, path, Math.Max(0, WordAt(text, Math.Max(0, nameEnd - 1)).Start)) is { } named && Overload(named, commas) is { } called)
                        return called.Parameters[commas].Type.ToString();
                    return null;
                }
                else if (c == ',' && depth == 0) commas++;
                else if (c == ';') return null;
            }
        }
        return null;
    }

    // The overload of a method that has a parameter at `argument` (the one with the fewest that does)
    private static MethodSymbol? Overload(MethodSymbol method, int argument)
    {
        IEnumerable<MethodSymbol> all = method.Container is TypeSymbol owner ? owner.Members.OfType<MethodSymbol>().Where(m => m.Name == method.Name) : [method];
        return all.Where(m => m.Parameters.Count > argument).OrderBy(m => m.Parameters.Count).FirstOrDefault();
    }

    private static ASLType? ValueTypeOf(Symbol symbol) => symbol switch
    {
        LocalSymbol local => local.Type,
        ParameterSymbol parameter => parameter.Type,
        FieldSymbol field => field.Type,
        MethodSymbol method => method.ReturnType,
        _ => null,
    };

    // ---- the places ----

    // A type is wanted: `name: `, `): `, `<`, `extends `, `implements `, `as `, `is `, `new ` (constructing)
    private static bool TypePosition(string text, int start, out bool constructing)
    {
        constructing = false;
        string before = text[Math.Max(0, start - 200)..start];
        if (Regex.IsMatch(before, @"\bnew\s+$")) { constructing = true; return true; }
        if (Regex.IsMatch(before, @"\b(extends|implements|as|is)\s+$")) return true;
        if (Regex.IsMatch(before, @"\b(const|let)\s+\w+\s*:\s*$")) return true;
        if (Regex.IsMatch(before, @"\)\s*:\s*$")) return true;
        if (Regex.IsMatch(before, @"(^|\n)\s*((public|private|protected|internal|static|readonly|final)\s+)*\w+\??\s*:\s*$")) return true;
        if (Regex.IsMatch(before, @"\btype\s+\w+\s*=\s*$")) return true;
        // A parameter's type: inside a function's parentheses
        if (Regex.IsMatch(before, @"[(,]\s*(\.\.\.)?\w+\??\s*:\s*$") && Regex.IsMatch(before, @"\bfunction\s+\w*\s*(<[^>]*>)?\([^)]*$")) return true;
        // A generic's argument: `List<` (a name before the "<")
        if (Regex.IsMatch(before, @"[A-Z]\w*<\s*([\w\[\]?]+\s*,\s*)*$")) return true;
        return false;
    }

    // Where an object literal's field starts: after "{" or ","
    private static bool FieldPosition(string text, int start)
    {
        int i = start - 1;
        while (i >= 0 && char.IsWhiteSpace(text[i])) i--;
        return i >= 0 && text[i] is '{' or ',';
    }

    // Whether [from, to) is inside "{ }" (a markup attribute's value)
    private static bool InsideBraces(string text, int from, int to)
    {
        int depth = 0;
        for (int i = from; i < to && i < text.Length; i++)
        {
            if (text[i] == '{') depth++;
            else if (text[i] == '}') depth--;
        }
        return depth > 0;
    }

    private static bool InComment(string text, string lineBefore, int offset)
    {
        if (CountQuotes(lineBefore.Split("//")[0]) % 2 == 0 && lineBefore.Contains("//", StringComparison.Ordinal)) return true;
        int open = text.LastIndexOf("/*", Math.Max(0, offset - 1), StringComparison.Ordinal);
        return open >= 0 && text.IndexOf("*/", open, StringComparison.Ordinal) is int close && (close < 0 || close >= offset);
    }

    private static int CountQuotes(string text)
    {
        int count = 0;
        for (int i = 0; i < text.Length; i++)
        {
            if (text[i] == '\\') { i++; continue; }
            if (text[i] == '"') count++;
        }
        return count;
    }

    // ---- the catalog ----

    private static IEnumerable<string> AllModules(Analysis analysis)
        => analysis.Compilation is { } c ? c.Modules.Keys.Concat(c.Library?.Modules.Keys ?? []).Where(m => m.Length > 0).Distinct().Order(StringComparer.Ordinal) : [];

    // Every type there is (no import needed for a type)
    private static IEnumerable<TypeSymbol> Types(Analysis analysis)
    {
        if (analysis.Compilation is not { } c) return [];
        return c.Modules.Values.Concat(c.Library?.Modules.Values ?? []).SelectMany(m => m.Types)
            .Where(t => !Compilation.IsLooseHolder(t) && !t.Name.StartsWith('$') && !t.Name.StartsWith('<') && (t.Modifiers & Modifier.Private) == 0)
            .DistinctBy(t => t.Name);
    }

    // What `import { ... } from module` can name: a module's functions, values and types, or a class's statics
    private static IEnumerable<Symbol> Importable(Analysis analysis, string module)
    {
        if (analysis.Compilation is not { } c) yield break;
        var modules = c.Modules.Concat(c.Library?.Modules ?? new Dictionary<string, ModuleSymbol>()).ToList();
        foreach ((string key, ModuleSymbol symbol) in modules.Where(m => m.Key == module))
        {
            foreach (TypeSymbol type in symbol.Types)
            {
                if (Compilation.IsLooseHolder(type)) { foreach (Symbol member in type.Members.Where(IsPublic)) yield return member; }
                else if (IsPublic(type)) yield return type;
            }
        }
        // `from React.Hooks`: the class Hooks of module React
        int dot = module.LastIndexOf('.');
        if (dot > 0)
        {
            string owner = module[..dot], className = module[(dot + 1)..];
            foreach ((string key, ModuleSymbol symbol) in modules.Where(m => m.Key == owner))
            {
                foreach (TypeSymbol type in symbol.Types.Where(t => t.Name == className))
                    foreach (Symbol member in type.Members.Where(m => IsPublic(m) && (m.Modifiers & Modifier.Static) != 0)) yield return member;
            }
        }
    }

    // The library's names that need an import (module functions and values, and hooks), with where they come from
    private static IEnumerable<(string Module, Symbol Symbol)> LibraryNames(Analysis analysis)
    {
        if (analysis.Compilation is not { } c) yield break;
        foreach ((string key, ModuleSymbol module) in c.Modules.Concat(c.Library?.Modules ?? new Dictionary<string, ModuleSymbol>()))
        {
            // System's are reached without an import
            if (key == "System" || key.StartsWith("System.", StringComparison.Ordinal)) continue;
            foreach (TypeSymbol type in module.Types)
            {
                if (Compilation.IsLooseHolder(type))
                {
                    foreach (Symbol member in type.Members.Where(m => IsPublic(m) && m is MethodSymbol or FieldSymbol)) yield return (key, member);
                }
                else if (IsPublic(type))
                {
                    // A class's hooks are imported from it: `import { useState } from React.Hooks;`
                    foreach (MethodSymbol hook in type.Members.OfType<MethodSymbol>().Where(m => IsPublic(m) && (m.Modifiers & Modifier.Static) != 0 && m.Name.StartsWith("use", StringComparison.Ordinal)))
                        yield return (key + "." + type.Name, hook);
                }
            }
        }
    }

    private static bool IsPublic(Symbol symbol) => (symbol.Modifiers & (Modifier.Public | Modifier.Internal)) != 0;

    private static IEnumerable<string> LibraryFiles(Analysis analysis)
        => analysis.Files.Keys.Concat(Directory.Exists(Workspace.LibraryFolder) ? Directory.EnumerateFiles(Workspace.LibraryFolder, "*.asl", SearchOption.AllDirectories) : []);

    // ---- auto-import ----

    // The import a type needs where it is chosen, as C#'s `using` is added: none for System's own types, the file's own
    // module's, or one already imported
    private static (string Module, (int Start, int End, string Text)? Edit)? TypeImport(string text, TypeSymbol type)
    {
        if (type.Container is not ModuleSymbol owner) return null;
        string module = owner.QualifiedName;
        if (module.Length == 0 || module == "System" || module == ModuleOfFile(text)) return null;
        if (ImportEdit(text, module, type.Name) is not { } edit) return null;
        return (module, edit);
    }

    // The edit that imports `name` from `module`: into its import line when there is one, else a new line after the
    // imports (inside `module X {` for a module file); null when it is imported already
    private static (int Start, int End, string Text)? ImportEdit(string text, string module, string name)
    {
        Match existing = Regex.Match(text, @"(?m)^(\s*)import\s*\{([^}]*)\}\s*from\s+" + Regex.Escape(module) + @"\s*;");
        if (existing.Success)
        {
            string names = existing.Groups[2].Value;
            if (Regex.IsMatch(names, @"\b" + Regex.Escape(name) + @"\b")) return null;
            int close = existing.Index + existing.Value.IndexOf('}');
            int end = close;
            while (end > 0 && text[end - 1] == ' ') end--;
            return (end, end, (names.Trim().Length > 0 ? ", " : " ") + name + " ");
        }
        MatchCollection imports = Regex.Matches(text, @"(?m)^(\s*)import\s.*;[ \t]*$");
        if (imports.Count > 0)
        {
            Match last = imports[^1];
            int at = last.Index + last.Length;
            return (at, at, "\n" + last.Groups[1].Value.TrimStart('\n', '\r') + $"import {{ {name} }} from {module};");
        }
        Match moduleLine = Regex.Match(text, @"(?m)^\s*module\s+[\w.]+\s*\r?\n?\s*\{");
        if (moduleLine.Success)
        {
            int at = moduleLine.Index + moduleLine.Length;
            return (at, at, $"\n    import {{ {name} }} from {module};");
        }
        // A script: after its first comment lines
        int top = 0;
        while (top < text.Length && text.AsSpan(top).StartsWith("//")) top = text.IndexOf('\n', top) + 1;
        return (top, top, $"import {{ {name} }} from {module};\n");
    }

    /// <summary>A completion list being made: one item a name, each with its doc to come.</summary>
    private sealed class Items(Lines lines)
    {
        private readonly JsonArray _list = [];
        private readonly HashSet<string> _seen = new(StringComparer.Ordinal);

        public int Count => _list.Count;

        public bool Has(string label) => _seen.Contains(label);

        public void Symbol(Symbol symbol, string sort = "1", (string Module, (int Start, int End, string Text)? Edit)? import = null)
        {
            if (symbol.Name.Length == 0 || symbol.Name.StartsWith('$') || symbol.Name.StartsWith('<')) return;
            string detail = Describe.Signature(symbol);
            if (import is { } from) detail = $"(import from {from.Module}) " + detail;
            // What every value has (toString, equals, getHashCode...) goes after the type's own members
            if (symbol.Container is TypeSymbol { IsBuiltIn: true, Name: "any" }) sort = "8";
            JsonObject? item = Add(symbol.Name, Describe.CompletionKind(symbol), detail, () => Describe.Comment(symbol, Workspace.Text), sort: sort);
            // Beside the name, as an IDE shows it: `price(item: string)` then `int`, and where it comes from
            if (item != null)
            {
                (string? right, string? description) = symbol switch
                {
                    MethodSymbol method => ($"{(method.TypeParameters.Count > 0 ? "<" + string.Join(", ", method.TypeParameters.Select(t => t.Name)) + ">" : string.Empty)}({string.Join(", ", method.Parameters.Select(Describe.Parameter))})", method.ReturnType.ToString()),
                    FieldSymbol field => (null, field.Type.ToString()),
                    LocalSymbol local => (null, local.Type.ToString()),
                    ParameterSymbol parameter => (null, parameter.Type.ToString()),
                    EnumMemberSymbol member => (null, member.Container?.Name),
                    TypeSymbol type => (type.TypeParameters.Count > 0 ? "<" + string.Join(", ", type.TypeParameters.Select(t => t.Name)) + ">" : null, ModuleNameOf(type)),
                    _ => (null, null),
                };
                if (import is { } source) description = (description is null || description == source.Module ? string.Empty : description + "  ") + "import " + source.Module;
                var details = new JsonObject();
                if (right != null) details["detail"] = right;
                if (!string.IsNullOrEmpty(description)) details["description"] = description;
                if (details.Count > 0) item["labelDetails"] = details;
            }
            if (item != null && import is { Edit: { } edit })
            {
                item["additionalTextEdits"] = new JsonArray(new JsonObject { ["range"] = lines.Range(edit.Start, edit.End), ["newText"] = edit.Text });
            }
        }

        public JsonObject? Add(string label, int kind, string? detail, Func<string>? doc, string? insert = null, bool snippet = false,
            string sort = "1", string? filter = null, (int Start, int End)? replace = null)
        {
            if (!_seen.Add(label)) return null;
            var item = new JsonObject { ["label"] = label, ["kind"] = kind, ["sortText"] = sort + label };
            if (detail != null) item["detail"] = detail;
            if (filter != null) item["filterText"] = filter;
            if (insert != null) item["insertText"] = insert;
            if (snippet) item["insertTextFormat"] = 2;
            if (replace is { } range) item["textEdit"] = new JsonObject { ["range"] = lines.Range(range.Start, range.End), ["newText"] = insert ?? label };
            if (doc != null)
            {
                CompletionDocs.Add(doc);
                item["data"] = CompletionDocs.Count - 1;
            }
            _list.Add(item);
            return item;
        }

        public JsonObject Result(bool incomplete) => new() { ["isIncomplete"] = incomplete, ["items"] = _list };
    }
}
