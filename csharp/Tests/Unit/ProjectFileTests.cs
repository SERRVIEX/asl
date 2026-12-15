namespace ASL.Tests.Unit;

/// <summary>The project file, asl.json (<see cref="ASLProjectFile"/>): the nearest one up the folders, its include
/// entries (a folder, a file, a folder and a pattern), made declarations left out where the module's source is in the
/// program. The Rust side has the same cases (rust/src/scripting/asl_project_file.rs).</summary>
public class ProjectFileTests : IDisposable
{
    private readonly string _root = Path.Combine(Path.GetTempPath(), "asl-project-" + Guid.NewGuid().ToString("N")[..8]);

    public ProjectFileTests() => Directory.CreateDirectory(_root);

    public void Dispose()
    {
        try { Directory.Delete(_root, true); } catch (IOException) { }
    }

    private void Write(string relative, string text)
    {
        string path = Path.Combine(_root, relative);
        Directory.CreateDirectory(Path.GetDirectoryName(path)!);
        File.WriteAllText(path, text);
    }

    [Fact]
    public void TheNearestProjectFileBringsInFoldersFilesAndPatterns()
    {
        Write("api/Core.asl", "module Game { }");
        Write("api/Players.asl", "module Game { }");
        Write("mods/include/Scores.d.asl", "// made\nmodule Scores { }");
        Write("mods/include/Other.d.asl", "module Other { }");
        Write("mods/include/scores.asl", "module Scores { }");
        Write("mods/asl.json", "{\n  // the host\n  \"include\": [\"../api\", \"include/*.d.asl\" /* made */]\n}");
        Directory.CreateDirectory(Path.Combine(_root, "mods/plugins/deep"));

        ASLProjectFile project = ASLProjectFile.Find(Path.Combine(_root, "mods/plugins/deep"))!;
        Assert.NotNull(project);
        Assert.Equal(["../api", "include/*.d.asl"], project.Include);
        Assert.Equal(["Core.asl", "Players.asl", "Other.d.asl", "Scores.d.asl"], project.Files().Select(f => f.Name));
        Assert.Equal(["Core.asl", "Players.asl", "Other.d.asl"], project.Files(new HashSet<string> { "Scores" }).Select(f => f.Name));
        Assert.Empty(project.Missing());
    }

    [Fact]
    public void ABadProjectFileIsAnErrorAndNoneIsNone()
    {
        Assert.Null(ASLProjectFile.Find(_root) is { } found && found.Path.StartsWith(_root, StringComparison.OrdinalIgnoreCase) ? found : null);
        Write("asl.json", "{ \"include\": \"api\" }");
        Assert.Throws<InvalidDataException>(() => ASLProjectFile.Find(_root));
        Write("asl.json", "{ \"include\": [\"nowhere\"] }");
        Assert.Equal(["nowhere"], ASLProjectFile.Find(_root)!.Missing());
    }

    [Fact]
    public void TheModuleASourceDeclares()
    {
        Assert.Equal("Game.Shop", ASLProjectFile.ModuleName("// a\n/* b\n c */\nmodule Game.Shop {"));
        Assert.Null(ASLProjectFile.ModuleName("const x = 1;"));
    }

    [Fact]
    public void AProgramCompilesWithWhatItsProjectFileBringsIn()
    {
        Write("api/Core.asl", "module Game\n{\n    public function twice(n: int): int { return n * 2; }\n}");
        Write("mods/asl.json", "{ \"include\": [\"../api\"] }");
        ASLProjectFile project = ASLProjectFile.Find(Path.Combine(_root, "mods"))!;
        var sources = project.Files().Select(f => new SourceFile(f.Name, File.ReadAllText(f.Path))).ToList();
        using ASLScript script = ASLScript.Forge("import { twice } from Game;\nreturn twice(21);", new ASLOptions { Sources = sources });
        Assert.Equal(42, script.Run());
    }
}
