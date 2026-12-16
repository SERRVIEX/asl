namespace ASL.Tests.Unit;

using ASL.Forge;

[Collection("Limits")]
public class ForgeJsonLifetimeTests
{
    private const string Source = """
        let saved: any;
        function keep(): int
        {
            saved = JSON.parse("{\"anchor\":[{\"nested\":{\"hp\":19}}]}");
            return (int)saved.anchor[0].nested.hp;
        }

        function read(): string { return JSON.stringify(saved); }

        function churn(): int
        {
            let total = 0;
            for (let i = 0; i < 3000; i++)
            {
                const text = "{\"hp\":7,\"tempLayout" + i + "\":1}";
                const data: any = JSON.parse(text);
                total += (int)data.hp;
            }
            return total;
        }
        """;

    [Fact]
    public void TransientTypesAreReclaimedWhileTheScriptIsLive()
    {
        using ASLScript script = ASLScript.Forge(Source);
        ASLRuntime.Collect();
        Assert.Equal(21000, script.Call<int>("churn"));
        Assert.True(TransientTypes() < 1500);
        ASLRuntime.Collect();
        Assert.Equal(0, TransientTypes());
        Assert.Equal(19, script.Call<int>("keep"));
    }

    [Fact]
    public void ASecondScriptKeepsItsNestedLayoutsAfterUnloadAndReuse()
    {
        using ASLScript survivor = ASLScript.Forge(Source);
        Assert.Equal(19, survivor.Call<int>("keep"));
        using (ASLScript other = ASLScript.Forge(Source))
        {
            Assert.Equal(19, other.Call<int>("keep"));
            Assert.Equal(21000, other.Call<int>("churn"));
        }

        ASLRuntime.Collect();
        Assert.Equal(21000, survivor.Call<int>("churn"));
        ASLRuntime.Collect();
        Assert.Equal("""{"anchor":[{"nested":{"hp":19}}]}""", survivor.Call<string>("read"));
    }

    private const string Reentrant = """
        class Bridge { public extern static function collect(): int; }
        function process(): string
        {
            const obj: any = JSON.parse("{\"a\":1,\"b\":2}");
            const copy: any = { ...obj };
            const one: any = JSON.parse("{\"a:int,b\":3}");
            Bridge.collect();
            return JSON.stringify([copy, one]);
        }
        """;

    [Fact]
    public void AHostCollectionPreservesDistinctLayoutsInTheSuspendedFrame()
    {
        using ASLScript script = ASLScript.Forge(Reentrant);
        script.Bind("Bridge.collect", (_, _) =>
        {
            ASLRuntime.Collect();
            return ASL.Runtime.Value.Int(0);
        });
        Assert.Equal("""[{"a":1,"b":2},{"a:int,b":3}]""", script.Call<string>("process"));
    }

    private static int TransientTypes()
    {
        using ForgeGate.Hold gate = ForgeGate.Enter();
        int count = 0;
        for (int id = 1; id < ForgeTypes.Count; id++)
            if (ForgeTypes.TypeOf(id) is { IsShape: true } shape && shape.Name.Contains("tempLayout")) count++;
        return count;
    }
}
