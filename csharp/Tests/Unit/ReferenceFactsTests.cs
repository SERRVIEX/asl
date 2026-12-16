namespace ASL.Tests.Unit;

using ASL.Bytecode;
using ASL.Image;

public class ReferenceFactsTests
{
    [Theory]
    [InlineData("128515", """
        function probe(flag: bool): int
        {
            let label = "a😀b";
            if (flag) label = "a" + "😀b";
            if (label != "a😀b") return 1;
            return label.length + (int)label[1];
        }
        return probe(true);
        """)]
    [InlineData("6", """
        function probe(flag: bool): int
        {
            let label = "abc";
            if (flag) label = "😀水é";
            return label.length;
        }
        return probe(false) + probe(true);
        """)]
    [InlineData("9", """
        function probe(flag: bool): int
        {
            let data = [2, 5, 7];
            if (flag) data = new int[3];
            data[0] = 6;
            if (data == null) return 10;
            return data.length + data[0];
        }
        return probe(true);
        """)]
    [InlineData("4", """
        class Entry { public count = 4; }
        function probe(): int
        {
            const entry = new Entry();
            if (entry == null) return 0;
            const label: object = "demo";
            if (label is string) return entry.count;
            return 1;
        }
        return probe();
        """)]
    [InlineData("7", """
        function probe(): int
        {
            const a: any = "";
            const b: any = "🌤";
            if (a) return 0;
            if (b) return 7;
            return 1;
        }
        return probe();
        """)]
    [InlineData("201", """
        function probe(flag: bool): int
        {
            let size = 3;
            if (flag) size = 1 + 2;
            const data = new int[size];
            const text = "axe";
            return data.length + (int)text[size - 1];
        }
        return probe(true) + probe(false) - 7;
        """)]
    public void FoldObservations(string expected, string source)
    {
        var (_, module, _) = ASLScript.Compile(source);
        var probe = Assert.Single(module.Functions, f => f.Name.EndsWith(".probe", StringComparison.Ordinal));
        var code = probe.Blocks.SelectMany(b => b.Code).ToArray();
        Assert.DoesNotContain(code, ip => ip.Op is Op.StringLen or Op.StringIndex or Op.ArrayLen
            or Op.StrEq or Op.StrNe or Op.IsInst or Op.DynamicTruthy
            || ip.Type.IsManagedPointer && ip.Op is Op.CmpEq or Op.CmpNe or Op.BrEq or Op.BrNe);
        if (source.Contains("new int[3]")) Assert.Contains(code, ip => ip.Op == Op.ArrayNew);
        Check(source, expected);
    }

    [Theory]
    [InlineData("9", """
        function probe(label: string): int
        {
            if (label == null) return 7;
            if (label == null) return 0;
            if (label != null) return 2;
            return 1;
        }
        return probe(null) + probe("ok");
        """)]
    [InlineData("128516", """
        function probe(label: string): int
        {
            if (label != "a😀b") return 1;
            return label.length + (int)label[1];
        }
        return probe(null) + probe("a😀b");
        """)]
    public void RefineOnMatchingEdge(string expected, string source)
    {
        var (_, module, _) = ASLScript.Compile(source);
        var probe = Assert.Single(module.Functions, f => f.Name.EndsWith(".probe", StringComparison.Ordinal));
        var code = probe.Blocks.SelectMany(b => b.Code).ToArray();
        Assert.Single(code, ip => ip.Op is Op.StrEq or Op.StrNe or Op.CmpEq or Op.CmpNe or Op.BrEq or Op.BrNe);
        Assert.DoesNotContain(code, ip => ip.Op is Op.StringLen or Op.StringIndex);
        Check(source, expected);
    }

    [Theory]
    [InlineData("12", """
        function read(flag: bool): int
        {
            let text = "a";
            if (flag) text = "b";
            return text == "a" ? 1 : 2;
        }
        return read(false) * 10 + read(true);
        """)]
    [InlineData("4", """
        function change(ref label: string) { label = "next"; }
        function read(): int
        {
            let label = "x";
            change(ref label);
            return label.length;
        }
        return read();
        """)]
    [InlineData("9", """
        function read(n: int): int
        {
            let text = "a";
            let length = 0;
            for (let i = 0; i < n; i++)
            {
                length += text.length;
                text += "😀";
            }
            return length + text.length;
        }
        return read(2) + read(1);
        """)]
    [InlineData("17", """
        function read(): int
        {
            const missing: string = null;
            let failures = 0;
            try { return missing.length; } catch { failures++; }
            try { return (int)"😀"[1]; } catch { failures += 2; }
            try { return (int)"abc"[-1]; } catch { failures += 4; }
            try { const data = new int[-1]; return data.length; } catch { failures += 10; }
            return failures;
        }
        return read();
        """)]
    [InlineData("105", """
        function read(n: int): int
        {
            let name = "a";
            try
            {
                name = "first";
                if (n == 0) throw new Exception("stop");
                name = null;
                throw new Exception("stop");
            }
            catch { return name == null ? 100 : name.length; }
        }
        return read(0) + read(1);
        """)]
    [InlineData("8", """
        function read(n: int): int
        {
            let data = [1, 2, 3];
            if (n > 0) data = new int[n];
            return data.length;
        }
        return read(0) + read(5);
        """)]
    [InlineData("4", """
        function read(): int
        {
            const a = [1, 2];
            const b = [1, 2];
            if (a == b) return 1;
            const alias = a;
            alias[0] = 3;
            return a[0] + b[0];
        }
        return read();
        """)]
    [InlineData("42", """
        function read(): int
        {
            const none: string = null;
            const empty = "";
            if (none == empty) return 0;
            if (none != null) return 1;
            const value = none + "😀";
            return value.length + 41;
        }
        return read();
        """)]
    [InlineData("9", """
        function probe(text: string, replacement: string): int
        {
            if (text == "yes")
            {
                text = replacement;
                return text.length;
            }
            return text == null ? 4 : 30;
        }
        return probe("yes", "other") + probe(null, "unused");
        """)]
    [InlineData("11", """
        function invoke(options: any): int
        {
            const action: () => int = options.action;
            if (action != null) return action();
            return 4;
        }
        return invoke({action: null}) + invoke({action: () => 7});
        """)]
    public void PreserveIdentityFaultsAndAssignments(string expected, string source) => Check(source, expected);

    private static void Check(string source, string expected)
    {
        using var direct = ASLScript.Forge(source);
        using var loaded = ASLScript.Load(ASLX.Compile(source).Bytes);
        Assert.Equal(expected, direct.Run()?.ToString());
        Assert.Equal(expected, loaded.Run()?.ToString());
    }
}
