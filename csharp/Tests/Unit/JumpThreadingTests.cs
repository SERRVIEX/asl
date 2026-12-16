namespace ASL.Tests.Unit;

using ASL.Bytecode;
using ASL.Image;

public class JumpThreadingTests
{
    [Theory]
    [InlineData("2111", """
        function probe(x: int, flag: bool): int
        {
            let key = 3;
            if (flag) key = 7;
            if (key == 3) return x + 10;
            return x + 20;
        }
        return 100 * probe(1, true) + probe(1, false);
        """)]
    [InlineData("2111", """
        function probe(x: int, flag: bool): int
        {
            let key = 3;
            if (flag) key = 7;
            switch (key)
            {
                case 3: return x + 10;
                case 4: return 9;
                default: return x + 20;
            }
            return 0;
        }
        return 100 * probe(1, true) + probe(1, false);
        """)]
    [InlineData("203", """
        function probe(x: int, flag: bool): int
        {
            let level = 7;
            if (flag) level = 12;
            if (level * 3 > 24) return x + 1;
            return x + 2;
        }
        return 100 * probe(1, true) + probe(1, false);
        """)]
    [InlineData("2111", """
        function probe(x: int, flag: bool): int
        {
            let key = 4294967297L;
            if (flag) key = 4294967298L;
            if (key == 4294967297L) return x + 10;
            return x + 20;
        }
        return 100 * probe(1, true) + probe(1, false);
        """)]
    [InlineData("2111", """
        function probe(x: int, flag: bool): int
        {
            let level = -1.5;
            if (flag) level = 3.0;
            if (level < 2.0) return x + 10;
            return x + 20;
        }
        return 100 * probe(1, true) + probe(1, false);
        """)]
    public void BypassKnownTests(string expected, string source)
    {
        var (_, module, _) = ASLScript.Compile(source);
        var probe = Assert.Single(module.Functions, f => f.Symbol?.Name == "probe");
        Assert.Equal(3, probe.Blocks.Count);
        Assert.Equal(Op.BrIf, Assert.Single(probe.Blocks[0].Code).Op);
        Assert.DoesNotContain(probe.Blocks.SelectMany(b => b.Code),
            ip => ip.Op is Op.Alloca or Op.Store or Op.Switch or Op.Mul);
        Check(source, expected);
    }

    [Fact]
    public void SharedSwitchLabelsTakeDifferentEdges()
    {
        const string source = """
            function probe(x: int): int
            {
                switch (x)
                {
                    case 3: case 7:
                        if (x == 3) return 1;
                        return 2;
                    default: return 3;
                }
                return 0;
            }
            return 100 * probe(3) + 10 * probe(7) + probe(5);
            """;
        var (_, module, _) = ASLScript.Compile(source);
        var probe = Assert.Single(module.Functions, f => f.Symbol?.Name == "probe");
        var dispatch = Assert.Single(probe.Blocks[0].Code);
        Assert.Equal(Op.Switch, dispatch.Op);
        Assert.Equal(2, dispatch.CaseTargets.Count);
        Assert.NotSame(dispatch.CaseTargets[0], dispatch.CaseTargets[1]);
        foreach (var target in dispatch.CaseTargets) Assert.Equal(Op.Ret, Assert.Single(target.Code).Op);
        Check(source, "123");
    }

    [Theory]
    [InlineData("63", """
        function probe(flag: bool, score: int): int
        {
            if (flag) score++;
            if (flag) return score;
            return 3;
        }
        return 10 * probe(true, 5) + probe(false, 5);
        """)]
    [InlineData("62", """
        function probe(key: int, score: int): int
        {
            if (key != 7) score++;
            if (key == 7) return 2;
            return score;
        }
        return 10 * probe(5, 5) + probe(7, 5);
        """)]
    public void BypassRepeatedPredicate(string expected, string source)
    {
        var (_, module, _) = ASLScript.Compile(source);
        var probe = Assert.Single(module.Functions, f => f.Symbol?.Name == "probe");
        var split = probe.Blocks[0].Code[^1];
        Assert.Equal(Op.Ret, Assert.Single(split.Args[^1].Block!.Code).Op);
        Check(source, expected);
    }

    [Theory]
    [InlineData("211", """
        function probe(x: int, y: int): int
        {
            let z = y;
            const ok = x != 7;
            if (ok) { if (y >= 1) z = 11; }
            if (ok) return z + 200;
            return z;
        }
        return probe(0, 1);
        """)]
    [InlineData("211", """
        function probe(x: double, y: int): int
        {
            let z = y;
            const ok = x != 7.5;
            if (ok) { if (y >= 1) z = 11; }
            if (ok) return z + 200;
            return z;
        }
        return probe(0.5, 1);
        """)]
    [InlineData("147", """
        function probe(x: int, flag: bool): int
        {
            let key = x;
            if (flag) key = 4;
            if (key == 4) return 1;
            return 7;
        }
        return 100 * probe(9, true) + 40 * probe(4, false) + probe(9, false);
        """)]
    [InlineData("19", """
        function probe(x: int, flag: bool): int
        {
            let key = 3;
            if (flag)
            {
                key = 7;
                key = x;
            }
            if (key == 7) return 10;
            return key;
        }
        return probe(7, true) + probe(6, true) + probe(6, false);
        """)]
    [InlineData("37", """
        function change(ref value: int): void { value += 10; }
        function probe(flag: bool): int
        {
            let key = 3;
            if (flag)
            {
                key = 7;
                change(ref key);
            }
            if (key == 7) return 100;
            return key;
        }
        return 2 * probe(true) + probe(false);
        """)]
    [InlineData("102", """
        function probe(flag: bool): int
        {
            let key = 0;
            if (flag) key = 3;
            try
            {
                if (6 / key == 2) return 2;
                return 9;
            }
            catch (DivideByZeroException error) { return 100; }
        }
        return probe(true) + probe(false);
        """)]
    [InlineData("3723", """
        function probe(flag: bool): int
        {
            let level = 7;
            if (flag) level = 12;
            const offset = level * 3;
            if (offset > 24) return offset + 1;
            return offset + 2;
        }
        return 100 * probe(true) + probe(false);
        """)]
    [InlineData("21", """
        function probe(flag: bool): int
        {
            let key = 1;
            if (flag) key = 2;
            let count = 0;
            while (key > 0)
            {
                count++;
                key--;
            }
            return count;
        }
        return 10 * probe(true) + probe(false);
        """)]
    [InlineData("357", """
        function probe(x: int): int
        {
            if (x == 3 || x == 5) return x;
            return 7;
        }
        return 100 * probe(3) + 10 * probe(5) + probe(8);
        """)]
    [InlineData("101", """
        function probe(flag: bool): int
        {
            let key = 3;
            if (flag) key = 7;
            key++;
            if (key == 4) return 1;
            return 10;
        }
        return 10 * probe(true) + probe(false);
        """)]
    public void PreserveRequiredWork(string expected, string source) => Check(source, expected);

    private static void Check(string source, string expected)
    {
        using var direct = ASLScript.Forge(source);
        using var loaded = ASLScript.Load(ASLX.Compile(source).Bytes);
        Assert.Equal(expected, direct.Run()?.ToString());
        Assert.Equal(expected, loaded.Run()?.ToString());
    }
}
