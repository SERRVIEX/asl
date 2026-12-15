namespace ASL.Tests.E2E;

using ASL.Bytecode;
using ASL.Forge;
using ASL.Runtime;
using ASL.Semantics;

/// <summary>Every example on Forge alone, against what the interpreter's goldens say it prints.</summary>
/// <remarks>
/// Every example lowers and prints its golden exactly; the floor is all nineteen, so a change that
/// leaves one behind on the interpreter fails here.
/// </remarks>
public class GoldenTests
{
    /// <summary>The examples Forge runs entirely, at least.</summary>
    private const int Lowered = 19;

    [Fact]
    public void EveryExampleForgeRunsPrintsItsGolden() => OnGameThread(PrintsGoldens);

    [Fact]
    public void EveryExampleSurvivesCollectingOften() => OnGameThread(SurvivesCollecting);

    // On a thread with a game's main-thread stack (8 MB): a script call nests on the host's stack, so the
    // `recursion` example's depth depends on it, and a test runner's worker threads have less
    private static void OnGameThread(Action body)
    {
        Exception? failed = null;
        var thread = new Thread(() =>
        {
            try
            {
                body();
            }
            catch (Exception thrown)
            {
                failed = thrown;
            }
        }, 8 * 1024 * 1024);
        thread.Start();
        thread.Join();
        if (failed is not null)
        {
            System.Runtime.ExceptionServices.ExceptionDispatchInfo.Capture(failed).Throw();
        }
    }

    private static void PrintsGoldens()
    {
        string corpus = Path.Combine(AppContext.BaseDirectory, "corpus");
        var failures = new List<string>();
        int lowered = 0;
        foreach (string golden in Directory.GetFiles(Path.Combine(AppContext.BaseDirectory, "golden"), "*.txt").Order())
        {
            string example = Path.GetFileNameWithoutExtension(golden);
            RuntimeLayout.Clear();
            Layout.Clear();
            var compilation = new Compilation();
            foreach (string path in Directory
                .GetFiles(Path.Combine(corpus, "lib"), "*.asl", SearchOption.AllDirectories)
                .Append(Path.Combine(corpus, example + ".asl")))
            {
                compilation.AddSource(new SourceFile(Path.GetFileName(path), File.ReadAllText(path)));
            }

            compilation.Declare();
            compilation.BindBodies();
            var module = new BytecodeModule("Example");
            new BytecodeGenerator(compilation, module).GenerateAll();

            using var forge = new ForgeModule(module);
            forge.InitializeStatics(compilation);
            BytecodeFunction? run = module.Functions.FirstOrDefault(f => f.Name == "Example.Program.run");
            if (run is null || forge.Compile(run, out _) is not { } entry)
            {
                continue;
            }

            lowered++;
            if (!entry.TryRunToText([], out string? text))
            {
                failures.Add($"{example}: ended with {entry.Failure?.Type}: {entry.Failure?.Message}");
            }
            else if (File.ReadAllText(golden).ReplaceLineEndings("\n").TrimEnd('\n') != (text ?? string.Empty).TrimEnd('\n'))
            {
                failures.Add($"{example}: printed something else");
            }
        }

        Assert.True(failures.Count == 0, string.Join("\n", failures));
        Assert.True(lowered >= Lowered, $"only {lowered} examples lowered, fewer than {Lowered}");
    }

    /// <summary>Every example again with the collector running every 64 kilobytes: what a missing root or
    /// a stale reference does shows here, where a run that never reaches the threshold would hide it.</summary>
    private static void SurvivesCollecting()
    {
        string corpus = Path.Combine(AppContext.BaseDirectory, "corpus");
        var failures = new List<string>();
        Sweeper.ForcedThreshold = 64 * 1024;
        try
        {
            foreach (string golden in Directory.GetFiles(Path.Combine(AppContext.BaseDirectory, "golden"), "*.txt").Order())
            {
                string example = Path.GetFileNameWithoutExtension(golden);
                try
                {
                    using ASLScript script = ASLScript.Forge(File.ReadAllText(Path.Combine(corpus, example + ".asl")), new ASLOptions { FileName = example + ".asl" });
                    string text = script.Run() as string ?? string.Empty;
                    if (File.ReadAllText(golden).ReplaceLineEndings("\n").TrimEnd('\n') != text.TrimEnd('\n'))
                    {
                        failures.Add(example);
                    }
                }
                catch (Exception thrown) when (thrown is not OutOfMemoryException)
                {
                    failures.Add($"{example} ({thrown.GetType().Name}: {thrown.Message})");
                }
            }
        }
        finally
        {
            Sweeper.ForcedThreshold = null;
        }

        Assert.True(failures.Count == 0, "printed something else: " + string.Join(", ", failures));
    }
}
