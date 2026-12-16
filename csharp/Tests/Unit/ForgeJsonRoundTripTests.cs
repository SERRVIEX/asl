namespace ASL.Tests.Unit;

using ASL.Image;

public class ForgeJsonRoundTripTests
{
    private const string HostText = """
        function encode(text: string): string
        {
            return text.length + ":" + JSON.stringify(text);
        }
        """;

    [Fact]
    public void HostTextKeepsCodePoints()
    {
        using ASLScript script = ASLScript.Forge(HostText);
        foreach (string text in new[] { "", "ascii", "Grüße", "水😀é", "🌎🌍🌏" })
            Assert.Equal($"{text.EnumerateRunes().Count()}:\"{text}\"", script.Call<string>("encode", text));
    }

    [Theory]
    [InlineData("{\"a\":1,\"b\":2}", """
        const x = { a: 1, b: 2 };
        const pretty = JSON.stringify(x, ["a"], 2);
        return JSON.stringify(x);
        """)]
    [InlineData("1:4:9:8", """
        const rows = JSON.parse("[{\"a\":1,\"b\":2},{\"a\":3,\"b\":4},{\"b\":8,\"a\":5,\"\\u0061\":9}]");
        return rows[0].a + ":" + rows[1].b + ":" + rows[2].a + ":" + rows[2].b;
        """)]
    [InlineData("32:101:17:99:0:31", """
        let up = "";
        let down = "";
        for (let i = 0; i < 32; i++)
        {
            up += (i == 0 ? "" : ",") + "\"k" + i + "\":" + i;
            down = "\"k" + i + "\":" + i + "," + down;
        }
        const rows = JSON.parse("[{" + up + "},{" + down + "\"k0\":101,\"k31\":99}]");
        return Object.keys(rows[1]).length + ":" + rows[1].k0 + ":" + rows[1].k17 + ":" + rows[1].k31
            + ":" + rows[0].k0 + ":" + rows[0].k31;
        """)]
    [InlineData("0,0.125,1e-10,1e+30,1.25,null", """
        const words = JSON.parse("[-0.0,0.125,1e-10,1e30,1.2500000000000000000000000000000000,1e999]");
        const text = JSON.stringify(words);
        return text.substring(1, text.length - 2);
        """)]
    [InlineData("-9223372036854775808", """
        return JSON.stringify(-9223372036854775807L - 1L);
        """)]
    [InlineData("true:512", """
        let text = "";
        for (let i = 0; i < 64; i++) text += "😀水é\\\"\n\t/";
        const encoded = JSON.stringify({ name: text });
        const copy: string = JSON.parse(encoded).name;
        return (text == copy ? "true:" : "false:") + copy.length;
        """)]
    [InlineData("[[],[1,2],[1,2]]", """
        import { List } from System.Collections;
        const empty = new List<int>();
        const pair = new List<int>();
        pair.add(1);
        pair.add(2);
        return JSON.stringify([empty, pair, pair]);
        """)]
    [InlineData("Converting circular structure to JSON", """
        import { Exception } from System;
        const value: any = { ok: true };
        value.child = value;
        try { return JSON.stringify(value); }
        catch (Exception e) { return e.message(); }
        """)]
    [InlineData("Unexpected token 'f' in JSON at position 6", """
        import { Exception } from System;
        try { return JSON.stringify(JSON.parse("[true,fa]")); }
        catch (Exception e) { return e.message(); }
        """)]
    public void PreservesValuesAndErrors(string expected, string source)
    {
        using ASLScript script = ASLScript.Forge(source);
        using ASLScript loaded = ASLScript.Load(ASLX.Compile(source).Bytes);
        Assert.Equal(expected, script.Run());
        Assert.Equal(expected, loaded.Run());
    }
}
