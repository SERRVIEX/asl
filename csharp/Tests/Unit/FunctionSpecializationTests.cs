namespace ASL.Tests.Unit;

using ASL.Bytecode;
using ASL.Image;

public class FunctionSpecializationTests
{
    [Theory]
    [InlineData("26", """
        function select(kind: int, price: int): int
        {
            switch (kind)
            {
                case 1: return price * 2 + 4;
                case 2: return price - 10;
                default: return 5;
            }
            return 0;
        }
        function probe(x: int): int
        {
            return select(1, x) + select(2, x) + select(9, x);
        }
        return probe(9);
        """)]
    [InlineData("24", """
        function select(negative: bool, value: int): int
        {
            if (negative) return -value;
            return value * 3;
        }
        function probe(x: int): int { return select(true, x) + select(false, x); }
        return probe(12);
        """)]
    [InlineData("14", """
        function select(sign: double, x: int): int
        {
            if (1.0 / sign < 0.0) return x * 10;
            return x;
        }
        function probe(x: int): int { return select(-0.0, x) + select(0.0, x + 3); }
        return probe(1);
        """)]
    [InlineData("7", """
        function select(scale: float, x: float): float
        {
            if (scale < 0.5f) return 0.0f;
            return scale * x;
        }
        function probe(x: float): int { return (int)(select(0.25f, x) + select(1.75f, x)); }
        return probe(4.0f);
        """)]
    [InlineData("9", """
        enum Mode { Once = 1, Twice = 2 }
        function select(value: int, mode: Mode): int
        {
            if (mode == Mode.Twice) return value * 2;
            return value;
        }
        function probe(x: int): int { return select(x, Mode.Twice) + select(x, Mode.Once); }
        return probe(3);
        """)]
    [InlineData("4294967300", """
        function select(high: bool, value: long): long
        {
            if (high) return 4294967296L + value;
            return value;
        }
        function probe(x: long): long { return select(true, x) + select(false, x); }
        return probe(2L);
        """)]
    [InlineData("39", """
        class Prices
        {
            public static function select(kind: int, x: int): int
            {
                if (kind == 2) return x * 2;
                return x;
            }
            public static function select(kind: int, x: long): long
            {
                if (kind == 2) return x * 11L;
                return x;
            }
        }
        function probe(x: int): int
        {
            return Prices.select(2, x) + (int)Prices.select(2, (long)x);
        }
        return probe(3);
        """)]
    [InlineData("22", """
        function select(x: int, isSmall: bool): int
        {
            if (isSmall) return x + 1;
            return x + 2;
        }
        function probe(x: int): int
        {
            return select(x, true) + select(x + 1, true) + select(x * 2, true) + select(x - 3, true);
        }
        return probe(4);
        """)]
    public void SpecializeConstantArguments(string expected, string source)
    {
        var (_, module, _) = ASLScript.Compile(source);
        var probe = Assert.Single(module.Functions, f => f.Symbol?.Name == "probe");
        Assert.DoesNotContain(Assert.Single(probe.Blocks).Code, ip => ip.Op == Op.Call);
        Assert.Contains(module.Functions, f => f.Symbol?.Name == "select" && f.Blocks.Count > 1);
        Check(source, expected);
    }

    [Theory]
    [InlineData("7", """
        function select(mode: int, x: int): int
        {
            if (mode == 0) return x;
            return x + mode;
        }
        function probe(x: int): int
        {
            return select(0, x) + select(1, x) + select(2, x) + select(3, x)
                + select(4, x) + select(5, x) + select(0, x);
        }
        return probe(1) - 15;
        """)]
    public void BoundVariantsAndKeepTheNamedEntry(string expected, string source)
    {
        var (_, module, _) = ASLScript.Compile(source);
        var probe = Assert.Single(module.Functions, f => f.Symbol?.Name == "probe");
        Assert.Equal(2, probe.Blocks.SelectMany(b => b.Code).Count(ip => ip.Op == Op.Call));
        Check(source, expected, checkEntry: true);
    }

    [Theory]
    [InlineData("35", """
        function select(first: bool, x: int, y: int): int { if (first) return x; return y; }
        function probe(x: int): int
        {
            let i = x;
            const result = select(true, i++, i++);
            return result * 10 + i;
        }
        return probe(3);
        """)]
    [InlineData("25", """
        function divide(use: bool, n: int): int
        {
            if (use) return 40 / n;
            return 3;
        }
        function probe(n: int): int { return divide(true, n) + divide(false, 0); }
        let extra = 0;
        try { probe(0); }
        catch { extra = 2; }
        return probe(2) + extra;
        """)]
    [InlineData("15", """
        function bump(change: bool, ref x: int): int
        {
            if (change) x++;
            return x;
        }
        function probe(x: int): int { return bump(true, ref x) + bump(false, ref x) + x; }
        return probe(4);
        """)]
    [InlineData("63", """
        class World { public static ticks = 0; }
        function select(enabled: bool, n: int): int
        {
            World.ticks += 1;
            if (enabled) return n + 1;
            return n;
        }
        function probe(n: int): int { return select(true, n) + select(false, n); }
        return probe(30) + World.ticks;
        """)]
    [InlineData("10", """
        function sum(n: int): int
        {
            if (n == 0) return 0;
            return n + sum(n - 1);
        }
        return sum(4);
        """)]
    [InlineData("13", """
        class Base
        {
            public virtual function read(flag: bool): int { if (flag) return 3; return 4; }
        }
        class Derived extends Base
        {
            public override function read(flag: bool): int { if (flag) return 10; return 11; }
        }
        function probe(obj: Base): int { return obj.read(true); }
        return probe(new Base()) + probe(new Derived());
        """)]
    [InlineData("12", """
        function select<T>(flag: bool, x: T, y: T): T { if (flag) return x; return y; }
        return select<int>(true, 7, 5) + select<int>(false, 7, 5);
        """)]
    [InlineData("66", """
        function select(flag: bool, x: int): int
        {
            if (flag) return x * 2;
            return x + 7;
        }
        function probe(flag: bool): int { return select(flag, 4) * select(true, 2); }
        return probe(false) + probe(true) - 10;
        """)]
    public void KeepEvaluationOrderFaultsAndDispatch(string expected, string source) => Check(source, expected);

    private static void Check(string source, string expected, bool checkEntry = false)
    {
        using var direct = ASLScript.Forge(source);
        using var loaded = ASLScript.Load(ASLX.Compile(source).Bytes);
        foreach (var script in new[] { direct, loaded })
        {
            Assert.Equal(expected, script.Run()?.ToString());
            if (checkEntry) Assert.Equal(47, script.Call<int>("select", 5, 42));
        }
    }
}
