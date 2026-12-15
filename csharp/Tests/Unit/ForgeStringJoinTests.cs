namespace ASL.Tests.Unit;

using ASL.Forge;
using ASL.Image;

[Collection("Limits")]
public class ForgeStringJoinTests
{
    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public void StringJoinsAllocateOnlyTheTwoResultsPerIteration(bool image)
    {
        using ASLScript script = Create("""
            function work(n: int): int
            {
                let total = 0;
                for (let i = 0; i < n; i++)
                {
                    const a = "mob" + i + ":" + (i * 3) + "/" + "hp";
                    const b = $"mob {i} hp {i % 100} at {i * 2},{i * 7}";
                    total += a.length + b.length;
                }
                return total;
            }
            """, image);

        // Warm the script, then measure the fixed cost of a call without the loop.
        script.Call<int>("work", 2);
        long before = ForgeStats.Allocations;
        Assert.Equal(0, script.Call<int>("work", 0));
        long fixedAllocations = ForgeStats.Allocations - before;

        const int count = 10_000;
        before = ForgeStats.Allocations;
        Assert.Equal(435_930, script.Call<int>("work", count));
        Assert.Equal(fixedAllocations + 2 * count, ForgeStats.Allocations - before);
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public void StringJoinsPreserveOrderAcrossTheOperandLimit(bool image)
    {
        // Seventy operands span three joins, each with a 32-bit integer mask.
        string tail = string.Concat(Enumerable.Range(0, 34).Select(i => $" + part + (start + {i})"));
        using ASLScript script = Create($$"""
            function build(part: string, minimum: long, start: int): string
            {
                return part + minimum{{tail}};
            }
            return build("😀", long.minValue, -1);
            """, image);
        string expectedTail = string.Concat(Enumerable.Range(0, 33).Select(i => $"😀{i}"));
        Assert.Equal("😀-9223372036854775808😀-1" + expectedTail, script.Run());
    }

    private static ASLScript Create(string source, bool image)
        => image ? ASLScript.Load(ASLX.Compile(source).Bytes) : ASLScript.Forge(source);
}
