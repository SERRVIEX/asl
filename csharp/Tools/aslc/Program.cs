// The ASL compiler: source to a compiled file (.aslx), the one form the runtime loads (Docs/ASLX.md).
//
//   aslc file.asl [-I dir]... [--no-project] [--host-api api.json] [--strip] [-o file.aslx]
//       compiles file.asl, with every .asl under each -I folder as the modules it may import, against a host's API;
//       writes file.aslx beside it unless -o says where. Errors as file:line:col: severity CODE: message; exit 1.
//       The nearest asl.json in the file's folder or above it adds its "include" entries after the -I folders (as
//       the language server does; ASLProjectFile); --no-project leaves it out.
//   aslc --dump file.aslx       the file's tables and code as text
//   aslc --check file.aslx [--host-api api.json]
//       read, verified and linked against this runtime and the host, not run: "ok", or every problem (exit 1)
//   aslc --run file.aslx [--host-api api.json]
//       loads the file and runs it: what it prints, then what it gives back
//   aslc --bench file.asl [-I dir]... [--host-api api.json] [-n 20] [--run]
//       times loading it from source (compile, then load) against loading its .aslx, best and median of n loads after a
//       warm-up; --run also times running it each way
//
// Exit codes: 0 done, 1 the program does not compile (or the file does not load), 2 the command line or a file is wrong.
using System.Text;
using ASL;
using ASL.Image;

string? input = null;
string? output = null;
string? hostAPI = null;
bool strip = false;
bool dump = false;
bool check = false;
bool bench = false;
bool run = false;
bool noProject = false;
int repeats = 20;
var includes = new List<string>();

for (int i = 0; i < args.Length; i++)
{
    string arg = args[i];
    string? Value()
    {
        if (i + 1 < args.Length) return args[++i];
        Console.Error.WriteLine($"aslc: {arg} needs a value");
        return null;
    }

    switch (arg)
    {
        case "-o": output = Value(); if (output is null) return 2; break;
        case "-I": if (Value() is { } dir) includes.Add(dir); else return 2; break;
        case "--host-api": hostAPI = Value(); if (hostAPI is null) return 2; break;
        case "--strip": strip = true; break;
        case "--dump": dump = true; break;
        case "--check": check = true; break;
        case "--bench": bench = true; break;
        case "--run": run = true; break;
        case "--no-project": noProject = true; break;
        case "-n": if (Value() is { } n && int.TryParse(n, out repeats) && repeats > 0) break; Console.Error.WriteLine("aslc: -n needs a count"); return 2;
        case "-h" or "--help": Usage(); return 0;
        default:
            if (arg.StartsWith("-I", StringComparison.Ordinal) && arg.Length > 2) includes.Add(arg[2..]);
            else if (arg.StartsWith('-')) { Console.Error.WriteLine($"aslc: unknown option {arg}"); Usage(); return 2; }
            else if (input is null) input = arg;
            else { Console.Error.WriteLine($"aslc: one file at a time ({input}, {arg})"); return 2; }
            break;
    }
}

if (input is null)
{
    Usage();
    return 2;
}

if (!File.Exists(input))
{
    Console.Error.WriteLine($"{input}: error: no such file");
    return 2;
}

ASLXHost? host = null;
if (hostAPI is not null)
{
    try
    {
        host = ASLXHost.Load(hostAPI);
    }
    catch (Exception e) when (e is IOException or FormatException or UnauthorizedAccessException)
    {
        Console.Error.WriteLine($"{hostAPI}: error: {e.Message}");
        return 2;
    }
}

if (dump || check || (run && !bench))
{
    byte[] bytes = File.ReadAllBytes(input);
    if (dump)
    {
        try
        {
            Console.Write(ASLX.Dump(bytes));
            return 0;
        }
        catch (ASLXException e)
        {
            foreach (string problem in e.Problems) Console.Error.WriteLine($"{input}: error: {problem}");
            return 1;
        }
    }

    if (run)
    {
        try
        {
            using ASLScript script = ASLScript.Load(bytes, new ASLOptions { Host = host });
            object? result = script.RunUntilSettled(script.Run());
            if (result is not null) Console.WriteLine(result.ToString());
            return 0;
        }
        catch (Exception e) when (e is ASLXException or ASLException)
        {
            Console.Error.WriteLine($"{input}: error: {e.Message}");
            return 1;
        }
    }

    IReadOnlyList<string> problems = ASLX.Check(bytes, host);
    foreach (string problem in problems) Console.Error.WriteLine($"{input}: error: {problem}");
    if (problems.Count == 0) Console.WriteLine("ok");
    return problems.Count == 0 ? 0 : 1;
}

// The modules a program may import: every .asl under the include folders, named by their path inside it
string entryPath = Path.GetFullPath(input);
var paths = new Dictionary<string, string>(StringComparer.Ordinal) { [Path.GetFileName(input)] = input };
var sources = new List<SourceFile>();
foreach (string include in includes)
{
    if (!Directory.Exists(include))
    {
        Console.Error.WriteLine($"{include}: error: no such include folder");
        return 2;
    }

    foreach (string file in Directory.GetFiles(include, "*.asl", SearchOption.AllDirectories).Order(StringComparer.Ordinal))
    {
        if (Path.GetFullPath(file) == entryPath) continue;
        string name = Path.GetRelativePath(include, file).Replace(Path.DirectorySeparatorChar, '/');
        if (paths.ContainsKey(name)) continue;
        paths[name] = file;
        sources.Add(new SourceFile(name, File.ReadAllText(file)));
    }
}

// The nearest asl.json: its include entries after the -I folders (a module's made declarations left out where its
// source is here already)
if (!noProject)
{
    ASLProjectFile? project;
    try { project = ASLProjectFile.Find(Path.GetDirectoryName(entryPath) ?? "."); }
    catch (InvalidDataException e)
    {
        Console.Error.WriteLine($"{e.Message}: error: not a project file");
        return 2;
    }
    if (project is not null)
    {
        foreach (string missing in project.Missing())
        {
            Console.Error.WriteLine($"{project.Path}: error: \"{missing}\" names no file or folder");
            return 2;
        }
        var declared = new HashSet<string>(sources.Select(s => ASLProjectFile.ModuleName(s.Text)).Append(ASLProjectFile.ModuleName(File.ReadAllText(input))).OfType<string>(), StringComparer.Ordinal);
        foreach (var (file, name) in project.Files(declared))
        {
            if (string.Equals(file, entryPath, StringComparison.OrdinalIgnoreCase) || paths.ContainsKey(name)) continue;
            paths[name] = file;
            sources.Add(new SourceFile(name, File.ReadAllText(file)));
        }
    }
}

if (host is not null)
{
    foreach (SourceFile api in host.Sources) paths.TryAdd(api.Name, (hostAPI ?? "api.json") + "#" + api.Name);
}

var options = new ASLOptions { FileName = Path.GetFileName(input), Sources = sources, Host = host, Strip = strip };
if (bench) return Bench(File.ReadAllText(input), options);
ASLXCompiled compiled;
try
{
    compiled = ASLX.Compile(File.ReadAllText(input), options);
}
catch (ASLCompileException errors)
{
    foreach (Diagnostic error in errors.Errors) Console.Error.WriteLine(Line(error));
    Console.Error.WriteLine($"aslc: {input}: {errors.Errors.Count} error{(errors.Errors.Count == 1 ? "" : "s")}");
    return 1;
}

foreach (Diagnostic warning in compiled.Warnings) Console.Error.WriteLine(Line(warning));

output ??= Path.ChangeExtension(input, ".aslx");
string? folder = Path.GetDirectoryName(Path.GetFullPath(output));
if (folder is not null) Directory.CreateDirectory(folder);
File.WriteAllBytes(output, compiled.Bytes);
Console.WriteLine($"{output}: {compiled.Bytes.Length} bytes");
return 0;

// file:line:col: severity CODE: message, the file as it is on disk
string Line(Diagnostic d)
{
    string severity = d.Severity switch { Severity.Warning => "warning", Severity.Fatal => "fatal", _ => "error" };
    if (d.File is not { } file) return $"{input}: {severity} {d.Number}: {d.Message} [{d.Code}]";
    LineColumn at = file.PositionOf(d.Span.Start);
    string path = paths.TryGetValue(file.Name, out string? onDisk) ? onDisk : file.Name;
    return $"{path}:{at.Line}:{at.Column}: {severity} {d.Number}: {d.Message} [{d.Code}]";
}

// Loading from source (compile, then load the file made in memory) against loading the compiled file
int Bench(string source, ASLOptions options)
{
    byte[] image = ASLX.Compile(source, options).Bytes;
    double[] Time(Func<ASLScript> load, bool andRun, out double[] runs)
    {
        using (ASLScript warm = load())
        {
            if (andRun) warm.Run();
        }

        var loads = new double[repeats];
        runs = new double[andRun ? repeats : 0];
        for (int i = 0; i < repeats; i++)
        {
            var clock = System.Diagnostics.Stopwatch.StartNew();
            using ASLScript script = load();
            loads[i] = clock.Elapsed.TotalMilliseconds;
            if (!andRun) continue;
            clock.Restart();
            script.Run();
            runs[i] = clock.Elapsed.TotalMilliseconds;
        }

        return loads;
    }

    static string Of(double[] times)
    {
        if (times.Length == 0) return "-";
        double[] sorted = [.. times.Order()];
        return $"best {sorted[0]:0.00} ms, median {sorted[sorted.Length / 2]:0.00} ms";
    }

    var compile = new double[repeats];
    for (int i = 0; i < repeats; i++)
    {
        var clock = System.Diagnostics.Stopwatch.StartNew();
        ASLX.Compile(source, options);
        compile[i] = clock.Elapsed.TotalMilliseconds;
    }

    double[] fromSource = Time(() => ASLScript.Forge(source, options), run, out double[] runSource);
    double[] fromImage = Time(() => ASLScript.Load(image, options), run, out double[] runImage);
    Console.WriteLine($"{input}: {source.Length} chars of source, {image.Length} bytes compiled, {repeats} times each");
    Console.WriteLine($"  compile to .aslx      {Of(compile)}");
    Console.WriteLine($"  load from source      {Of(fromSource)}");
    Console.WriteLine($"  load from .aslx       {Of(fromImage)}");
    if (run)
    {
        Console.WriteLine($"  run (from source)     {Of(runSource)}");
        Console.WriteLine($"  run (from .aslx)      {Of(runImage)}");
    }

    return 0;
}

static void Usage()
{
    var text = new StringBuilder();
    text.AppendLine("usage: aslc file.asl [-I include_dir]... [--no-project] [--host-api api.json] [--strip] [-o file.aslx]");
    text.AppendLine("       aslc --dump file.aslx");
    text.AppendLine("       aslc --check file.aslx [--host-api api.json]");
    text.AppendLine("       aslc --run file.aslx [--host-api api.json]");
    text.AppendLine("       aslc --bench file.asl [-I include_dir]... [--host-api api.json] [-n 20] [--run]");
    Console.Error.Write(text.ToString());
}
