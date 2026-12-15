using System.Text;
using System.Text.RegularExpressions;

namespace ASL.LanguageServer;

/// <summary>
/// ASL laid out as C# is: four spaces a level, a declaration's and a statement's '{' on its own line, a case's statements a
/// level under it, a statement carried on to the next line a level in, markup indented by its tags. Strings, comments and
/// the text of markup are never touched.
/// </summary>
internal static class Formatter
{
    private const string Unit = "    ";

    // A header ending with its '{' (`function a() {`, `} else {`): the brace goes on a line of its own. A lambda's (`=> {`)
    // and an object's (`= {`, `({`) stay where they are.
    private static readonly Regex BraceOpener = new(
        @"^(?<close>\}\s*)?(?<head>(?:@\w+(?:\([^)]*\))?\s+)*(?:(?:public|private|protected|internal|static|abstract|virtual|override|final|extern|async)\s+)*" +
        @"(?:function|class|struct|interface|enum|module|if|else|for|foreach|while|switch|try|catch|finally|do|get|set|operator|implicit|explicit|[A-Z]\w*\s*\()[^{]*?)\s*\{\s*$",
        RegexOptions.Compiled);

    private enum Kind { Brace, Paren, Bracket, TagAttributes, TagChildren }

    // Hanging: code follows it on its line (`foo(a,` / `{ x: 1,`): the lines after are lined up by hand
    private sealed record Open(Kind Kind, int Inner, int Line, bool IsSwitch, bool Hanging = false);

    // What a line is in when it starts: a string or a comment carried over from the line before
    private enum Carried { None, BlockComment, Raw, Verbatim }

    private sealed class State
    {
        public readonly List<Open> Stack = [];
        public Carried Carried;
        public int CommentLevel;
        // The last character of code and the last word, for whether a '<' opens a tag
        public char LastCode = '\n';
        public string LastWord = string.Empty;
        public bool PendingSwitch;
        // A line that starts with a tag's '>': its level, the tag's
        public int TagLine = -1;
        public int PreviousCodeLine = -1;
        // The line closing a '{' and the line that '{' stood on (an on-type '}' formats that block)
        public readonly Dictionary<int, int> ClosedFrom = [];
    }

    /// <summary>The text formatted from line <paramref name="from"/> to <paramref name="to"/> (all of it: 0 and the last).</summary>
    /// <param name="text">The file.</param>
    /// <param name="from">The first line formatted.</param>
    /// <param name="to">The last line formatted.</param>
    /// <param name="keepIndent">A line kept indented when blank: the one the cursor is on.</param>
    /// <returns>The lines from..to as they are written now.</returns>
    public static string Format(string text, int from, int to, int keepIndent = -1)
    {
        string newline = text.Contains("\r\n") ? "\r\n" : "\n";
        string[] lines = text.Replace("\r\n", "\n").Split('\n');
        to = Math.Min(to, lines.Length - 1);
        var state = new State();
        var output = new List<string>();
        string? previousCode = null;
        string previousTrimmed = string.Empty;
        for (int i = 0; i < lines.Length && i <= to; i++)
        {
            bool formatting = i >= from;
            foreach (string piece in formatting && state.Carried == Carried.None && !InChildren(state) ? Split(lines[i]) : [lines[i]])
            {
                string made = Line(piece, i, state, ref previousCode, ref previousTrimmed, i == keepIndent);
                if (formatting) output.Add(made);
            }
        }
        return string.Join(newline, output);
    }

    /// <summary>The line a '}' at the start of a line closes the block of, or -1.</summary>
    public static int OpenedAt(string text, int line)
    {
        string[] lines = text.Replace("\r\n", "\n").Split('\n');
        var state = new State();
        string? previousCode = null;
        string previousTrimmed = string.Empty;
        for (int i = 0; i < lines.Length && i <= line; i++) Line(lines[i], i, state, ref previousCode, ref previousTrimmed, false);
        return state.ClosedFrom.TryGetValue(line, out int open) ? open : -1;
    }

    private static bool InChildren(State state) => state.Stack.Count > 0 && state.Stack[^1].Kind == Kind.TagChildren;

    // `function a() {` as two lines, `} else {` as three; any other line as it is
    private static string[] Split(string line)
    {
        string trimmed = line.Trim();
        Match m = BraceOpener.Match(trimmed);
        if (!m.Success || m.Groups["head"].Value.Contains("=>") || m.Groups["head"].Value.TrimEnd().EndsWith('=')) return [line];
        if (Code(trimmed) is not { Length: > 0 } code || code[^1] != '{') return [line];
        string before = code[..^1].TrimEnd();
        if (before.Length == 0 || before[^1] is '(' or ',' or '[') return [line];
        string head = m.Groups["head"].Value.TrimEnd();
        return m.Groups["close"].Success ? ["}", head, "{"] : [head, "{"];
    }

    // A line's code: its strings and comments blanked, for what it really ends with
    private static string Code(string line)
    {
        var made = new StringBuilder();
        for (int i = 0; i < line.Length; i++)
        {
            char c = line[i];
            if (c == '/' && i + 1 < line.Length && line[i + 1] == '/') break;
            // A verbatim string (`@"C:\"`, `$@"..."`): no escapes, '""' a quote
            if (c is '@' or '$' && line.IndexOf('"', i) is var quote and > 0 && quote <= i + 2 && line[i..quote].Contains('@'))
            {
                int end = quote + 1;
                while (end < line.Length && (line[end] != '"' || (end + 1 < line.Length && line[end + 1] == '"' && ++end > 0))) end++;
                i = Math.Min(end, line.Length);
                made.Append("\"\"");
                continue;
            }
            if (c is '"' or '\'')
            {
                int end = i + 1;
                while (end < line.Length && line[end] != c) end += line[end] == '\\' ? 2 : 1;
                i = Math.Min(end, line.Length);
                made.Append("\"\"");
                continue;
            }
            made.Append(c);
        }
        return made.ToString().TrimEnd();
    }

    // One line: its indent worked out from what is open before it, then its characters read for what they open and close
    private static string Line(string line, int index, State state, ref string? previousCode, ref string previousTrimmed, bool keepIndent)
    {
        string trimmed = line.Trim();
        switch (state.Carried)
        {
            case Carried.Raw or Carried.Verbatim:
                Scan(line, 0, index, state, 0);
                // The string's last line ends the statement as its code says (`""";`)
                if (state.Carried == Carried.None)
                {
                    previousCode = trimmed;
                    previousTrimmed = trimmed;
                    state.PreviousCodeLine = index;
                }
                return line.TrimEnd();
            case Carried.BlockComment:
            {
                int level = state.CommentLevel;
                Scan(line, 0, index, state, level);
                return trimmed.StartsWith('*') ? Indent(level) + " " + trimmed : line.TrimEnd();
            }
        }

        // What the line starts by closing
        int at = 0;
        while (at < line.Length && line[at] is ' ' or '\t') at++;
        int start = at;
        at = Closers(line, at, index, state);

        int top = state.Stack.Count > 0 ? state.Stack[^1].Inner : 0;
        int levelOf = state.TagLine >= 0 ? state.TagLine : top;
        state.TagLine = -1;
        bool inChildren = InChildren(state);
        bool closes = at != start;
        if (state.Stack.Count > 0 && state.Stack[^1].IsSwitch && !Regex.IsMatch(trimmed, @"^(case\b|default\b|\})")) levelOf += Step;
        // A statement carried on: the line before ends with none of what ends one
        bool carried = !inChildren && previousCode is { Length: > 0 } before && !closes && trimmed.Length > 0
            && !trimmed.StartsWith('{') && !trimmed.StartsWith("//", StringComparison.Ordinal)
            && !(state.Stack.Count > 0 && state.Stack[^1].Kind == Kind.TagAttributes)
            && !previousTrimmed.StartsWith('@') && !Ends(before, previousTrimmed)
            && !(state.Stack.Count > 0 && state.Stack[^1].Line == state.PreviousCodeLine);
        if (carried) levelOf += Step;
        if (!closes && trimmed.StartsWith('{') && state.Stack.Count > 0 && state.Stack[^1].Kind == Kind.Paren) levelOf = state.Stack[^1].Inner - Step;
        // Lined up by hand (a carried expression under its '=', arguments under their '(', attributes under the tag's
        // first): kept, as Visual Studio keeps it, when it is deeper than the level
        bool aligned = !closes && (carried || (state.Stack.Count > 0 && (state.Stack[^1].Hanging || state.Stack[^1].Kind is Kind.TagAttributes or Kind.TagChildren)));
        string written = line[..start];
        int writtenWidth = written.Replace("\t", Unit).Length;

        // Kept as written when lined up deeper by hand: what opens on it indents from where it stands
        bool keep = aligned && trimmed.Length > 0 && writtenWidth > levelOf - Step && writtenWidth != levelOf;
        if (keep) levelOf = writtenWidth;
        Scan(line, at, index, state, levelOf);
        if (trimmed.Length > 0 && !trimmed.StartsWith("//", StringComparison.Ordinal) && !trimmed.StartsWith("/*", StringComparison.Ordinal)
            && !trimmed.StartsWith('*'))
        {
            previousCode = Code(trimmed);
            previousTrimmed = trimmed;
            state.PreviousCodeLine = index;
        }

        if (trimmed.Length == 0) return keepIndent ? Indent(levelOf) : string.Empty;
        if (keep) return written + trimmed;
        return Indent(levelOf) + trimmed;
    }

    // Whether a line ends a statement or opens what the next line is inside of
    private static bool Ends(string code, string trimmed)
    {
        if (code.Length == 0) return true;
        char last = code[^1];
        if (last is ';' or '{' or '}' or ',' or '(' or '[' or '>') return true;
        if (last == ':' && Regex.IsMatch(trimmed, @"^(case\b|default\b)")) return true;
        // `function a()`, `class A extends B`, `if (x)`... before their '{': the brace's own line follows
        return Regex.IsMatch(trimmed, @"^(@\w+.*\s+)?((public|private|protected|internal|static|abstract|virtual|override|final|extern|async)\s+)*(function|class|struct|interface|enum|module|try|finally|do|else|get|set|operator|implicit|explicit)\b")
            || Regex.IsMatch(trimmed, @"^(\}\s*)?(if|else\s+if|for|foreach|while|switch|catch)\b.*\)$") || Regex.IsMatch(trimmed, @"^(public|private|protected|internal)?\s*[A-Z]\w*\s*\(.*\)$");
    }

    // The closers a line starts with: '}', ')', ']', '/>', '>' of a tag's attributes, a closing tag
    private static int Closers(string line, int at, int index, State state)
    {
        while (at < line.Length && state.Stack.Count > 0)
        {
            Open open = state.Stack[^1];
            char c = line[at];
            if ((c == '}' && open.Kind == Kind.Brace) || (c == ')' && open.Kind == Kind.Paren) || (c == ']' && open.Kind == Kind.Bracket))
            {
                if (c == '}') state.ClosedFrom[index] = open.Line;
                state.Stack.RemoveAt(state.Stack.Count - 1);
                if (state.TagLine < 0) state.TagLine = open.Inner - Step;
                at++;
            }
            else if (open.Kind == Kind.TagAttributes && c == '>')
            {
                // A tag's '>' on a line of its own: at the tag's level, its children under it
                state.Stack.RemoveAt(state.Stack.Count - 1);
                state.Stack.Add(new Open(Kind.TagChildren, open.Inner, index, false));
                if (state.TagLine < 0) state.TagLine = open.Inner - Step;
                state.LastCode = '>';
                at++;
            }
            else if (open.Kind == Kind.TagAttributes && c == '/' && at + 1 < line.Length && line[at + 1] == '>')
            {
                state.Stack.RemoveAt(state.Stack.Count - 1);
                if (state.TagLine < 0) state.TagLine = open.Inner - Step;
                state.LastCode = '>';
                at += 2;
            }
            else if (open.Kind == Kind.TagChildren && c == '<' && at + 1 < line.Length && line[at + 1] == '/')
            {
                state.Stack.RemoveAt(state.Stack.Count - 1);
                if (state.TagLine < 0) state.TagLine = open.Inner - Step;
                int end = line.IndexOf('>', at);
                at = end < 0 ? line.Length : end + 1;
                state.LastCode = '>';
            }
            else break;
            while (at < line.Length && line[at] is ' ' or '\t') at++;
        }
        return at;
    }

    // Reads a line from a place: what it opens and closes, its strings and comments
    private static void Scan(string line, int at, int index, State state, int level)
    {
        int i = at;
        if (state.Carried != Carried.None) i = Carry(line, 0, state);
        for (; i < line.Length; i++)
        {
            char c = line[i];
            Open? top = state.Stack.Count > 0 ? state.Stack[^1] : null;
            if (top?.Kind == Kind.TagChildren)
            {
                // A tag's children: text, until a tag or an expression
                if (c == '<')
                {
                    if (i + 1 < line.Length && line[i + 1] == '/')
                    {
                        state.Stack.RemoveAt(state.Stack.Count - 1);
                        int end = line.IndexOf('>', i);
                        i = end < 0 ? line.Length : end;
                        state.LastCode = '>';
                    }
                    else
                    {
                        state.Stack.Add(new Open(Kind.TagAttributes, level + Step, index, false));
                        i = Name(line, i + 1) - 1;
                    }
                }
                else if (c == '{')
                {
                    state.Stack.Add(new Open(Kind.Brace, level + Step, index, false));
                    state.LastCode = '{';
                }
                continue;
            }

            if (char.IsWhiteSpace(c)) continue;
            if (c == '/' && i + 1 < line.Length && line[i + 1] == '/') return;
            if (c == '/' && i + 1 < line.Length && line[i + 1] == '*')
            {
                state.Carried = Carried.BlockComment;
                state.CommentLevel = level;
                i = Carry(line, i + 2, state) - 1;
                continue;
            }

            if (c == '"' && i + 2 < line.Length && line[i + 1] == '"' && line[i + 2] == '"')
            {
                state.Carried = Carried.Raw;
                i = Carry(line, i + 3, state) - 1;
                state.LastCode = '"';
                continue;
            }

            if ((c == '@' && i + 1 < line.Length && line[i + 1] == '"') || (c is '@' or '$' && i + 2 < line.Length && line[i + 1] is '$' or '@' && line[i + 1] != c && line[i + 2] == '"'))
            {
                state.Carried = Carried.Verbatim;
                i = Carry(line, line.IndexOf('"', i) + 1, state) - 1;
                state.LastCode = '"';
                continue;
            }

            if (c == '$' && i + 1 < line.Length && line[i + 1] == '"')
            {
                i = Interpolated(line, i + 2);
                state.LastCode = '"';
                continue;
            }

            if (c is '"' or '\'')
            {
                int end = i + 1;
                while (end < line.Length && line[end] != c) end += line[end] == '\\' ? 2 : 1;
                i = Math.Min(end, line.Length);
                state.LastCode = c;
                continue;
            }

            if (char.IsLetterOrDigit(c) || c == '_')
            {
                int end = Name(line, i);
                string word = line[i..end];
                if (word == "switch" && line[..i].Trim().Length == 0) state.PendingSwitch = true;
                state.LastWord = word;
                state.LastCode = 'a';
                i = end - 1;
                continue;
            }

            if (top?.Kind == Kind.TagAttributes)
            {
                if (c == '/' && i + 1 < line.Length && line[i + 1] == '>')
                {
                    state.Stack.RemoveAt(state.Stack.Count - 1);
                    state.LastCode = '>';
                    i++;
                    continue;
                }

                if (c == '>')
                {
                    state.Stack.RemoveAt(state.Stack.Count - 1);
                    // Its children a level under the tag (the attributes' own level)
                    state.Stack.Add(new Open(Kind.TagChildren, top.Inner, index, false));
                    state.LastCode = '>';
                    continue;
                }
            }

            switch (c)
            {
                case '{':
                    state.Stack.Add(new Open(Kind.Brace, level + Step, index, state.PendingSwitch, Hangs(line, i)));
                    state.PendingSwitch = false;
                    break;
                case '(':
                    state.Stack.Add(new Open(Kind.Paren, level + Step, index, false, Hangs(line, i)));
                    break;
                case '[':
                    state.Stack.Add(new Open(Kind.Bracket, level + Step, index, false, Hangs(line, i)));
                    break;
                case '}' or ')' or ']':
                    Kind wanted = c == '}' ? Kind.Brace : c == ')' ? Kind.Paren : Kind.Bracket;
                    int found = state.Stack.FindLastIndex(o => o.Kind == wanted);
                    if (found >= 0)
                    {
                        if (c == '}') state.ClosedFrom[index] = state.Stack[found].Line;
                        state.Stack.RemoveRange(found, state.Stack.Count - found);
                    }
                    break;
                case ';':
                    state.PendingSwitch = false;
                    break;
                case '<' when IsTag(line, i, state):
                    state.Stack.Add(new Open(Kind.TagAttributes, level + Step, index, false));
                    i = Name(line, i + 1) - 1;
                    state.LastCode = 'a';
                    continue;
            }

            state.LastCode = c;
        }
    }

    // Whether a '<' opens a tag: a name, '/' or '>' after it, and after it what markup comes after (not a name, as a
    // generic's or a comparison's '<' does)
    private static bool Hangs(string line, int i)
    {
        string rest = line[(i + 1)..].Trim();
        return rest.Length > 0 && !rest.StartsWith("//", StringComparison.Ordinal);
    }

    private static bool IsTag(string line, int i, State state)
    {
        if (i + 1 >= line.Length || !(char.IsLetter(line[i + 1]) || line[i + 1] == '>')) return false;
        if (state.LastCode == 'a') return state.LastWord is "return" or "yield" or "await" or "else";
        return state.LastCode is '\n' or '(' or ',' or '=' or '{' or '}' or '>' or '?' or ':' or '&' or '|' or '[';
    }

    private static int Name(string line, int i)
    {
        while (i < line.Length && (char.IsLetterOrDigit(line[i]) || line[i] is '_' or '.')) i++;
        return i;
    }

    // `$"...{hole}..."`: to its closing quote, past the holes (and the strings in them)
    private static int Interpolated(string line, int i)
    {
        int depth = 0;
        for (; i < line.Length; i++)
        {
            char c = line[i];
            if (depth == 0)
            {
                if (c == '\\') { i++; continue; }
                if (c == '"') return i;
                if (c == '{') { if (i + 1 < line.Length && line[i + 1] == '{') i++; else depth++; }
                continue;
            }

            if (c == '"') { i++; while (i < line.Length && line[i] != '"') i += line[i] == '\\' ? 2 : 1; continue; }
            if (c == '{') depth++;
            else if (c == '}') depth--;
        }
        return line.Length;
    }

    // Through a comment or string carried over lines: where it ends on this one, or the line's end
    private static int Carry(string line, int i, State state)
    {
        switch (state.Carried)
        {
            case Carried.BlockComment:
            {
                int end = line.IndexOf("*/", i, StringComparison.Ordinal);
                if (end < 0) return line.Length;
                state.Carried = Carried.None;
                return end + 2;
            }
            case Carried.Raw:
            {
                int end = line.IndexOf("\"\"\"", i, StringComparison.Ordinal);
                if (end < 0) return line.Length;
                state.Carried = Carried.None;
                return end + 3;
            }
            case Carried.Verbatim:
                for (; i < line.Length; i++)
                {
                    if (line[i] != '"') continue;
                    if (i + 1 < line.Length && line[i + 1] == '"') { i++; continue; }
                    state.Carried = Carried.None;
                    return i + 1;
                }
                return line.Length;
        }
        return i;
    }

    // Indents are columns, a level Step of them
    private const int Step = 4;

    private static string Indent(int columns) => new(' ', Math.Max(0, columns));
}
