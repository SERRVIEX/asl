namespace ASL.Tests.Unit;

using ASL.Forge;
using ASL.Image;

[Collection("Limits")]
public class ForgeLoopCompactionTests
{
    private const string Source = """
        function sum(n: int): int
        {
            let total = 0;
            for (let i = 0; i < n; i++) total += i;
            switch (total)
            {
                case 6: return 11;
                case 10: return 22;
                default: return total;
            }
        }
        """;

    [Fact]
    public void FusedLoopHasNoDuplicateBranchAndStillCancels()
    {
        using ASLScript script = ASLScript.Load(ASLX.Compile(Source).Bytes,
            new ASLOptions { Listings = true, TimeLimit = TimeSpan.FromSeconds(2) });
        var sum = script.Function<int, int>("sum");
        Assert.Equal(11, sum(4));
        Assert.Equal(22, sum(5));
        Assert.Equal(3, sum(3));

        string listing = Assert.Single(ForgeListing.Of(script), pair => pair.Name.EndsWith(".sum", StringComparison.Ordinal)).Listing;
        string[] lines = listing.Split('\n');
        int at = Array.FindIndex(lines, line => line.Contains("  tick ", StringComparison.Ordinal));
        Assert.InRange(at, 0, lines.Length - 2);
        string branch = lines[at].Split("  tick ")[1];
        Assert.False(lines[at + 1].EndsWith("  " + branch, StringComparison.Ordinal));

        // A bounded loop also terminates if a regression drops the back-edge check.
        using var cancel = new Timer(_ => script.Cancel(), null, 25, Timeout.Infinite);
        var stopped = Assert.Throws<ASLLimitException>(() => sum(100_000_000));
        Assert.Equal(ASLLimit.Cancelled, stopped.Limit);
        Assert.Equal(11, sum(4));
    }
}
