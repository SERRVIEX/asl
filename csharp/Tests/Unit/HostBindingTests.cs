namespace ASL.Tests.Unit;

using ASL.Image;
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

    private const string MalformedPolicies = """
        "natives":{}
        "natives":false
        "natives":[null]
        "natives":[{}]
        "natives":[{"name":"Bridge.read"}]
        "natives":[{"name":"Bridge.read","signature":1}]
        "natives":[{"name":"Bridge.read","signature":" "}]
        "natives":[{"name":"","signature":"Bridge.read(int): int"}]
        "refused":null
        "refused":"Bridge"
        "refused":[false]
        "refused":[{"name":"Bridge"},{}]
        "refused":[{"name":" "}]
        "refused":[{"name":"Bridge "}]
        "refused":[{"name":42}]
        "refused":[{"name":"Bridge","why":false}]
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

    [Fact]
    public void LoadingALinkedFileChecksHostPermissions()
    {
        byte[] image = ASLX.Compile(Source).Bytes;
        var none = new ASLXHost { Natives = [] };
        using ASLLinkedFile unrestricted = ASLScript.Link(image);
        Assert.Throws<ASLXException>(() => ASLScript.Load(unrestricted, new ASLOptions { Host = none }));
        Assert.False(unrestricted.Ready);

        var natives = new List<(string, string)>
        {
            ("Bridge.read", "Bridge.read(int): int"),
            ("Bridge.tick", "Bridge.tick(): int"),
            ("Bridge.sum", "Bridge.sum(int, int, int, int, int): int"),
        };
        var refused = new List<(string, string)> { ("Files", "no files") };
        var host = new ASLXHost { Natives = natives, Refused = refused };
        var options = new ASLOptions { Host = host };
        using ASLLinkedFile changed = ASLScript.Link(image, host);
        using ASLLinkedFile equivalent = ASLScript.Link(image, host);
        using ASLLinkedFile inherited = ASLScript.Link(image, host);

        // Editing the original host after linking must not change what was checked.
        refused.Add(("Bridge.read", "disabled"));
        Assert.Throws<ASLXException>(() => ASLScript.Load(changed, options));
        refused.RemoveAt(1);
        refused[0] = ("Files", "unavailable");
        natives.Reverse();
        using ASLScript explicitHost = ASLScript.Load(equivalent, options);
        using ASLScript linkedHost = ASLScript.Load(inherited);
        foreach (ASLScript script in new[] { explicitHost, linkedHost })
        {
            script.Bind("Bridge.read", (_, args) => Value.Int(args[0].Bits + 1));
            Assert.Equal(8, script.Call<int>("sample", 7));
        }
    }

    [Fact]
    public void HostPoliciesRejectMalformedListsAndEntries()
    {
        foreach (string policy in MalformedPolicies.Split('\n', StringSplitOptions.TrimEntries | StringSplitOptions.RemoveEmptyEntries))
        {
            string json = "{\"format\":\"asl-host-api/1\"," + policy + "}";
            var error = Assert.Throws<FormatException>(() => ASLXHost.FromJSON(json));
            Assert.Contains(policy.Split('"')[1], error.Message);
        }

        Assert.Null(ASLXHost.FromJSON("""{"format":"asl-host-api/1"}""").Natives);
        Assert.Null(ASLXHost.FromJSON(new ASLXHost().ToJSON()).Natives);
        var host = ASLXHost.FromJSON("""{"format":"asl-host-api/1","natives":[],"refused":[{"name":"Bridge"}]}""");
        Assert.Empty(host.Natives!);
        Assert.Equal("refused by the host", host.Why("Bridge.read"));
    }
}
