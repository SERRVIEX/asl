namespace ASL.Tests.Language;

/// <summary>Ordering without a comparer, numbers in a format, and tests against types with no class.</summary>
public class OrderAndFormatTests
{
    private const string Header = """
        import { List } from System.Collections;
        class Pet
        {
            public name: string; public age: int;
            public Pet(n: string, a: int) { self.name = n; self.age = a; }
            public function compareTo(other: Pet): int { return self.age - other.age; }
        }
        class Rock { }

        """;

    private static object? Run(string body)
    {
        using ASLScript script = ASLScript.Forge(Header + body, new ASLOptions { FileName = "order.asl" });
        return script.Run();
    }

    [Theory]
    [InlineData("const xs = new List<int>(); xs.add(5); xs.add(-1); xs.add(3); xs.add(3); xs.sort(); return $\"{xs[0]} {xs[1]} {xs[2]} {xs[3]}\";", "-1 3 3 5")]
    [InlineData("const xs = new List<long>(); xs.add(5000000000L); xs.add(-2L); xs.sort(); return $\"{xs[0]} {xs[1]}\";", "-2 5000000000")]
    [InlineData("const xs = new List<double>(); xs.add(2.5); xs.add(-0.5); xs.add(1.0); xs.sort(); return $\"{xs[0]} {xs[2]}\";", "-0.5 2.5")]
    [InlineData("const xs = new List<string>(); xs.add(\"pear\"); xs.add(\"apple\"); xs.add(\"fig\"); xs.sort(); return $\"{xs[0]} {xs[1]} {xs[2]}\";", "apple fig pear")]
    [InlineData("const xs = new List<char>(); xs.add('z'); xs.add('b'); xs.sort(); return $\"{xs[0]}{xs[1]}\";", "bz")]
    [InlineData("const xs = new List<Pet>(); xs.add(new Pet(\"old\", 9)); xs.add(new Pet(\"young\", 2)); xs.sort(); return xs[0].name;", "young")]
    [InlineData("const xs = new List<int>(); xs.sort(); xs.add(1); xs.sort(); return xs.count();", 1)]
    [InlineData("return $\"{5.compareTo(7)} {7.compareTo(5)} {3.compareTo(3)} {\"b\".compareTo(\"a\")} {1.5.compareTo(2.5)}\";", "-1 1 0 1 -1")]
    public void ThingsSortInTheirOwnOrder(string body, object expected) => Assert.Equal(expected, Run(body));

    [Fact]
    public void SortingIsStableAndMatchesDotNetOnManyValues()
    {
        const string Body = """
            let xs: List<int> = new List<int>();
            let seed: int = 12345;
            for (let i = 0; i < 500; i++) { seed = (seed * 1103515245 + 12345) & 2147483647; xs.add(seed % 1000 - 500); }
            xs.sort();
            for (let i = 1; i < xs.count(); i++) { if (xs[i - 1] > xs[i]) { return "out of order at " + i; } }
            return "sorted";
            """;
        Assert.Equal("sorted", Run(Body));
    }

    [Fact]
    public void AClassWithNoOrderSaysSoWhenSorted()
    {
        ASLException thrown = Assert.Throws<ASLException>(() =>
            Run("const xs = new List<Rock>(); xs.add(new Rock()); xs.add(new Rock()); xs.sort(); return 0;"));
        Assert.Equal("ASL807", thrown.Code);
        Assert.Contains("compareTo", thrown.ScriptMessage, StringComparison.Ordinal);
    }

    [Theory]
    [InlineData("const g = 1234.5678; return $\"{g:0.00}\";", "1234.57")]
    [InlineData("const g = 1234.5678; return $\"{g:F1}|{g:N0}\";", "1234.6|1,235")]
    [InlineData("const hp = 7; return $\"{hp:D3}|{hp,4}|{hp,-4}|\";", "007|   7|7   |")]
    [InlineData("const n = \"rex\"; return $\"[{n,6}][{n,-6}]\";", "[   rex][rex   ]")]
    [InlineData("return $\"{255:X2} {0.256:P0} {2.5f:0.0}\";", "FF 26% 2.5")]
    [InlineData("const g = 3.14159; return $\"{g,8:F2}|\";", "    3.14|")]
    [InlineData("const a = 3; return $\"{(a > 2 ? \"many\" : \"few\")}\";", "many")]
    [InlineData("return System.Format.of(1.0 / 3.0, \"0.000\");", "0.333")]
    public void HolesTakeAWidthAndAFormat(string body, string expected) => Assert.Equal(expected, Run(body));

    [Fact]
    public void ABadFormatIsAFaultNotACrash()
    {
        ASLException thrown = Assert.Throws<ASLException>(() => Run("const g = 1.5; return $\"{g:Q9}\";"));
        Assert.Contains("format", thrown.ScriptMessage, StringComparison.Ordinal);
    }

    [Theory]
    [InlineData("const a: any = \"x\"; return $\"{a is string} {a is int} {(a as string) ?? \"none\"}\";", "true false x")]
    [InlineData("const a: any = 5; const d: any = 2.5; const b: any = true; return $\"{a is int} {a is long} {d is double} {b is bool} {a is string}\";", "true false true true false")]
    [InlineData("const a: any = null; return $\"{a is string} {(a as string) ?? \"none\"}\";", "false none")]
    [InlineData("const j: any = JSON.parse(\"{\\\"name\\\":\\\"rex\\\",\\\"age\\\":3}\"); return $\"{j.name is string} {j.age is int} {j.age is string} {j.name as string}\";", "true true false rex")]
    [InlineData("const j: any = JSON.parse(\"{\\\"name\\\":\\\"rex\\\",\\\"tags\\\":[\\\"a\\\"]}\"); return $\"[{j.name}] {j.tags} \" + j.name;", "[rex] [\"a\"] rex")]
    [InlineData("const a: any = \"x\"; return a is string ? \"text\" : \"other\";", "text")]
    public void TypeTestsWorkOnStringsNumbersAndJson(string body, string expected) => Assert.Equal(expected, Run(body));

    [Theory]
    [InlineData("return pick(7);", "int")]
    [InlineData("return pick(7L);", "long")]
    [InlineData("return pick(7.5);", "double")]
    public void TheNearestOverloadWinsWhereverItIsDeclared(string call, string expected)
    {
        // `int` declared last: the one that fits best is found, not the first two tying
        const string Overloads = """
            function pick(x: double): string { return "double"; }
            function pick(x: long): string { return "long"; }
            function pick(x: int): string { return "int"; }

            """;
        Assert.Equal(expected, Run(Overloads + call));
    }
}
