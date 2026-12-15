namespace ASL.Tests.Unit;

using ASL.Runtime;

/// <summary>Several entries compiled as one program (<see cref="ASLProgram"/>): compiled once, each entry its own script
/// with its own state, host bindings and objects, as if it had been compiled alone.</summary>
public class ProgramTests
{
    // A module both entries import, with state of its own: a counter, a list, and a function the host answers
    private const string Shared = """
        module Shared
        {
            import { List } from System.Collections;

            public static class Counter
            {
                public static count: int = 0;
                public static seen: List<string> = new List<string>();
                public static function add(who: string): int { Counter.count += 1; Counter.seen.add(who); return Counter.count; }
            }

            public static class Host
            {
                public extern static function name(): string;
            }

            public function hello(): string { return "hello " + Host.name(); }
        }
        """;

    // Two entries, both App.asl (in folders of their own), each with its own top
    private const string First = """
        import { Counter, hello } from Shared;
        function App(): string { return "first"; }
        Counter.add("first");
        Counter.add("first");
        """;

    private const string Second = """
        import { Counter, hello } from Shared;
        function App(): string { return "second"; }
        Counter.add("second");
        """;

    private static IReadOnlyList<ASLScript> Start()
        => ASLProgram.Compile([new SourceFile("ui/first/App.asl", First), new SourceFile("ui/second/App.asl", Second)],
            [new SourceFile("Shared.asl", Shared)]).Start();

    [Fact]
    public void EachEntryHasItsOwnState()
    {
        IReadOnlyList<ASLScript> scripts = Start();
        Assert.Equal(2, scripts.Count);
        using ASLScript first = scripts[0];
        using ASLScript second = scripts[1];

        // Each runs its own top, against its own statics
        first.Run();
        second.Run();
        // first's top added twice, second's once: each count goes on from its own
        Assert.Equal(3, first.Call<int>("Shared.Counter.add", "host"));
        Assert.Equal(2, second.Call<int>("Shared.Counter.add", "host"));
        Assert.Equal(4, first.Call<int>("Shared.Counter.add", "host"));
        Assert.Equal(3, second.Call<int>("Shared.Counter.add", "host"));
    }

    [Fact]
    public void EachEntryHasItsOwnBindings()
    {
        IReadOnlyList<ASLScript> scripts = Start();
        using ASLScript first = scripts[0];
        using ASLScript second = scripts[1];
        first.Bind("Shared.Host.name", (_, _) => ScriptContext.Text("one"));
        second.Bind("Shared.Host.name", (_, _) => ScriptContext.Text("two"));
        Assert.Equal("hello one", first.Call<string>("Shared.hello"));
        Assert.Equal("hello two", second.Call<string>("Shared.hello"));
    }

    [Fact]
    public void OneGoneTheOtherGoesOn()
    {
        IReadOnlyList<ASLScript> scripts = Start();
        ASLScript first = scripts[0];
        using ASLScript second = scripts[1];
        first.Run();
        second.Run();
        first.Dispose();

        // The other still makes objects of the shared module's types, and collects
        for (int i = 0; i < 2000; i++) second.Call<int>("Shared.Counter.add", "again " + i);
        Assert.Equal(2002, second.Call<int>("Shared.Counter.add", "last"));
    }

    [Fact]
    public void ACompileErrorNamesItsFile()
    {
        var failed = Assert.Throws<ASLCompileException>(() => ASLProgram.Compile(
            [new SourceFile("ui/first/App.asl", First), new SourceFile("ui/broken/App.asl", "const x: int = \"text\";")],
            [new SourceFile("Shared.asl", Shared)]));
        Assert.Contains("ui/broken/App.asl", failed.Message);
    }
}
