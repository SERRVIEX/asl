using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.Json;

namespace ASL;

/// <summary>
/// A project file, <c>asl.json</c>: what a folder's programs are compiled with besides their own files, the way their
/// host compiles them. The nearest one in a program's folder or above it counts. aslc reads it (as more <c>-I</c>
/// folders), and so does the language server, so the editor and the command line see the same program.
/// <code>
/// {
///     // the host's API (its module Game of extern declarations) and the modules other programs make
///     "include": ["../scripts/API", "scripting/include/*.d.asl"]
/// }
/// </code>
/// Each <c>include</c> entry is relative to the file (or absolute): a folder (every .asl under it), one file, or a
/// folder with a file pattern last (<c>*.d.asl</c>: the matching files under that folder). Comments (<c>//</c>,
/// <c>/* */</c>) are allowed; other keys are kept for later and not read. The Rust side reads it the same way
/// (<c>rust/src/scripting/asl_project_file.rs</c>).
/// </summary>
public sealed class ASLProjectFile
{
    /// <summary>The file's name.</summary>
    public const string FileName = "asl.json";

    /// <summary>The asl.json itself.</summary>
    public string Path { get; }

    /// <summary>Its folder: what the entries are relative to.</summary>
    public string Folder { get; }

    /// <summary>The <c>include</c> entries, as written.</summary>
    public IReadOnlyList<string> Include { get; }

    private ASLProjectFile(string path, IReadOnlyList<string> include)
    {
        Path = path;
        Folder = System.IO.Path.GetDirectoryName(path) ?? ".";
        Include = include;
    }

    /// <summary>The nearest asl.json in <paramref name="folder"/> or a folder above it; null when there is none.</summary>
    /// <exception cref="InvalidDataException">The nearest one is not a valid project file.</exception>
    public static ASLProjectFile? Find(string folder)
    {
        for (string? dir = System.IO.Path.GetFullPath(folder); dir != null; dir = System.IO.Path.GetDirectoryName(dir))
        {
            string path = System.IO.Path.Combine(dir, FileName);
            if (File.Exists(path)) return Read(path);
        }
        return null;
    }

    /// <summary>Reads one project file.</summary>
    /// <exception cref="InvalidDataException">Not JSON, not an object, or <c>include</c> not a list of texts.</exception>
    public static ASLProjectFile Read(string path)
    {
        path = System.IO.Path.GetFullPath(path);
        try
        {
            using JsonDocument doc = JsonDocument.Parse(File.ReadAllText(path), new JsonDocumentOptions { CommentHandling = JsonCommentHandling.Skip });
            if (doc.RootElement.ValueKind != JsonValueKind.Object) throw new InvalidDataException($"{path}: not a JSON object");
            var include = new List<string>();
            if (doc.RootElement.TryGetProperty("include", out JsonElement list))
            {
                if (list.ValueKind != JsonValueKind.Array) throw new InvalidDataException($"{path}: \"include\" is not a list");
                foreach (JsonElement entry in list.EnumerateArray())
                {
                    if (entry.ValueKind != JsonValueKind.String || string.IsNullOrWhiteSpace(entry.GetString()))
                        throw new InvalidDataException($"{path}: an \"include\" entry is not a path");
                    include.Add(entry.GetString()!);
                }
            }
            return new ASLProjectFile(path, include);
        }
        catch (JsonException e)
        {
            throw new InvalidDataException($"{path}: {e.Message}", e);
        }
    }

    /// <summary>
    /// Every .asl file the entries name, each once, in the entries' order (sorted within an entry): its full path, and
    /// its name inside its entry (the path below the entry's folder, with '/'; a file entry: its file name), the name
    /// aslc's <c>-I</c> gives it. A module's made declarations (<c>Name.d.asl</c> files declaring a module in
    /// <paramref name="declared"/>) are left out: the program has that module's source. An entry that names nothing
    /// is skipped (<see cref="Missing"/> lists them).
    /// </summary>
    public IReadOnlyList<(string Path, string Name)> Files(ISet<string>? declared = null)
    {
        var files = new List<(string Path, string Name)>();
        var seen = new HashSet<string>(OperatingSystem.IsWindows() ? StringComparer.OrdinalIgnoreCase : StringComparer.Ordinal);
        foreach (string entry in Include)
        {
            var (folder, pattern, single) = Resolve(entry);
            IEnumerable<string> found = single != null ? [single]
                : Directory.Exists(folder) ? Directory.EnumerateFiles(folder, pattern, SearchOption.AllDirectories).Order(StringComparer.Ordinal) : [];
            foreach (string file in found)
            {
                string full = System.IO.Path.GetFullPath(file);
                if (!full.EndsWith(".asl", StringComparison.OrdinalIgnoreCase) || !seen.Add(full)) continue;
                if (declared != null && full.EndsWith(".d.asl", StringComparison.OrdinalIgnoreCase) && ModuleName(File.ReadAllText(full)) is { } module && declared.Contains(module)) continue;
                string name = single != null ? System.IO.Path.GetFileName(full) : System.IO.Path.GetRelativePath(folder, full).Replace(System.IO.Path.DirectorySeparatorChar, '/');
                files.Add((full, name));
            }
        }
        return files;
    }

    /// <summary>The entries that name no file or folder (each as written).</summary>
    public IReadOnlyList<string> Missing() =>
        [.. Include.Where(entry => Resolve(entry) is var (folder, _, single) && single == null && !Directory.Exists(folder))];

    // An entry: a file (single), or a folder and the pattern its files match
    private (string Folder, string Pattern, string? Single) Resolve(string entry)
    {
        string full = System.IO.Path.GetFullPath(System.IO.Path.Combine(Folder, entry));
        if (File.Exists(full)) return (System.IO.Path.GetDirectoryName(full) ?? Folder, "", full);
        string last = System.IO.Path.GetFileName(full);
        if (last.Contains('*') || last.Contains('?')) return (System.IO.Path.GetDirectoryName(full) ?? Folder, last, null);
        return (full, "*.asl", null);
    }

    /// <summary>The module a source declares (<c>module Name</c> before anything else, comments aside); null for a
    /// script.</summary>
    public static string? ModuleName(string text)
    {
        bool block = false;
        foreach (string raw in text.Split('\n'))
        {
            string line = raw.Trim();
            if (block)
            {
                int end = line.IndexOf("*/", StringComparison.Ordinal);
                if (end < 0) continue;
                block = false;
                line = line[(end + 2)..].Trim();
            }
            if (line.StartsWith("/*", StringComparison.Ordinal))
            {
                int end = line.IndexOf("*/", 2, StringComparison.Ordinal);
                if (end < 0) { block = true; continue; }
                line = line[(end + 2)..].Trim();
            }
            if (line.Length == 0 || line.StartsWith("//", StringComparison.Ordinal)) continue;
            if (!line.StartsWith("module ", StringComparison.Ordinal)) return null;
            string name = line["module ".Length..].Trim();
            int stop = name.IndexOfAny([' ', '{', ';', '\t', '\r']);
            return stop < 0 ? name : name[..stop];
        }
        return null;
    }
}
