namespace ASL.Tests.Unit;

using ASL.Runtime;
using ASL.Semantics;

/// <summary>The one-call API, <see cref="ASLScript"/>: every case on Forge.</summary>
/// <remarks>Nothing here loops for long or recurses: each call does a few steps of work.</remarks>
public class ASLApiTests
{
    public static TheoryData<string, string, string> EntryCases => new()
    {
        { "program_main", "31", "module Game; class Program { public static function main(): int { return 31; } }" },
        { "loose_main", "7", "function main(): int { return 7; }" },
        { "generated_main_avoids_user_names", "15", "function main(): int { return 7; } const main1 = 8; return main() + main1;" },
    };

    [Theory]
    [MemberData(nameof(EntryCases))]
    public void CamelCaseEntriesGiveTheirAnswer(string name, string expected, string source)
    {
        using ASLScript script = ASLScript.Forge(source, new ASLOptions { FileName = name + ".asl" });
        Assert.Equal(expected, script.Run()?.ToString());
    }

    [Fact]
    public void UppercaseMainHasNoSpecialEntryMeaning()
    {
        using ASLScript script = ASLScript.Forge("module Game; class Program { public static function Main(): int { return 31; } }");
        Assert.Equal("the script declares no run or main to run", Assert.Throws<InvalidOperationException>(() => script.Run()).Message);
    }

    [Fact]
    public void GeneratedEntryDoesNotHideAModulesMain()
    {
        using ASLScript script = ASLScript.Forge("module Game; const f: () => int = main; return main() + f();",
            new ASLOptions { Sources = [new SourceFile("helper.asl", "module Game; function main(): int { return 7; }")] });
        Assert.Equal(14, script.Run());
    }

    private const string Source = """
        module Game
        {
            import { Exception, InvalidOperationException } from System;

            public type Step = (value: int) => int;

            public class Bridge
            {
                public extern static function twice(n: int): int;
                public extern static function apply(step: Step, value: int): int;
            }

            public class Player
            {
                private m_health: int;
                public name: string;

                public Player(name: string, health: int) { self.name = name; self.m_health = health; }

                public health: int {
                    public get { return self.m_health; }
                    public set { self.m_health = value < 0 ? 0 : value; }
                }

                public function damage(amount: int) { self.health = self.health - amount; }

                public function describe(): string { return self.name + " " + self.m_health; }
            }

            public static class Rules
            {
                public static function doubled(n: long): long { return n * 2; }
                public static function half(x: double): double { return x / 2.0; }
                public static function even(n: int): bool { return n % 2 == 0; }
                public static function greet(name: string): string { return "hi " + name; }
                public static function sum(values: int[]): int { let total = 0; foreach (const v in values) { total = total + v; } return total; }
                public static function words(): string[] { const made = new string[2]; made[0] = "a"; made[1] = "b"; return made; }
                public static function make(name: string): Player { return new Player(name, 10); }
                public static function adder(amount: int): Step { return (value: int) => { return value + amount; }; }
                public static function twice(n: int): int { return Bridge.twice(n); }
                public static function callback(value: int): int { return Bridge.apply((v: int) => { return v * 10; }, value); }
                public static function fail() { throw new InvalidOperationException("nope"); }
            }

            public static class Program
            {
                public static function run(): string { return "ran"; }
            }
        }
        """;

    public static TheoryData<string> Engines => ["forge"];

    [Theory]
    [MemberData(nameof(Engines))]
    public void RunAndCallTakeAndGiveBackPlainHostValues(string engine)
    {
        using ASLScript script = Make(engine);
        Assert.Equal("ran", script.Run());
        Assert.Equal(84L, script.Call("Game.Rules.doubled", 42));
        Assert.Equal(1.25, script.Call<double>("Game.Rules.half", 2.5));
        Assert.Equal(true, script.Call("Game.Rules.even", 4));
        Assert.Equal("hi Ada", script.Call<string>("Game.Rules.greet", "Ada"));
        Assert.Equal(6, script.Call<int>("Game.Rules.sum", new[] { 1, 2, 3 }));
        Assert.Equal(["a", "b"], script.Call<string[]>("Game.Rules.words")!);
    }

    [Theory]
    [MemberData(nameof(Engines))]
    public void TheScriptsObjectsAreReachedByName(string engine)
    {
        using ASLScript script = Make(engine);
        ASLInstance player = script.Create("Game.Player", "Ada", 30);
        Assert.Equal("Game.Player", player.TypeName);
        Assert.Equal("Ada", player.Get<string>("name"));

        // The property's own setter runs: it clamps at zero
        player.Set("health", -70);
        Assert.Equal(0, player.Get<int>("health"));
        player.Set("health", 30);
        player.Call("damage", 12);
        Assert.Equal("Ada 18", player.Call<string>("describe"));

        ASLInstance made = script.Call<ASLInstance>("Game.Rules.make", "Grace")!;
        Assert.Equal("Grace 10", made.Call<string>("describe"));
    }

    [Theory]
    [MemberData(nameof(Engines))]
    public void AClosureTheScriptHandsBackIsCalledFromTheHost(string engine)
    {
        using ASLScript script = Make(engine);
        ASLInstance add = script.Call<ASLInstance>("Game.Rules.adder", 7)!;
        Assert.Equal(17, add.Invoke(10));
    }

    [Theory]
    [MemberData(nameof(Engines))]
    public void HostFunctionsAreBoundAndCanCallBackIntoTheScript(string engine)
    {
        using ASLScript script = Make(engine);
        script.Bind("Game.Bridge.twice", (_, a) => Value.Int(a[0].Bits * 2));
        script.Bind("Game.Bridge.apply", (context, a) => context.Invoke(a[0].Object, a[1]));
        Assert.Equal(42, script.Call<int>("Game.Rules.twice", 21));
        Assert.Equal(50, script.Call<int>("Game.Rules.callback", 5));
    }

    [Theory]
    [MemberData(nameof(Engines))]
    public void WhatTheScriptThrowsArrivesAsAnASLException(string engine)
    {
        using ASLScript script = Make(engine);
        ASLException thrown = Assert.Throws<ASLException>(() => script.Call("Game.Rules.fail"));
        Assert.Equal("System.InvalidOperationException", thrown.ScriptType);
        Assert.Equal("nope", thrown.ScriptMessage);
        Assert.Throws<ArgumentException>(() => script.Call("Game.Rules.Missing"));
    }

    [Fact]
    public void AScriptThatDoesNotCompileSaysWhere()
    {
        ASLCompileException failed = Assert.Throws<ASLCompileException>(() => ASLScript.Forge("module M { public static class P { public static int F() { return nope; } } }"));
        Assert.NotEmpty(failed.Errors);
        Assert.Contains("nope", failed.Message, StringComparison.Ordinal);
    }

    [Fact]
    public void AsyncFunctionsStopAtAwaitAndGoOnWhenThePromiseSettles()
    {
        using ASLScript script = ASLScript.Forge("""
            module Jobs
            {
                public class Tally { public value: int; }

                public static class Program
                {
                    private static log = "";

                    private static async function total(upTo: int): Promise<int>
                    {
                        let sum = 0;
                        for (let i = 1; i <= upTo; i++) { sum = sum + i; }
                        Program.log += "[total " + upTo + "]";
                        return sum;
                    }

                    private static async function touch(tally: Tally): Promise<void> { tally.value = tally.value + 1; }

                    private static async function early(tally: Tally): Promise<void> { if (tally.value > 0) { return; } tally.value = 99; }

                    private static async function fails(): Promise<int>
                    {
                        await Promise.delay(1);
                        throw new InvalidOperationException("no");
                    }

                    private static function later(word: string, milliseconds: int): Promise<string>
                    {
                        return new Promise<string>((resolve, reject) => { setTimeout(() => { resolve(word); }, milliseconds); });
                    }

                    private static async function main(): Promise<string>
                    {
                        const first = total(10);
                        Program.log += "[after]";
                        const a = await first;
                        const b = a + await total(20);

                        const tally = new Tally();
                        await touch(tally);
                        await early(tally);

                        let caught = "";
                        try { await fails(); } catch (InvalidOperationException e) { caught = e.message(); } finally { caught += "!"; }

                        const words = await Promise.all([later("x", 15), later("y", 1)]);
                        const chained = await total(3).then(v => v * 100).then(v => "c" + v);
                        const rescued = await fails().catch(e => -1);

                        let turns = 0;
                        while (await total(turns) < 6) { turns++; }

                        return a + " " + b + " touched=" + tally.value + " caught=" + caught + " all=" + words[0] + words[1]
                            + " " + chained + " rescued=" + rescued + " turns=" + turns;
                    }

                    public static function run(): Promise<string> { return Program.main(); }

                    public static function order(): string { return Program.log; }
                }
            }
            """);
        Assert.Equal("55 265 touched=1 caught=no! all=xy c600 rescued=-1 turns=3", script.RunUntilSettled(script.Run()));
        Assert.StartsWith("[total 10][after][total 20]", script.Call<string>("Jobs.Program.order"), StringComparison.Ordinal);
    }

    [Fact]
    public void ARejectedPromiseThrowsWhereTheHostWaitsForIt()
    {
        using ASLScript script = ASLScript.Forge("""
            async function main(): Promise<int> { await Promise.delay(1); throw new FormatException("bad"); }
            return main();
            """);
        ASLException thrown = Assert.Throws<ASLException>(() => script.RunUntilSettled(script.Run()));
        Assert.Contains("bad", thrown.Message, StringComparison.Ordinal);
    }

    [Fact]
    public void TimersRunWhenTheHostTurnsTheLoop()
    {
        using ASLScript script = ASLScript.Forge("""
            let ticks = 0;
            let id = 0;
            id = setInterval(() => { ticks++; if (ticks % 10 == 3) { clearInterval(id); } }, 1);
            setTimeout(() => { ticks += 100; }, 0);
            queueMicrotask(() => { ticks += 1000; });
            function count(): int { return ticks; }
            return ticks;
            """);
        Assert.Equal(0, script.Run());
        Assert.Equal(1000, script.Call<int>("count"));
        long wait;
        var clock = System.Diagnostics.Stopwatch.StartNew();
        while ((wait = script.RunEventLoop()) >= 0 && clock.ElapsedMilliseconds < 5000)
        {
            System.Threading.Thread.Sleep((int)Math.Min(wait, 5));
        }

        Assert.Equal(1103, script.Call<int>("count"));
    }

    [Fact]
    public void FetchOnlyReachesApprovedDomains()
    {
        using ASLScript script = ASLScript.Forge("""
            async function main(): Promise<string> {
                let said = "";
                foreach (const url in ["https://evil.test/x", "ftp://files.example.test/", "not an address"]) {
                    try { await fetch(url, { method: "POST", body: "x" }); said += "reached;"; }
                    catch (IOException e) { said += e.message() + ";"; }
                }
                return said;
            }
            return main();
            """, new ASLOptions { ApprovedDomains = new ASLDomains("api.example.test", "*.example.test") });
        string said = (string)script.RunUntilSettled(script.Run())!;
        Assert.Contains("'evil.test' is not an approved domain", said, StringComparison.Ordinal);
        Assert.Contains("only http and https", said, StringComparison.Ordinal);
        Assert.Contains("is not an address", said, StringComparison.Ordinal);
    }

    [Theory]
    [InlineData("api.example.com", true)]
    [InlineData("API.Example.com", true)]
    [InlineData("cdn.assets.example.org", true)]
    [InlineData("example.org", false)]
    [InlineData("evilexample.org", false)]
    [InlineData("example.com", false)]
    [InlineData("other.net", false)]
    public void ADomainIsApprovedByNameOrPattern(string host, bool approved)
    {
        var domains = new ASLDomains("https://api.example.com/v1", "*.example.org");
        Assert.Equal(approved, domains.AllowsHost(host));
        Assert.True(new ASLDomains().Approve("*").AllowsHost(host));
        Assert.False(ASLDomains.None.AllowsHost(host));
        Assert.False(domains.Allows(new Uri("ftp://api.example.com/")));
    }

    [Fact]
    public void HeadersAndResponsesWorkWithoutANetwork()
    {
        using ASLScript script = ASLScript.Forge("""
            async function main(): Promise<string> {
                const headers = new Headers({ "Content-Type": "application/json", Accept: "text/plain" });
                headers.append("accept", "text/html");
                headers.delete("content-type");
                let names = "";
                headers.forEach((value, name) => { names += name + "=" + value + ";"; });

                const response = new Response("{\"items\":[1,2,3],\"name\":\"ada\"}", 201, "Created");
                const copy = response.clone();
                const data = await response.json();
                let twice = "";
                try { await response.text(); } catch (InvalidOperationException e) { twice = "used"; }
                const again = await copy.text();
                return names + " has=" + headers.has("CONTENT-TYPE") + " get=" + headers.get("ACCEPT")
                    + " ok=" + response.ok + " " + response.status + " " + data.name + data.items[2] + " " + twice
                    + " copy=" + again.length;
            }
            return main();
            """);
        Assert.Equal(
            "Accept=text/plain, text/html; has=false get=text/plain, text/html ok=true 201 ada3 used copy=30",
            script.RunUntilSettled(script.Run()));
    }

    [Fact]
    public void AwaitIsOnlyAllowedInAnAsyncFunction()
    {
        ASLCompileException failed = Assert.Throws<ASLCompileException>(() => ASLScript.Forge("""
            function f(): int { const v = await Promise.resolve(3); return v; }
            return f();
            """));
        Assert.Contains("only allowed in an async function", failed.Message, StringComparison.Ordinal);

        ASLCompileException notPromise = Assert.Throws<ASLCompileException>(() => ASLScript.Forge("""
            async function f(): int { return 1; }
            return f();
            """));
        Assert.Contains("returns a 'Promise'", notPromise.Message, StringComparison.Ordinal);
    }

    [Theory]
    [InlineData("const a = 2; const b = 3; return a + b;", 5)]
    [InlineData("return 2 + 3 * 4;", 14)]
    [InlineData("const x = 1;\nif (x > 0) { return \"positive\"; }\nreturn \"other\";", "positive")]
    [InlineData("let count = 0;\ncount = count + 1;", null)]
    [InlineData("for (let i = 0; i < 100; i++) { if (i * i > 50) { return i; } }\nreturn -1;", 8)]
    [InlineData("const x = 5;\nif (x > 0) { return; }\nreturn x;", null)]
    [InlineData("let total = 0;\nfunction add(v: int) { if (v < 0) { return; } total = total + v; }\nadd(3); add(-2); add(4);\nreturn total;", 7)]
    public void StatementsOutsideAnyClassAreTheScript(string source, object? expected)
    {
        using ASLScript script = ASLScript.Forge(source);
        Assert.Equal(expected, script.Run());
    }

    [Fact]
    public void FunctionsOutsideAnyClassAreCalledByName()
    {
        using ASLScript script = ASLScript.Forge("""
            import { List } from System.Collections;

            class Point { public x: int; public y: int; public Point(x: int, y: int) { self.x = x; self.y = y; } }

            function square(x: int): int { return x * x; }
            function length(p: Point): int { return p.x + p.y; }

            let xs: List<int> = new List<int>();
            for (let i = 1; i <= 3; i++) { xs.add(square(i)); }
            return "sum=" + (xs[0] + xs[1] + xs[2]) + " length=" + length(new Point(3, 4));
            """);
        Assert.Equal("sum=14 length=7", script.Run());
        Assert.Equal(81, script.Call<int>("square", 9));

        using ASLScript shop = ASLScript.Forge("""
            module Shop

            function price(count: int): int { return count * 3; }

            public static class Program
            {
                public static function run(): string { return "price=" + price(4); }
            }
            """);
        Assert.Equal("price=12", shop.Run());
        Assert.Equal(30, shop.Call<int>("Shop.price", 10));
    }

    [Fact]
    public void AScriptsFunctionsShareItsVariables()
    {
        using ASLScript script = ASLScript.Forge("""
            let count: int = 0;
            let log: string = "";

            function bump(by: int) { count = count + by; log = log + by + ","; }
            function twice(): int { return count * 2; }

            bump(1);
            bump(5);
            const Limit: int = 10;
            for (let i = 0; i < 3; i++) { bump(i); }
            return "count=" + count + " twice=" + twice() + " log=" + log + " limit=" + Limit;
            """);
        Assert.Equal("count=9 twice=18 log=1,5,0,1,2, limit=10", script.Run());

        // Run again from the top: each variable is set again where its line stands
        Assert.Equal("count=9 twice=18 log=1,5,0,1,2, limit=10", script.Run());
    }

    [Theory]
    [InlineData("static function add(a: int, b: int): int { return a + b; }\nreturn add(1, 2);", "'static'")]
    [InlineData("virtual function add(a: int, b: int): int { return a + b; }\nreturn add(1, 2);", "'virtual'")]
    [InlineData("extern function native(): int;\nreturn native();", "'extern'")]
    public void AFunctionOutsideAClassTakesOnlyWhoSeesIt(string source, string named)
    {
        ASLCompileException failed = Assert.Throws<ASLCompileException>(() => ASLScript.Forge(source));
        Assert.Contains(named + " does not apply outside a class", failed.Message, StringComparison.Ordinal);
    }

    [Fact]
    public void AModuleDeclaresFunctionsAndFieldsOfItsOwn()
    {
        const string Words = """
            module Lib.Words
            {
                public count: int = 3;
                private mark: string = "!";
                public function greet(name: string): string { return "Hello " + name + helper(); }
                public function shout(text: string): string { return text.toUpper() + mark; }
                function helper(): string { return dot(); }
            }
            """;
        const string More = "module Lib.Words { private function dot(): string { return \".\"; } }";
        var files = new[] { new SourceFile("words.asl", Words), new SourceFile("more.asl", More) };

        // Imported by name, or named through the module; private ones reach every file of the module
        using ASLScript script = ASLScript.Forge(
            "import { greet, count } from Lib.Words;\nreturn greet(\"Ada\") + \" \" + count + \" \" + Lib.Words.shout(\"hi\");",
            new ASLOptions { Sources = files });
        Assert.Equal("Hello Ada. 3 HI!", script.Run());

        // And no further
        ASLCompileException failed = Assert.Throws<ASLCompileException>(() => ASLScript.Forge(
            "return Lib.Words.helper();", new ASLOptions { Sources = files }));
        Assert.Contains("'helper' is private in module 'Lib.Words'", failed.Message, StringComparison.Ordinal);
    }

    [Theory]
    [InlineData("const total = 3;\n\"total \" + total;")]
    [InlineData("const a = 2;\na * 3;")]
    [InlineData("const a = 2;\na;")]
    public void AValueLeftOnItsOwnLineIsAnError(string source)
    {
        ASLCompileException failed = Assert.Throws<ASLCompileException>(() => ASLScript.Forge(source));
        Assert.Contains("this makes a value and does nothing with it", failed.Message, StringComparison.Ordinal);
    }

    [Fact]
    public void TypedFunctionsAreCalledStraightThrough()
    {
        using ASLScript script = ASLScript.Forge("""
            import { Math } from System;

            function smooth(t: double): double { const x = Math.clamp(t, 0.0, 1.0); return x * x * (3.0 - 2.0 * x); }
            function hot(temp: double, y: double): bool { return Math.clamp((temp - 0.3) * 2.0, 0.0, 1.0) > 0.5 && y > 40.0; }
            function add(a: int, b: int): int { return a + b; }
            function big(a: long): long { return a * 3; }
            function half(x: float): float { return x / 2; }
            function fail(a: int): int { return 10 / a; }
            function greet(name: string): string { return "hi " + name; }
            """);

        Func<double, double> smooth = script.Function<double, double>("smooth");
        Assert.Equal(0.5, smooth(0.5));
        Assert.Equal(1.0, smooth(7.0));
        Assert.True(script.Function<double, double, bool>("hot")(0.9, 50));
        Assert.False(script.Function<double, double, bool>("hot")(0.9, 10));
        Assert.Equal(-3, script.Function<int, int, int>("add")(2, -5));
        Assert.Equal(9_000_000_000L, script.Function<long, long>("big")(3_000_000_000L));
        Assert.Equal(1.25f, script.Function<float, float>("half")(2.5f));
        Assert.Throws<ASLException>(() => script.Function<int, int>("fail")(0));

        // Anything that is not a number or a bool goes the general way, with the same answer
        Assert.Equal("hi Ada", script.Function<string, string>("greet")("Ada"));
    }

    [Fact]
    public void NativeMathGivesWhatItsBodyGives()
    {
        // Each helper through Math (run natively) and through a copy of its body (run as ASL), over
        // a fixed set of awkward values; every pair must agree. A bounded loop: 13 values cubed
        using ASLScript script = ASLScript.Forge("""
            import { Math } from System;

            function clampF(x: float, lo: float, hi: float): float { if (x < lo) { return lo; } if (x > hi) { return hi; } return x; }
            function clampD(x: double, lo: double, hi: double): double { if (x < lo) { return lo; } if (x > hi) { return hi; } return x; }
            function absF(x: float): float { if (x < 0) { return -x; } return x; }
            function absD(x: double): double { if (x < 0) { return -x; } return x; }
            function signD(x: double): int { if (x < 0) { return -1; } if (x > 0) { return 1; } return 0; }
            function lerpF(a: float, b: float, t: float): float { return a + (b - a) * clampF(t, 0, 1); }
            function lerpD(a: double, b: double, t: double): double { return a + (b - a) * clampD(t, 0.0, 1.0); }
            function smoothF(a: float, b: float, t: float): float { const x = clampF(t, 0, 1); return a + (b - a) * (x * x * (3 - 2 * x)); }
            function smoothD(a: double, b: double, t: double): double { const x = clampD(t, 0.0, 1.0); return a + (b - a) * (x * x * (3.0 - 2.0 * x)); }
            function inverseF(a: float, b: float, v: float): float { if (a == b) { return 0; } return clampF((v - a) / (b - a), 0, 1); }
            function towardsD(a: double, b: double, step: double): double { const gap = b - a; if (absD(gap) <= step) { return b; } return a + (double)signD(gap) * step; }
            function repeatD(x: double, len: double): double { if (len == 0.0) { return 0.0; } const w = x - Math.floor(x / len) * len; return clampD(w, 0.0, len); }
            function repeatF(x: float, len: float): float { if (len == 0) { return 0; } const w = x - Math.floor(x / len) * len; return clampF(w, 0, len); }
            function pingD(x: double, len: double): double { const w = repeatD(x, len * 2.0); return len - absD(w - len); }
            function absI(x: int): int { if (x < 0) { return -x; } return x; }
            function clampI(x: int, lo: int, hi: int): int { if (x < lo) { return lo; } if (x > hi) { return hi; } return x; }

            function sameD(a: double, b: double): bool { return a == b || (a != a && b != b); }
            function sameF(a: float, b: float): bool { return a == b || (a != a && b != b); }

            let values: double[] = new double[13];
            values[0] = 0.0; values[1] = -0.0; values[2] = 1.0; values[3] = -1.0; values[4] = 0.5; values[5] = 0.3;
            values[6] = 2.75; values[7] = -7.125; values[8] = 1000000.5; values[9] = 0.0 / 0.0; values[10] = 1.0 / 3.0;
            values[11] = -0.0001; values[12] = 123456789.0;
            let wrong: int = 0;
            let checks: int = 0;
            for (let i = 0; i < 13; i++)
            {
                for (let j = 0; j < 13; j++)
                {
                    for (let k = 0; k < 13; k++)
                    {
                        const a = values[i]; const b = values[j]; const c = values[k];
                        const fa: float = (float)a; const fb: float = (float)b; const fc: float = (float)c;
                        if (!sameD(Math.clamp(a, b, c), clampD(a, b, c))) { wrong++; }
                        if (!sameF(Math.clamp(fa, fb, fc), clampF(fa, fb, fc))) { wrong++; }
                        if (!sameD(Math.lerp(a, b, c), lerpD(a, b, c))) { wrong++; }
                        if (!sameF(Math.lerp(fa, fb, fc), lerpF(fa, fb, fc))) { wrong++; }
                        if (!sameD(Math.smoothStep(a, b, c), smoothD(a, b, c))) { wrong++; }
                        if (!sameF(Math.smoothStep(fa, fb, fc), smoothF(fa, fb, fc))) { wrong++; }
                        if (!sameF(Math.inverseLerp(fa, fb, fc), inverseF(fa, fb, fc))) { wrong++; }
                        if (!sameD(Math.moveTowards(a, b, c), towardsD(a, b, c))) { wrong++; }
                        checks = checks + 8;
                    }

                    const x = values[i]; const len = values[j];
                    if (!sameD(Math.repeat(x, len), repeatD(x, len))) { wrong++; }
                    if (!sameF(Math.repeat((float)x, (float)len), repeatF((float)x, (float)len))) { wrong++; }
                    if (!sameD(Math.pingPong(x, len), pingD(x, len))) { wrong++; }
                    if (!sameD(Math.min(x, len), x < len ? x : len)) { wrong++; }
                    if (!sameD(Math.max(x, len), x > len ? x : len)) { wrong++; }
                    checks = checks + 5;
                }

                const v = values[i];
                if (!sameD(Math.abs(v), absD(v))) { wrong++; }
                if (Math.sign(v) != signD(v)) { wrong++; }
                if (!sameF(Math.sin((float)v), (float)Math.sin((double)(float)v))) { wrong++; }
                checks = checks + 3;
            }

            if (Math.abs(-2147483647 - 1) != absI(-2147483647 - 1)) { wrong++; }
            if (Math.clamp(5, 10, 1) != clampI(5, 10, 1)) { wrong++; }
            return "checks=" + (checks + 2) + " wrong=" + wrong;
            """);
        Assert.Equal("checks=18462 wrong=0", script.Run());
    }

    [Theory]
    [InlineData("return 0x923 + 0xFF + 0XAb + 0b1010 + 1_000;", 3775)]
    [InlineData("const a = 12; const b = 10; return (a & b) + \" \" + (a | b) + \" \" + (a ^ b) + \" \" + (~a) + \" \" + (a << 3) + \" \" + (-a >> 1) + \" \" + (-a >>> 28);", "8 14 6 -13 96 -6 15")]
    [InlineData("let a = -16; a >>>= 28; let c = 12; c &= 10; c |= 1; c ^= 3; c <<= 2; c >>= 1; return a + \" \" + c;", "15 20")]
    [InlineData("let x: byte = 0xF0; x &= 0x3C; x |= 1; x ^= 0xFF; x <<= 1; x >>= 2; let w: byte = 200; w += 100; return x + \" \" + w;", "39 44")]
    [InlineData("const x: byte = 0xF0; const y: byte = 0x3C; return (x & y) + \" \" + (x | y) + \" \" + (x ^ y) + \" \" + (~x) + \" \" + (x >> 4) + \" \" + (x << 1);", "48 252 204 -241 15 480")]
    [InlineData("let l: long = 1; l = l << 40; return (l | 5L) + \" \" + (l >>> 1) + \" \" + (~0L >>> 60) + \" \" + (-1L >>> 1);", "1099511627781 549755813888 15 9223372036854775807")]
    [InlineData("const one = 1; const n = 33; const l: long = 1; const m = 65; const neg = -8; return (one << n) + \" \" + (one << 32) + \" \" + (l << m) + \" \" + (neg >> n) + \" \" + (1 << 33) + \" \" + (-8 >>> 1);", "2 1 2 -4 2 2147483644")]
    [InlineData("const a = 2147483647; return (a + 1) + \" \" + (a + 1 < 0);", "-2147483648 true")]
    public void HexAndBitwiseWork(string source, object expected)
    {
        using ASLScript script = ASLScript.Forge(source);
        Assert.Equal(expected, script.Run());
    }

    [Theory]
    [InlineData("let b: byte = 1; const big = 300; b += big; return b;")]
    [InlineData("let b: byte = 1; b += 300; return b;")]
    public void ACompoundAssignmentNarrowsOnlyWhatFits(string source)
        => Assert.Throws<ASLCompileException>(() => ASLScript.Forge(source));

    [Theory]
    [InlineData("const add: Func<int, int, int> = (b: int, c: int) => { return b + c; };\nreturn add(2, 3);", 5)]
    [InlineData("let add = (b: int, c: int) => { return b + c; };\nlet greet = (n: string) => { return \"hi \" + n; };\nreturn add(2, 3) + \" \" + greet(\"ada\");", "5 hi ada")]
    [InlineData("let total = 0;\nconst bump: Action<int> = (x: int) => { total = total + x; };\nconst twice: Action = () => { bump(1); bump(1); };\nbump(3); twice();\nreturn total;", 5)]
    [InlineData("function apply(f: Func<int, int>, v: int): int { return f(v); }\nfunction MakeAdder(n: int): Func<int, int> { return (x: int) => { return x + n; }; }\nlet add10 = MakeAdder(10);\nreturn apply(add10, 5) + \" \" + apply((x: int) => { return x * x; }, 7);", "15 49")]
    [InlineData("type Fn = (x: int) => int;\nconst sq = (x: int) => { return x * x; };\nconst seven: Func<int> = () => { return 7; };\nreturn sq(3) + seven();", 16)]
    public void FunctionsAreValuesAsFuncAndAction(string source, object expected)
    {
        using ASLScript script = ASLScript.Forge(source);
        Assert.Equal(expected, script.Run());
    }

    [Fact]
    public void AnonymousFunctionsShareTheVariablesTheyUse()
    {
        using ASLScript script = ASLScript.Forge("""
            module M
            {
                import { Func, Action } from System;
                import { List } from System.Collections;
                public static class Program
                {
                    private static function bump(n: int): int
                    {
                        const add: Action = () => { n = n + 10; };
                        add(); add();
                        return n;
                    }

                    public static function run(): string
                    {
                        let count = 0;
                        const inc: Action = () => { count++; };
                        inc(); inc();
                        let a = "count=" + count;

                        let seen = 1;
                        const read: Func<int> = () => { return seen; };
                        seen = 42;
                        a = a + " seen=" + read();

                        let shared = 0;
                        const up: Action = () => { shared = shared + 1; };
                        const get: Func<int> = () => { return shared; };
                        up(); up(); up();
                        a = a + " shared=" + get() + " param=" + Program.bump(5);

                        let outer = 0;
                        const nest: Action = () => { const inner: Action = () => { outer = outer + 100; }; inner(); inner(); };
                        nest();
                        a = a + " nested=" + outer;

                        const made = new List<Func<int>>();
                        // A for loop's own variable is a new one each pass
                        for (let i = 0; i < 3; i++) { made.add(() => { return i; }); }
                        a = a + " for=" + made[0]() + made[1]() + made[2]();

                        const copies = new List<Func<int>>();
                        for (let j = 0; j < 3; j++) { const copy = j; copies.add(() => { return copy; }); }
                        a = a + " copies=" + copies[0]() + copies[1]() + copies[2]();

                        const start: Func<int, int> = (from: int) => { const twice: Action = () => { from = from + 1; }; twice(); twice(); return from; };
                        const plain = 7;
                        const just: Func<int> = () => { return plain * 2; };
                        return a + " lambda=" + start(10) + " plain=" + just();
                    }
                }
            }
            """);
        Assert.Equal("count=2 seen=42 shared=3 param=25 nested=200 for=012 copies=012 lambda=12 plain=14", script.Run());
    }

    [Fact]
    public void AMemberNotThereIsNull()
    {
        using ASLScript script = ASLScript.Forge("""
            module M
            {
                public static class Program
                {
                    public static function run(): string
                    {
                        const j: any = { a: 1, n: null, s: "x" };
                        return "[" + j.missing + "][" + j.n + "][" + j.s + "][" + j.a + "]" + (j.missing == null) + (j["n"] == null);
                    }
                }
            }
            """);
        Assert.Equal("[null][null][x][1]truetrue", script.Run());
    }

    [Fact]
    public void LetAndConstInferTheirTypes()
    {
        using ASLScript script = ASLScript.Forge("""
            module M
            {
                import { List } from System.Collections;
                const Accent = "#f0a93b";
                const Prices = [3, 5, 8];
                let visits = 0;
                const scale: double = 1.5;
                const twice = (x: int) => x * 2;
                public static class Program
                {
                    public static function run(): string
                    {
                        visits = visits + 1;
                        let total = 0;
                        for (let i = 0; i < Prices.length; i++) { total += Prices[i]; }
                        const names = new List<string>();
                        names.add("a");
                        foreach (const name in names) { total += name.length; }
                        let a = 1, b: long = 2;
                        return Accent + " " + total + " " + visits + " " + scale + " " + twice(21) + " " + (a + b);
                    }
                }
            }
            """);
        Assert.Equal("#f0a93b 17 1 1.5 42 3", script.Run());
    }

    [Theory]
    [InlineData("const x = 1; x = 2;", "'x' is a const and cannot be assigned")]
    [InlineData("const x = 1; x = 2;", "'x' is a const and cannot be assigned")]
    public void ConstsAreNeverWrittenAndLetNeedsAType(string body, string error)
    {
        var compilation = new Compilation();
        compilation.AddSource(new SourceFile("m.asl", "module M { public static class P { public static void run() { " + body + " } } }"));
        compilation.Declare();
        compilation.BindBodies();
        Assert.Contains(compilation.Diagnostics.Items, d => d.Format().Contains(error, StringComparison.Ordinal));
    }

    [Fact]
    public void ObjectLiteralsMakeShapes()
    {
        using ASLScript script = ASLScript.Forge("""
            module M
            {
                import { List } from System.Collections;
                public type Price = { coins: int, bucks?: int };
                public type Card = { title: string; price: Price; rare?: bool };
                public static class Program
                {
                    private static function show(c: Card): string { return c.title + " " + c.price.coins + "/" + (c.price.bucks ?? 0) + (c.rare ? " rare" : ""); }
                    private static function make(t: string): Card { return { title: t, price: { coins: 9 } }; }
                    public static function run(): string
                    {
                        let card: Card = { title: "Wheat", price: { coins: 3, bucks: 1 }, rare: true };
                        card.price.coins = card.price.coins + 1;
                        const cards = new List<Card>();
                        cards.add({ title: "Flax", price: { coins: 5 } });
                        const row = [{ title: "Oats", price: { coins: 2 } }];
                        return show(card) + " | " + show(row[0]) + " | " + show(make("Rye")) + " | " + show(cards[0]);
                    }
                }
            }
            """);
        Assert.Equal("Wheat 4/1 rare | Oats 2/0 | Rye 9/0 | Flax 5/0", script.Run());
    }

    [Theory]
    [InlineData("let a: Card = { titel: \"x\", price: 1 };", "'Card' has no field 'titel'")]
    [InlineData("let b: Card = { title: \"y\" };", "'Card' needs 'price'")]
    [InlineData("let c: Card = { title: 3, price: 1 };", "cannot convert")]
    public void AShapeIsCheckedFieldByField(string body, string error)
    {
        var compilation = new Compilation();
        compilation.AddSource(new SourceFile("m.asl", "module M { type Card = { title: string, price: int }; public static class P { public static void run() { " + body + " } } }"));
        compilation.Declare();
        compilation.BindBodies();
        Assert.Contains(compilation.Diagnostics.Items, d => d.Format().Contains(error, StringComparison.Ordinal));
    }

    [Fact]
    public void UnionsAndLiteralTypesWork()
    {
        using ASLScript script = ASLScript.Forge("""
            module M
            {
                public type Direction = "row" | "column";
                public type Size = "small" | "large" | int;
                public type Card = { title: string, dir?: Direction };
                public static class Program
                {
                    private static function describe(s: Size): string { if (s is int n) { return "n" + (n + 1); } return "w" + s; }
                    public static function run(): string
                    {
                        let d: Direction = "row";
                        d = "column";
                        let s: Size = "small";
                        let t: Size = 12;
                        const plain: string = d;
                        let c: Card = { title: "x", dir: "row" };
                        let n: string | null = null;
                        return d + " " + plain.length + " " + describe(s) + " " + describe(t) + " " + c.dir + " " + (d == "column") + " " + (n == null);
                    }
                }
            }
            """);
        Assert.Equal("column 6 wsmall n13 row true true", script.Run());
    }

    [Fact]
    public void ObjectLiteralsHaveTheirOwnTypes()
    {
        using ASLScript script = ASLScript.Forge("""
            module M
            {
                public type Point = { d: int, asd: string, ad: {} };
                const Origin = { x: 0, y: 0 };
                public static class Program
                {
                    private static function show(p: Point): string { return p.asd + p.d; }
                    public static function run(): string
                    {
                        let a = { d: 23, asd: "asd", ad: {} };
                        a.d = a.d + 1;
                        let rows = [{ n: 1, tags: ["a", "b"] }, { n: 2, tags: [] }];
                        let b = { d: 1, asd: "b", ad: {} };
                        b = a;
                        let p: Point = a;
                        return a.d + a.asd + " " + rows[1].n + rows[0].tags[1] + rows.length + " " + show(p) + " " + (Origin.x + Origin.y);
                    }
                }
            }
            """);
        Assert.Equal("24asd 2b2 asd24 0", script.Run());
    }

    [Fact]
    public void AnyReadsAndWritesMembersWhenItRuns()
    {
        using ASLScript script = ASLScript.Forge("""
            module M
            {
                public class Box { public n: int = 1; public w: double = 0.5; public label: string = "box"; public next: Box? = null; }
                public static class Program
                {
                    private static function fails(a): string
                    {
                        const x = a.missing; return "" + x;
                    }
                    public static function run(): string
                    {
                        const a: any = { d: 23, asd: "asd", tags: ["x", "y"] };
                        const b: any = new Box();
                        b.n = 41;
                        b.n = b.n + 1;
                        b.w = 2;
                        b.next = new Box();
                        b.next.label = "inner";
                        const s: any = "four";
                        let written = "";
                        try { b.label = 3; } catch (Exception e) { written = e.message(); }
                        const u: object = b;
                        let narrowed = u is Box box ? box.n : 0;
                        const label: string = b.next.label;
                        const n: int = b.n;
                        const typed: Box = b;
                        const other: any = new Box();
                        if (b == other || !(b == b) || !(a.asd == "asd")) { return "objects compared wrongly"; }
                        return a.d + a.asd + a.tags[1] + a.tags.length + " " + b.n + " " + b.w + " " + b.next.label + " " + s.length
                            + " " + narrowed + " | " + fails(b) + " | " + written + " | " + label + n + typed.label;
                    }
                }
            }
            """);
        Assert.Equal("23asdy2 42 2.0 inner 4 42 | null | 'label' is a 'string' and cannot hold an int | inner42box", script.Run());
    }

    [Fact]
    public void JSONParsesAndStringifies()
    {
        using ASLScript script = ASLScript.Forge("""
            module M
            {
                import { List } from System.Collections;
                public type Card = { title: string, price: int, rare?: bool, tags: string[] };
                public type Shop = { name: string, cards: Card[] };
                public class Box { public n: int = 1; public w: double = 0.5; public label: string? = null; public counts: int[] = [1, 2]; }
                public static class Program
                {
                    private static function fails(text: string): string
                    {
                        try { const x = JSON.parse(text); return "parsed"; } catch (Exception e) { return e.message(); }
                    }
                    public static function run(): string
                    {
                        const data = JSON.parse("{\"name\": \"Mill\", \"cards\": [{\"title\": \"Wheat\", \"price\": 3, \"tags\": [\"crop\"]}, {\"title\": \"Corn\", \"price\": 5.0, \"rare\": true, \"tags\": []}]}");
                        let shop: Shop = data;
                        let total = 0;
                        foreach (const card in shop.cards) { total += card.price; }
                        let names = new List<string>();
                        names.add("a");
                        names.add("b\"q");
                        let back = JSON.stringify({ shop: shop.name, total: total, ok: true, ratio: 0.25, none: null, names: names });
                        let again = JSON.parse(back);
                        return data.name + " " + data.cards[1].title + " " + total + " " + shop.cards[1].rare + " | " + back
                            + " | " + again.names[1] + " | " + JSON.stringify(new Box())
                            + " | " + JSON.stringify([1, 2], null, 2)
                            + " | " + JSON.stringify(new Box(), ["n"], null)
                            + " | " + fails("{\"a\": }") + " | " + fails("[1, 2") + " | " + JSON.stringify("x");
                    }
                }
            }
            """);
        Assert.Equal("Mill Corn 8 true | {\"shop\":\"Mill\",\"total\":8,\"ok\":true,\"ratio\":0.25,\"none\":null,\"names\":[\"a\",\"b\\\"q\"]}"
            + " | b\"q | {\"n\":1,\"w\":0.5,\"label\":null,\"counts\":[1,2]} | [\n  1,\n  2\n] | {\"n\":1}"
            + " | Unexpected token '}' in JSON at position 6 | Unexpected end of JSON input | \"x\"", script.Run());
    }

    [Fact]
    public void ObjectKeysAndStringIndexesWork()
    {
        using ASLScript script = ASLScript.Forge("""
            module M
            {
                public static class Program
                {
                    public static function run(): string
                    {
                        const o = JSON.parse("{\"b\": 2, \"a\": \"x\"}");
                        let text = "";
                        foreach (const key in Object.keys(o)) { text = text + key + "=" + o[key] + ";"; }
                        o["b"] = 5;
                        return text + " " + o.b + " " + o["missing"] + " " + Object.keys([7, 8]).length;
                    }
                }
            }
            """);
        Assert.Equal("b=2;a=x; 5 null 2", script.Run());
    }

    [Fact]
    public void AnAnyNumberReadsAsTheNumberItIs()
    {
        using ASLScript script = ASLScript.Forge("""
            module M
            {
                public static class Program
                {
                    public static function run(): string
                    {
                        const a = JSON.parse("{\"n\": 3, \"r\": 2.5, \"w\": 4.0}");
                        const d: double = a.n;
                        const g: float = a.r;
                        const w: int = a.w;
                        const l: long = a.n;
                        const truncated: int = a.r;
                        return d + " " + g + " " + w + " " + l + " | " + truncated;
                    }
                }
            }
            """);
        Assert.Equal("3.0 2.5 4 3 | 2", script.Run());
    }

    [Fact]
    public void ObjectsSpreadAndShorten()
    {
        using ASLScript script = ASLScript.Forge("""
            module M
            {
                public type Card = { title: string, price: int, rare?: bool };
                public static class Program
                {
                    public static function run(): string
                    {
                        let card: Card = { title: "Wheat", price: 3 };
                        let dearer = { ...card, price: 4 };
                        let title = "Corn";
                        let price = 9;
                        let short = { title, price };
                        let back: Card = short;
                        const loose = JSON.parse("{\"x\": 1}");
                        let both = { ...loose, ...short, y: 2 };
                        return dearer.title + dearer.price + " " + card.price + " " + back.title + back.price + " " + JSON.stringify(both);
                    }
                }
            }
            """);
        Assert.Equal("Wheat4 3 Corn9 {\"x\":1,\"title\":\"Corn\",\"price\":9,\"y\":2}", script.Run());
    }

    [Fact]
    public void AnyIsTruthyAndKeywordsAreMemberNames()
    {
        using ASLScript script = ASLScript.Forge("""
            module M
            {
                public static class Program
                {
                    public static function run(): string
                    {
                        const said = JSON.parse("{\"do\": \"trade\", \"new\": true, \"n\": 0, \"s\": \"\"}");
                        let text = said.do;
                        if (said.new) { text = text + " new"; }
                        if (said.n || said.s || said.missing) { text = text + " wrong"; }
                        if (!said.n) { text = text + " zero"; }
                        const loose = said.missing ?? null;
                        const none: int = said.missing;
                        const off: bool = said.missing;
                        if (none != 0 || off) { return "null read as a number"; }
                        const group = (
                            said.do + "!"
                        );
                        text = text + " " + group;
                        const either = said.new ? { a: 1 } : { a: 2, b: "x" };
                        return text + " " + (loose == null) + " " + either.a;
                    }
                }
            }
            """);
        Assert.Equal("trade new zero trade! true 1", script.Run());
    }

    [Fact]
    public void FunctionsAreWrittenAsASLWritesThem()
    {
        using ASLScript script = ASLScript.Forge("""
            module M
            {
                public type Props = { label: string, width?: int, accent?: bool };
                public type Twice = (x: int) => int;
                public type Pair<T> = (a: T, b: T) => string;
                public type Box<T> = { value: T };

                function twice(x: int): int { return x * 2; }
                function half(x: double) { return x / 2; }
                function greet(name: string, punctuation = "!") { return "hi " + name + punctuation; }
                function sum(...values: int[]) { let total = 0; foreach (const v in values) { total += v; } return total; }
                function maybe(text?: string) { return text ?? "none"; }
                function card({ label, width = 3, accent }: Props) { return label + width + (accent ?? false); }
                function fact(n: int): int { return n <= 1 ? 1 : n * fact(n - 1); }

                public class Counter
                {
                    count: int = 0;
                    step = 2;

                    Counter(start: int) { self.count = start; }

                    function bump(): void { self.count = self.count + self.step; }
                    function value() { return self.count; }
                }

                public static class Program
                {
                    public static function run(): string
                    {
                        const counter = new Counter(5);
                        counter.bump();
                        const apply = (f: Func<int, int>, v: int) => f(v);
                        let some: int? = 4;
                        let loose = null;
                        let later: string;
                        loose = 3;
                        later = "x";
                        if (loose + 1 != 4 || later != "x") { return "implicit any wrong"; }
                        const sure = some! + 1;
                        if (sure != 5 || !(counter! == counter)) { return "non-null wrong"; }
                        const doubled: Twice = x => x * 2;
                        const joined: Pair<string> = (a, b) => a + b;
                        const box: Box<int> = { value: 3 };
                        if (doubled(4) != 8 || joined("a", "b") != "ab" || box.value != 3) { return "function types wrong"; }
                        return twice(4) + " " + half(5) + " " + greet("Ada") + greet("Bo", "?") + " " + sum(1, 2, 3) + " " + maybe()
                            + " " + card({ label: "w" }) + card({ label: "x", width: 9, accent: true }) + " " + fact(5) + " " + counter.value()
                            + " " + apply((x: int) => x + 1, 1);
                    }
                }
            }
            """);
        Assert.Equal("8 2.5 hi Ada!hi Bo? 6 none w3falsex9true 120 7 2", script.Run());
    }

    [Fact]
    public void AParsedObjectMissingAFieldSaysWhich()
    {
        using ASLScript script = ASLScript.Forge("""
            module M
            {
                public type Card = { title: string, price: int };
                public static class Program
                {
                    public static function run(): string
                    {
                        try { let c: Card = JSON.parse("{\"title\": \"x\"}"); return "made"; } catch (Exception e) { return e.message(); }
                    }
                }
            }
            """);
        Assert.Equal("'Card' needs 'price'", script.Run());
    }

    [Theory]
    [InlineData("let d: Direction = \"diagonal\";", "\"diagonal\" is not")]
    [InlineData("const w = \"row\"; let e: Direction = w;", "string is not")]
    [InlineData("let s: Size = 1.5;", "double is not")]
    [InlineData("function f(k: Size): int { const i: int = k; return i; }", "may not be 'int'")]
    [InlineData("type Loop = Loop; let l: Loop = 1;", "names itself")]
    public void AUnionTakesOnlyWhatItMayHold(string body, string error)
    {
        var compilation = new Compilation();
        compilation.AddSource(new SourceFile("m.asl", "type Direction = \"row\" | \"column\"; type Size = \"small\" | int; " + body + " return 0;"));
        compilation.Declare();
        compilation.BindBodies();
        Assert.Contains(compilation.Diagnostics.Items, d => d.Format().Contains(error, StringComparison.Ordinal));
    }

    private static ASLScript Make(string engine) => ASLScript.Forge(Source);
}
