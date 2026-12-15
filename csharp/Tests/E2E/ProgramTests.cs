namespace ASL.Tests.E2E;

/// <summary>
/// Whole programs of several files, end to end, loaded the way a host loads them (the entry and the modules beside it,
/// <see cref="ASLOptions.Sources"/>), run to the end and held against what they printed before (golden/programs/).
/// </summary>
public class ProgramTests
{
    /// <summary>A roguelike of seven files played by nobody: the same seed, the same game. Between them the files use
    /// classes, structs, enums, interfaces, inheritance, generics, delegates, closures, properties, exceptions, objects,
    /// elements and a promise.</summary>
    [Fact]
    public void ARoguelikeOfSevenFilesPlaysTheSameGame() => Plays("game");

    /// <summary>The same game again with a collection every 64 KB: what the collector frees mid-game is never what the
    /// game still holds.</summary>
    [Fact]
    public void TheRoguelikeSurvivesCollectingOften()
    {
        long? before = Forge.Sweeper.ForcedThreshold;
        Forge.Sweeper.ForcedThreshold = 64 << 10;
        try
        {
            Plays("game");
        }
        finally
        {
            Forge.Sweeper.ForcedThreshold = before;
        }
    }

    private static void Plays(string program)
    {
        string folder = Path.Combine(AppContext.BaseDirectory, "corpus", program);
        var modules = Directory.GetFiles(folder, "*.asl")
            .Where(f => Path.GetFileName(f) != "Main.asl")
            .Order(StringComparer.Ordinal)
            .Select(f => new SourceFile(Path.GetFileName(f), File.ReadAllText(f)))
            .ToList();
        string expected = File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "golden", "programs", program + ".txt")).TrimEnd();

        // On a thread with a game's main-thread stack, as the game runs scripts
        string? printed = null;
        Exception? failed = null;
        var thread = new Thread(() =>
        {
            try
            {
                using ASLScript script = ASLScript.Forge(File.ReadAllText(Path.Combine(folder, "Main.asl")), new ASLOptions { FileName = "Main.asl", Sources = modules });
                printed = script.RunUntilSettled(script.Run())?.ToString()?.TrimEnd();
            }
            catch (Exception thrown)
            {
                failed = thrown;
            }
        }, 8 * 1024 * 1024);
        thread.Start();
        thread.Join();
        if (failed is not null) System.Runtime.ExceptionServices.ExceptionDispatchInfo.Capture(failed).Throw();
        Assert.Equal(expected, printed);
    }
}
