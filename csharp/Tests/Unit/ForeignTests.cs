namespace ASL.Tests.Unit;

using ASL.Bytecode;
using ASL.Forge;
using ASL.Runtime;

/// <summary>A host object, used from a script.</summary>
/// <remarks>
/// What has to hold is not that the calls arrive — that is the extern mechanism, which the standard
/// library already leans on — but that the object a script is holding <em>is</em> the host's object.
/// Writing through it changes the host's, the same object arrives as the same reference however many
/// times it is handed over, and one that is not there is null. Each script runs on Forge.
/// </remarks>
public class ForeignTests
{
    private sealed class Counter
    {
        public static readonly Counter One = new();

        public int Value { get; set; }

        public void Add(int amount) => Value += amount;

        public override string ToString() => $"Counter({Value})";
    }

    private const string HostDeclarations = """
        module Host
        {
            public class Counter
            {
                public extern value: int { public get; public set; }
                public extern function add(amount: int);
                public extern static function one(): Counter;
                public extern static function none(): Counter;
                public extern static function fresh(): Counter;
            }
        }
        """;

    // The script on Forge, the host's Counter bound to it
    private static string Run(string body)
    {
        RuntimeLayout.Clear();
        Layout.Clear();
        using ASLScript script = ASLScript.Forge($$"""
        module Example
        {
            public static class Program
            {
                public static function run(): string
                {
                    {{body}}
                }
            }
        }
        """, new ASLOptions { FileName = "script.asl", Sources = [new SourceFile("host.asl", HostDeclarations)] });

        new Foreign<Counter>(script.Host, "Host.Counter")
            .Get("value", c => Foreign.Of(c.Value))
            .Set("value", (c, v) => c.Value = (int)v.Bits)
            .Method("add", 1, (c, a) => { c.Add((int)a[0].Bits); return default; })
            .Static("one", 0, _ => Foreign.Of(Counter.One))
            .Static("none", 0, _ => Foreign.Of(null))
            .Static("fresh", 0, _ => Foreign.Of(new Counter()));
        return script.Run() as string ?? string.Empty;
    }

    [Fact]
    public void AScriptWritesThroughToTheHostsObject()
    {
        Counter.One.Value = 0;
        Assert.Equal("11", Run("""
            let c: Host.Counter = Host.Counter.one();
            c.value = 7;
            c.add(4);
            return "" + c.value;
            """));

        // The point: the object the test is holding changed, not a copy of it.
        Assert.Equal(11, Counter.One.Value);
    }

    [Fact]
    public void TheSameObjectHandedOverTwiceIsTheSameReference()
        => Assert.Equal("yes", Run("""
            let a: Host.Counter = Host.Counter.one();
            let b: Host.Counter = Host.Counter.one();
            return a == b ? "yes" : "no";
            """));

    [Fact]
    public void AnObjectThatIsNotThereIsNull()
        => Assert.Equal("yes", Run("""
            let missing: Host.Counter = Host.Counter.none();
            return missing == null ? "yes" : "no";
            """));

    [Fact]
    public void TheHostSaysWhatItsObjectPrintsAs()
    {
        Counter.One.Value = 3;
        Assert.Equal("Counter(3)", Run("""
            let c: Host.Counter = Host.Counter.one();
            return "" + c;
            """));
    }

    [Fact]
    public void AGetterAndItsSetterAreNotTheSameBinding()
    {
        // Both are `Host.Counter.Value`; only the argument count tells them apart, and reading one
        // bound by name alone would run the setter and answer nothing.
        Counter.One.Value = 41;
        Assert.Equal("41", Run("""
            let c: Host.Counter = Host.Counter.one();
            return "" + c.value;
            """));
    }

    [Fact]
    public void ForgeLetsGoOfHostObjectsNoScriptHolds()
    {
        // Two thousand objects made by the host and dropped by the script; collecting every few
        // kilobytes, the table of held objects has to stay small rather than keep them all
        Sweeper.ForcedThreshold = 4096;
        try
        {
            Assert.Equal("1999", Run("""
                let last: int = 0;
                for (let i = 0; i < 2000; i = i + 1)
                {
                    const c = Host.Counter.fresh();
                    c.add(i);
                    last = c.value;
                }

                return "" + last;
                """));
            Assert.True(ForgeForeign.Held < 1000, $"{ForgeForeign.Held} host objects still held");
        }
        finally
        {
            Sweeper.ForcedThreshold = null;
        }
    }
}
