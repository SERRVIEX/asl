namespace ASL.Tests.Unit;

using ASL.Bytecode;
using ASL.Image;

public class PartialEscapeTests
{
    [Theory]
    [InlineData("13", """
        function probe(x: int): int
        {
            const pair = [x, x + 1];
            return pair[0] + pair[1] + pair.length;
        }
        return probe(5);
        """)]
    [InlineData("13", """
        type Position = { x: int, y: int };
        function probe(x: int): int
        {
            const p: Position = { x: x, y: x + 2 };
            p.y++;
            return p.x + p.y;
        }
        return probe(5);
        """)]
    [InlineData("4", """
        class Point { public x: int; public y: int; }
        function probe(n: int): int
        {
            let total = 0;
            for (let i = 0; i < n; i++)
            {
                const p = new Point();
                p.x++;
                total += p.x + p.y;
            }
            return total;
        }
        return probe(4);
        """)]
    [InlineData("5", """
        function probe(n: int): int
        {
            let total = 0;
            for (let i = 0; i < n; i++)
            {
                const p = new int[3];
                total += p[0] + ++p[2];
            }
            return total;
        }
        return probe(5);
        """)]
    [InlineData("21", """
        function probe(x: int): int
        {
            const values = [x, x + 1];
            const second = [values[0], values[1]];
            second[0] += 10;
            return second[0] + second[1];
        }
        return probe(5);
        """)]
    [InlineData("0", """
        function probe(): int
        {
            const empty = new int[0];
            return empty.length;
        }
        return probe();
        """)]
    [InlineData("24", """
        function probe(x: double): int
        {
            const data = [x, x + 0.25];
            return (int)((data[0] + data[1]) * 4);
        }
        return probe(2.875);
        """)]
    [InlineData("78", """
        function probe(n: int): int
        {
            let x = n;
            const values = [++x, ++x];
            return values[0] * 10 + values[1];
        }
        return probe(6);
        """)]
    public void ScalarizeLocalValues(string expected, string source)
    {
        var probe = Probe(source);
        Assert.DoesNotContain(probe.Blocks.SelectMany(b => b.Code), ip =>
            ip.Op is Op.New or Op.ArrayNew or Op.FieldLoad or Op.FieldStore or Op.ArrayLen
            or Op.ArrayLoad or Op.ArrayStore);
        Check(source, expected);
    }

    [Theory]
    [InlineData("21", """
        function consume(value: int[]): int
        {
            if (value.length < 1) return 0;
            value[0] = value[1] * 4;
            return value[0] + value.length;
        }
        function probe(x: int, flag: bool): int
        {
            const pair = [x, x + 1];
            if (flag) return pair[1];
            return consume(pair);
        }
        return probe(2, true) + probe(3, false);
        """)]
    [InlineData("12", """
        type Position = { x: int, y: int };
        function probe(x: int, flag: bool): Position
        {
            const p: Position = { x: x, y: x + 2 };
            if (flag) return p;
            return null;
        }
        const saved = probe(5, true);
        return probe(5, false) == null ? saved.x + saved.y : -1;
        """)]
    [InlineData("11", """
        function probe(x: int, flag: bool): int[]
        {
            const pair = [x, x + 1];
            if (flag) return pair;
            return null;
        }
        const saved = probe(5, true);
        return probe(5, false) == null ? saved[0] + saved[1] : -1;
        """)]
    [InlineData("6", """
        function probe(x: int, flag: bool): int[]
        {
            const pair = [x, x + 1];
            if (flag) return pair;
            return null;
        }
        const a = probe(5, true);
        const b = probe(5, true);
        a[1] = 20;
        return b[1];
        """)]
    public void AllocateOnEscapingArm(string expected, string source)
    {
        var probe = Probe(source);
        Assert.DoesNotContain(probe.Blocks[0].Code, ip => ip.Op is Op.New or Op.ArrayNew);
        Assert.Single(probe.Blocks.SelectMany(b => b.Code), ip => ip.Op is Op.New or Op.ArrayNew);
        Check(source, expected);
    }

    [Theory]
    [InlineData("14", """
        function probe(x: int): int
        {
            const pair = [x, x + 1];
            const alias = pair;
            alias[0] += 9;
            return pair[0];
        }
        return probe(5);
        """)]
    [InlineData("9", """
        function probe(x: int): int
        {
            const pair = [4, 9];
            return pair[x];
        }
        return probe(1);
        """)]
    [InlineData("17", """
        function probe(): int
        {
            try { const pair = [4, 9]; return pair[2]; }
            catch { return 17; }
        }
        return probe();
        """)]
    [InlineData("9", """
        function probe(): int
        {
            const data = new int[9];
            return data.length;
        }
        return probe();
        """)]
    [InlineData("8", """
        function probe(x: int): int
        {
            const pair = [x, x + 1];
            const read: () => int = () => pair[1];
            pair[1] += 2;
            return read();
        }
        return probe(5);
        """)]
    [InlineData("5", """
        function probe(): int
        {
            const pair = ["red", "ok"];
            return pair[0].length + pair[1].length;
        }
        return probe();
        """)]
    [InlineData("4", """
        function probe(x: int, flag: bool): int[]
        {
            const pair = [x, 4 / x];
            if (flag) return pair;
            return null;
        }
        try { probe(0, false); return 0; }
        catch { return 4; }
        """)]
    [InlineData("42", """
        function replace(ref data: int[]) { data = [42]; }
        function probe(): int
        {
            let data = [1];
            replace(ref data);
            return data[0];
        }
        return probe();
        """)]
    [InlineData("9", """
        function probe(x: int): int
        {
            try { const pair = [x, 9]; return pair[1]; }
            catch { return -1; }
        }
        return probe(3);
        """)]
    [InlineData("11", """
        function probe(x: int, flag: bool): int[]
        {
            const pair = [x, x + 1];
            if (flag) return pair;
            pair[0]++;
            return pair;
        }
        return probe(5, true)[0] + probe(5, false)[0];
        """)]
    [InlineData("6", """
        function probe(x: int): int[]
        {
            const pair = [x, x + 1];
            if (pair[0] > 0) return pair;
            return null;
        }
        return probe(-3) == null ? probe(5)[1] : -1;
        """)]
    public void PreserveObservableAllocations(string expected, string source)
    {
        var probe = Probe(source);
        Assert.Contains(probe.Blocks.SelectMany(b => b.Code), ip => ip.Op == Op.ArrayNew);
        Check(source, expected);
    }

    private static BytecodeFunction Probe(string source)
    {
        var (_, module, _) = ASLScript.Compile(source);
        return Assert.Single(module.Functions, f => f.Name.EndsWith(".probe", StringComparison.Ordinal));
    }

    private static void Check(string source, string expected)
    {
        using var direct = ASLScript.Forge(source);
        using var loaded = ASLScript.Load(ASLX.Compile(source).Bytes);
        Assert.Equal(expected, direct.Run()?.ToString());
        Assert.Equal(expected, loaded.Run()?.ToString());
    }
}
