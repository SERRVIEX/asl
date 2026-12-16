namespace ASL.Tests.Unit;

using ASL.Bytecode;
using ASL.Image;

public class ForgeSwitchTests
{
    // Literal labels exercise the jump table. A named constant can become a comparison chain.
    private const string Source = """
        function classify(n: long): int
        {
            switch (n)
            {
                case 9223372036854775807L: return 3;
                case 0L: return 2;
                case 0x8000000000000000L: return 1;
                default: return 4;
            }
            return 0;
        }
        function nearby(n: long): int
        {
            switch (n)
            {
                case 9223372036854775805L: return 5;
                case 9223372036854775807L: return 7;
                default: return 6;
            }
            return 0;
        }
        """;

    [Fact]
    public void SparseAndDenseTablesDispatchAtLongLimits()
    {
        var (_, module, _) = ASLScript.Compile(Source);
        var body = Assert.Single(module.Functions, f => f.Symbol?.Name == "classify");
        var table = Assert.Single(body.Blocks.SelectMany(b => b.Code), ip => ip.Op == Op.Switch);
        Assert.Contains(long.MinValue, table.Cases);
        Assert.Contains(long.MaxValue, table.Cases);

        using var direct = ASLScript.Forge(Source);
        using var loaded = ASLScript.Load(ASLX.Compile(Source).Bytes);
        foreach (var script in new[] { direct, loaded })
        {
            var classify = script.Function<long, int>("classify");
            Assert.Equal(1, classify(long.MinValue));
            Assert.Equal(2, classify(0));
            Assert.Equal(3, classify(long.MaxValue));
            Assert.Equal(4, classify(-1));

            var nearby = script.Function<long, int>("nearby");
            Assert.Equal(5, nearby(long.MaxValue - 2));
            Assert.Equal(6, nearby(long.MaxValue - 1));
            Assert.Equal(7, nearby(long.MaxValue));
            Assert.Equal(6, nearby(long.MinValue));
        }
    }
}
