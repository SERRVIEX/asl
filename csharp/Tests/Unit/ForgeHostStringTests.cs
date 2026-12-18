namespace ASL.Tests.Unit;

using ASL.Forge;
using ASL.Runtime;

[Collection("Limits")]
public sealed class ForgeHostStringTests
{
    [Fact]
    public void ConstantsAndHeapCopiesShareManagedTextAcrossCollections()
    {
        using ASLScript script = ASLScript.Forge("""
            class Bridge { public extern static function echo(text: string): string; }
            function literal(): string { return Bridge.echo("weapon"); }
            function pass(text: string): string { return Bridge.echo(text); }
            """);
        var received = new List<ScriptString>();
        script.Bind("Bridge.echo", (_, args) =>
        {
            received.Add((ScriptString)args[0].Object!);
            return args[0];
        });
        Assert.Equal("weapon", script.Call<string>("literal"));
        string special = "café\0🚀";
        Assert.Equal(special, script.Call<string>("pass", special));
        ASLRuntime.Collect();
        Assert.Same(received[0].Text, script.Call<string>("pass", "weapon"));
        Assert.Same(received[1].Text, script.Call<string>("pass", special));
        Assert.Same(received[0], received[2]);
        Assert.Same(received[1], received[3]);
    }

    [Fact]
    public unsafe void AlternatingHashCollisionsKeepTheirOwnValuesWithoutAllocating()
    {
        using ForgeGate.Hold gate = ForgeGate.Enter();
        using var module = new ForgeModule(null);
        ulong* first = ForgeStrings.Constant(module, "host_04f8qgb");
        ulong* second = ForgeStrings.Constant(module, "host_0t7abvh");
        Assert.Equal(ForgeStrings.Hash(first), ForgeStrings.Hash(second));
        Assert.True(ForgeValues.TryValue(first, out Value a, module.Owner));
        Assert.True(ForgeValues.TryValue(second, out Value b, module.Owner));
        Assert.Equal("host_04f8qgb", Assert.IsType<ScriptString>(a.Object).Text);
        Assert.Equal("host_0t7abvh", Assert.IsType<ScriptString>(b.Object).Text);

        bool correct = true;
        long start = GC.GetAllocatedBytesForCurrentThread();
        for (int i = 0; i < 1024; i++)
        {
            correct &= ForgeValues.TryValue(first, out Value x, module.Owner) && x.Object == a.Object;
            correct &= ForgeValues.TryValue(second, out Value y, module.Owner) && y.Object == b.Object;
        }

        long allocated = GC.GetAllocatedBytesForCurrentThread() - start;
        Assert.True(correct);
        Assert.Equal(0, allocated);
    }

    [Fact]
    public unsafe void ManagedCopiesBelongToOneScriptAndNeverRetainLargePayloads()
    {
        using ForgeGate.Hold gate = ForgeGate.Enter();
        using var module = new ForgeModule(null);
        using var other = new ForgeModule(null);
        ulong* key = ForgeStrings.Constant(module, "inventory");
        int owner = module.Owner;
        Assert.True(ForgeValues.TryValue(key, out Value original, owner));
        Assert.True(ForgeValues.TryValue(key, out Value separate, other.Owner));
        Assert.NotSame(original.Object, separate.Object);

        module.Limit(0, TimeSpan.Zero);
        Assert.Equal(owner, module.Owner);
        Assert.True(ForgeValues.TryValue(key, out Value reused, owner));
        Assert.NotSame(original.Object, reused.Object);

        ulong* large = ForgeStrings.Constant(module, new string('x', 4096));
        Assert.True(ForgeValues.TryValue(large, out Value first, owner));
        Assert.True(ForgeValues.TryValue(large, out Value second, owner));
        Assert.NotSame(first.Object, second.Object);
    }
}
