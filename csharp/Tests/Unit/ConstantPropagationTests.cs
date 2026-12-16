namespace ASL.Tests.Unit;

using ASL.Bytecode;
using ASL.Image;

public class ConstantPropagationTests
{
    private const string Join = """
        function probe(x: int, flag: bool): int
        {
            const dead = (x + 1) * 37;
            let result = x * 90;
            result = x + 1;
            let a = 42;
            if (flag) a = 42;
            if (a == 42) return result;
            return 600;
        }
        return probe(123, false) + probe(3, true);
        """;

    private const string Switch = """
        function probe(n: int, flag: bool): int
        {
            let kind = 2;
            if (flag) kind = 6 - 4;
            switch (kind)
            {
                case 1: return n + 1;
                case 2: return n + 2;
                default: return n + 3;
            }
            return 100;
        }
        return probe(42, true);
        """;

    [Theory]
    [InlineData("128", "Join")]
    [InlineData("44", "Switch")]
    public void EqualInputsLeaveOnePath(string expected, string example)
    {
        string source = example == "Join" ? Join : Switch;
        var (_, module, _) = ASLScript.Compile(source);
        var probe = Assert.Single(module.Functions, f => f.Name.EndsWith(".probe", StringComparison.Ordinal));
        var block = Assert.Single(probe.Blocks);
        Assert.DoesNotContain(block.Code, ip => ip.Op is Op.Mul or Op.Switch or Op.BrIf || ip.CaseTargets.Count != 0);
        Assert.Single(block.Code, ip => ip.Op == Op.Add);
        Check(source, expected);
    }

    [Theory]
    [InlineData("17", """
        function read(flag: bool): int
        {
            let value = 7;
            if (flag) value = 10;
            return value;
        }
        return read(false) + read(true);
        """)]
    [InlineData("304", """
        function work(n: int): int
        {
            let total = 0;
            for (let i = 0; i < n; i++)
            {
                const v = i + 1;
                if (v == 1) total += 4;
                else total += 100;
            }
            return total;
        }
        return work(0) + work(4);
        """)]
    [InlineData("33", """
        function choose(x: int): int
        {
            const n = -7;
            switch (n)
            {
                case -100: return 1;
                case 42: return 2;
                default: return x + 30;
            }
            return 0;
        }
        return choose(3);
        """)]
    [InlineData("9", """
        function set(ref x: int): void { x = 9; }
        function call(): int
        {
            let local = 2;
            set(ref local);
            if (local == 2) return 123;
            return local;
        }
        return call();
        """)]
    [InlineData("4294967297", """
        function large(flag: bool): long
        {
            let value = 4294967296L;
            if (flag) value = 4294967296L;
            return value + 1L;
        }
        return large(true);
        """)]
    [InlineData("3", """
        function sign(flag: bool): int
        {
            let value = 0.0;
            if (flag) value = -0.0;
            if (1.0 / value < 0.0) return 1;
            return 2;
        }
        return sign(true) + sign(false);
        """)]
    [InlineData("16", """
        function read(x: int): int
        {
            let value = 3;
            try
            {
                value = 7;
                value = 18 / x;
            }
            catch { return value; }
            return value;
        }
        return read(0) + read(2);
        """)]
    public void ChangingFactsAndValueWidths(string expected, string source) => Check(source, expected);

    private static void Check(string source, string expected)
    {
        using var direct = ASLScript.Forge(source);
        using var loaded = ASLScript.Load(ASLX.Compile(source).Bytes);
        Assert.Equal(expected, direct.Run()?.ToString());
        Assert.Equal(expected, loaded.Run()?.ToString());
    }
}
