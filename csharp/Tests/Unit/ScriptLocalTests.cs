namespace ASL.Tests.Unit;

using ASL.Bytecode;
using ASL.Image;
using ASL.Runtime;

public class ScriptLocalTests
{
    private const string Counters = """
        let total = 0L;
        let fraction = 0.0;
        const count = 10;
        for (let i = 0; i < count; i++)
        {
            total += i;
            fraction += (double)total * 0.5;
        }
        return total + (long)(fraction * 2.0);
        """;

    private const string Nested = """
        class Bridge { public extern static function next(): int; }
        let value = Bridge.next();
        for (let i = 0; i < 3; i++) value++;
        Bridge.next();
        return value;
        """;

    private static readonly ASLOptions Options = new() { StandardLibrary = false };

    [Fact]
    public void PrivateCountersUseLocalStorage()
    {
        var (_, module, _) = ASLScript.Compile(Counters, Options);
        var body = Assert.Single(module.Functions, f => f.Symbol?.IsScriptBody == true);
        Assert.DoesNotContain(body.Blocks.SelectMany(b => b.Instructions), ip => ip.Op is Op.StaticLoad or Op.StaticStore);
        CheckRuns(Counters, "210", "210");
    }

    [Theory]
    [InlineData("16", "16", """
        let total = 0;
        for (let i = 0; i < 2; i++)
        {
            let x = 4;
            total += x + x++;
        }
        return total;
        """)]
    [InlineData("4", "4", """
        let score = 1;
        const action: any = () => score++;
        let total = 0;
        for (let i = 0; i < 1; i++) total += score + (int)action() + score;
        return total;
        """)]
    [InlineData("144", "144", """
        let total = 3;
        for (let i = 0; i < 2; i++) total = total * total + total;
        return total - 12;
        """)]
    [InlineData("3", "6", """
        let counter: int;
        for (let i = 0; i < 3; i++) counter++;
        return counter;
        """)]
    [InlineData("9", "9", """
        let score = 3;
        function read(): int { return score; }
        for (let i = 0; i < 3; i++) score += 2;
        return read();
        """)]
    [InlineData("10", "10", """
        let score = 1;
        ref other = ref score;
        for (let i = 0; i < 3; i++) other += 3;
        return score;
        """)]
    [InlineData("12", "12", """
        let value = (byte)250;
        for (let i = 0; i < 3; i++) value = (byte)(value + 6);
        return (int)value;
        """)]
    [InlineData("7", "7", """
        let total = 0;
        for (let i = 0; i < 6; i++)
        {
            if (i == 3) continue;
            if (i == 5) break;
            total += i;
        }
        return total;
        """)]
    public void ScopeAliasesAndWidthSurviveReload(string first, string second, string source) => CheckRuns(source, first, second);

    [Fact]
    public void ReentryCanReplaceTheValueReadAfterACall()
    {
        using ASLScript script = ASLScript.Forge(Nested, Options);
        int calls = 0;
        script.Bind("Bridge.next", (_, _) =>
        {
            if (++calls == 2) Assert.Equal(6, script.Run());
            return Value.Int(calls);
        });
        Assert.Equal(6, script.Run());
        Assert.Equal(4, calls);
    }

    private static void CheckRuns(string source, string first, string second)
    {
        using ASLScript script = ASLScript.Forge(source, Options);
        using ASLScript loaded = ASLScript.Load(ASLX.Compile(source, Options).Bytes);
        foreach (var program in new[] { script, loaded })
        {
            Assert.Equal(first, program.Run()?.ToString());
            Assert.Equal(second, program.Run()?.ToString());
        }
    }
}
