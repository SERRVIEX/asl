// Runs ASL programs on Forge: the examples against their goldens, or any program.
//
//   asl-run                    every example that has a golden, compared against it
//   asl-run --bench            the benchmarks, the same way
//   asl-run <example> [-n 5]   just that one: what it returned, and its best time over n runs
//   asl-run file.asl [--plain] any program: its Program.Run (--plain: only what it returned)
//   asl-run <file | folder> --check   compiled only, not run: every error and warning, or "ok" (a UI folder needs its host to run);
//   asl-run <file | folder> --fix     every .asl mended by the lint's sure fixes (unused imports, unreachable code);
//   asl-run <folder> --with <folder>   add modules alongside the include entries in the nearest asl.json
//   asl-run <example> --list   the Forge instructions each of its functions was lowered to
//   asl-run --cover            every function of every example lowered (none run): what cannot be
//   asl-run <example> -d       its bytecode
//   asl-run [programs as above] --aot Compiled.cs   their functions as C# (class ASLCompiled), not run; build that into this
//                              tool with `dotnet build Tools/asl-run -c Release -p:AOT=/path/Compiled.cs` and they run compiled
//   --collect-often            collects every 64 KB allocated: what a missed reference breaks, sooner
//
// One process for all of them; each program gets its own compilation, the standard library included.
using System.Diagnostics;
using System.Globalization;
using ASL;
using ASL.Bytecode;
using ASL.Forge;
using ASL.Runtime;

// Up out of bin/<configuration>/<framework>/ to the tool, and up again to ASL's own folder (the one with its tests)
string root = AppContext.BaseDirectory;
while (root.Length > 1 && !File.Exists(Path.Combine(root, "Tests", "ASL.Tests.csproj")))
{
    root = Path.GetDirectoryName(root.TrimEnd(Path.DirectorySeparatorChar)) ?? "/";
}

string corpus = Path.Combine(root, "Tests", "corpus");
string goldens = Path.Combine(root, "Tests", "golden");

string? only = null;
string? aot = null;
var compiled = new List<ASLScript>();
int repeats = 1;
bool bench = false;
bool dump = false;
bool plain = false;
bool list = false;
bool cover = false;
bool check = false;
bool fix = false;
var with = new List<string>();

for (int i = 0; i < args.Length; i++)
{
    switch (args[i])
    {
        case "-n": repeats = Math.Max(1, int.Parse(args[++i], CultureInfo.InvariantCulture)); break;
        case "-d": dump = true; break;
        case "--bench": bench = true; break;
        case "--plain": plain = true; break;
        case "--check": check = true; break;
        case "--fix": fix = true; break;
        case "--with": with.Add(args[++i]); break;
        case "--list": list = true; break;
        case "--cover": cover = true; break;
        case "--aot": aot = args[++i]; break;
        case "--collect-often": ASL.Forge.Sweeper.ForcedThreshold = 64 << 10; break;
        default: only = args[i]; break;
    }
}

List<string> programs = only is not null
    ? [only]
    : [.. Directory.GetFiles(bench ? Path.Combine(goldens, "bench") : goldens, "*.txt")
        .Select(Path.GetFileNameWithoutExtension)
        .OfType<string>()
        .Order(StringComparer.Ordinal)];

// --fix: every .asl of the file or folder mended by the fixes the compiler is sure of (unused imports, unreachable code)
if (fix)
{
    int mended = 0;
    foreach (string program in programs)
    {
        string[] files = Directory.Exists(program) ? Directory.GetFiles(program, "*.asl", SearchOption.AllDirectories) : [program];
        foreach (string file in files.Order(StringComparer.Ordinal))
        {
            string text = File.ReadAllText(file);
            string fixedText = ASLLint.Fix(Path.GetFileName(file), text);
            if (fixedText == text) continue;
            File.WriteAllText(file, fixedText);
            Console.WriteLine($"fixed {Path.GetRelativePath(Directory.Exists(program) ? program : Path.GetDirectoryName(program) ?? ".", file)}");
            mended++;
        }
    }

    Console.WriteLine(mended == 0 ? "nothing to fix" : $"{mended} files fixed");
    return 0;
}

var whole = Stopwatch.StartNew();
int failed = 0;
foreach (string program in programs)
{
    // A folder is a program of several files: a UI's App.asl (its App mounted, as React's root.render does) or a
    // program's Main.asl, and the modules beside it
    string entry = Directory.Exists(program) && File.Exists(Path.Combine(program, ReactApp.FileName)) ? ReactApp.FileName : "Main.asl";
    bool isFolder = Directory.Exists(program) && File.Exists(Path.Combine(program, entry));
    bool isFile = isFolder || (program.EndsWith(".asl", StringComparison.Ordinal) && File.Exists(program));
    string path = isFolder ? Path.Combine(program, entry) : isFile ? program : Path.Combine(corpus, program + ".asl");
    SourceFile[] modules;
    try
    {
        modules = isFolder ? Modules(program, path, with) : [];
    }
    catch (Exception error) when (error is IOException or InvalidDataException or UnauthorizedAccessException)
    {
        Console.Error.WriteLine(error.Message);
        failed++;
        continue;
    }

    if (!File.Exists(path))
    {
        Console.WriteLine($"{program,-14} no such program");
        failed++;
        continue;
    }

    string name = isFile ? Path.GetFileNameWithoutExtension(path) : program;
    var options = new ASLOptions { FileName = Path.GetFileName(path), Listings = list, KeepBytecode = dump, Sources = modules, ApprovedDomains = ASLDomains.Any };
    var clock = Stopwatch.StartNew();
    ASLScript script;
    try
    {
        string text = File.ReadAllText(path);
        script = ASLScript.Forge(ReactApp.IsApp(path) ? ReactApp.WithMount(text, Path.GetFileName(path)) : text, options);
    }
    catch (ASLCompileException errors)
    {
        if (check)
        {
            foreach (Diagnostic error in errors.Errors)
            {
                Console.WriteLine(error.Format());
            }
        }
        else
        {
            Console.WriteLine($"{name,-14} does not compile");
            Console.WriteLine(errors.Message);
        }

        failed++;
        continue;
    }

    if (aot is not null)
    {
        compiled.Add(script);
        continue;
    }

    using (script)
    {
        if (check)
        {
            // It compiles: what it warns of (the language's lint among them), then ok
            foreach (Diagnostic warning in script.Warnings)
            {
                Console.WriteLine(warning.Format());
            }

            Console.WriteLine(script.Warnings.Count > 0 ? $"ok, {script.Warnings.Count} warnings" : "ok");
            continue;
        }

        if (dump)
        {
            Console.WriteLine(BytecodePrinter.Print(script.Module));
        }

        if (cover)
        {
            foreach ((string function, string why) in ForgeListing.Failures(script))
            {
                Console.WriteLine($"{name,-14} {function}: {why}");
                failed++;
            }

            continue;
        }

        BindDemoHost(script);
        script.Prepare();
        double ready = clock.Elapsed.TotalMilliseconds;
        object? result = null;
        string? failure = null;
        double best = double.MaxValue;
        for (int run = 0; run < repeats && failure is null; run++)
        {
            clock.Restart();
            try
            {
                // A promise it gave back (`return main();`) is waited for, the event loop run until it settles
                result = script.RunUntilSettled(script.Run());

                // Then on, as long as timers wait: a script's setTimeout runs before the tool ends
                for (long wait = script.RunEventLoop(); wait >= 0; wait = script.RunEventLoop())
                {
                    System.Threading.Thread.Sleep((int)Math.Min(wait, 50));
                }
            }
            catch (ASLException thrown)
            {
                failure = $"{thrown.ScriptType}: {thrown.ScriptMessage}";
            }

            best = Math.Min(best, clock.Elapsed.TotalMilliseconds);
        }

        string text = result as string ?? result?.ToString() ?? string.Empty;
        if (plain)
        {
            Console.WriteLine(failure ?? text.TrimEnd('\n'));
            failed += failure is null ? 0 : 1;
            continue;
        }

        if (list)
        {
            foreach ((string function, string listing) in ForgeListing.Of(script).Where(l => l.Name.StartsWith("Example.", StringComparison.Ordinal)))
            {
                Console.WriteLine($"-- {function}\n{listing}");
            }
        }

        // Line by line, whatever endings the checkout gave the golden (a Windows one has CRLF)
        string? golden = Golden(name);
        string verdict = failure is not null ? "THREW"
            : golden is null ? "ran"
            : Lines(File.ReadAllText(golden)) == Lines(text) ? "MATCHES" : "DIFFERS";
        Console.WriteLine(string.Create(CultureInfo.InvariantCulture,
            $"{name,-14} {verdict,-8} ready {ready,6:0}ms   ran {best,8:0.00}ms{(repeats > 1 ? $" (best of {repeats})" : string.Empty)}"));
        if (failure is not null)
        {
            Console.WriteLine("    " + failure);
            failed++;
        }
        else if (verdict == "DIFFERS")
        {
            FirstDifference(File.ReadAllText(golden!), text);
            failed++;
        }
        else if (golden is null)
        {
            Console.WriteLine(text.TrimEnd('\n'));
        }
    }
}

if (aot is not null)
{
    File.WriteAllText(aot, ASL.AOT.ForgeAOT.Generate(compiled, "ASLCompiled"));
    Console.WriteLine($"{aot}: {compiled.Count} programs");
    return failed == 0 ? 0 : 1;
}

if (!plain && !check)
{
    using Process self = Process.GetCurrentProcess();
    Console.WriteLine(string.Create(CultureInfo.InvariantCulture,
        $"{programs.Count - failed}/{programs.Count} in {whole.ElapsedMilliseconds:N0}ms, {GC.GetTotalAllocatedBytes() >> 20}MB allocated, {self.PeakWorkingSet64 >> 20}MB resident, Forge heap {ForgeStats.AllocatedBytes >> 20}MB allocated"));
    if (ForgeCompiled.Registered > 0) Console.WriteLine($"functions: {ForgeCompiled.Attached} compiled, {ForgeCompiled.Interpreted} interpreted");
}

return failed == 0 ? 0 : 1;

string? Golden(string program)
{
    string plainGolden = Path.Combine(goldens, program + ".txt");
    if (File.Exists(plainGolden))
    {
        return plainGolden;
    }

    string heavy = Path.Combine(goldens, "bench", program + ".txt");
    return File.Exists(heavy) ? heavy : null;
}

// A text's lines with LF endings, the last ones off
static string Lines(string text) => text.ReplaceLineEndings("\n").TrimEnd('\n');

// Where the output first parts from the golden, both ways
static void FirstDifference(string expected, string got)
{
    string[] want = Lines(expected).Split('\n');
    string[] have = Lines(got).Split('\n');
    int at = 0;
    while (at < want.Length && at < have.Length && want[at] == have[at])
    {
        at++;
    }

    Console.WriteLine($"    line {at + 1}: expected {(at < want.Length ? want[at] : "(end)")}");
    Console.WriteLine($"    line {at + 1}: got      {(at < have.Length ? have[at] : "(end)")}");
}

// The host side of the guide's extern example (Example.NativeBuffer): buffers of longs, by handle
static void BindDemoHost(ASLScript script)
{
    var buffers = new List<long[]>();
    script.Bind("Example.NativeBuffer.create", (_, args) =>
    {
        buffers.Add(new long[args[0].Bits]);
        return Value.Int(buffers.Count - 1);
    });
    script.Bind("Example.NativeBuffer.set", (_, args) =>
    {
        buffers[(int)args[0].Bits][args[1].Bits] = args[2].Bits;
        return Value.Null;
    });
    script.Bind("Example.NativeBuffer.sum", (_, args) => Value.Int(buffers[(int)args[0].Bits].Sum()));
}

// Local sources, explicit --with folders and project includes may overlap. Compile each file once.
static SourceFile[] Modules(string program, string entry, List<string> with)
{
    var modules = new List<SourceFile>();
    var seen = new HashSet<string>(OperatingSystem.IsWindows() ? StringComparer.OrdinalIgnoreCase : StringComparer.Ordinal)
    {
        Path.GetFullPath(entry)
    };

    void Add(string file, string name)
    {
        if (seen.Add(Path.GetFullPath(file))) modules.Add(new SourceFile(name, File.ReadAllText(file)));
    }

    foreach (string folder in with.Prepend(program))
    {
        string prefix = folder == program ? "" : "library/";
        foreach (string file in Directory.EnumerateFiles(folder, "*.asl", SearchOption.AllDirectories).Order(StringComparer.Ordinal))
            Add(file, prefix + Path.GetRelativePath(folder, file).Replace(Path.DirectorySeparatorChar, '/'));
    }

    if (ASLProjectFile.Find(program) is { } project)
    {
        if (project.Missing().FirstOrDefault() is { } missing)
            throw new InvalidDataException($"{project.Path}: \"{missing}\" names no file or folder");

        var declared = new HashSet<string>(modules.Select(s => ASLProjectFile.ModuleName(s.Text)).OfType<string>(), StringComparer.Ordinal);
        foreach (var (file, name) in project.Files(declared)) Add(file, "library/" + name);
    }

    return [.. modules];
}
