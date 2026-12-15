using System.Collections.Concurrent;
using System.Text;
using System.Text.Json.Nodes;
using ASL;
using ASL.Semantics;
using ASL.Syntax;

namespace ASL.LanguageServer;

/// <summary>
/// ASL's language server: an editor runs it and speaks LSP with it over stdin and stdout. It compiles what the editor
/// shows with ASL's own compiler and answers with diagnostics as you type, hover (a name's declaration and its comment,
/// an expression's type), definitions, references, rename, the outline, workspace symbols, completion and signature help.
/// </summary>
internal static partial class Program
{
    private static readonly Rpc Rpc = new();
    private static readonly Workspace Workspace = new();
    private static readonly BlockingCollection<Action> Work = [];
    private static Timer? _publishing;
    private static readonly HashSet<string> Waiting = new(StringComparer.Ordinal);

    // The keywords the extension's snippets (Tools/vscode/snippets/asl.json) write out: listed once, by the snippet
    private static readonly HashSet<string> SnippetKeywords =
    [
        "class", "enum", "for", "foreach", "if", "import", "interface", "module", "operator", "struct", "switch", "throw", "try", "type",
    ];

    private static readonly string[] Keywords =
    [
        "function", "const", "let", "if", "else", "for", "foreach", "in", "while", "do", "return", "break", "continue", "switch",
        "case", "default", "class", "struct", "interface", "enum", "type", "module", "import", "from", "public", "private",
        "protected", "internal", "static", "abstract", "virtual", "override", "final", "async", "await", "new", "self", "super",
        "null", "true", "false", "try", "catch", "finally", "throw", "extends", "implements", "is", "as", "yield", "typeof",
        "any", "object", "int", "long", "float", "double", "bool", "string", "char", "byte", "void", "operator", "implicit", "explicit",
    ];

    private static int Main(string[] args)
    {
        // `asl-lsp --format file...`: each file formatted, written back with --write, else printed
        if (args.Length > 0 && args[0] == "--format")
        {
            bool write = args.Contains("--write");
            foreach (string file in args.Skip(1).Where(a => a != "--write"))
            {
                string text = File.ReadAllText(file);
                string made = Formatter.Format(text, 0, int.MaxValue);
                if (write) File.WriteAllText(file, made);
                else Console.Write(made);
            }
            return 0;
        }

        // Messages are read on this thread and handled one at a time on the worker, in order
        var worker = new Thread(() =>
        {
            foreach (Action job in Work.GetConsumingEnumerable())
            {
                try
                {
                    job();
                }
                catch (Exception failed)
                {
                    Rpc.Log("asl-lsp: " + failed);
                }
            }
        }) { IsBackground = true };
        worker.Start();

        while (Rpc.Read() is { } message)
        {
            if (message["method"]?.ToString() == "exit") break;
            Work.Add(() => Handle(message));
        }
        return 0;
    }

    private static void Handle(JsonObject message)
    {
        string method = message["method"]?.ToString() ?? string.Empty;
        JsonNode? id = message["id"];
        JsonObject p = message["params"] as JsonObject ?? new JsonObject();
        try
        {
            switch (method)
            {
                case "initialize":
                    Rpc.Respond(id, Initialize(p));
                    return;
                case "shutdown":
                    Rpc.Respond(id, null);
                    return;
                case "textDocument/didOpen":
                    Workspace.Open(PathOf(p["textDocument"]!["uri"]!), p["textDocument"]!["text"]!.ToString());
                    Publish(PathOf(p["textDocument"]!["uri"]!), now: true);
                    return;
                case "textDocument/didChange":
                    string changed = PathOf(p["textDocument"]!["uri"]!);
                    // Whole texts only (the server asks for them: textDocumentSync 1)
                    if (p["contentChanges"] is JsonArray changes && changes.Count > 0) Workspace.Open(changed, changes[^1]!["text"]!.ToString());
                    Publish(changed, now: false);
                    return;
                case "textDocument/didSave":
                    Workspace.Changed(PathOf(p["textDocument"]!["uri"]!));
                    Publish(PathOf(p["textDocument"]!["uri"]!), now: true);
                    return;
                case "textDocument/didClose":
                    Workspace.Close(PathOf(p["textDocument"]!["uri"]!));
                    return;
                case "workspace/didChangeWatchedFiles":
                    if (p["changes"] is JsonArray watched) foreach (JsonNode? each in watched) Workspace.Changed(PathOf(each!["uri"]!));
                    return;
                case "textDocument/hover":
                    Rpc.Respond(id, Hover(p));
                    return;
                case "textDocument/definition":
                    Rpc.Respond(id, Definition(p));
                    return;
                case "textDocument/codeLens":
                    Rpc.Respond(id, ModuleLens(p));
                    return;
                case "textDocument/references":
                    Rpc.Respond(id, References(p));
                    return;
                case "textDocument/prepareRename":
                    Rpc.Respond(id, PrepareRename(p));
                    return;
                case "textDocument/rename":
                    Rpc.Respond(id, Rename(p));
                    return;
                case "textDocument/documentHighlight":
                    Rpc.Respond(id, Highlights(p));
                    return;
                case "textDocument/documentSymbol":
                    Rpc.Respond(id, DocumentSymbols(p));
                    return;
                case "workspace/symbol":
                    Rpc.Respond(id, WorkspaceSymbols(p));
                    return;
                case "textDocument/completion":
                    Rpc.Respond(id, Completion(p));
                    return;
                case "completionItem/resolve":
                    Rpc.Respond(id, ResolveCompletion(p));
                    return;
                case "textDocument/signatureHelp":
                    Rpc.Respond(id, SignatureHelp(p));
                    return;
                case "textDocument/codeAction":
                    Rpc.Respond(id, CodeActions(p));
                    return;
                case "textDocument/onTypeFormatting":
                    Rpc.Respond(id, OnTypeFormatting(p));
                    return;
                case "textDocument/formatting":
                    Rpc.Respond(id, FormatRange(PathOf(p["textDocument"]!["uri"]!), 0, int.MaxValue, -1));
                    return;
                case "textDocument/rangeFormatting":
                    Rpc.Respond(id, FormatRange(PathOf(p["textDocument"]!["uri"]!), p["range"]!["start"]!["line"]!.GetValue<int>(), p["range"]!["end"]!["line"]!.GetValue<int>(), -1));
                    return;
                case "asl/dump":
                    // For finding what the index holds: a file's references and typed expressions
                    string dumped = PathOf(p["uri"]!);
                    Analysis analysis = Workspace.AnalysisOf(dumped);
                    Rpc.Respond(id, new JsonObject
                    {
                        ["failure"] = analysis.Failure,
                        ["references"] = new JsonArray(analysis.References.Where(r => r.Path == dumped).Select(r => (JsonNode)$"{r.Start}-{r.End} {r.Symbol.Kind} {r.Symbol.Name}{(r.IsDeclaration ? " (declared)" : "")}").ToArray()),
                        ["types"] = new JsonArray(analysis.Types.Where(t => t.Path == dumped).Select(t => (JsonNode)$"{t.Start}-{t.End} {t.Type}").ToArray()),
                    });
                    return;
                case "asl/aslx":
                    // A compiled file shown in the editor: its tables and code as text
                    Rpc.Respond(id, AslxOf(p["path"]!.GetValue<string>()));
                    return;
                default:
                    if (id != null) Rpc.Respond(id, null);
                    return;
            }
        }
        catch (Exception failed)
        {
            Rpc.Log($"asl-lsp: {method} failed: {failed}");
            if (id != null) Rpc.Fail(id, -32603, failed.Message);
        }
    }

    private static JsonObject Initialize(JsonObject p)
    {
        string? root = p["rootUri"] is JsonValue uri ? PathOf(uri) : p["rootPath"]?.ToString();
        Workspace.Root = root;
        Workspace.Start(p["initializationOptions"]?["libraryPath"]?.ToString());
        Rpc.Log("asl-lsp: the standard library is " + Workspace.LibraryFolder);
        return new JsonObject
        {
            ["capabilities"] = new JsonObject
            {
                ["textDocumentSync"] = new JsonObject { ["openClose"] = true, ["change"] = 1, ["save"] = true },
                ["hoverProvider"] = true,
                // The lint's fixes: a quick fix on each, organize imports (the unused taken out), fix all
                ["documentOnTypeFormattingProvider"] = new JsonObject { ["firstTriggerCharacter"] = "\n", ["moreTriggerCharacter"] = new JsonArray("}", ";") },
                ["documentFormattingProvider"] = true,
                ["documentRangeFormattingProvider"] = true,
                ["codeActionProvider"] = new JsonObject { ["codeActionKinds"] = new JsonArray("quickfix", "source.organizeImports", "source.fixAll") },
                ["definitionProvider"] = true,
                ["codeLensProvider"] = new JsonObject(),
                ["referencesProvider"] = true,
                ["renameProvider"] = new JsonObject { ["prepareProvider"] = true },
                ["documentHighlightProvider"] = true,
                ["documentSymbolProvider"] = true,
                ["workspaceSymbolProvider"] = true,
                ["completionProvider"] = new JsonObject { ["triggerCharacters"] = new JsonArray(".", "<", " "), ["resolveProvider"] = true, ["completionItem"] = new JsonObject { ["labelDetailsSupport"] = true } },
                ["signatureHelpProvider"] = new JsonObject { ["triggerCharacters"] = new JsonArray("(", ","), ["retriggerCharacters"] = new JsonArray(",") },
            },
            ["serverInfo"] = new JsonObject { ["name"] = "asl-lsp", ["version"] = "0.1.0" },
        };
    }

    // ---- diagnostics ----

    // A file changed: its project's diagnostics published, now or once typing pauses
    private static void Publish(string path, bool now)
    {
        lock (Waiting)
        {
            Waiting.Add(path);
        }
        if (now)
        {
            PublishWaiting();
            return;
        }
        _publishing?.Dispose();
        _publishing = new Timer(_ => Work.Add(PublishWaiting), null, 150, Timeout.Infinite);
    }

    private static void PublishWaiting()
    {
        string[] paths;
        lock (Waiting)
        {
            paths = [.. Waiting];
            Waiting.Clear();
        }
        foreach (string project in paths.Select(Workspace.ProjectOf).Distinct())
        {
            Analysis analysis = Workspace.Analyze(project);
            if (analysis.Failure != null)
            {
                Rpc.Log("asl-lsp: the compiler failed: " + analysis.Failure);
                continue;
            }
            foreach ((string file, List<Diagnostic> diagnostics) in analysis.Diagnostics)
            {
                Lines lines = Lines.Of(analysis.Files[file].Text);
                var list = new JsonArray();
                foreach (Diagnostic d in diagnostics)
                {
                    var made = new JsonObject
                    {
                        ["range"] = lines.Range(d.Span.Start, Math.Max(d.Span.End, d.Span.Start + 1)),
                        ["severity"] = d.Severity == Severity.Warning ? 2 : 1,
                        ["code"] = d.Number,
                        ["source"] = "asl",
                        ["message"] = d.Message + (d.Notes.Count > 0 ? "\n" + string.Join("\n", d.Notes.Where(n => n.Span.IsEmpty && n.File == null).Select(n => n.Message)) : string.Empty),
                    };
                    // What is never used or never reached: a warning (yellow) drawn faded too, tagged Unnecessary
                    if (d.Id is DiagId.UnusedLocal or DiagId.UnusedImport or DiagId.Unreachable or DiagId.UnusedPrivate)
                        made["tags"] = new JsonArray(1);
                    var related = new JsonArray();
                    foreach (Note note in d.Notes.Where(n => !n.Span.IsEmpty))
                    {
                        string where = note.File?.Name ?? file;
                        Lines noted = where == file ? lines : Lines.Of(Workspace.Text(where));
                        related.Add(new JsonObject { ["location"] = Location(where, noted.Range(note.Span.Start, note.Span.End)), ["message"] = note.Message });
                    }
                    if (related.Count > 0) made["relatedInformation"] = related;
                    list.Add(made);
                }
                Rpc.Notify("textDocument/publishDiagnostics", new JsonObject { ["uri"] = UriOf(file), ["diagnostics"] = list });
            }
        }
    }

    // ---- hover, definitions, references ----

    // A class in a className string: what it sets (its variants said, and a minus taking it away)
    private static JsonNode? TailwindHover(string text, int offset)
    {
        if (offset <= 0 || offset > text.Length) return null;
        int lineStart = text.LastIndexOf('\n', Math.Max(0, offset - 1)) + 1;
        string before = text[lineStart..offset];
        if (before.Count(c => c == '"') % 2 == 0) return null;
        int quote = lineStart + before.LastIndexOf('"');
        if (!Tailwind.IsClassString(text, quote)) return null;
        int start = offset, end = offset;
        while (start > quote + 1 && !char.IsWhiteSpace(text[start - 1])) start--;
        while (end < text.Length && text[end] != '"' && !char.IsWhiteSpace(text[end])) end++;
        string word = text[start..end];
        if (word.Length == 0) return null;
        string[] parts = word.Split(':');
        string name = parts[^1].TrimStart('!');
        bool negative = name.StartsWith('-');
        if (negative) name = name[1..];
        string opacity = string.Empty;
        Tailwind.Utility? found = Tailwind.All(Workspace.LibraryFolder).Cast<Tailwind.Utility?>().FirstOrDefault(u => u!.Value.Name == name);
        if (found == null && name.LastIndexOf('/') is var slash and > 0)
        {
            string bare = name[..slash];
            found = Tailwind.All(Workspace.LibraryFolder).Cast<Tailwind.Utility?>().FirstOrDefault(u => u!.Value.Name == bare && u.Value.Color != null);
            if (found != null) opacity = $" at {name[(slash + 1)..]}% opacity";
        }
        string said = found is { } utility ? "`" + utility.Sets + "`" + opacity + (negative ? " (taken away)" : string.Empty)
            : name.Contains('[') ? "an arbitrary value" : "not a class Tailwind knows here (Tailwind.check lists them)";
        var variants = parts[..^1].Select(v => Tailwind.Variants.FirstOrDefault(x => x.Name == v) is { Name: not null } known ? $"`{v}:` {known.Means}" : $"`{v}:` (not a variant here)").ToList();
        string value = $"**{word}** (Tailwind)\n\n{said}" + (variants.Count > 0 ? "\n\n" + string.Join("  \n", variants) : string.Empty);
        return new JsonObject
        {
            ["contents"] = new JsonObject { ["kind"] = "markdown", ["value"] = value },
            ["range"] = Lines.Of(text).Range(start, end),
        };
    }

    private static JsonNode? Hover(JsonObject p)
    {
        (string path, Analysis analysis, int offset) = At(p);
        if (TailwindHover(Workspace.Text(path), offset) is { } utility) return utility;
        // A prop in markup, or an option field passed to a call: its declaration's type and comment
        if (PropAt(analysis, path, offset) is { } prop)
        {
            string written = $"(property) {prop.Name}{(prop.Optional ? "?" : string.Empty)}: {prop.Type}";
            string doc = prop.Doc.Markdown();
            return new JsonObject
            {
                ["contents"] = new JsonObject { ["kind"] = "markdown", ["value"] = "```asl\n" + written + "\n```" + (doc.Length > 0 ? "\n\n" + doc : string.Empty) },
            };
        }
        if (PropertyAt(analysis, path, offset) is { } property)
        {
            string doc = DocComment.Above(property.File.Text, property.Member.KeySpan.Start).Markdown();
            return NameHover(analysis.Files[path], property.Use, property.Preview(), doc);
        }
        if (ReferenceAt(analysis, path, offset) is { } reference)
        {
            string doc = Describe.Comment(reference.Symbol, Workspace.Text);
            if (reference.Symbol is ModuleSymbol module)
            {
                int count = analysis.ModuleFiles(module.Name).Count;
                doc = count == 1 ? "1 file" : $"{count} files";
            }
            string signature = Describe.Signature(reference.Symbol);
            if (analysis.Objects.StyleSummary(reference.Symbol) is { } styles) signature += " = " + styles;
            return NameHover(analysis.Files[path], new Span(reference.Start, reference.End), signature, doc);
        }
        // No name: the innermost expression's type
        Typed? typed = analysis.Types.Where(t => t.Path == path && t.Start <= offset && offset < t.End).OrderBy(t => t.End - t.Start).Cast<Typed?>().FirstOrDefault();
        if (typed is { } found)
        {
            return new JsonObject
            {
                ["contents"] = new JsonObject { ["kind"] = "markdown", ["value"] = "```asl\n" + found.Type + "\n```" },
                ["range"] = Lines.Of(analysis.Files[path].Text).Range(found.Start, found.End),
            };
        }
        return null;
    }

    private static JsonObject NameHover(SourceFile file, Span span, string signature, string doc)
    {
        string text = "```asl\n" + signature + "\n```" + (doc.Length > 0 ? "\n\n" + doc : string.Empty);
        return new JsonObject
        {
            ["contents"] = new JsonObject { ["kind"] = "markdown", ["value"] = text },
            ["range"] = Lines.Of(file.Text).Range(span.Start, span.End),
        };
    }

    private static JsonNode? Definition(JsonObject p)
    {
        (string path, Analysis analysis, int offset) = At(p);
        if (PropAt(analysis, path, offset) is { } prop && prop.Path.Length > 0)
        {
            string declared = Workspace.Text(prop.Path);
            return Location(prop.Path, Lines.Of(declared).Range(prop.Start, prop.Start + prop.Name.Length));
        }
        if (PropertyAt(analysis, path, offset) is { } property)
        {
            Span key = property.Key;
            return Location(property.File.Name, Lines.Of(property.File.Text).Range(key.Start, key.End));
        }
        if (ReferenceAt(analysis, path, offset) is not { } reference) return null;
        if (reference.Symbol is ModuleSymbol module)
        {
            var locations = new JsonArray();
            foreach (ParsedFile part in analysis.ModuleFiles(module.Name))
                locations.Add(Location(part.File.Name, ModuleRange(part.File, part.Unit.ModuleSpan)));
            return locations;
        }
        return DeclarationOf(reference.Symbol);
    }

    // A single action on the declaration, even when the file has many imports. The picker
    // asks for definitions when clicked so changes in sibling files are included.
    private static JsonArray ModuleLens(JsonObject p)
    {
        string path = PathOf(p["textDocument"]!["uri"]!);
        Analysis analysis = Workspace.AnalysisOf(path);
        var result = new JsonArray();
        Reference header = analysis.References.FirstOrDefault(r => r.Path == path && r.IsDeclaration && r.Symbol is ModuleSymbol);
        if (header.Symbol is not ModuleSymbol module) return result;
        int count = analysis.ModuleFiles(module.Name).Count;
        if (count < 2) return result;
        JsonObject range = ModuleRange(analysis.Files[path], new Span(header.Start, header.End));
        result.Add(new JsonObject
        {
            ["range"] = range,
            ["command"] = new JsonObject
            {
                ["title"] = $"{count} files",
                ["command"] = "asl.showModuleFiles",
                ["arguments"] = new JsonArray(module.Name, UriOf(path), range["start"]!.DeepClone()),
            },
        });
        return result;
    }

    // The compiler has already indexed line starts. Avoid scanning every file's text on a
    // definition request for a large module. LSP positions are zero-based.
    private static JsonObject ModuleRange(SourceFile file, Span name)
    {
        JsonObject Position(int offset)
        {
            LineColumn point = file.PositionOf(offset);
            return new JsonObject { ["line"] = point.Line - 1, ["character"] = point.Column - 1 };
        }
        return new JsonObject { ["start"] = Position(name.Start), ["end"] = Position(name.End) };
    }

    // Where a symbol is declared: its name in its declaration
    private static JsonObject? DeclarationOf(Symbol symbol)
    {
        if (symbol.File is not { } file || symbol.Span.IsEmpty) return null;
        string path = file.Name;
        string text = File.Exists(path) || Workspace.Text(path).Length > 0 ? Workspace.Text(path) : file.Text;
        int at = Analysis.NameIn(text, symbol.Name, symbol.Span.Start, symbol.Span.End, []);
        int start = at >= 0 ? at : symbol.Span.Start;
        int end = at >= 0 ? at + symbol.Name.Length : symbol.Span.Start;
        return Location(path, Lines.Of(text).Range(start, end));
    }

    private static JsonNode References(JsonObject p)
    {
        (string path, Analysis analysis, int offset) = At(p);
        var list = new JsonArray();
        if (ReferenceAt(analysis, path, offset) is not { } reference) return list;
        bool declarations = p["context"]?["includeDeclaration"]?.GetValue<bool>() ?? true;
        foreach (Reference each in Uses(analysis, reference.Symbol).Where(r => declarations || !r.IsDeclaration))
        {
            list.Add(Location(each.Path, Lines.Of(Workspace.Text(each.Path)).Range(each.Start, each.End)));
        }
        // Declared outside the project (the library): its declaration too
        if (declarations && !Uses(analysis, reference.Symbol).Any(r => r.IsDeclaration) && DeclarationOf(reference.Symbol) is { } declared) list.Add(declared);
        return list;
    }

    private static JsonNode Highlights(JsonObject p)
    {
        (string path, Analysis analysis, int offset) = At(p);
        var list = new JsonArray();
        if (ReferenceAt(analysis, path, offset) is not { } reference) return list;
        Lines lines = Lines.Of(analysis.Files[path].Text);
        foreach (Reference each in Uses(analysis, reference.Symbol).Where(r => r.Path == path))
        {
            list.Add(new JsonObject { ["range"] = lines.Range(each.Start, each.End), ["kind"] = each.IsDeclaration ? 3 : 2 });
        }
        return list;
    }

    private static JsonNode? PrepareRename(JsonObject p)
    {
        (string path, Analysis analysis, int offset) = At(p);
        if (ReferenceAt(analysis, path, offset) is not { } reference) return null;
        if (!Renamable(analysis, reference.Symbol)) throw new InvalidOperationException($"'{reference.Symbol.Name}' is declared outside this project: it cannot be renamed here");
        return new JsonObject { ["range"] = Lines.Of(analysis.Files[path].Text).Range(reference.Start, reference.End), ["placeholder"] = reference.Symbol.Name };
    }

    // ---- a compiled file (.aslx) ----

    private static JsonObject AslxOf(string path)
    {
        try
        {
            byte[] bytes = File.ReadAllBytes(path);
            return new JsonObject { ["size"] = bytes.Length, ["text"] = ASL.Image.ASLX.Dump(bytes) };
        }
        catch (Exception e)
        {
            return new JsonObject { ["error"] = e.Message };
        }
    }

    // ---- the lint's fixes ----

    private static JsonNode CodeActions(JsonObject p)
    {
        string path = PathOf(p["textDocument"]!["uri"]!);
        string text = Workspace.Text(path);
        Lines lines = Lines.Of(text);
        int from = lines.Offset(p["range"]!["start"]!), to = lines.Offset(p["range"]!["end"]!);
        var only = p["context"]?["only"] is JsonArray kinds ? kinds.Select(k => k!.ToString()).ToHashSet() : null;
        bool Wants(string kind) => only == null || only.Any(k => kind == k || kind.StartsWith(k + ".", StringComparison.Ordinal));
        IReadOnlyList<Diagnostic> lint = ASLLint.Check(Path.GetFileName(path), text);
        var actions = new JsonArray();
        JsonObject Edit(string newText) => new()
        {
            ["changes"] = new JsonObject { [UriOf(path)] = new JsonArray(new JsonObject { ["range"] = lines.Range(0, text.Length), ["newText"] = newText }) },
        };
        JsonObject Edits(IEnumerable<TextEdit> edits)
        {
            var list = new JsonArray();
            foreach (TextEdit e in edits.Distinct()) list.Add(new JsonObject { ["range"] = lines.Range(e.Span.Start, e.Span.End), ["newText"] = e.Text });
            return new JsonObject { ["changes"] = new JsonObject { [UriOf(path)] = list } };
        }

        if (Wants("quickfix"))
            foreach (Diagnostic d in lint.Where(d => d.Fix.Count > 0 && d.Span.Start <= to && d.Span.End >= from))
            {
                string title = d.Id == DiagId.UnusedImport ? "Take out the unused import" : "Delete the unreachable code";
                actions.Add(new JsonObject { ["title"] = title, ["kind"] = "quickfix", ["isPreferred"] = true, ["edit"] = Edits(d.Fix) });
            }

        if (Wants("quickfix")) Generators(path, text, lines, from, to, actions);

        string organized = ASLLint.Fix(Path.GetFileName(path), text, "unused-import");
        if (Wants("source.organizeImports") && organized != text)
            actions.Add(new JsonObject { ["title"] = "Organize imports (take out the unused)", ["kind"] = "source.organizeImports", ["edit"] = Edit(organized) });
        string mended = ASLLint.Fix(Path.GetFileName(path), text);
        if (Wants("source.fixAll") && mended != text)
            actions.Add(new JsonObject { ["title"] = "Fix all the lint can fix", ["kind"] = "source.fixAll.asl", ["edit"] = Edit(mended) });
        return actions;
    }

    // ---- the fixes the compiler's errors ask for, as an IDE makes them ----

    // Implement an interface, implement abstract members, make a class abstract, import a name not imported
    private static void Generators(string path, string text, Lines lines, int from, int to, JsonArray actions)
    {
        Analysis analysis = Workspace.AnalysisOf(path);
        if (analysis.Compilation is not { } compilation) return;
        JsonObject Change(int start, int end, string newText) => new()
        {
            ["changes"] = new JsonObject { [UriOf(path)] = new JsonArray(new JsonObject { ["range"] = lines.Range(start, end), ["newText"] = newText }) },
        };
        void Offer(string title, JsonObject edit, bool preferred = false)
            => actions.Add(new JsonObject { ["title"] = title, ["kind"] = "quickfix", ["isPreferred"] = preferred, ["edit"] = edit });

        // The class the cursor is in or on
        foreach (TypeSymbol type in AllTypes(compilation).Where(t => t.File?.Name == path && t.AggregateKind is AggregateKind.Class or AggregateKind.Struct && !t.IsShape))
        {
            if (ClassBody(text, type) is not { } body || from < type.Span.Start || from > body.Close) continue;
            (List<(MethodSymbol Member, Dictionary<string, string> Args)> faces, List<MethodSymbol> abstracts) = Missing(type);
            string classIndent = IndentAt(text, type.Span.Start);
            string indent = classIndent + "    ";
            int insertFrom = body.Close;
            while (insertFrom > body.Open + 1 && char.IsWhiteSpace(text[insertFrom - 1])) insertFrom--;
            string Insert(IEnumerable<string> members)
                => (insertFrom == body.Open + 1 ? "\n" : "\n\n") + string.Join("\n\n", members) + "\n" + classIndent;

            if (faces.Count > 0)
            {
                IEnumerable<string> members = Stubs(faces.Select(f => (f.Member, f.Args, string.Empty)), indent);
                string names = string.Join(", ", faces.Select(f => f.Member.Container?.Name).Distinct());
                Offer($"Implement interface {names}", Change(insertFrom, body.Close, Insert(members)), preferred: true);
            }
            if (abstracts.Count > 0)
            {
                IEnumerable<string> members = Stubs(abstracts.Select(m => (m, ArgsOf(type, (TypeSymbol)m.Container!), "override ")), indent);
                Offer("Implement abstract members", Change(insertFrom, body.Close, Insert(members)), preferred: faces.Count == 0);
                if ((type.Modifiers & Modifier.Abstract) == 0 && System.Text.RegularExpressions.Regex.Match(text[..Math.Min(text.Length, type.Span.End)], @"\b(class)\s+" + System.Text.RegularExpressions.Regex.Escape(type.Name) + @"\b(?![\s\S]*\bclass\s+" + System.Text.RegularExpressions.Regex.Escape(type.Name) + @"\b)") is { Success: true } header)
                    Offer($"Make '{type.Name}' abstract", Change(header.Index, header.Index, "abstract "));
            }
            if (faces.Count > 0 && abstracts.Count > 0)
            {
                IEnumerable<string> all = Stubs(faces.Select(f => (f.Member, f.Args, string.Empty)).Concat(abstracts.Select(m => (m, ArgsOf(type, (TypeSymbol)m.Container!), "override "))), indent);
                Offer("Implement all missing members", Change(insertFrom, body.Close, Insert(all)));
            }
        }

        // A body on an interface's method: the method as an interface writes it, ended with ';'
        if (analysis.Diagnostics.TryGetValue(path, out List<Diagnostic>? bodies))
        {
            foreach (Diagnostic d in bodies.Where(d => d.Id == DiagId.BodyInInterface && d.Span.Start <= to && d.Span.End >= from))
            {
                if (Braces(text, d.Span.End) is not { } body) continue;
                int start = body.Open;
                while (start > d.Span.End && char.IsWhiteSpace(text[start - 1])) start--;
                Offer("Remove the body (an interface names the method, its classes write it)", Change(start, body.Close + 1, ";"), preferred: true);
            }
        }

        // A name not in scope that a module has: its import
        if (analysis.Diagnostics.TryGetValue(path, out List<Diagnostic>? found))
        {
            foreach (Diagnostic d in found.Where(d => d.Id == DiagId.UnknownName && d.Span.Start <= to && d.Span.End >= from))
            {
                if (System.Text.RegularExpressions.Regex.Match(d.Message, "'([A-Za-z_]\\w*)'") is not { Success: true } quoted) continue;
                string name = quoted.Groups[1].Value;
                foreach ((string module, Symbol _) in LibraryNames(analysis).Where(n => n.Symbol.Name == name).DistinctBy(n => n.Module))
                    if (ImportEdit(text, module, name) is { } edit) Offer($"Import '{name}' from {module}", Change(edit.Start, edit.End, edit.Text), preferred: true);
                foreach (TypeSymbol type in Types(analysis).Where(t => t.Name == name))
                    if (TypeImport(text, type) is { Module: var module, Edit: { } edit }) Offer($"Import '{name}' from {module}", Change(edit.Start, edit.End, edit.Text), preferred: true);
            }
        }
    }

    private static IEnumerable<TypeSymbol> AllTypes(Compilation compilation)
    {
        var pending = new Stack<TypeSymbol>(compilation.Modules.Values.SelectMany(m => m.Types));
        while (pending.Count > 0)
        {
            TypeSymbol type = pending.Pop();
            yield return type;
            foreach (TypeSymbol nested in type.Members.OfType<TypeSymbol>()) pending.Push(nested);
        }
    }

    // What a class leaves out: its interfaces' members (with what their type parameters stand for) and its bases' abstract
    // methods, the compiler's own rule (a body of the name and parameter count somewhere in the class or above it)
    private static (List<(MethodSymbol Member, Dictionary<string, string> Args)> Faces, List<MethodSymbol> Abstracts) Missing(TypeSymbol type)
    {
        var chain = new List<TypeSymbol>();
        for (TypeSymbol? at = type; at != null && !chain.Contains(at); at = at.BaseSymbol) chain.Add(at);
        bool HasBody(MethodSymbol wanted) => chain.Any(level => level.Members.OfType<MethodSymbol>().Any(m =>
            m.Name == wanted.Name && m.Parameters.Count == wanted.Parameters.Count && m.IsPropertySet == wanted.IsPropertySet && (m.Modifiers & Modifier.Abstract) == 0));

        var abstracts = chain.Skip(1).SelectMany(level => level.Members.OfType<MethodSymbol>().Where(m => (m.Modifiers & Modifier.Abstract) != 0 && !HasBody(m)))
            .DistinctBy(m => (m.Name, m.Parameters.Count)).ToList();
        var faces = new List<(MethodSymbol, Dictionary<string, string>)>();
        var seen = new HashSet<TypeSymbol>();
        var pending = new Stack<ASLType>(chain.SelectMany(level => level.Interfaces));
        while (pending.Count > 0)
        {
            if (pending.Pop() is not AggregateType { Definition: { AggregateKind: AggregateKind.Interface } face } used || !seen.Add(face)) continue;
            var args = new Dictionary<string, string>();
            for (int i = 0; i < face.TypeParameters.Count && i < used.TypeArguments.Count; i++) args[face.TypeParameters[i].Name] = used.TypeArguments[i].ToString();
            foreach (MethodSymbol member in face.Members.OfType<MethodSymbol>().Where(m => !m.IsStatic && !HasBody(m) && m.Kind == ASL.Semantics.SymbolKind.Method))
                if (!faces.Any(f => f.Item1.Name == member.Name && f.Item1.Parameters.Count == member.Parameters.Count && f.Item1.IsPropertySet == member.IsPropertySet)) faces.Add((member, args));
            foreach (ASLType inherited in face.Interfaces) pending.Push(inherited);
        }
        return (faces, abstracts);
    }

    // What a base's type parameters stand for in a class: `class Pack extends Box<int>` makes Box's T int
    private static Dictionary<string, string> ArgsOf(TypeSymbol type, TypeSymbol owner)
    {
        var args = new Dictionary<string, string>();
        for (TypeSymbol? at = type; at != null; at = at.BaseSymbol)
        {
            if (at.BaseType is AggregateType { } baseType && ReferenceEquals(baseType.Definition.InstantiatedFrom ?? baseType.Definition, owner))
            {
                for (int i = 0; i < owner.TypeParameters.Count && i < baseType.TypeArguments.Count; i++) args[owner.TypeParameters[i].Name] = baseType.TypeArguments[i].ToString();
                break;
            }
        }
        return args;
    }

    // The members as written: a method with a body that throws, a property with its accessors
    private static IEnumerable<string> Stubs(IEnumerable<(MethodSymbol Member, Dictionary<string, string> Args, string Override)> members, string indent)
    {
        string Of(ASLType type, Dictionary<string, string> args)
            => System.Text.RegularExpressions.Regex.Replace(type.ToString(), @"\b[A-Za-z_]\w*\b", m => args.TryGetValue(m.Value, out string? to) ? to : m.Value);
        var done = new HashSet<string>();
        foreach (IGrouping<string, (MethodSymbol Member, Dictionary<string, string> Args, string Override)> group in members.GroupBy(m => m.Member.IsPropertyGet || m.Member.IsPropertySet ? "property " + m.Member.Name : m.Member.Name + "/" + m.Member.Parameters.Count + "/" + Guid.NewGuid()))
        {
            (MethodSymbol first, Dictionary<string, string> args, string over) = group.First();
            string access = (first.Modifiers & Modifier.Protected) != 0 ? "protected" : "public";
            if (first.IsPropertyGet || first.IsPropertySet)
            {
                if (!done.Add(first.Name)) continue;
                MethodSymbol? get = group.Select(g => g.Member).FirstOrDefault(m => m.IsPropertyGet);
                bool set = group.Any(g => g.Member.IsPropertySet);
                ASLType propertyType = get?.ReturnType ?? first.Parameters[^1].Type;
                yield return $"{indent}{access} {over}{first.Name}: {Of(propertyType, args)} {{ {(get != null ? "get; " : string.Empty)}{(set ? "set; " : string.Empty)}}}";
                continue;
            }
            string typeParameters = first.TypeParameters.Count > 0 ? "<" + string.Join(", ", first.TypeParameters.Select(t => t.Name)) + ">" : string.Empty;
            string parameters = string.Join(", ", first.Parameters.Select(p => $"{(p.IsVarargs ? "..." : string.Empty)}{p.Name}: {Of(p.Type, args)}"));
            string returns = first.ReturnType.IsVoid ? string.Empty : ": " + Of(first.ReturnType, args);
            string async = (first.Modifiers & Modifier.Async) != 0 ? "async " : string.Empty;
            yield return $"{indent}{access} {over}{async}function {first.Name}{typeParameters}({parameters}){returns}\n{indent}{{\n{indent}    throw new NotImplementedException();\n{indent}}}";
        }
    }

    // A class's braces: the '{' after its name and the '}' that closes it (strings and comments skipped)
    private static (int Open, int Close)? ClassBody(string text, TypeSymbol type) => Braces(text, type.Span.End);

    // The first '{' from a place, and the '}' that closes it (strings and comments skipped)
    private static (int Open, int Close)? Braces(string text, int open)
    {
        while (open < text.Length && text[open] != '{' && text[open] != ';') open++;
        if (open >= text.Length || text[open] != '{') return null;
        int depth = 0;
        for (int i = open; i < text.Length; i++)
        {
            char c = text[i];
            if (c == '/' && i + 1 < text.Length && text[i + 1] == '/') { i = text.IndexOf('\n', i); if (i < 0) return null; continue; }
            if (c == '/' && i + 1 < text.Length && text[i + 1] == '*') { i = text.IndexOf("*/", i + 2, StringComparison.Ordinal); if (i < 0) return null; i++; continue; }
            if (c is '"' or '\'')
            {
                for (i++; i < text.Length && text[i] != c && text[i] != '\n'; i++) if (text[i] == '\\') i++;
                continue;
            }
            if (c == '{') depth++;
            else if (c == '}' && --depth == 0) return (open, i);
        }
        return null;
    }

    private static string IndentAt(string text, int at)
    {
        int lineStart = text.LastIndexOf('\n', Math.Max(0, at - 1)) + 1;
        int i = lineStart;
        while (i < text.Length && text[i] is ' ' or '\t') i++;
        return text[lineStart..i];
    }

    // Formatting as it is typed, as Visual Studio does: Enter lays out the line left and the new one (a header's '{' put
    // on its own line), '}' the block it closes, ';' its line
    private static JsonNode OnTypeFormatting(JsonObject p)
    {
        string path = PathOf(p["textDocument"]!["uri"]!);
        string text = Workspace.Text(path);
        int line = p["position"]!["line"]!.GetValue<int>();
        string typed = p["ch"]?.GetValue<string>() ?? "\n";
        return typed switch
        {
            "\n" => FormatRange(path, Math.Max(0, line - 1), line, line),
            "}" when Formatter.OpenedAt(text, line) is var open and >= 0 => FormatRange(path, open, line, -1),
            _ => FormatRange(path, line, line, -1),
        };
    }

    // The lines from..to formatted: one edit for them, none when they are already as they should be
    private static JsonNode FormatRange(string path, int from, int to, int keepIndent)
    {
        string text = Workspace.Text(path);
        string[] lines = text.Replace("\r\n", "\n").Split('\n');
        to = Math.Min(to, lines.Length - 1);
        if (from > to) return new JsonArray();
        string newline = text.Contains("\r\n") ? "\r\n" : "\n";
        string was = string.Join(newline, lines[from..(to + 1)]);
        string made = Formatter.Format(text, from, to, keepIndent);
        if (made == was) return new JsonArray();
        var range = new JsonObject
        {
            ["start"] = new JsonObject { ["line"] = from, ["character"] = 0 },
            ["end"] = new JsonObject { ["line"] = to, ["character"] = lines[to].TrimEnd('\r').Length },
        };
        return new JsonArray(new JsonObject { ["range"] = range, ["newText"] = made });
    }

    private static JsonNode? Rename(JsonObject p)
    {
        (string path, Analysis analysis, int offset) = At(p);
        string name = p["newName"]!.ToString();
        if (ReferenceAt(analysis, path, offset) is not { } reference) return null;
        if (!Renamable(analysis, reference.Symbol)) throw new InvalidOperationException($"'{reference.Symbol.Name}' is declared outside this project");
        var changes = new JsonObject();
        foreach (IGrouping<string, Reference> file in Uses(analysis, reference.Symbol).GroupBy(r => r.Path))
        {
            Lines lines = Lines.Of(Workspace.Text(file.Key));
            var edits = new JsonArray();
            foreach (Reference each in file.DistinctBy(r => r.Start)) edits.Add(new JsonObject { ["range"] = lines.Range(each.Start, each.End), ["newText"] = name });
            changes[UriOf(file.Key)] = edits;
        }
        return new JsonObject { ["changes"] = changes };
    }

    private static bool Renamable(Analysis analysis, Symbol symbol) => symbol.File is { } file && analysis.Files.ContainsKey(file.Name);

    private static IEnumerable<Reference> Uses(Analysis analysis, Symbol symbol)
        => analysis.References.Where(r => ReferenceEquals(r.Symbol, symbol) || Same(r.Symbol, symbol)).DistinctBy(r => (r.Path, r.Start));

    // Two symbols for one declaration (a type found again by its name): the same name, file and place
    private static bool Same(Symbol a, Symbol b)
        => a.Kind == b.Kind && a.Name == b.Name && a.Span == b.Span && a.File?.Name == b.File?.Name && !a.Span.IsEmpty;

    // ---- the outline and symbols ----

    private static JsonNode DocumentSymbols(JsonObject p)
    {
        string path = PathOf(p["textDocument"]!["uri"]!);
        Analysis analysis = Workspace.AnalysisOf(path);
        var list = new JsonArray();
        if (!analysis.Files.TryGetValue(path, out SourceFile? file)) return list;
        Lines lines = Lines.Of(file.Text);
        List<Reference> declared = analysis.References.Where(r => r.Path == path && r.IsDeclaration && r.Symbol is not LocalSymbol and not ParameterSymbol).ToList();
        foreach (Reference top in declared.Where(r => r.Symbol is TypeSymbol || r.Symbol.Container is not TypeSymbol || Compilation.IsLooseHolder((TypeSymbol)r.Symbol.Container)))
        {
            if (top.Symbol is TypeSymbol holder && Compilation.IsLooseHolder(holder)) continue;
            JsonObject made = Outline(top, lines);
            if (top.Symbol is TypeSymbol type)
            {
                var children = new JsonArray();
                foreach (Reference member in declared.Where(r => ReferenceEquals(r.Symbol.Container, type))) children.Add(Outline(member, lines));
                made["children"] = children;
            }
            list.Add(made);
        }
        return list;
    }

    private static JsonObject Outline(Reference reference, Lines lines)
    {
        Symbol symbol = reference.Symbol;
        int start = Math.Min(symbol.Span.Start, reference.Start), end = Math.Max(symbol.Span.End, reference.End);
        return new JsonObject
        {
            ["name"] = symbol.Name,
            ["detail"] = Describe.Detail(symbol),
            ["kind"] = Describe.SymbolKind(symbol),
            ["range"] = lines.Range(start, end),
            ["selectionRange"] = lines.Range(reference.Start, reference.End),
        };
    }

    private static JsonNode WorkspaceSymbols(JsonObject p)
    {
        string query = p["query"]?.ToString() ?? string.Empty;
        var list = new JsonArray();
        foreach (Analysis analysis in Workspace.All)
        {
            foreach (Reference r in analysis.References.Where(r => r.IsDeclaration && r.Symbol is not LocalSymbol and not ParameterSymbol
                && r.Symbol.Name.Contains(query, StringComparison.OrdinalIgnoreCase)).Take(500))
            {
                list.Add(new JsonObject
                {
                    ["name"] = r.Symbol.Name,
                    ["kind"] = Describe.SymbolKind(r.Symbol),
                    ["containerName"] = r.Symbol.Container?.Name,
                    ["location"] = Location(r.Path, Lines.Of(Workspace.Text(r.Path)).Range(r.Start, r.End)),
                });
            }
        }
        return list;
    }

    // ---- completion (Program.Completion.cs) ----

    // What can follow `receiver.`: an expression's members, a type's statics, a module's contents
    private static IEnumerable<Symbol> MembersBefore(Analysis analysis, string path, int dot)
    {
        string source = Workspace.Text(path);
        string module = ModuleOfFile(source);
        Reference? named = analysis.References.Where(r => r.Path == path && r.End == dot).Cast<Reference?>().FirstOrDefault();
        TypeSymbol? inside = analysis.Methods.Where(m => m.Path == path && m.Span.Start <= dot && dot <= m.Span.End)
            .OrderBy(m => m.Span.Length).Select(m => m.Method.Container as TypeSymbol).FirstOrDefault();
        (int wordStart, int wordEnd) = WordAt(source, dot);
        string word = wordEnd == dot && wordEnd > wordStart ? source[wordStart..wordEnd] : string.Empty;

        // `int.parse`, `string.format`: a keyword's statics are its library holder's (`String.format` too)
        if (KeywordHolder(analysis, word) is { } holder) return MembersOf(holder, statics: true, inside, module);
        if (named is { Symbol: TypeSymbol type })
        {
            if (type.IsBuiltIn && type.Name == "String" && KeywordHolder(analysis, "string") is { } strings) return MembersOf(strings, statics: true, inside, module);
            return MembersOf(type, statics: true, inside, module);
        }
        if (named is { Symbol: ModuleSymbol namedModule }) return ModuleContents(analysis, namedModule.Name, module);

        // A type by its name, imported or not yet (`Debug.` with no import: its statics, the import added when one is chosen)
        if (named is null && word.Length > 0 && char.IsUpper(word[0]) && TypeNamed(analysis, word) is { } typeByName
            && (wordStart == 0 || source[wordStart - 1] != '.'))
            return MembersOf(typeByName, statics: true, inside, module);
        Typed? typed = analysis.Types.Where(t => t.Path == path && t.End == dot).OrderByDescending(t => t.End - t.Start).Cast<Typed?>().FirstOrDefault();
        if (typed is { } found) return ValueMembers(analysis, found.Type, inside, module);

        // The line being written does not compile, so what is before the dot was never typed: compiled again with that
        // line replaced by `let __probe = <what is before the dot>;`, whose type is the answer (Roslyn completes so too)
        if (ExpressionStart(source, dot) is int exprStart && exprStart < dot)
        {
            int lineStart = source.LastIndexOf('\n', Math.Max(0, dot - 1)) + 1;
            int lineEnd = source.IndexOf('\n', dot);
            if (lineEnd < 0) lineEnd = source.Length;
            if (exprStart >= lineStart)
            {
                string probe = "let __probe = " + source[exprStart..dot] + "; __probe = __probe;";
                Analysis again = Workspace.AnalyzeWith(path, source[..lineStart] + probe + source[lineEnd..]);
                Symbol? probed = again.Methods.SelectMany(m => m.Locals).FirstOrDefault(l => l.Name == "__probe")
                    ?? again.References.Where(r => r.Path == path && r.IsDeclaration && r.Symbol.Name == "__probe").Select(r => r.Symbol).FirstOrDefault();
                ASLType? probedType = probed switch { LocalSymbol l => l.Type, FieldSymbol f => f.Type, _ => null };
                if (probedType is { IsError: false }) return ValueMembers(again, probedType, inside, module);
            }
        }

        // Not in the tree (the line has an error): the word before the dot means what it meant last before it
        if (word.Length > 0 && SameNameBefore(analysis, path, word, wordStart) is { } known)
        {
            if (known.Symbol is TypeSymbol knownType) return MembersOf(knownType, statics: true, inside, module);
            if (known.Symbol is ModuleSymbol knownModule) return ModuleContents(analysis, knownModule.Name, module);
            ASLType? valueType = known.Symbol switch
            {
                LocalSymbol local => local.Type,
                ParameterSymbol parameter => parameter.Type,
                FieldSymbol field => field.Type,
                MethodSymbol method => method.ReturnType,
                _ => null,
            };
            if (valueType != null) return ValueMembers(analysis, valueType, inside, module);
        }

        // After a bracket or a literal: `(bonus + 5).`, `list[0].`, `"text".`: what is inside, as typed, or what every
        // value has; never the module's contents
        char before = dot > 0 ? source[dot - 1] : ' ';
        if (before is ')' or ']' or '"' or '\'')
        {
            if (before is '"' or '\'') return ValueMembers(analysis, before == '"' ? analysis.Compilation!.Types.String : analysis.Compilation!.Types.Char, inside, module);
            int open = Matching(source, dot - 1);
            if (open >= 0)
            {
                Typed? innerTyped = analysis.Types.Where(t => t.Path == path && t.Start > open && t.End < dot).OrderByDescending(t => t.End - t.Start).Cast<Typed?>().FirstOrDefault();
                if (before == ')' && innerTyped is { } inner) return ValueMembers(analysis, inner.Type, inside, module);
                if (before == ']' && analysis.Types.Where(t => t.Path == path && t.End == open).OrderByDescending(t => t.End - t.Start).Cast<Typed?>().FirstOrDefault() is { Type: ArrayType array }) return ValueMembers(analysis, array.Element, inside, module);
            }
            return ValueMembers(analysis, analysis.Compilation!.Types.Any, inside, module);
        }

        // A dotted module name being written (React.Na...): the modules below it
        int start = dot;
        while (start > 0 && (Analysis.IsWord(source[start - 1]) || source[start - 1] == '.')) start--;
        string prefix = source[start..dot];
        return ModuleContents(analysis, prefix, module);
    }

    // Where the expression that ends at a dot starts: back over names, dots, calls, indexes, brackets and strings
    // (`items.first()`, `(bonus + 5)`, `list[0].name`, `"text"`)
    private static int ExpressionStart(string source, int dot)
    {
        int i = dot - 1;
        while (i >= 0)
        {
            char c = source[i];
            if (c is ')' or ']')
            {
                int open = Matching(source, i);
                if (open < 0) return dot;
                i = open - 1;
                continue;
            }
            if (c == '"')
            {
                int quote = source.LastIndexOf('"', Math.Max(0, i - 1));
                if (quote < 0) return dot;
                i = quote - 1;
                if (i >= 0 && source[i] is '$' or '@') i--;
            }
            else if (Analysis.IsWord(c))
            {
                while (i >= 0 && Analysis.IsWord(source[i])) i--;
            }
            else return i + 1;

            // A chain goes on through a dot (`a.b`, `a?.b`) or into a call's or index's name (`first()`, `items[0]`)
            if (i >= 0 && source[i] == '.' ) { i--; if (i >= 0 && source[i] == '?') i--; continue; }
            if (i >= 0 && source[i] is ')' or ']' && source[i + 1] is '(' or '[') continue;
            return i + 1;
        }
        return 0;
    }

    // The type of the expression that ends at a dot: itself, or, for `(...)`, what is inside the brackets (they are not
    // an expression of their own)
    private static ASLType? TypedBefore(Analysis analysis, string path, string source, int dot)
    {
        if (analysis.Types.Where(t => t.Path == path && t.End == dot).OrderByDescending(t => t.End - t.Start).Cast<Typed?>().FirstOrDefault() is { } whole) return whole.Type;
        if (dot > 0 && source[dot - 1] == ')' && Matching(source, dot - 1) is int open && open >= 0
            && analysis.Types.Where(t => t.Path == path && t.Start > open && t.End < dot).OrderByDescending(t => t.End - t.Start).Cast<Typed?>().FirstOrDefault() is { } inner)
            return inner.Type;
        return null;
    }

    // The '(' or '[' a ')' or ']' at `close` closes, or -1
    private static int Matching(string text, int close)
    {
        char closing = text[close], opening = closing == ')' ? '(' : '[';
        int depth = 0;
        for (int i = close; i >= 0; i--)
        {
            if (text[i] == closing) depth++;
            else if (text[i] == opening && --depth == 0) return i;
            else if (text[i] is ';' or '{' or '}') return -1;
        }
        return -1;
    }

    // A type the project or the library declares, by its simple name
    private static TypeSymbol? TypeNamed(Analysis analysis, string name)
        => Types(analysis).FirstOrDefault(t => t.Name == name && (t.Modifiers & Modifier.Private) == 0);

    // What a value of a type has: its type's members; a string's and an array's `length` and the helpers the compiler
    // lets them call as their own (`text.padStart(3, "0")` is System.Texts's, `items.map(f)` System.Arrays's); and
    // what every value has (`toString`, `equals`...)
    private static IEnumerable<Symbol> ValueMembers(Analysis analysis, ASLType type, TypeSymbol? inside, string module)
    {
        var all = new List<Symbol>();
        if (TypeOf(analysis, type) is { } definition) all.AddRange(MembersOf(definition, statics: false, inside, module));
        if (analysis.Compilation is not { } compilation) return all;
        ASLType bare = type is NullableType nullable ? nullable.Element : type;
        string? helpers = bare switch
        {
            ArrayType => "System.Arrays",
            AggregateType { Definition: { IsBuiltIn: true, Name: "Type" } } => "System.Types",
            _ when bare.Kind == TypeKind.String => "System.Texts",
            _ => null,
        };
        if (bare is ArrayType || bare.Kind == TypeKind.String) all.Add(new FieldSymbol("length", compilation.Types.Int) { Modifiers = Modifier.Public });
        if (helpers != null && compilation.FindType(helpers) is { } holder)
            all.AddRange(holder.Members.OfType<MethodSymbol>().Where(m => (m.Modifiers & Modifier.Static) != 0 && (m.Modifiers & Modifier.Public) != 0 && m.Parameters.Count > 0));
        if (compilation.BuiltInTypes.TryGetValue("any", out TypeSymbol? root)) all.AddRange(root.Members.OfType<MethodSymbol>());
        return all;
    }

    // The library class holding a keyword's statics: `int.parse` is System.Int's, `string.format` System.Text.Strings's
    private static TypeSymbol? KeywordHolder(Analysis analysis, string keyword)
    {
        string? holder = keyword switch
        {
            "int" => "System.Int",
            "long" => "System.Long",
            "double" => "System.Double",
            "float" => "System.Float",
            "bool" => "System.Bool",
            "char" => "System.Char",
            "string" or "String" => "System.Text.Strings",
            _ => null,
        };
        return holder == null ? null : analysis.Compilation?.FindType(holder);
    }

    // The module a file declares (`module Game.Shop`), "" for a script
    private static string ModuleOfFile(string text)
        => System.Text.RegularExpressions.Regex.Match(text, @"(?m)^\s*module\s+([\w.]+)") is { Success: true } m ? m.Groups[1].Value : string.Empty;

    private static string RootOf(string module) => module.Split('.')[0];

    // Whether code in `module` (inside the type `inside`, if any) may name a member: as the compiler decides it
    private static bool Reachable(Symbol member, TypeSymbol owner, TypeSymbol? inside, string module)
    {
        if (member is EnumMemberSymbol || (member.Modifiers & Modifier.Public) != 0) return true;
        string theirs = owner.Container is ModuleSymbol own ? own.QualifiedName : ModuleNameOf(owner);
        if (Compilation.IsLooseHolder(owner))
        {
            return (member.Modifiers & Modifier.Internal) != 0 ? RootOf(theirs) == RootOf(module) : theirs == module;
        }
        bool within = false, derives = false;
        for (TypeSymbol? at = inside; at != null; at = at.Container as TypeSymbol) within |= ReferenceEquals(at, owner);
        for (TypeSymbol? at = inside; at != null; at = at.BaseSymbol) derives |= ReferenceEquals(at, owner) || ReferenceEquals(at.InstantiatedFrom, owner);
        if ((member.Modifiers & Modifier.Private) != 0) return within;
        if ((member.Modifiers & Modifier.Protected) != 0) return within || derives;
        if ((member.Modifiers & Modifier.Internal) != 0) return theirs == module;
        return false;
    }

    private static string ModuleNameOf(Symbol symbol)
    {
        for (Symbol? at = symbol; at != null; at = at.Container) if (at is ModuleSymbol m) return m.QualifiedName;
        return string.Empty;
    }

    private static IEnumerable<Symbol> ModuleContents(Analysis analysis, string name, string from = "")
    {
        if (analysis.Compilation is not { } compilation) yield break;
        IEnumerable<KeyValuePair<string, ModuleSymbol>> modules = compilation.Modules.Concat(compilation.Library?.Modules ?? new Dictionary<string, ModuleSymbol>());
        foreach ((string key, ModuleSymbol module) in modules)
        {
            if (key == name)
            {
                foreach (TypeSymbol type in module.Types)
                {
                    if (Compilation.IsLooseHolder(type)) { foreach (Symbol member in type.Members.Where(m => Reachable(m, type, null, from))) yield return member; }
                    else if ((type.Modifiers & Modifier.Private) == 0 && (type.Modifiers & Modifier.Internal) == 0 || ModuleNameOf(type) == from) yield return type;
                }
            }
            else if (key.StartsWith(name + ".", StringComparison.Ordinal))
            {
                string next = key[(name.Length + 1)..].Split('.')[0];
                yield return new ModuleSymbol(next);
            }
        }
    }

    // A type's members, its bases' too; statics only, or everything
    private static IEnumerable<Symbol> MembersOf(TypeSymbol type, bool statics, TypeSymbol? inside = null, string? module = null)
    {
        module ??= inside != null ? ModuleNameOf(inside) : string.Empty;
        var seen = new HashSet<TypeSymbol>();
        for (TypeSymbol? at = type; at != null && seen.Add(at); at = at.BaseSymbol)
        {
            foreach (Symbol member in at.Members)
            {
                if (member.Kind is ASL.Semantics.SymbolKind.Constructor or ASL.Semantics.SymbolKind.Operator or ASL.Semantics.SymbolKind.Conversion) continue;
                if (member.Name.StartsWith('$') || member.Name.StartsWith('<')) continue;
                bool isStatic = (member.Modifiers & Modifier.Static) != 0 || member is EnumMemberSymbol || member is TypeSymbol;
                if (statics == isStatic && Reachable(member, at.InstantiatedFrom ?? at, inside, module)) yield return member;
            }
        }
    }

    // The type whose members a value of `type` has: its own, or the library's for string, arrays and the numbers
    private static TypeSymbol? TypeOf(Analysis analysis, ASLType type)
    {
        if (type is AggregateType aggregate) return aggregate.Definition.InstantiatedFrom ?? aggregate.Definition;
        if (analysis.Compilation is not { } compilation) return null;
        string? name = type switch
        {
            ArrayType => "Array",
            NullableType nullable => TypeOf(analysis, nullable.Element)?.Name,
            _ => type.ToString() switch
            {
                "string" => "String",
                "int" => "Int",
                "long" => "Long",
                "double" => "Double",
                "float" => "Float",
                "bool" => "Bool",
                "char" => "Char",
                _ => null,
            },
        };
        return name == null ? null : compilation.FindType(name) ?? compilation.FindType("System." + name);
    }

    // ---- signature help ----

    private static JsonNode? SignatureHelp(JsonObject p)
    {
        string path = PathOf(p["textDocument"]!["uri"]!);
        string text = Workspace.Text(path);
        int offset = Lines.Of(text).Offset(p["position"]!);
        // The open call around the position: its "(" and how many commas before the position, at its own depth
        int depth = 0, commas = 0, open = -1;
        for (int i = offset - 1; i >= 0; i--)
        {
            char c = text[i];
            if (c is ')' or ']' or '}') depth++;
            else if (c is '(' or '[' or '{')
            {
                if (depth == 0)
                {
                    if (c == '(') open = i;
                    break;
                }
                depth--;
            }
            else if (c == ',' && depth == 0) commas++;
            else if (c == ';') break;
        }
        if (open <= 0) return null;
        int end = open;
        while (end > 0 && char.IsWhiteSpace(text[end - 1])) end--;
        Analysis analysis = Workspace.AnalysisOf(path);
        Reference? called = analysis.References.Where(r => r.Path == path && r.End == end && r.Symbol is MethodSymbol).Cast<Reference?>().FirstOrDefault();
        if (called is not { Symbol: MethodSymbol method }) return null;
        // Every overload of that name, the one with enough parameters first
        IEnumerable<MethodSymbol> overloads = method.Container is TypeSymbol owner
            ? owner.Members.OfType<MethodSymbol>().Where(m => m.Name == method.Name)
            : [method];
        var signatures = new JsonArray();
        int active = 0, index = 0;
        foreach (MethodSymbol each in overloads.OrderBy(m => m.Parameters.Count))
        {
            if (each.Parameters.Count > commas && active == 0 && index > 0 && overloads.First().Parameters.Count <= commas) active = index;
            // The summary for the call; each parameter's @param beside it as it is written
            DocComment doc = Describe.Doc(each, Workspace.Text);
            signatures.Add(new JsonObject
            {
                ["label"] = Describe.Signature(each),
                ["documentation"] = new JsonObject { ["kind"] = "markdown", ["value"] = doc.Summary + (doc.Returns.Length > 0 ? "\n\n*@returns* — " + doc.Returns : string.Empty) },
                ["parameters"] = new JsonArray(each.Parameters.Select(x => (JsonNode)new JsonObject
                {
                    ["label"] = Describe.Parameter(x),
                    ["documentation"] = new JsonObject { ["kind"] = "markdown", ["value"] = doc.Parameter(x.Name) },
                }).ToArray()),
            });
            index++;
        }
        return new JsonObject { ["signatures"] = signatures, ["activeSignature"] = active, ["activeParameter"] = commas };
    }

    // ---- positions ----

    private static (string Path, Analysis Analysis, int Offset) At(JsonObject p)
    {
        string path = PathOf(p["textDocument"]!["uri"]!);
        Analysis analysis = Workspace.AnalysisOf(path);
        string text = analysis.Files.TryGetValue(path, out SourceFile? file) ? file.Text : Workspace.Text(path);
        return (path, analysis, Lines.Of(text).Offset(p["position"]!));
    }

    // A prop or an option field at a position (not a symbol the index knows)
    private static Prop? PropAt(Analysis analysis, string path, int offset)
    {
        string text = analysis.Files.TryGetValue(path, out SourceFile? file) ? file.Text : Workspace.Text(path);
        IEnumerable<string> library = Directory.Exists(Workspace.LibraryFolder)
            ? Directory.EnumerateFiles(Workspace.LibraryFolder, "*.asl", SearchOption.AllDirectories)
            : [];
        IEnumerable<string> own = analysis.Files.Keys;
        return Props.At(analysis, path, text, offset, Workspace.Text, own.Concat(library));
    }

    private static ObjectProperty? PropertyAt(Analysis analysis, string path, int offset)
        => analysis.Files.TryGetValue(path, out SourceFile? file)
            ? analysis.Objects.At(file, WordAt(file.Text, offset).Start) : null;

    private static Reference? ReferenceAt(Analysis analysis, string path, int offset)
    {
        Reference? found = analysis.References.Where(r => r.Path == path && r.Start <= offset && offset <= r.End).OrderBy(r => r.End - r.Start).Cast<Reference?>().FirstOrDefault();
        if (found != null || !analysis.Files.TryGetValue(path, out SourceFile? file)) return found;
        // A statement with an error keeps no tree: the word there means what the same word meant last before it
        (int start, int end) = WordAt(file.Text, offset);
        if (end <= start) return null;
        // An unrelated local or another object's key is never evidence for a missing member.
        int before = start;
        while (before > 0 && char.IsWhiteSpace(file.Text[before - 1])) before--;
        if (before > 0 && file.Text[before - 1] == '.') return null;
        string word = file.Text[start..end];
        Reference? same = SameNameBefore(analysis, path, word, start);
        return same is { } known ? known with { Start = start, End = end, IsDeclaration = false } : null;
    }

    private static Reference? SameNameBefore(Analysis analysis, string path, string word, int before)
        => analysis.References.Where(r => r.Path == path && r.Symbol.Name == word && r.Start < before).OrderByDescending(r => r.Start).Cast<Reference?>().FirstOrDefault()
            ?? analysis.References.Where(r => r.Symbol.Name == word && r.IsDeclaration).Cast<Reference?>().FirstOrDefault();

    private static (int Start, int End) WordAt(string text, int offset)
    {
        int start = Math.Min(offset, text.Length), end = start;
        while (start > 0 && Analysis.IsWord(text[start - 1])) start--;
        while (end < text.Length && Analysis.IsWord(text[end])) end++;
        return (start, end);
    }

    private static JsonObject Location(string path, JsonObject range) => new() { ["uri"] = UriOf(path), ["range"] = range };

    // A file's path from its URI. VS Code on Windows writes the drive's colon escaped (file:///e%3A/Projects/...), which
    // Uri does not read as a drive: its path came out \e:\Projects and resolved against the current drive, e:\e:\Projects
    private static string PathOf(JsonNode uri)
    {
        string text = uri.ToString();
        string local = new Uri(text.StartsWith("file:", StringComparison.OrdinalIgnoreCase) ? Uri.UnescapeDataString(text) : text).LocalPath;
        if (OperatingSystem.IsWindows() && local.Length > 2 && (local[0] == '\\' || local[0] == '/') && local[2] == ':') local = local[1..];
        return local;
    }

    private static string UriOf(string path) => new Uri(path).AbsoluteUri;
}

/// <summary>A text's line starts: offsets to LSP's positions (zero-based lines, UTF-16 columns) and back.</summary>
internal sealed class Lines
{
    private readonly List<int> _starts = [0];
    private readonly int _length;

    private Lines(string text)
    {
        _length = text.Length;
        for (int i = 0; i < text.Length; i++)
        {
            if (text[i] == '\n') _starts.Add(i + 1);
        }
    }

    public static Lines Of(string text) => new(text);

    public JsonObject Position(int offset)
    {
        offset = Math.Clamp(offset, 0, _length);
        int line = _starts.BinarySearch(offset);
        if (line < 0) line = ~line - 1;
        return new JsonObject { ["line"] = line, ["character"] = offset - _starts[line] };
    }

    public JsonObject Range(int start, int end) => new() { ["start"] = Position(start), ["end"] = Position(end) };

    public int Offset(JsonNode position)
    {
        int line = Math.Clamp(position["line"]!.GetValue<int>(), 0, _starts.Count - 1);
        return Math.Min(_length, _starts[line] + position["character"]!.GetValue<int>());
    }
}
