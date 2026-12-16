namespace ASL.Tests.Unit;

using ASL.Bytecode;
using ASL.Image;

public class KnownBitsTests
{
    [Theory]
    [InlineData("9", """
        function probe(flags: int): int
        {
            if ((flags & 15) == 16) return 1;
            if ((flags | 32) != 4) return 9;
            return 2;
        }
        return probe(3);
        """)]
    [InlineData("42", """
        function probe(x: int): int { return (x ^ x) + (x - x) + (x * 0) + 42; }
        return probe(17);
        """)]
    [InlineData("4", """
        function probe(x: int): int { return ((x * 8 + 5) - 1) & 7; }
        return probe(-34);
        """)]
    [InlineData("5", """
        function probe(x: int): int
        {
            const positive = (x & 2147483647) >>> -1;
            const negative = (x | ~2147483647) >> 31;
            return 6 + positive + negative;
        }
        return probe(-31);
        """)]
    [InlineData("1", """
        function probe(x: long): long { return ((x | 4294967296L) & 4294967296L) >>> 32; }
        return probe(12L);
        """)]
    [InlineData("6", """
        function probe(x: int, count: int): int { return ((x << ((count & -32) | 3)) & 7) + 6; }
        return probe(123, -9);
        """)]
    [InlineData("21", """
        function probe(x: int): int
        {
            if ((x & 127) > 127) return 1;
            if ((x & 127) < 0) return 2;
            if ((int)(byte)x <= 255) return 21;
            return 3;
        }
        return probe(-1);
        """)]
    [InlineData("4", """
        function probe(x: int): int { return ~((x | 4) ^ 5) & 4; }
        return probe(-2);
        """)]
    public void PartialIntegerFactsProveConstantReturns(string expected, string source)
    {
        var (_, module, _) = ASLScript.Compile(source);
        var body = Assert.Single(module.Functions, f => f.Symbol?.Name == "probe");
        var ret = Assert.Single(Assert.Single(body.Blocks).Code);
        Assert.Equal(Op.Ret, ret.Op);
        Assert.Equal(OperandKind.Immediate, Assert.Single(ret.Operands).Kind);
        Assert.Equal(expected, ret.Operands[0].Constant.ToString());
        Check(source, expected);
    }

    [Theory]
    [InlineData("78", """
        function carry(x: int): int
        {
            const sum = (x & 15) + 1;
            if (sum == 16) return 77;
            return sum;
        }
        return carry(15) + carry(0);
        """)]
    [InlineData("62", """
        function borrow(x: int): int { return (x & 31) - 1 < 0 ? 55 : 7; }
        return borrow(0) + borrow(1);
        """)]
    [InlineData("12", """
        function sign(x: int): int { return (x >>> 32) < 0 ? 10 : 2; }
        return sign(-1) + sign(1);
        """)]
    [InlineData("1", """
        function high(x: long): long { return (x & 4294967296L) >>> 32; }
        return high(0L) + high(-1L);
        """)]
    [InlineData("1", """
        let visits = 0;
        function read(): int { visits++; return visits; }
        const value = read() * 0;
        return value + visits;
        """)]
    [InlineData("94", """
        function divide(n: int): int
        {
            try { return (1 / n) * 0; }
            catch { return 94; }
        }
        return divide(2) + divide(0);
        """)]
    [InlineData("4", """
        function compare(x: double): int { return x == x ? 1 : 3; }
        return compare(double.NaN) + compare(4.0);
        """)]
    public void UnknownBitsAndObservableOperandsSurvive(string expected, string source) => Check(source, expected);

    private static void Check(string source, string expected)
    {
        using var direct = ASLScript.Forge(source);
        using var loaded = ASLScript.Load(ASLX.Compile(source).Bytes);
        Assert.Equal(expected, direct.Run()?.ToString());
        Assert.Equal(expected, loaded.Run()?.ToString());
    }
}
