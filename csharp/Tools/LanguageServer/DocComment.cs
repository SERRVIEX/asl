using System.Text;

namespace ASL.LanguageServer;

/// <summary>
/// A declaration's doc comment, TSDoc's style (<c>/** ... @param x ... @returns ... */</c>), or the <c>//</c> lines above it
/// as its description: read from the text above the declaration, attributes between skipped.
/// </summary>
internal sealed class DocComment
{
    public string Summary { get; private set; } = string.Empty;
    public List<(string Name, string Text)> Parameters { get; } = [];
    public List<(string Name, string Text)> TypeParameters { get; } = [];
    public string Returns { get; private set; } = string.Empty;
    public List<(string Type, string Text)> Throws { get; } = [];
    public List<string> Examples { get; } = [];
    public List<string> See { get; } = [];
    public string Deprecated { get; private set; } = string.Empty;

    public bool IsEmpty => Summary.Length == 0 && Parameters.Count == 0 && Returns.Length == 0 && Examples.Count == 0;

    /// <summary>The comment above the declaration starting at <paramref name="declaration"/> in <paramref name="text"/>.</summary>
    public static DocComment Above(string text, int declaration)
    {
        var made = new DocComment();
        if (declaration <= 0 || declaration > text.Length) return made;
        int lineStart = text.LastIndexOf('\n', Math.Max(0, declaration - 1)) + 1;
        // Up past attributes ([Expose] lines)
        int end = lineStart - 1;
        while (end > 0)
        {
            int start = text.LastIndexOf('\n', end - 1) + 1;
            string line = text[start..end].Trim();
            if (line.StartsWith('[') && line.EndsWith(']')) end = start - 1;
            else break;
        }
        if (end <= 0) return made;
        int previousStart = text.LastIndexOf('\n', end - 1) + 1;
        string previous = text[previousStart..end].Trim();

        if (previous.EndsWith("*/", StringComparison.Ordinal))
        {
            int open = text.LastIndexOf("/**", end, StringComparison.Ordinal);
            if (open >= 0) made.Parse(text[(open + 3)..text.LastIndexOf("*/", end, StringComparison.Ordinal)]);
            return made;
        }

        // `//` lines: the description
        var lines = new List<string>();
        int at = end;
        while (at > 0)
        {
            int start = text.LastIndexOf('\n', at - 1) + 1;
            string line = text[start..at].Trim();
            if (!line.StartsWith("//", StringComparison.Ordinal)) break;
            string said = line[2..].TrimStart();
            if (said.StartsWith("----", StringComparison.Ordinal)) break;
            lines.Insert(0, said);
            at = start - 1;
        }
        made.Summary = string.Join("\n", lines);
        return made;
    }

    /// <summary>A comment that is only a description (a parameter's @param text).</summary>
    public static DocComment FromText(string text) => new() { Summary = text };

    /// <summary>What a parameter's @param says, empty when none.</summary>
    public string Parameter(string name) => Parameters.FirstOrDefault(p => p.Name == name).Text ?? string.Empty;

    /// <summary>The whole comment as Markdown, for hover.</summary>
    public string Markdown()
    {
        var made = new StringBuilder();
        if (Deprecated.Length > 0) made.Append("**Deprecated.** ").Append(Deprecated).Append("\n\n");
        if (Summary.Length > 0) made.Append(Summary).Append("\n\n");
        if (TypeParameters.Count > 0)
        {
            foreach ((string name, string text) in TypeParameters) made.Append("*@typeParam* `").Append(name).Append("` — ").Append(text).Append("  \n");
            made.Append('\n');
        }
        foreach ((string name, string text) in Parameters) made.Append("*@param* `").Append(name).Append("` — ").Append(text).Append("  \n");
        if (Parameters.Count > 0) made.Append('\n');
        if (Returns.Length > 0) made.Append("*@returns* — ").Append(Returns).Append("\n\n");
        foreach ((string type, string text) in Throws) made.Append("*@throws* `").Append(type).Append("` — ").Append(text).Append("  \n");
        if (Throws.Count > 0) made.Append('\n');
        foreach (string example in Examples) made.Append("*@example*\n```asl\n").Append(example).Append("\n```\n\n");
        foreach (string see in See) made.Append("*@see* ").Append(see).Append("  \n");
        return made.ToString().TrimEnd();
    }

    // A /** */ block's inside: its description, then its tags
    private void Parse(string inside)
    {
        var lines = inside.Split('\n').Select(l =>
        {
            string line = l.TrimStart();
            if (line.StartsWith('*')) line = line[1..];
            if (line.StartsWith(' ')) line = line[1..];
            return line.TrimEnd();
        }).ToList();

        var summary = new StringBuilder();
        string? tag = null;
        var body = new StringBuilder();
        void Close()
        {
            if (tag == null) return;
            string content = body.ToString().Trim('\n', ' ');
            switch (tag)
            {
                case "param":
                    Parameters.Add(Named(content));
                    break;
                case "typeParam":
                case "template":
                    TypeParameters.Add(Named(content));
                    break;
                case "returns":
                case "return":
                    Returns = content;
                    break;
                case "throws":
                case "exception":
                    Throws.Add(Named(content));
                    break;
                case "example":
                    Examples.Add(content.Replace("```asl", string.Empty).Replace("```", string.Empty).Trim('\n'));
                    break;
                case "see":
                    See.Add(content);
                    break;
                case "deprecated":
                    Deprecated = content.Length > 0 ? content : "Deprecated.";
                    break;
            }
            body.Clear();
        }

        foreach (string line in lines)
        {
            if (line.StartsWith('@'))
            {
                Close();
                int space = line.IndexOf(' ');
                tag = space < 0 ? line[1..] : line[1..space];
                body.Append(space < 0 ? string.Empty : line[(space + 1)..]);
                continue;
            }
            if (tag == null) summary.Append(line).Append('\n');
            else body.Append('\n').Append(line);
        }
        Close();
        Summary = summary.ToString().Trim('\n', ' ');
    }

    // "name the text" (or "name - the text")
    private static (string Name, string Text) Named(string content)
    {
        int space = content.IndexOfAny([' ', '\n']);
        if (space < 0) return (content, string.Empty);
        string text = content[(space + 1)..].TrimStart();
        if (text.StartsWith("- ", StringComparison.Ordinal)) text = text[2..];
        return (content[..space], text);
    }
}
