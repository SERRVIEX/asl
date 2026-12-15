namespace ASL.Tests.Language;

/// <summary>Bugs found by writing ordinary game code, and the few forms that were missing.</summary>
public class LanguageTests
{
    private const string Header = """
        import { List, Map } from System.Collections;
        enum Mood { Calm, Angry, Sleepy }
        struct V { public x: int; public y: int; }
        class Body { public pos: V; public name: string; public age: int; }
        class Animal { public function sound(): string { return "..."; } }
        class Dog extends Animal { public function bark(): string { return "woof"; } }

        """;

    private static object? Run(string body)
    {
        using ASLScript script = ASLScript.Forge(Header + body, new ASLOptions { FileName = "language.asl" });
        return script.Run();
    }

    [Theory]
    [InlineData("const m = Mood.Angry; switch (m) { case Mood.Calm: return \"calm\"; case Mood.Angry: return \"angry\"; } return \"none\";", "angry")]
    [InlineData("const m = Mood.Sleepy; switch (m) { case Mood.Calm: case Mood.Angry: return \"awake\"; default: return \"asleep\"; }", "asleep")]
    public void SwitchOnAnEnumMatchesEveryMember(string body, string expected) => Assert.Equal(expected, Run(body));

    [Fact]
    public void AStructNobodyAssignedIsZerosNotNull()
    {
        const string Body = """
            let a: V; a.x = 1; let b: V = a; b.x = 5;
            let body: Body = new Body(); body.pos.y = 3;
            function make(): V { let v: V; v.y = 9; return v; }
            return $"{a.x} {b.x} {body.pos.y} {make().y}";
            """;
        Assert.Equal("1 5 3 9", Run(Body));
    }

    [Fact]
    public void AFloatPrintsItsOwnDigits() => Assert.Equal("0.33333334 0.1", Run("const a: float = 1.0f / 3.0f; const b: float = 0.1f; return $\"{a} {b}\";"));

    [Fact]
    public void OverloadsOfAGenericTypeStayApartOnceInstantiated()
    {
        // List<int>.Sum(Func<T, int>) then Sum(Func<T, long>): once mixed up, the second ran the first
        const string Body = """
            let xs: List<int> = new List<int>(); xs.add(1); xs.add(2);
            let a: int = xs.sum(x => x);
            let b: long = xs.sum(x => (long)x * 3000000000L);
            let c: double = xs.sum(x => x * 0.5);
            return $"{a} {b} {c}";
            """;
        Assert.Equal("3 9000000000 1.5", Run(Body));
    }

    [Theory]
    [InlineData("const a: any = 5; if (a is int n) { return n + 1; } return 0;", 6)]
    [InlineData("const a: any = \"hi\"; if (a is string s && s.length == 2) { return s; } return \"no\";", "hi")]
    [InlineData("const a = new Dog(); if (a is Dog d) { return d.bark(); } return \"no\";", "woof")]
    [InlineData("const a = new Animal(); if (a is Dog d) { return d.bark(); } return \"not a dog\";", "not a dog")]
    [InlineData("const a: any = 2.5; return a is double x ? x * 2 : 0.0;", 5.0)]
    public void ATypeTestCanNameWhatItFound(string body, object expected) => Assert.Equal(expected, Run(body));

    [Theory]
    [InlineData("const hp = -3; return hp switch { <= 0 => \"dead\", < 30 => \"hurt\", _ => \"fine\" };", "dead")]
    [InlineData("const hp = 50; return hp switch { <= 0 => \"dead\", < 30 => \"hurt\", _ => \"fine\" };", "fine")]
    [InlineData("const m = Mood.Calm; return m switch { Mood.Calm => 1, Mood.Angry => 2, _ => 3 };", 1)]
    [InlineData("const s = \"b\"; return s switch { \"a\" or \"b\" => \"early\", _ => \"late\" };", "early")]
    [InlineData("const k = 7; return k switch { _ when k > 5 => \"big\", _ => \"small\" };", "big")]
    [InlineData("let calls = 0; function next(): int { calls++; return 2; } const r = next() switch { 1 => 10, 2 => 20, _ => 30 }; return r + calls;", 21)]
    public void ASwitchCanBeAValue(string body, object expected) => Assert.Equal(expected, Run(body));

    [Fact]
    public void ASwitchValueWithNoMatchingArmIsAFault()
    {
        ASLException thrown = Assert.Throws<ASLException>(() => Run("const v = 3; return v switch { 1 => \"one\", 2 => \"two\" };"));
        Assert.Equal("ASL807", thrown.Code);
    }

    [Theory]
    [InlineData("const b = new Body { name = \"rex\", age = 3 }; return b.name + b.age;", "rex3")]
    [InlineData("const xs = new List<int> { 3, 1, 2 }; return xs.count() * 10 + xs[0];", 33)]
    [InlineData("const m = new Map<string, int> { [\"a\"] = 1, [\"b\"] = 2 }; return m.get(\"b\");", 2)]
    [InlineData("const bs = new List<Body> { new Body { age = 1 }, new Body { age = 2 } }; return bs[1].age;", 2)]
    public void ANewObjectCanBeFilledInWhereItIsMade(string body, object expected) => Assert.Equal(expected, Run(body));

    [Fact]
    public void ListsAnswerQueriesInAChain()
    {
        const string Body = """
            let ps: List<Body> = new List<Body> { new Body { name = "rex", age = 9 }, new Body { name = "bo", age = 2 }, new Body { name = "cy", age = 5 } };
            let names: List<string> = ps.orderBy(p => p.age).select(p => p.name);
            let xs: List<int> = new List<int> { 1, 2, 3, 4 };
            let total: int = 0; xs.forEach(x => total += x);
            return $"{string.empty}{names[0]},{names[1]},{names[2]} {xs.where(x => x > 1).select(x => x * 10).sum(x => x)} {ps.first(p => p.age > 4).name} {ps.firstOrDefault(p => p.age > 100) == null} {ps.some(p => p.age == 2)} {ps.all(p => p.age > 1)} {xs.count(x => x % 2 == 0)} {ps.maxBy(p => p.age).name} {total}";
            """;
        Assert.Equal("bo,cy,rex 90 rex true true true 2 rex 10", Run(Body.Replace("{string.empty}", string.Empty, StringComparison.Ordinal)));
    }

    [Fact]
    public void ADefaultIsAPropertysFirstValue()
        => Assert.Equal(5, Run("class P { public hp: int { get; set; } = 3; } const p = new P(); p.hp += 2; return p.hp;"));

    [Theory]
    [InlineData("return int.parse(\"42\") + int.parse(\"-8\");", 34)]
    [InlineData("return double.parse(\"1.5e3\");", 1500.0)]
    [InlineData("return long.parse(\"9000000000\");", 9000000000L)]
    [InlineData("let n: int; return int.tryParse(\"99999999999\", out n);", false)]
    [InlineData("let n: int; return int.tryParse(\" 7\", out n);", false)]
    [InlineData("let d: double; return double.tryParse(\"0.25\", out d) && d == 0.25;", true)]
    [InlineData("return int.maxValue;", 2147483647)]
    [InlineData("const ws = new List<string> { \"a\", \"b\" }; return string.join(\"-\", ws) + \"|\" + string.join(\",\", \"x y\".split(\" \"));", "a-b|x,y")]
    [InlineData("return char.isLetter((char)233) && char.isDigit('7') && char.toUpper('a') == 'A';", true)]
    [InlineData("let ok: bool; return Numbers.parseDouble(\"0.1\", out ok) == 0.1;", true)]
    public void TheKeywordsAnswerTheirStatics(string body, object expected)
        => Assert.Equal(expected, Run("import { Numbers } from System.Text;\n" + body));

    [Fact]
    public void ParsingTextThatIsNotANumberIsAFormatFault()
        => Assert.Equal("ASL800", Assert.Throws<ASLException>(() => Run("return int.parse(\"abc\");")).Code);
}
