using System.Diagnostics;

namespace ASL.Tests.E2E;

/// <summary>
/// The command line, end to end: asl-run (Tools/asl-run) built and started as a process, as a person or a tool runs it —
/// a script run, a mistake reported with its line, a fault, a UI folder checked, every example against its golden.
/// </summary>
public class CommandLineTests : IDisposable
{
    private static readonly Lazy<string> Runner = new(Build);
    private readonly string _folder = Directory.CreateTempSubdirectory("asl-cli-").FullName;

    public void Dispose() => Directory.Delete(_folder, true);

    [Fact]
    public void AScriptRunsAndPrintsWhatItReturned()
    {
        (int code, string output) = Run(Write("answer.asl", "return 6 * 7;"), "--plain");
        Assert.Equal(0, code);
        Assert.Equal("42", output.Trim());
    }

    [Fact]
    public void AMistakeIsReportedWithItsLineAndFails()
    {
        (int code, string output) = Run(Write("typo.asl", "const score = 1;\nreturn scroe + 1;"), "--plain");
        Assert.NotEqual(0, code);
        Assert.Contains("typo.asl(2,8): error ASL309: no name 'scroe' in scope", output, StringComparison.Ordinal);
        Assert.Contains("^^^^^", output, StringComparison.Ordinal);
    }

    [Fact]
    public void AFaultWhileRunningFails()
    {
        (int code, string output) = Run(Write("fault.asl", "const a = [1];\nreturn a[5];"), "--plain");
        Assert.NotEqual(0, code);
        Assert.Contains("index 5 is outside an array of 1", output, StringComparison.Ordinal);
    }

    [Fact]
    public void CheckingCompilesOnly()
    {
        // A loop that never ends: checked, never run
        (int code, string output) = Run(Write("forever.asl", "while (true) { }\nreturn 0;"), "--check");
        Assert.Equal(0, code);
        Assert.Equal("ok", output.Trim());
    }

    [Fact]
    public void AUIFolderIsCheckedWithItsModules()
    {
        Write("ui/App.asl", """
            import { Tag } from React;
            import { Card } from Cards;
            function App(): Tag { return <Card title="Wheat" />; }
            """);
        Write("ui/Card.asl", """
            module Cards
            {
                import { Tag } from React;
                import { View, Text } from React.Native;
                public function Card({ title }: { title: string }): Tag { return <View><Text>{title}</Text></View>; }
            }
            """);
        (int code, string output) = Run(Path.Combine(_folder, "ui"), "--check");
        Assert.Equal(0, code);
        Assert.Equal("ok", output.Trim());

        Write("ui/Card.asl", "module Cards { public function Card(): int { return \"no\"; } }");
        (int failedCode, string errors) = Run(Path.Combine(_folder, "ui"), "--check");
        Assert.NotEqual(0, failedCode);
        Assert.Contains("Card.asl(1,", errors, StringComparison.Ordinal);
    }

    [Fact]
    public void AFolderIncludesSharedModulesOnce()
    {
        Write("app/Main.asl", "import { answer } from Shared; return answer();");
        Write("lib/Shared.asl", "module Shared { public function answer(): int { return 42; } }");
        Write("asl.json", """{"include":["lib", "app"]}""");
        (int code, string output) = Run(Path.Combine(_folder, "app"), "--plain");
        Assert.Equal(0, code);
        Assert.Equal("42", output.Trim());

        (code, output) = Run(Path.Combine(_folder, "app"), "--with", Path.Combine(_folder, "lib"), "--plain");
        Assert.Equal(0, code);
        Assert.Equal("42", output.Trim());
    }

    [Fact]
    public void EveryExampleMatchesItsGolden()
    {
        (int code, string output) = Run();
        Assert.Equal(0, code);
        Assert.Matches(@"(\d+)/\1 in", output);
        Assert.DoesNotContain("DIFFERS", output, StringComparison.Ordinal);
    }

    private string Write(string name, string text)
    {
        string path = Path.Combine(_folder, name);
        Directory.CreateDirectory(Path.GetDirectoryName(path)!);
        File.WriteAllText(path, text);
        return path;
    }

    private static (int Code, string Output) Run(params string[] arguments)
    {
        var start = new ProcessStartInfo("dotnet") { RedirectStandardOutput = true, RedirectStandardError = true, UseShellExecute = false };
        start.ArgumentList.Add(Runner.Value);
        foreach (string argument in arguments) start.ArgumentList.Add(argument);
        using Process process = Process.Start(start)!;
        Task<string> error = process.StandardError.ReadToEndAsync();
        string output = process.StandardOutput.ReadToEnd();
        process.WaitForExit();
        return (process.ExitCode, output + error.Result);
    }

    // asl-run built (Release, as it is shipped) once for the tests, its dll's path
    private static string Build()
    {
        string asl = AppContext.BaseDirectory;
        while (asl.Length > 1 && !File.Exists(Path.Combine(asl, "Tests", "ASL.Tests.csproj")))
        {
            asl = Path.GetDirectoryName(asl.TrimEnd(Path.DirectorySeparatorChar)) ?? "/";
        }

        string project = Path.Combine(asl, "Tools", "asl-run");
        var start = new ProcessStartInfo("dotnet", "build -c Release -nologo -v q") { WorkingDirectory = project, RedirectStandardOutput = true, UseShellExecute = false };
        using Process build = Process.Start(start)!;
        string said = build.StandardOutput.ReadToEnd();
        build.WaitForExit();
        Assert.True(build.ExitCode == 0, "asl-run does not build:\n" + said);
        return Path.Combine(project, "bin", "Release", "net8.0", "asl-run.dll");
    }
}
