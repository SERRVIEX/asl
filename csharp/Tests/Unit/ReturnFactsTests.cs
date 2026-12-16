namespace ASL.Tests.Unit;

using ASL.Bytecode;
using ASL.Image;

public class ReturnFactsTests
{
    private const string SideEffects = """
        function touch(ref n: int, large: bool): int
        {
            if (large) { n += 5; return 7; }
            n += 2;
            return 7;
        }
        function probe(large: bool): int
        {
            let n = 0;
            if (touch(ref n, large) == 7) return n + 1;
            return -100;
        }
        return probe(true) + probe(false);
        """;

    private const string Chain = """
        function leaf(fail: bool): bool
        {
            if (fail) throw new InvalidOperationException("no answer");
            return true;
        }
        function middle(fail: bool): int
        {
            if (leaf(fail)) return 40;
            return -1;
        }
        function probe(fail: bool): int
        {
            if (middle(fail) == 40) return 42;
            return -2;
        }
        try { probe(true); }
        catch (InvalidOperationException e) { return probe(false) + 1; }
        return 0;
        """;

    private const string Real = """
        function speed(fast: bool): double
        {
            if (fast) return 1.5;
            return 3.0 / 2.0;
        }
        function probe(fast: bool): int
        {
            if (speed(fast) * 2.0 == 3.0) return 7;
            return 0;
        }
        return probe(true) + probe(false);
        """;

    private const string Overloads = """
        class Rules
        {
            public static function select(flag: bool): int
            {
                if (flag) return 20;
                return 20;
            }
            public static function select(n: int): int
            {
                if (n > 0) return 22;
                return 22;
            }
        }
        function probe(flag: bool): int
        {
            if (Rules.select(flag) == 20) return Rules.select(1);
            return 0;
        }
        return probe(true) + probe(false);
        """;

    private const string Recursion = """
        function walk(depth: int, ref count: int): int
        {
            count++;
            if (depth <= 0) return 7;
            return walk(depth - 1, ref count);
        }
        function probe(depth: int): int
        {
            let count = 0;
            if (walk(depth, ref count) == 7) return count;
            return -1;
        }
        return probe(4);
        """;

    [Theory]
    [InlineData("9", "SideEffects")]
    [InlineData("43", "Chain")]
    [InlineData("14", "Real")]
    [InlineData("44", "Overloads")]
    [InlineData("5", "Recursion")]
    public void FoldUsersAndKeepCalls(string expected, string example)
    {
        string source = example switch
        {
            "SideEffects" => SideEffects,
            "Chain" => Chain,
            "Real" => Real,
            "Overloads" => Overloads,
            _ => Recursion,
        };
        var (_, module, _) = ASLScript.Compile(source);
        var probe = Assert.Single(module.Functions, f => f.Name.EndsWith(".probe", StringComparison.Ordinal));
        var block = Assert.Single(probe.Blocks);
        Assert.Equal(example == "Overloads" ? 2 : 1, block.Code.Count(ip => ip.Op == Op.Call));
        Check(source, expected);
    }

    [Theory]
    [InlineData("3", """
        function signed(flag: bool): double
        {
            if (flag) return -0.0;
            return 0.0;
        }
        function probe(flag: bool): int { return 1.0 / signed(flag) < 0.0 ? 1 : 2; }
        return probe(true) + probe(false);
        """)]
    [InlineData("8589934592", """
        function wide(flag: bool): long
        {
            if (flag) return 4294967296L;
            return 4294967296L;
        }
        return wide(false) + wide(true);
        """)]
    [InlineData("24", """
        function choose(flag: bool): int
        {
            if (flag) return 9;
            return 15;
        }
        return choose(false) + choose(true);
        """)]
    [InlineData("37", """
        function read(fail: bool): int
        {
            if (fail) throw new InvalidOperationException("failed");
            return 30;
        }
        function probe(fail: bool): int
        {
            let result = 6;
            try { result = read(fail) + 1; }
            catch (InvalidOperationException e) { return result; }
            return result;
        }
        return probe(true) + probe(false);
        """)]
    [InlineData("9", """
        class Base
        {
            public virtual function value(flag: bool): int { if (flag) return 4; return 4; }
        }
        class Child extends Base
        {
            public override function value(flag: bool): int { return 5; }
        }
        function probe(obj: Base): int { return obj.value(false); }
        return probe(new Child()) + probe(new Base());
        """)]
    public void RespectAlternativeResultsAndUnwind(string expected, string source) => Check(source, expected);

    private static void Check(string source, string expected)
    {
        using var direct = ASLScript.Forge(source);
        using var loaded = ASLScript.Load(ASLX.Compile(source).Bytes);
        Assert.Equal(expected, direct.Run()?.ToString());
        Assert.Equal(expected, loaded.Run()?.ToString());
    }
}
