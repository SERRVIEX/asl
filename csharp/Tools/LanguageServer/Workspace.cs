using System.Reflection;
using ASL;
using ASL.Semantics;

namespace ASL.LanguageServer;

/// <summary>
/// The files the editor has open and the projects they belong to, each compiled when asked after it changed. A file's
/// folder tree (going up while the folder above holds .asl files too) is where its program is: a module belongs with
/// every module there, and a script (statements at its top) is a program of its own with those modules, the other
/// scripts left out (an ASL UI: its entry script and its modules; a folder of examples: each on its own). The standard
/// library is a project of its own. Everything compiles over the standard library, read from disk so a definition opens
/// its file: the workspace's own (csharp/Library) when it has one, else the copy built into ASL.
/// </summary>
internal sealed class Workspace
{
    // The library is compiled again after this many projects (each adds generic instantiations to its symbols)
    private const int LibraryReuse = 40;

    private readonly Dictionary<string, string> _open = new(StringComparer.Ordinal);
    private readonly Dictionary<string, Analysis> _analyses = new(StringComparer.Ordinal);
    private readonly HashSet<string> _dirty = new(StringComparer.Ordinal);
    // Each project's files brought in by an asl.json (full paths): a change to one compiles the project again
    private readonly Dictionary<string, HashSet<string>> _included = new(StringComparer.Ordinal);
    private Analysis? _library;
    private int _libraryUses;

    public string? Root { get; set; }

    /// <summary>Where the standard library's .asl files are.</summary>
    public string LibraryFolder { get; private set; } = string.Empty;

    /// <summary>The analyses made so far (for workspace symbols).</summary>
    public IEnumerable<Analysis> All => _analyses.Values.Append(Library());

    public void Start(string? libraryPath)
    {
        LibraryFolder = FindLibrary(libraryPath) ?? ExtractLibrary();
    }

    // ---- files ----

    public void Open(string path, string text)
    {
        _open[path] = text;
        Changed(path);
    }

    public void Close(string path)
    {
        _open.Remove(path);
        Changed(path);
    }

    /// <summary>A file changed: its project (and, for the library, every project) compiles again when next asked.</summary>
    public void Changed(string path)
    {
        string project = ProjectOf(path);
        _dirty.Add(project);
        if (project == LibraryFolder)
        {
            _library = null;
            foreach (string each in _analyses.Keys) _dirty.Add(each);
            return;
        }
        // A module is in every program of its tree: each of them compiles again
        string root = project[..(project.IndexOf('#') + 1)];
        foreach (string each in _analyses.Keys.Where(k => k.StartsWith(root, StringComparison.Ordinal))) _dirty.Add(each);
        // A file an asl.json brings in (a host's API): every program that includes it compiles again
        foreach (var (each, included) in _included)
            if (included.Contains(Path.GetFullPath(path))) _dirty.Add(each);
    }

    public string Text(string path) => _open.TryGetValue(path, out string? text) ? text : File.Exists(path) ? File.ReadAllText(path) : string.Empty;

    // ---- projects ----

    /// <summary>The project a file belongs to: the library's folder; else its folder tree's root, with the file when it
    /// is a script ("root#script"), alone when it is a module ("root#").</summary>
    public string ProjectOf(string path)
    {
        if (IsUnder(path, LibraryFolder)) return LibraryFolder;
        string folder = Path.GetDirectoryName(path) ?? path;
        string? top = Root?.TrimEnd('/', '\\');
        // Up while the folder above holds .asl files too (a UI's screens/ and components/ under it), never past the workspace
        while (!SameFolder(folder, top) && Path.GetDirectoryName(folder) is { } above && Directory.Exists(above) && Directory.EnumerateFiles(above, "*.asl").Any())
        {
            folder = above;
        }
        return folder + "#" + (IsModule(Text(path)) ? string.Empty : path);
    }

    /// <summary>The project's files compiled, now or as last compiled when nothing changed.</summary>
    public Analysis Analyze(string project)
    {
        if (project == LibraryFolder) return Library();
        if (!_dirty.Contains(project) && _analyses.TryGetValue(project, out Analysis? kept)) return kept;
        Compilation? library = Library().Compilation;
        if (++_libraryUses > LibraryReuse)
        {
            _libraryUses = 0;
            _library = null;
            library = Library().Compilation;
        }
        Analysis analysis = Analysis.Run(FilesOf(project), library);
        _analyses[project] = analysis;
        _dirty.Remove(project);
        return analysis;
    }

    /// <summary>The analysis of a file's project as if the file held <paramref name="text"/> (kept nowhere): what
    /// completion compiles when the line being written does not, with that line's unfinished part taken out.</summary>
    public Analysis AnalyzeWith(string path, string text)
    {
        string project = ProjectOf(path);
        List<(string Path, string Text)> files = FilesOf(project).Select(f => f.Path == path ? (f.Path, text) : f).ToList();
        if (!files.Any(f => f.Path == path)) files.Add((path, text));
        return Analysis.Run(files, Library().Compilation);
    }

    /// <summary>The analysis a file is in.</summary>
    public Analysis AnalysisOf(string path) => Analyze(ProjectOf(path));

    // Whether two folders are one, whichever separators they are written with
    private static bool SameFolder(string a, string? b)
        => b != null && string.Equals(a.Replace('\\', '/').TrimEnd('/'), b.Replace('\\', '/').TrimEnd('/'),
            OperatingSystem.IsWindows() ? StringComparison.OrdinalIgnoreCase : StringComparison.Ordinal);

    // A module file: `module Name` before anything else (comments aside)
    private static bool IsModule(string text)
    {
        foreach (string raw in text.Split('\n'))
        {
            string line = raw.Trim();
            if (line.Length == 0 || line.StartsWith("//", StringComparison.Ordinal)) continue;
            return line.StartsWith("module ", StringComparison.Ordinal);
        }
        return false;
    }

    private Analysis Library()
    {
        if (_library != null && !_dirty.Contains(LibraryFolder)) return _library;
        _library = Analysis.Run(FilesOf(LibraryFolder), null);
        _dirty.Remove(LibraryFolder);
        return _library;
    }

    private List<(string Path, string Text)> FilesOf(string project)
    {
        if (project == LibraryFolder)
        {
            IEnumerable<string> library = Directory.EnumerateFiles(project, "*.asl", SearchOption.AllDirectories);
            return library.Concat(_open.Keys.Where(p => IsUnder(p, project))).Distinct().OrderBy(p => p, StringComparer.Ordinal).Select(p => (p, Text(p))).ToList();
        }
        string root = project[..project.IndexOf('#')];
        string script = project[(project.IndexOf('#') + 1)..];
        // The tree's modules (an open file not yet saved counts too), and the script when there is one
        IEnumerable<string> found = Directory.Exists(root) ? Directory.EnumerateFiles(root, "*.asl", SearchOption.AllDirectories) : [];
        var paths = found.Concat(_open.Keys.Where(p => IsUnder(p, root))).Distinct()
            .Where(p => !p.Contains("/node_modules/", StringComparison.Ordinal) && IsModule(Text(p)))
            .OrderBy(p => p, StringComparer.Ordinal).ToList();
        if (script.Length > 0) paths.Insert(0, script);
        // What the nearest asl.json up the folders brings in (a host's API declarations, other programs' modules), as
        // aslc compiles it; a project file that can't be read brings in nothing
        var included = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        ASLProjectFile? config;
        try { config = ASLProjectFile.Find(root); }
        catch (InvalidDataException) { config = null; }
        if (config != null)
        {
            var declared = new HashSet<string>(paths.Select(p => ASLProjectFile.ModuleName(Text(p))).OfType<string>(), StringComparer.Ordinal);
            foreach (var (file, _) in config.Files(declared))
            {
                if (paths.Any(p => string.Equals(Path.GetFullPath(p), file, StringComparison.OrdinalIgnoreCase))) continue;
                paths.Add(file);
                included.Add(file);
            }
        }
        _included[project] = included;
        return paths.Select(p => (p, Text(p))).ToList();
    }

    // Whether a path is in a folder, whichever separators either is written with (Windows' \ or /), its case on Windows aside
    private static bool IsUnder(string path, string folder)
    {
        if (folder.Length == 0) return false;
        string a = path.Replace('\\', '/'), b = folder.Replace('\\', '/').TrimEnd('/') + "/";
        return a.StartsWith(b, OperatingSystem.IsWindows() ? StringComparison.OrdinalIgnoreCase : StringComparison.Ordinal);
    }

    // ---- the standard library ----

    // The workspace's own library: the setting's folder, else csharp/Library under the workspace
    private string? FindLibrary(string? given)
    {
        if (!string.IsNullOrEmpty(given) && Directory.Exists(given)) return Path.GetFullPath(given);
        if (Root == null) return null;
        foreach (string candidate in new[] { "csharp/Library", "Library", "asl/csharp/Library", "godot/asl/csharp/Library" })
        {
            string folder = Path.Combine(Root, candidate);
            if (File.Exists(Path.Combine(folder, "System", "Core.asl"))) return Path.GetFullPath(folder);
        }
        return null;
    }

    // The library built into ASL, written out once (its definitions then open as files)
    private static string ExtractLibrary()
    {
        Assembly assembly = typeof(StandardLibrary).Assembly;
        string folder = Path.Combine(Path.GetTempPath(), "asl-lsp", "library-" + assembly.ManifestModule.ModuleVersionId.ToString("N")[..12]);
        foreach (string name in assembly.GetManifestResourceNames().Where(n => n.StartsWith("lib/", StringComparison.Ordinal)))
        {
            string target = Path.Combine(folder, name["lib/".Length..]);
            if (File.Exists(target)) continue;
            Directory.CreateDirectory(Path.GetDirectoryName(target)!);
            using Stream stream = assembly.GetManifestResourceStream(name)!;
            using FileStream file = File.Create(target);
            stream.CopyTo(file);
        }
        return folder;
    }
}
