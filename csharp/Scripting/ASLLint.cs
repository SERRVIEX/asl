#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;

namespace ASL;

using ASL.Parsing;

/// <summary>
/// The language's lint as an API (<see cref="Semantics.Linter"/>): a file's lint diagnostics without compiling it, and
/// the file mended by the fixes the compiler is sure of — unused imports taken out, unreachable code deleted. What
/// <c>asl-run --fix</c>, the editor's quick fixes and "organize imports" use.
/// </summary>
public static class ASLLint
{
    /// <summary>The rules that mend themselves.</summary>
    public static IReadOnlyList<string> Fixable { get; } = ["unused-import", "unreachable"];

    /// <summary>A file's lint: what the linter says of it, each with its fix when it has one.</summary>
    /// <param name="name">The file's name (as diagnostics show it).</param>
    /// <param name="text">Its text.</param>
    /// <returns>The lint diagnostics.</returns>
    public static IReadOnlyList<Diagnostic> Check(string name, string text)
    {
        ArgumentNullException.ThrowIfNull(text);
        var bag = new DiagnosticBag();
        Parser.Parse(new SourceFile(name, text), bag, lint: true);
        return [.. bag.Items.Where(d => DiagTable.Of(d.Id).Category == DiagCategory.Lint)];
    }

    /// <summary>A file mended: every fix of its lint (or only those of <paramref name="rules"/>: "unused-import",
    /// "lint/unreachable"...) made.</summary>
    /// <param name="name">The file's name.</param>
    /// <param name="text">Its text.</param>
    /// <param name="rules">The rules whose fixes are made; none: all of them.</param>
    /// <returns>The text mended (the same text when there was nothing to mend).</returns>
    public static string Fix(string name, string text, params string[] rules)
    {
        var wanted = new HashSet<string>(rules.Select(r => r.StartsWith("lint/", StringComparison.Ordinal) ? r[5..] : r), StringComparer.Ordinal);
        // Again while it changes: unreachable code taken out may leave an import unused
        for (int pass = 0; pass < 4; pass++)
        {
            var edits = Check(name, text)
                .Where(d => d.Fix.Count > 0 && (wanted.Count == 0 || wanted.Contains(DiagTable.Of(d.Id).Name)))
                .SelectMany(d => d.Fix).ToList();
            if (edits.Count == 0) break;
            text = TextEdit.Apply(text, edits);
        }

        return text;
    }
}
