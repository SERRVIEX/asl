namespace ASL.Tests.Language;

/// <summary><c>using</c>, as C# has it: <c>using (const d = make()) { }</c> and <c>using (value) { }</c> call the
/// value's <c>dispose()</c> however the block ends (at its end, by <c>return</c>, by an exception), in a function and
/// straight in the script. A type is named with <c>type</c>, not <c>using</c> (<see cref="ModuleTests"/>). Each case
/// returns what it computed; it has to be exactly this.</summary>
public class UsingTests
{
    private const string Prelude = """
        import { IDisposable, InvalidOperationException } from System;
        import { List } from System.Collections;

        class Door implements IDisposable
        {
            public static log = new List<string>();
            public final name: string;
            public Door(name: string) { self.name = name; }
            public function dispose(): void { Door.log.add("closed " + self.name); }
        }

        """;

    private static readonly Dictionary<string, (string Expected, string Source)> Cases = new()
    {
        ["straight in the script"] = ("in, closed a", """
            using (const d = new Door("a")) { Door.log.add("in"); }
            return Door.log.join(", ");
            """),
        ["in a function, left by return"] = ("7, closed b", """
            function read(): int
            {
                using (const d = new Door("b")) { return 7; }
            }
            const n = read();
            return $"{n}, {Door.log.join(", ")}";
            """),
        ["a value made before, and an exception"] = ("closed front, closed back, stuck", """
            const front = new Door("front");
            using (front) { }
            try
            {
                using (const back = new Door("back")) { throw new InvalidOperationException("stuck"); }
            }
            catch (InvalidOperationException e) { Door.log.add(e.message()); }
            return Door.log.join(", ");
            """),
    };

    public static TheoryData<string> Names => new([.. Cases.Keys]);

    [Theory]
    [MemberData(nameof(Names))]
    public void EachCaseGivesItsAnswer(string name)
    {
        (string expected, string source) = Cases[name];
        using ASLScript script = ASLScript.Forge(Prelude + source, new ASLOptions { FileName = "using.asl" });
        Assert.Equal(expected, script.RunUntilSettled(script.Run())?.ToString());
    }
}
