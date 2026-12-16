namespace ASL.Tests.Unit;

using ASL.Bytecode;
using ASL.Image;

public class RangePropagationTests
{
    [Theory]
    [InlineData("12", """
        function probe(x: int): int
        {
            if (x < 0) return -10;
            if (x >= 12) return 12;
            if (x < 30) return x;
            return 999;
        }
        return probe(-1) + probe(10) + probe(12);
        """)]
    [InlineData("501", """
        function probe(x: int): int
        {
            if (x == 5) return x * 100;
            if (x != 5) return 1;
            return 999;
        }
        return probe(5) + probe(4);
        """)]
    [InlineData("11", """
        function probe(flag: bool): int
        {
            let value = 4;
            if (flag) value = 7;
            if ((value + 3) * 2 > 20) return 999;
            return value;
        }
        return probe(true) + probe(false);
        """)]
    [InlineData("24", """
        function probe(key: int): int
        {
            if (key < 0) return -1;
            switch (key)
            {
                case -2: return 999;
                case 1: return key * 5;
                case 3: return key * 4;
                default: return key;
            }
            return 0;
        }
        return probe(-2) + probe(1) + probe(3) + probe(8);
        """)]
    [InlineData("-28", """
        function probe(x: int): int
        {
            if (x % 8 < -7) return 999;
            if (x % 8 > 7) return 999;
            return x;
        }
        return probe(-37) + probe(9);
        """)]
    [InlineData("8", """
        function probe(a: long, b: long): int
        {
            if (a < b)
            {
                if (b <= a) return 999;
                return 2;
            }
            if (a < b) return 999;
            return 3;
        }
        return probe(0L, 9L) + probe(0L, 0L) + probe(10L, -1L);
        """)]
    [InlineData("14", """
        function probe(x: int): int
        {
            if (x >= 15 && x <= 3) return 999;
            if (x == 4 || x != 4) return 7;
            return 999;
        }
        return probe(16) + probe(4);
        """)]
    [InlineData("6", """
        function probe(n: int): int
        {
            let x = 0;
            for (let i = 0; i < n; i++)
            {
                if (i >= 20) break;
                if (i >= 30) return 999;
                x++;
            }
            return x;
        }
        return probe(0) + probe(6);
        """)]
    [InlineData("19", """
        enum Status { Idle = 0, Active = 4, Complete = 9 }
        function probe(status: Status): int
        {
            if (status == Status.Active) return 9;
            if (status == Status.Active) return 999;
            return 10;
        }
        return probe(Status.Idle) + probe(Status.Active);
        """)]
    public void ProveImpossiblePaths(string expected, string source)
    {
        var (_, module, _) = ASLScript.Compile(source);
        var probe = Assert.Single(module.Functions, f => f.Symbol?.Name == "probe");
        var code = probe.Blocks.SelectMany(b => b.Code).ToArray();
        Assert.DoesNotContain(code, ip => ip.Operands.Any(o => o.Kind == OperandKind.Immediate && o.Constant == 999));
        Assert.DoesNotContain(code, ip => ip.Op is Op.Mul or Op.Rem || ip.CaseValues.Contains(-2));
        Check(source, expected);
    }

    [Theory]
    [InlineData("12", """
        function probe(flag: bool): int
        {
            let x = 2147483646;
            if (flag) x = 2147483647;
            if (x + 1 < 0) return 10;
            return 2;
        }
        return probe(true) + probe(false);
        """)]
    [InlineData("17", """
        function probe(flag: bool): int
        {
            let value = 9223372036854775806L;
            if (flag) value = 9223372036854775807L;
            if (value + 1L < 0L) return 8;
            return 9;
        }
        return probe(true) + probe(false);
        """)]
    [InlineData("15", """
        function probe(x: int): int
        {
            if (x == 7)
            {
                x++;
                if (x == 7) return 80;
                return x;
            }
            return 7;
        }
        return probe(7) + probe(8);
        """)]
    [InlineData("52", """
        function probe(n: int): int
        {
            let i = 0;
            let total = 0;
            while (i < n)
            {
                if (i < 20) total++;
                else total += 10;
                i++;
            }
            return total;
        }
        return probe(23) + probe(2);
        """)]
    [InlineData("22", """
        function probe(n: int): int
        {
            let x = 3;
            if (n > 1) x = 8;
            try
            {
                const ignored = x % n;
                return x;
            }
            catch { return x + 11; }
        }
        return probe(0) + probe(2);
        """)]
    [InlineData("31", """
        function mutate(ref x: int): void { x = 31; }
        function probe(x: int): int
        {
            if (x < 10)
            {
                mutate(ref x);
                if (x > 10) return x;
            }
            return 0;
        }
        return probe(3);
        """)]
    [InlineData("5", """
        function probe(x: double): int
        {
            if (x < 1.0) return 1;
            if (x >= 1.0) return 2;
            return 3;
        }
        return probe(0.0 / 0.0) + probe(2.0);
        """)]
    [InlineData("33", """
        function probe(x: int): int
        {
            if (x++ < 5 && x >= 5) return 30;
            return 3;
        }
        return probe(4) + probe(1);
        """)]
    [InlineData("13", """
        function probe(x: int, y: int): int
        {
            if (x <= y)
            {
                if (x == y) return 10;
                return 1;
            }
            return 2;
        }
        return probe(0, 0) + probe(1, 2) + probe(2, 1);
        """)]
    public void KeepUnprovenPathsAndFaults(string expected, string source) => Check(source, expected);

    private static void Check(string source, string expected)
    {
        using var direct = ASLScript.Forge(source);
        using var loaded = ASLScript.Load(ASLX.Compile(source).Bytes);
        Assert.Equal(expected, direct.Run()?.ToString());
        Assert.Equal(expected, loaded.Run()?.ToString());
    }
}
