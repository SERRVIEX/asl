using System.Text.Json;

namespace ASL.Tests.E2E;

/// <summary>The game's actual channel bridge, including the identities its subscribers receive.</summary>
public class BridgeTests
{
    [Theory]
    [InlineData("{\"a\":null}", "{\"b\":null}", false)]
    [InlineData("{\"a\":1}", "{\"b\":null}", false)]
    [InlineData("{\"a\":null}", "{\"a\":null}", true)]
    [InlineData("{\"a\":1}", "{\"a\":null}", false)]
    [InlineData("{\"row\":{\"a\":null}}", "{\"row\":{\"b\":null}}", false)]
    [InlineData("[{\"a\":null}]", "[{\"b\":null}]", false)]
    public void NullFieldsDoNotHideAChangedKey(string before, string after, bool reuse)
    {
        string source = $$"""
            import { Game } from Bridge;
            const before = {{JsonSerializer.Serialize(before)}};
            const after = {{JsonSerializer.Serialize(after)}};
            const old = JSON.parse(before);
            const made = JSON.parse(after);
            const kept = Game.kept(old, made);
            Game.receive("test", before);
            const previous = Game.channel("test").get();
            Game.receive("test", after);
            const received = Game.channel("test").get();
            return (kept == old) == {{(reuse ? "true" : "false")}}
                && (received == previous) == {{(reuse ? "true" : "false")}}
                && JSON.stringify(kept) == JSON.stringify(made)
                && JSON.stringify(received) == JSON.stringify(made)
                && JSON.stringify(old) == before;
            """;

        using ASLScript script = Compile(source);
        Assert.True((bool)script.Run()!);
    }

    [Fact]
    public void ReplacingANullKeyKeepsUnchangedChildren()
    {
        using ASLScript script = Compile("""
            import { Game } from Bridge;
            const old = JSON.parse("{\"a\":null,\"child\":{\"value\":2}}");
            const made = JSON.parse("{\"b\":null,\"child\":{\"value\":2}}");
            const kept = Game.kept(old, made);
            return kept != old && kept.child == old.child
                && Object.keys(kept).includes("b") && !Object.keys(kept).includes("a");
            """);
        Assert.True((bool)script.Run()!);
    }

    private static ASLScript Compile(string source)
    {
        string bridge = File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "corpus", "bridge", "Bridge.asl"));
        return ASLScript.Forge(source, new ASLOptions
        {
            FileName = "bridge-test.asl",
            Sources = [new SourceFile("Bridge.asl", bridge)],
        });
    }
}
