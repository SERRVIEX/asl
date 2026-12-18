namespace ASL.Tests.Unit;

public class ForgeNamedCallTests
{
    [Fact]
    public void WarmNamedCallsReuseDefaultsWithoutHoldingTheCallersArguments()
    {
        using ASLScript script = ASLScript.Forge("""
            class Score
            {
                public points = 0;
                public Score(initial = 3) { self.points = initial; }
                public function add(n: int, factor = 5): void { self.points += n * factor; }
            }
            function add(score: Score, n: int, factor = 7): void { score.add(n, factor); }
            return 0;
            """);
        script.Run();
        ASLInstance score = script.Create("Score");
        object?[] exact = [score, 1, 2];
        object?[] omitted = [score, 2];
        object?[] member = [3];

        for (int i = 0; i < 64; i++)
        {
            script.Call("add", exact);
            script.Call("add", omitted);
            score.Call("add", member);
        }

        omitted[1] = 4;
        member[0] = 6;
        long start = GC.GetAllocatedBytesForCurrentThread();
        for (int i = 0; i < 256; i++)
        {
            script.Call("add", exact);
            script.Call("add", omitted);
            score.Call("add", member);
        }

        long allocated = GC.GetAllocatedBytesForCurrentThread() - start;
        Assert.Equal(3 + 64 * (2 + 14 + 15) + 256 * (2 + 28 + 30), score.Get("points"));
        Assert.Equal(0, allocated);
    }

    [Fact]
    public void LargeCallReturnsItsBufferAfterArgumentConversionFails()
    {
        string parameters = string.Join(", ", Enumerable.Range(0, 65).Select(i => $"x{i}: int"));
        using ASLScript script = ASLScript.Forge($"function ends({parameters}): int {{ return x0 + x64; }} return 0;");
        script.Run();
        object?[] args = Enumerable.Range(1, 65).Cast<object?>().ToArray();
        Assert.Equal(66, script.Call("ends", args));
        args[64] = false;
        Assert.Throws<ArgumentException>(() => script.Call("ends", args));
        args[64] = 100;
        Assert.Equal(101, script.Call("ends", args));
    }
}
