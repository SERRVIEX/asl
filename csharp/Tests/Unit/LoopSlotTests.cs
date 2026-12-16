namespace ASL.Tests.Unit;

using ASL.Bytecode;
using ASL.Image;

public class LoopSlotTests
{
    private const string Grid = """
        function grid(rows: int, columns: int): int
        {
            let total = 0;
            for (let y = 0; y < rows; y++)
                for (let x = 0; x < columns; x++)
                    total += y * 16 + x;
            return total;
        }
        return grid(3, 2);
        """;

    [Fact]
    public void RowOffsetMovesOutsideTheInnerLoopOnly()
    {
        var (_, module, _) = ASLScript.Compile(Grid, new ASLOptions { StandardLibrary = false });
        BytecodeFunction grid = Assert.Single(module.Functions, f => f.Symbol?.Name == "grid");
        BytecodeBlock row = Assert.Single(grid.Blocks, b => b.Instructions.Any(ip => ip.Op == Op.Mul));
        Assert.NotSame(grid.Blocks[0], row);
        int offset = Assert.Single(row.Instructions, ip => ip.Op == Op.Mul).Result;
        BytecodeBlock cell = Assert.Single(grid.Blocks, b => b.Instructions.Any(ip => ip.Op == Op.Add
            && ip.Operands.Any(o => o.Kind == OperandKind.Register && o.Index == offset)));
        Assert.NotSame(row, cell);
        CheckImage("99", Grid);
    }

    [Theory]
    [InlineData("36", """
        function alias(count: int): int
        {
            let scale = 3;
            ref changed = ref scale;
            let total = 0;
            for (let i = 0; i < count; i++)
            {
                if (i % 2 == 0) changed++;
                total += scale * 2;
            }
            return total;
        }
        return alias(4);
        """)]
    [InlineData("18", """
        function skipped(count: int): int
        {
            let stride = 3;
            let total = 0;
            let i = 0;
            while (i < count)
            {
                i++;
                if (i % 2 == 1) { stride++; continue; }
                total += stride * 2;
            }
            return total;
        }
        return skipped(4);
        """)]
    [InlineData("0", """
        function empty(count: int): int
        {
            let total = 0;
            for (let y = 0; y < 2; y++)
                for (let x = 0; x < count; x++)
                    total += 12 / (y * 2);
            return total;
        }
        return empty(0);
        """)]
    [InlineData("3", """
        function rounded(count: int): int
        {
            let value = 16777216.0f;
            let total = 0;
            for (let y = 0; y < 2; y++)
            {
                for (let x = 0; x < count; x++)
                    total += (int)((value + 1.0f) - value);
                value = 1.0f;
            }
            return total;
        }
        return rounded(3);
        """)]
    public void LoopMotionPreservesWritesFaultsAndRounding(string expected, string source) => CheckImage(expected, source);

    private static void CheckImage(string expected, string source)
    {
        var options = new ASLOptions { StandardLibrary = false };
        using ASLScript script = ASLScript.Forge(source, options);
        Assert.Equal(expected, script.Run()?.ToString());
        using ASLScript loaded = ASLScript.Load(ASLX.Compile(source, options).Bytes);
        Assert.Equal(expected, loaded.Run()?.ToString());
    }
}
