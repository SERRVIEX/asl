namespace ASL.Tests.Library;

/// <summary>An array's methods as TypeScript has them (System.Arrays: `items.map(f)` is `Arrays.map(items, f)`), and a
/// List's under the same names. Each case returns what it computed; it has to be exactly what TypeScript gives.</summary>
public class ArrayMethodTests
{
    public static TheoryData<string> Names => new([.. Cases.Keys]);

    [Theory]
    [MemberData(nameof(Names))]
    public void EachCaseGivesWhatTypeScriptGives(string name)
    {
        (string expected, string source) = Cases[name];
        using ASLScript script = ASLScript.Forge(source, new ASLOptions { FileName = name + ".asl" });
        Assert.Equal(expected, script.Run()?.ToString());
    }

    [Fact]
    public void AMethodNoArrayHasIsAnError()
    {
        ASLCompileException failed = Assert.Throws<ASLCompileException>(() => ASLScript.Forge("""
            const xs = [1, 2];
            return xs.shuffle();
            """));
        Assert.Contains("'int[]' has no method 'shuffle'", failed.Message, StringComparison.Ordinal);
    }

    private static readonly Dictionary<string, (string Expected, string Source)> Cases = new()
    {
        ["map"] = ("6,2,4", "return [3, 1, 2].map(x => x * 2).join();"),
        // An array held in an any (JSON from the game) has the same methods, the callback's parameters choosing the overload
        ["mapOnJson"] = ("2,4 10,21", """
            const data: any = JSON.parse("{\"items\":[{\"n\":1},{\"n\":2}]}");
            return data.items.map(x => x.n * 2).join() + " " + data.items.map((x, i) => x.n * 10 + i).join();
            """),
        ["filterReduceSomeOnAny"] = ("2 6 true 3", """
            const items: any = [1, 2, 3];
            return $"{items.filter(x => x > 1).length} {items.reduce((sum, x) => sum + x, 0)} {items.some(x => x == 3)} {items.slice(1).join("").length + 1}";
            """),
        ["typedArrayInAny"] = ("true a-b", """
            const names: any = ["a", "b"];
            return $"{names.includes("b")} {names.join("-")}";
            """),
        ["mapWithIndex"] = ("0:a 1:b", """return ["a", "b"].map((s, i) => $"{i}:{s}").join(" ");"""),
        ["mapToOtherType"] = ("1,2,3", """return ["a", "bb", "ccc"].map(s => s.length).join();"""),
        ["filter"] = ("3,2", "return [3, 1, 2].filter(x => x > 1).join();"),
        ["filterWithIndex"] = ("a,c", """return ["a", "b", "c"].filter((s, i) => i != 1).join();"""),
        ["reduceWithStart"] = ("6", "return [3, 1, 2].reduce((sum, x) => sum + x, 0);"),
        ["reduceToText"] = ("abc", """return ["a", "b", "c"].reduce((text, s) => text + s, "");"""),
        ["reduceWithoutStart"] = ("6", "return [3, 1, 2].reduce((a, b) => a * b);"),
        ["reduceEmptyThrows"] = ("Reduce of empty array with no initial value", """
            const none = new int[0];
            try { none.reduce((a, b) => a + b); return "no"; } catch (InvalidOperationException e) { return e.message(); }
            """),
        ["findAndIndex"] = ("3 2 -1", "const xs = [3, 1, 2]; return xs.find(x => x > 1) + \" \" + xs.findIndex(x => x == 2) + \" \" + xs.findIndex(x => x > 9);"),
        ["findNone"] = ("none", """return ["a"].find(s => s == "z") ?? "none";"""),
        ["findLast"] = ("cc 2", """const xs = ["a", "cc", "b", "cc"]; return xs.findLast(s => s.length == 2) + " " + xs.findLastIndex(s => s == "b");"""),
        ["someEveryIncludes"] = ("true false true false", "const xs = [1, 2]; return xs.some(x => x > 1) + \" \" + xs.every(x => x > 1) + \" \" + xs.includes(2) + \" \" + xs.includes(5);"),
        ["indexOf"] = ("1 3 -1", "const xs = [5, 6, 7, 6]; return xs.indexOf(6) + \" \" + xs.lastIndexOf(6) + \" \" + xs.indexOf(9);"),
        ["join"] = ("1,2|1 - 2|12", """const xs = [1, 2]; return xs.join() + "|" + xs.join(" - ") + "|" + xs.join("");"""),
        ["slice"] = ("b,c|c|a,b|", """const xs = ["a", "b", "c"]; return xs.slice(1).join() + "|" + xs.slice(-1).join() + "|" + xs.slice(0, 2).join() + "|" + xs.slice(5).join();"""),
        ["concat"] = ("1,2,3", "return [1].concat([2, 3]).join();"),
        ["at"] = ("c a", """const xs = ["a", "b", "c"]; return xs.at(-1) + " " + xs.at(0);"""),
        ["forEach"] = ("0a1b", """let text = ""; ["a", "b"].forEach((s, i) => { text = text + i + s; }); return text;"""),
        ["flatMap"] = ("1,1,2,2", "return [1, 2].flatMap(x => [x, x]).join();"),
        ["sortInPlace"] = ("1,2,3 1,2,3", "const xs = [3, 1, 2]; const sorted = xs.sort(); return sorted.join() + \" \" + xs.join();"),
        ["sortBy"] = ("ccc,bb,a", """return ["bb", "a", "ccc"].sort((a, b) => b.length - a.length).join();"""),
        ["reverseAndFill"] = ("3,2,1 0,0", "return [1, 2, 3].reverse().join() + \" \" + new int[2].fill(0).join();"),
        ["chained"] = ("20,30", "return [1, 2, 3].map(x => x * 10).filter(x => x > 10).join();"),
        ["listMapFilter"] = ("20,40 2,4", """
            import { List } from System.Collections;
            const xs = new List<int> { 1, 2, 3, 4 };
            return xs.filter(x => x % 2 == 0).map(x => x * 10).join() + " " + xs.filter((x, i) => i % 2 == 1).join();
            """),
        ["listReduceEveryIncludes"] = ("10 true true", """
            import { List } from System.Collections;
            const xs = new List<int> { 1, 2, 3, 4 };
            return xs.reduce((s, x) => s + x, 0) + " " + xs.every(x => x > 0) + " " + xs.includes(4);
            """),
    };
}
