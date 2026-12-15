namespace ASL.Tests.Unit;

using ASL.Runtime;

/// <summary>The host side: what the host passes a script and gets back, the host's own types and functions, and every way
/// the host can ask wrong — each a clear exception, never a crash or a value read as something else.</summary>
/// <remarks>Limits, cancelling and threads are <see cref="LimitTests"/> and <see cref="ProductionTests"/>.</remarks>
public class HostingTests
{
    private const string Source = """
        import { Door } from Host;
        import { List } from System.Collections;

        class Hero
        {
            public name = "ann";
            public hp = 10;
            public Hero() { }
            public Hero(n: string) { self.name = n; }
            public function heal(by: int, twice = false): int { self.hp += twice ? by * 2 : by; return self.hp; }
        }

        class Champion extends Hero
        {
            public title = "the bold";
            public Champion() { super(); self.hp += 5; }
        }

        enum Mood { Calm, Angry = 5 }

        class Bridge
        {
            public extern static function fail(n: int): int;
            public extern static function pair(a: int, b: int): int;
            public extern static function pair(a: int): int;
        }

        function i(): int { return 7; }
        function l(): long { return 9000000000; }
        function d(): double { return 2.5; }
        function f(): float { return 1.5f; }
        function b(): bool { return true; }
        function s(): string { return "hi"; }
        function n(): string { return null; }
        function c(): char { return 'x'; }
        function arr(): int[] { return [1, 2, 3]; }
        function words(): string[] { return ["a", "b"]; }
        function hero(): Hero { return new Hero("bo"); }
        function echo(v: any): string { return "" + v; }
        function kind(v: object): string { return v is int ? "int" : v is double ? "double" : v is bool ? "bool" : v is string ? "string" : "other"; }
        function twice(x: int): int { return x * 2; }
        function small(x: byte): int { return x; }
        function half(x: double): double { return x / 2; }
        function len(t: string): int { return t.length; }
        function sum(xs: int[]): int { let t = 0; foreach (const x in xs) { t += x; } return t; }
        function reals(xs: double[]): double { let t = 0.0; foreach (const x in xs) { t += x; } return t; }
        function joined(xs: string[]): string { return xs.length + ":" + xs[0]; }
        function maybe(x?: int): string { return x == null ? "none" : "got " + x; }
        function greet(name: string, greeting = "hi", times = 1): string { let t = ""; for (let k = 0; k < times; k++) { t += greeting + " " + name + ";"; } return t; }
        function total(...xs: int[]): int { let t = 0; foreach (const x in xs) { t += x; } return t; }
        function mood(m: Mood): int { return m == Mood.Angry ? 1 : 0; }
        function named(h: Hero): string { return h.name; }
        function first<T>(xs: T[]): T { return xs[0]; }
        function boom(): int { throw new InvalidOperationException("script says no"); }
        async function later(n: int): Promise<int> { await Promise.resolve(0); return n + 1; }
        function forever(): Promise<int> { return new Promise<int>((res, rej) => { }); }
        function list(): List<int> { const l = new List<int>(); l.add(4); return l; }
        function fromOther(): int { return Helper.k(); }
        function useDoor(d: Door): string { d.open = true; d.knock(2); return "" + d.open + " " + d.knock(3); }
        function nullDoor(): string { try { const d: Door = null; d.knock(1); return "no"; } catch (NullReferenceException e) { return "caught"; } }
        function madeDoor(): Door { return Door.make(); }
        function catches(): string { try { Bridge.fail(1); return "no"; } catch (InvalidOperationException e) { return "caught " + e.message(); } }
        function finallyRuns(): string { let t = ""; try { try { Bridge.fail(1); } finally { t += "f"; } } catch (Exception e) { t += "c"; } return t; }
        function pairs(): int { return Bridge.pair(1, 2) * 10 + Bridge.pair(7); }
        function say(): int { Debug.log("hello"); Debug.warn("there"); return 1; }
        return 0;
        """;

    private sealed class Door
    {
        public bool Open;
        public int Knocks;
    }

    private static ASLScript Make(TextWriter? output = null)
    {
        var host = new ForeignRegistry("Host");
        host.Add<Door>("Door", "Host")
            .Get("open", typeof(bool), d => Value.Bool(((Door)d).Open))
            .Set("open", typeof(bool), (d, v) => ((Door)d).Open = v.Bits != 0)
            .Method("knock", typeof(int), [typeof(int)], (d, a) => Value.Int(((Door)d).Knocks += (int)a[0].Bits), "times")
            .Static("make", typeof(Door), [], _ => host.From(new Door { Knocks = 9 }));
        ASLScript script = ASLScript.Forge(Source, new ASLOptions
        {
            FileName = "hosting.asl",
            Foreign = host,
            Output = output,
            Sources = [new SourceFile("helper.asl", "class Helper { public static function k(): int { return 41; } }")],
        });
        script.Bind("Bridge.fail", (_, _) => throw new InvalidOperationException("host broke"));
        script.Bind("Bridge.pair", 2, (_, a) => Value.Int(a[0].Bits + a[1].Bits));
        script.Bind("Bridge.pair", 1, (_, a) => Value.Int(a[0].Bits));
        script.Run();
        return script;
    }

    [Fact]
    public void EveryKindOfResultComesBackAsItsHostType()
    {
        using ASLScript script = Make();
        Assert.Equal(7, script.Call("i"));
        Assert.Equal(9000000000L, script.Call("l"));
        Assert.Equal(2.5, script.Call("d"));
        Assert.Equal(1.5f, script.Call("f"));
        Assert.Equal(true, script.Call("b"));
        Assert.Equal("hi", script.Call("s"));
        Assert.Null(script.Call("n"));
        Assert.Equal('x', script.Call("c"));
        Assert.Equal([1, 2, 3], (int[])script.Call("arr")!);
        Assert.Equal(["a", "b"], (string[])script.Call("words")!);
        Assert.Equal("bo", script.Call<ASLInstance>("hero")!.Get("name"));
        Assert.Equal(4, script.Call<ASLInstance>("list")!.Call<int>("get", 0));
    }

    [Fact]
    public void CallOfTGivesTheDefaultWhenTheResultIsNotOne()
    {
        using ASLScript script = Make();
        Assert.Equal(7L, script.Call<long>("i"));
        Assert.Equal(7.0, script.Call<double>("i"));
        Assert.Null(script.Call<string>("i"));
        Assert.Equal(0, script.Call<int>("s"));
        Assert.Equal(0, script.Call<int>("l"));
        Assert.Null(script.Call<ASLInstance>("i"));
    }

    [Fact]
    public void ArgumentsAreCheckedAgainstWhatTheScriptDeclares()
    {
        using ASLScript script = Make();
        Assert.Equal(10, script.Call("twice", 5L));
        Assert.Equal(10, script.Call("twice", (short)5));
        Assert.Equal(8, script.Call("twice", 4.0));
        Assert.Equal(1.25, script.Call("half", 2.5f));
        Assert.Equal(1.0, script.Call("half", 2));
        Assert.Equal(1, script.Call("len", 'x'));

        ArgumentException text = Assert.Throws<ArgumentException>(() => script.Call("twice", "abc"));
        Assert.Contains("'x' is int", text.Message, StringComparison.Ordinal);
        Assert.Equal("x", text.ParamName);
        Assert.Throws<ArgumentException>(() => script.Call("twice", 2.7));
        Assert.Throws<ArgumentException>(() => script.Call("twice", true));
        Assert.Throws<ArgumentException>(() => script.Call("twice", (object?)null));
        Assert.Throws<ArgumentOutOfRangeException>(() => script.Call("twice", 5_000_000_000L));
        Assert.Throws<ArgumentOutOfRangeException>(() => script.Call("small", 300));
        Assert.Throws<ArgumentException>(() => script.Call("len", 5));
        Assert.Throws<ArgumentException>(() => script.Call("half", "2"));
        Assert.Throws<ArgumentException>(() => script.Call("named", 3));
        Assert.Throws<ArgumentException>(() => script.Call("named", "ann"));
        Assert.Throws<ArgumentException>(() => script.Call("useDoor", "nope"));
    }

    [Fact]
    public void ArraysAndListsAreMadeTheArrayAParameterTakes()
    {
        using ASLScript script = Make();
        Assert.Equal(6, script.Call("sum", new[] { 1, 2, 3 }));
        Assert.Equal(6, script.Call("sum", new long[] { 1, 2, 3 }));
        Assert.Equal(3, script.Call("sum", new List<int> { 1, 2 }));
        Assert.Equal(0, script.Call("sum", Array.Empty<int>()));
        Assert.Equal(4.0, script.Call("reals", new[] { 1, 3 }));
        Assert.Equal(2.5, script.Call("reals", new List<double> { 1.0, 1.5 }));
        Assert.Equal("2:a", script.Call("joined", new List<string> { "a", "b" }));
        Assert.Throws<ArgumentException>(() => script.Call("sum", 5));
        Assert.Throws<ArgumentException>(() => script.Call("sum", "123"));
        Assert.Throws<ArgumentException>(() => script.Call("sum", new object[] { 1, "two" }));
        Assert.Throws<ArgumentException>(() => script.Call("sum", new[] { 1.5 }));
    }

    [Fact]
    public void AnyUnknownAndNullableTakeNumbersBoxed()
    {
        using ASLScript script = Make();
        Assert.Equal("5", script.Call("echo", 5));
        Assert.Equal("x", script.Call("echo", "x"));
        Assert.Equal("true", script.Call("echo", true));
        Assert.Equal("null", script.Call("echo", (object?)null));
        Assert.Equal("int", script.Call("kind", 5));
        Assert.Equal("double", script.Call("kind", 2.5));
        Assert.Equal("bool", script.Call("kind", false));
        Assert.Equal("string", script.Call("kind", "s"));
        Assert.Equal("got 3", script.Call("maybe", 3));
        Assert.Equal("none", script.Call("maybe", (object?)null));
        Assert.Throws<ArgumentException>(() => script.Call("maybe", "3"));
    }

    [Fact]
    public void TrailingDefaultsAndRestMayBeLeftOut()
    {
        using ASLScript script = Make();
        Assert.Equal("none", script.Call("maybe"));
        Assert.Equal("hi ann;", script.Call("greet", "ann"));
        Assert.Equal("yo ann;", script.Call("greet", "ann", "yo"));
        Assert.Equal("yo ann;yo ann;", script.Call("greet", "ann", "yo", 2));
        Assert.Equal(0, script.Call("total"));
        Assert.Equal(6, script.Call("total", new[] { 1, 2, 3 }));
        Assert.Throws<ArgumentException>(() => script.Call("greet"));

        ASLInstance hero = script.Create("Hero");
        Assert.Equal(13, hero.Call("heal", 3));
        Assert.Equal(19, hero.Call("heal", 3, true));
    }

    [Fact]
    public void EnumsTakeTheirMembersOrTheirNumbers()
    {
        using ASLScript script = Make();
        Assert.Equal(1, script.Call("mood", 5));
        Assert.Equal(0, script.Call("mood", 0));
        Assert.Equal(1, script.Call("mood", DayOfWeek.Friday));
        Assert.Throws<ArgumentException>(() => script.Call("mood", "Angry"));
    }

    [Fact]
    public void CreateRunsTheFieldInitializersThenTheConstructor()
    {
        using ASLScript script = Make();
        ASLInstance hero = script.Create("Hero");
        Assert.Equal("ann", hero.Get("name"));
        Assert.Equal(10, hero.Get("hp"));
        Assert.Equal("zed", script.Create("Hero", "zed").Get("name"));

        // The base class's initialisers first, then the derived one's, then its constructor
        ASLInstance champion = script.Create("Champion");
        Assert.Equal("ann", champion.Get("name"));
        Assert.Equal("the bold", champion.Get("title"));
        Assert.Equal(15, champion.Get("hp"));
        Assert.Equal("ann", script.Call("named", champion));
    }

    [Fact]
    public void FieldsAreSetOnlyToWhatTheyHold()
    {
        using ASLScript script = Make();
        ASLInstance hero = script.Create("Hero");
        hero.Set("hp", 3);
        Assert.Equal(3, hero.Get("hp"));
        hero.Set("name", "bea");
        Assert.Equal("bea", hero.Get("name"));
        Assert.Throws<ArgumentException>(() => hero.Set("hp", "x"));
        Assert.Throws<ArgumentException>(() => hero.Set("hp", 1.5));
        Assert.Throws<ArgumentException>(() => hero.Set("name", 4));
        Assert.Equal(3, hero.Get("hp"));
        Assert.Throws<ArgumentException>(() => hero.Get("nope"));
        Assert.Throws<ArgumentException>(() => hero.Set("nope", 1));
        Assert.Throws<ArgumentException>(() => hero.Call("nope"));
        Assert.Throws<ArgumentException>(() => hero.Call("heal", 1, true, 3));
    }

    [Fact]
    public void WrongNamesAndCountsAreArgumentExceptions()
    {
        using ASLScript script = Make();
        Assert.Throws<ArgumentException>(() => script.Call("nope"));
        Assert.Throws<ArgumentException>(() => script.Call("twice"));
        Assert.Throws<ArgumentException>(() => script.Call("twice", 1, 2));
        Assert.Throws<ArgumentException>(() => script.Create("Nobody"));
        Assert.Throws<ArgumentException>(() => script.Create("Hero", 1, 2));
        Assert.Throws<ArgumentException>(() => script.Function<int>("nope")());
        Assert.Throws<ArgumentException>(() => script.Function<int, int, int>("twice")(1, 2));
        Assert.Equal(42, script.Function<int, int>("twice")(21));
    }

    [Fact]
    public void AGenericIsCalledThroughTheScriptNotDirectly()
    {
        using ASLScript script = Make();
        NotSupportedException refused = Assert.Throws<NotSupportedException>(() => script.Call("first", new[] { 3, 4 }));
        Assert.Contains("generic", refused.Message, StringComparison.Ordinal);
    }

    [Fact]
    public void WhatTheHostThrowsIsCaughtInTheScript()
    {
        using ASLScript script = Make();
        Assert.Equal("caught host broke", script.Call("catches"));
        Assert.Equal("fc", script.Call("finallyRuns"));
        Assert.Equal(37, script.Call("pairs"));
        ASLException thrown = Assert.Throws<ASLException>(() => script.Call("boom"));
        Assert.Equal("System.InvalidOperationException", thrown.ScriptType);
        Assert.Equal("script says no", thrown.ScriptMessage);
    }

    [Fact]
    public void TheHostsOwnTypesAreUsedThroughTheirRegistrations()
    {
        using ASLScript script = Make();
        var door = new Door();
        Assert.Equal("true 5", script.Call("useDoor", door));
        Assert.True(door.Open);
        Assert.Equal(5, door.Knocks);
        Assert.Equal(9, Assert.IsType<Door>(script.Call("madeDoor")).Knocks);

        // Through a null, as on the script's own objects: an exception the script can catch
        Assert.Equal("caught", script.Call("nullDoor"));
        ASLException thrown = Assert.Throws<ASLException>(() => script.Call("useDoor", (object?)null));
        Assert.Equal("System.NullReferenceException", thrown.ScriptType);
    }

    [Fact]
    public void OutputSourcesAndPromisesReachTheHost()
    {
        var output = new StringWriter();
        using ASLScript script = Make(output);
        script.Call("say");
        Assert.Equal("[1] hello\n[2] there\n", output.ToString().ReplaceLineEndings("\n"));
        Assert.Equal(41, script.Call("fromOther"));
        Assert.Equal(5, script.RunUntilSettled(script.Call("later", 4)));
        Assert.Throws<InvalidOperationException>(() => script.RunUntilSettled(script.Call("forever")));
    }

    [Fact]
    public void ADisposedScriptSaysSo()
    {
        ASLScript script = Make();
        ASLInstance hero = script.Create("Hero");
        script.Dispose();
        Assert.Throws<ObjectDisposedException>(() => script.Call("i"));
        Assert.Throws<ObjectDisposedException>(() => script.Create("Hero"));
        _ = hero;
    }
}
