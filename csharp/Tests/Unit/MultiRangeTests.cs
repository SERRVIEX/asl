namespace ASL.Tests.Unit;

using ASL.Bytecode;
using ASL.Image;

public class MultiRangeTests
{
    [Theory]
    [InlineData("11", """
        function probe(flag: bool): int
        {
            let x = 4;
            if (flag) x = 7;
            if (x == 5) return 999;
            if (x == 6) return 999;
            return x;
        }
        return probe(false) + probe(true);
        """)]
    [InlineData("21", """
        enum Phase { Idle = 1, Queued = 5, Moving = 9, Done = 31 }
        function probe(i: int): int
        {
            let mode = Phase.Idle;
            if (i == 1) mode = Phase.Moving;
            if (i == 2) mode = Phase.Done;
            switch (mode)
            {
                case Phase.Queued: return 999;
                case Phase.Idle: return 1;
                case Phase.Moving: return 4;
                case Phase.Done: return 16;
                default: return 999;
            }
            return 0;
        }
        return probe(0) + probe(1) + probe(2);
        """)]
    [InlineData("16", """
        function probe(key: int): int
        {
            if (key == 2) return 1;
            if (key == 8) return 2;
            if (key == 14) return 3;
            switch (key)
            {
                case 8: return 999;
                case 2: return 999;
                case 14: return 999;
                default: return 10;
            }
            return 0;
        }
        return probe(2) + probe(8) + probe(14) + probe(7);
        """)]
    [InlineData("30", """
        function probe(x: int): int
        {
            if (x < 0) return 1;
            if (x > 5) return 2;
            if (x != 1 && x != 4) return 3;
            if (x == 3) return 999;
            return 12;
        }
        return probe(-1) + probe(9) + probe(3) + probe(1) + probe(4);
        """)]
    [InlineData("25", """
        function probe(a: bool, b: bool): int
        {
            let x = 0;
            if (a) x = 10;
            let y = 2;
            if (b) y = 8;
            if (x == y) return 999;
            return x + y;
        }
        return probe(true, false) + probe(false, true) + 5;
        """)]
    [InlineData("18", """
        function probe(flag: bool): int
        {
            let x = -3;
            if (flag) x = 4;
            const price = -(x * 2 + 5);
            if (price == 0) return 999;
            return price;
        }
        return 30 + probe(true) + probe(false);
        """)]
    [InlineData("10", """
        function probe(a: bool, b: bool): int
        {
            let x = 1;
            if (a) x = 5;
            let y = 3;
            if (b) y = 9;
            if (x + y == 9) return 999;
            if (x - y == 1) return 999;
            return 5;
        }
        return probe(false, false) + probe(true, true);
        """)]
    [InlineData("23", """
        function probe(flag: bool): int
        {
            let x = 9223372036854775807L;
            if (flag) x = 0x8000000000000000L;
            switch (x)
            {
                case 0x8000000000000000L: return 11;
                case 0L: return 999;
                case 9223372036854775807L: return 12;
                default: return 999;
            }
            return 0;
        }
        return probe(true) + probe(false);
        """)]
    [InlineData("15", """
        function probe(x: int): int
        {
            switch (x)
            {
                case 6: return 1;
                case 10: return 2;
                case 15: return 4;
                default:
                    if (x == 10) return 999;
                    if (x == 6) return 999;
                    if (x == 15) return 999;
                    return 8;
            }
            return 0;
        }
        return probe(6) + probe(10) + probe(15) + probe(11);
        """)]
    [InlineData("9", """
        function probe(flag: bool, x: int): int
        {
            let first = 1;
            if (flag) first = 4;
            if (x == first)
            {
                if (x == 3) return 999;
                return x;
            }
            return 4;
        }
        return probe(true, 4) + probe(false, 1) + probe(true, 3);
        """)]
    public void RemoveImpossibleValuesAndDefaults(string expected, string source)
    {
        var (_, module, _) = ASLScript.Compile(source);
        var probe = Assert.Single(module.Functions, f => f.Symbol?.Name == "probe");
        Assert.DoesNotContain(probe.Blocks.SelectMany(b => b.Code),
            ip => ip.Operands.Any(input => input.Kind == OperandKind.Immediate && input.Constant == 999));
        Check(source, expected);
    }

    [Theory]
    [InlineData("49", """
        function probe(x: int): int
        {
            let kind = 2;
            if (x == 1) kind = 9;
            if (x == 2) kind = 18;
            switch (kind)
            {
                case 2: return 1;
                case 9: return 16;
                default: return kind + 14;
            }
            return 0;
        }
        return probe(0) + probe(1) + probe(2);
        """)]
    [InlineData("100", """
        function probe(x: int): int
        {
            let v = 1;
            if (x == 1) v = 3;
            if (x == 2) v = 5;
            if (x == 3) v = 7;
            if (x == 4) v = 9;
            if (x == 5) v = 11;
            if (x == 6) v = 13;
            if (x == 7) v = 15;
            if (x == 8) v = 17;
            if (x == 9) v = 19;
            return v;
        }
        let sum = 0;
        for (let i = 0; i < 10; i++) sum += probe(i);
        return sum;
        """)]
    [InlineData("14", """
        function probe(flag: bool): int
        {
            let price = 10;
            if (flag) price = 2147483647;
            if (price + 1 < 0) return 11;
            return 3;
        }
        return probe(false) + probe(true);
        """)]
    [InlineData("31", """
        function probe(n: int): int
        {
            let x = 1;
            let result = 0;
            for (let i = 0; i < n; i++)
            {
                if (x == 21) result += 20;
                else result++;
                x += 4;
            }
            return result;
        }
        return probe(12);
        """)]
    [InlineData("35", """
        function overwrite(ref x: int): void { x = 5; }
        function probe(flag: bool): int
        {
            let x = 4;
            if (flag) x = 7;
            if (flag) overwrite(ref x);
            if (x == 5) return 31;
            return x;
        }
        return probe(true) + probe(false);
        """)]
    [InlineData("23", """
        function probe(flag: bool): int
        {
            let x = 4;
            if (flag) x = 7;
            try
            {
                const ignored = 2 / (x - 7);
                return x;
            }
            catch { return x + 12; }
        }
        return probe(false) + probe(true);
        """)]
    [InlineData("10", """
        function probe(first: bool, second: bool): int
        {
            let x = 0;
            if (first) x = 8;
            let y = 1;
            if (second) y = 8;
            return x == y ? 9 : 1;
        }
        return probe(true, true) + probe(false, false);
        """)]
    public void PreserveReachableValuesAndEffects(string expected, string source) => Check(source, expected);

    private static void Check(string source, string expected)
    {
        using var direct = ASLScript.Forge(source);
        using var loaded = ASLScript.Load(ASLX.Compile(source).Bytes);
        Assert.Equal(expected, direct.Run()?.ToString());
        Assert.Equal(expected, loaded.Run()?.ToString());
    }
}
