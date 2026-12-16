namespace ASL.Tests.Unit;

using ASL.Runtime;

public class HostBindingTests
{
    private const string Source = """
        class Bridge
        {
            public extern static function read(n: int): int;
            public extern static function tick(): int;
            public extern static function sum(a: int, b: int, c: int, d: int, e: int): int;
        }

        function sample(n: int): int { return Bridge.read(n); }
        function batch(): int { return Bridge.sum(1, 2, 3, 4, 5) + Bridge.tick(); }
        """;

    [Fact]
    public void RebindingAnActiveSiteAffectsItsNextCall()
    {
        using ASLScript script = ASLScript.Forge(Source);
        script.Bind("Bridge.read", (_, a) => Value.Int(a[0].Bits + 1));
        Assert.Equal(8, script.Call<int>("sample", 7));
        script.Bind("Bridge.read", (context, a) =>
        {
            context.Host.Bind("Bridge.read", 1, (_, inner) => Value.Int(inner[0].Bits * 10));
            int nested = script.Call<int>("sample", 3);
            return Value.Int(nested + a[0].Bits);
        });
        Assert.Equal(37, script.Call<int>("sample", 7));
        script.Bind("Bridge.read", (_, _) => Value.Int(100));
        Assert.Equal(70, script.Call<int>("sample", 7));
        script.Bind("Bridge.read", 1, (_, _) => Value.Int(42));
        Assert.Equal(42, script.Call<int>("sample", 7));
    }

    [Fact]
    public void HostArgumentsRemainIndependent()
    {
        using ASLScript script = ASLScript.Forge(Source);
        var retained = new List<Value[]>();
        script.Bind("Bridge.read", (_, a) => { retained.Add(a); return a[0]; });
        script.Bind("Bridge.sum", (_, a) => Value.Int(a.Sum(v => v.Bits)));
        script.Bind("Bridge.tick", (_, a) => Value.Int(a.Length + 1));
        Assert.Equal(1, script.Call<int>("sample", 1));
        Assert.Equal(2, script.Call<int>("sample", 2));
        Assert.Equal(1, retained[0][0].Bits);
        Assert.Equal(16, script.Call<int>("batch"));
    }
}
