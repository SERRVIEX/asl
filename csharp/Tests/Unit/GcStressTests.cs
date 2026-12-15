namespace ASL.Tests.Unit;

using ASL.Forge;
using ASL.Runtime;
using ASL.Semantics;

/// <summary>The collector under load: every language case again with a collection every few hundred bytes (what finds a
/// value nothing holds on to), long runs, cycles, deep recursion, huge strings and arrays, many promises and
/// iterators, and scripts and their objects made and dropped while the host holds some of them.</summary>
/// <remarks>In the <c>Limits</c> collection: the forced threshold is the whole process's, so nothing runs beside it.</remarks>
[Collection("Limits")]
public class GcStressTests
{
    private static readonly Dictionary<string, Dictionary<string, (string Expected, string Source)>> Areas = new()
    {
        ["functions"] = FunctionTests.Cases,
        ["props"] = PropsTests.Cases,
        ["classes"] = ClassTests.Cases,
        ["control"] = ControlFlowTests.Cases,
        ["exceptions"] = ExceptionTests.Cases,
        ["collections"] = CollectionTests.Cases,
        ["library"] = LibraryTests.WithPrelude,
        ["text"] = TextTests.WithPrelude,
        ["any"] = AnyTests.WithPrelude,
        ["narrowing"] = NarrowingTests.WithPrelude,
        ["numbers"] = NumberTests.Cases,
        ["generics"] = GenericTests.Cases,
        ["patterns"] = PatternTests.Cases,
        ["interfaces"] = InterfaceTests.Cases,
        ["unions"] = UnionTests.Cases,
        ["closures"] = ClosureTests.Cases,
        ["iterators"] = IteratorTests.Cases,
        ["operators"] = OperatorTests.Cases,
    };

    public static TheoryData<string, string> EveryCase
    {
        get
        {
            var all = new TheoryData<string, string>();
            foreach ((string area, Dictionary<string, (string, string)> cases) in Areas)
            {
                foreach (string name in cases.Keys)
                {
                    all.Add(area, name);
                }
            }

            return all;
        }
    }

    public static TheoryData<string> Stresses => new([.. Stress.Keys]);

    [Theory]
    [MemberData(nameof(EveryCase))]
    public void EveryCaseGivesItsAnswerWhileTheCollectorRunsConstantly(string area, string name)
    {
        (string expected, string source) = Areas[area][name];
        Assert.Equal(expected, Collecting(512, () =>
        {
            using ASLScript script = ASLScript.Forge(source, new ASLOptions { FileName = name + ".asl", Sources = area == "any" ? [new SourceFile("dynamic-host.asl", AnyTests.HostDeclarations)] : [] });
            if (area == "any") AnyTests.BindHost(script);
            return script.RunUntilSettled(script.Run())?.ToString();
        }));
    }

    [Theory]
    [MemberData(nameof(Stresses))]
    public void EachStressGivesItsAnswer(string name)
    {
        (string expected, string source) = Stress[name];
        using ASLScript script = ASLScript.Forge(source, new ASLOptions { FileName = name + ".asl", TimeLimit = TimeSpan.FromSeconds(60) });
        Assert.Equal(expected, script.RunUntilSettled(script.Run())?.ToString());
    }

    [Fact]
    public void GarbageMadeForLongComesBackAndWhatIsHeldStays()
    {
        using ASLScript script = ASLScript.Forge("""
            import { List } from System.Collections;
            class Node { public value: int; public next: Node; public Node(v: int) { self.value = v; } }
            const kept = new List<Node>();
            function churn(rounds: int): int
            {
                let sum = 0;
                for (let r = 0; r < rounds; r++)
                {
                    // A ring nobody holds once the round is over, and one node kept from every hundredth
                    const first = new Node(r);
                    let at = first;
                    for (let i = 1; i < 50; i++) { at.next = new Node(i); at = at.next; }
                    at.next = first;
                    if (r % 100 == 0) { kept.add(first); }
                    sum += at.next.value;
                }
                return sum;
            }
            function check(): int { let sum = 0; for (let i = 0; i < kept.count(); i++) { sum += kept[i].next.next.value; } return sum; }
            return 0;
            """, new ASLOptions { FileName = "churn.asl", TimeLimit = TimeSpan.FromSeconds(60) });
        script.Run();
        Assert.Equal(1999000, script.Call("churn", 2000));
        long held = Sweeper.Live;
        for (int i = 0; i < 5; i++)
        {
            Assert.Equal(1999000, script.Call("churn", 2000));
        }

        // Five more times the garbage, and what is held after it grows only by the kept nodes' rings
        Assert.True(Sweeper.Live < held + (8L << 20), $"held {held} then {Sweeper.Live}");
        Assert.Equal(120 * 2, script.Call("check"));
    }

    [Fact]
    public void WhatTheHostHoldsOutlivesEveryCollection()
    {
        Collecting(1024, () =>
        {
            using ASLScript script = ASLScript.Forge("""
                import { List } from System.Collections;
                class Bag { public items = new List<string>(); public function put(s: string) { self.items.add(s); } public function text(): string { let t = ""; foreach (const s in self.items) { t += s; } return t; } }
                function make(): Bag { const b = new Bag(); b.put("a"); return b; }
                function garbage(n: int): int { let t = 0; for (let i = 0; i < n; i++) { const s = "x" + i; t += s.length; } return t; }
                function adder(k: int): (x: int) => int { const pad = "p" + k; return (x: int) => x + k + pad.length - 2; }
                return 0;
                """);
            script.Run();
            ASLInstance bag = script.Call<ASLInstance>("make")!;
            ASLInstance made = script.Create("Bag");
            ASLInstance add = script.Call<ASLInstance>("adder", 5)!;
            for (int i = 0; i < 20; i++)
            {
                script.Call("garbage", 500);
                bag.Call("put", "b" + i);
                made.Call("put", i.ToString(System.Globalization.CultureInfo.InvariantCulture));
            }

            Assert.StartsWith("ab0b1b2", bag.Call<string>("text"), StringComparison.Ordinal);
            Assert.Equal("012345678910111213141516171819", made.Call<string>("text"));
            Assert.Equal(15, add.Invoke(10));
            return null;
        });
    }

    [Fact]
    public void AHostCallbackThatMakesGarbageLeavesTheScriptsValuesWhole()
    {
        Collecting(1024, () =>
        {
            using ASLScript script = ASLScript.Forge("""
                class Bridge { public extern static function back(n: int): int; }
                function work(n: int): int { return n * 2; }
                function run(): string
                {
                    let t = "";
                    for (let i = 0; i < 200; i++)
                    {
                        const before = "v" + i;
                        const got = Bridge.back(i);
                        t = before + ":" + got;
                    }
                    return t;
                }
                return 0;
                """);
            script.Bind("Bridge.back", (context, a) => Value.Int((script.Call<int>("work", (int)a[0].Bits) + (int)script.Call("work", 1)!) - 2));
            script.Run();
            Assert.Equal("v199:398", script.Call("run"));
            return null;
        });
    }

    [Fact]
    public void ManyScriptsLiveAtOnceEachKeepingItsOwnState()
    {
        Collecting(4096, () =>
        {
            var scripts = new List<ASLScript>();
            try
            {
                for (int i = 0; i < 40; i++)
                {
                    ASLScript script = ASLScript.Forge($$"""
                        import { List } from System.Collections;
                        const seen = new List<string>();
                        function note(s: string): int { seen.add(s + "{{i}}"); return seen.count(); }
                        function last(): string { return seen[seen.count() - 1]; }
                        return 0;
                        """, new ASLOptions { FileName = $"s{i}.asl" });
                    script.Run();
                    scripts.Add(script);
                }

                for (int round = 0; round < 10; round++)
                {
                    for (int i = 0; i < scripts.Count; i++)
                    {
                        Assert.Equal(round + 1, scripts[i].Call("note", "r" + round));
                    }

                    // Every other one dropped halfway, the rest go on
                    if (round == 5)
                    {
                        for (int i = scripts.Count - 1; i >= 0; i -= 2)
                        {
                            scripts[i].Dispose();
                            scripts.RemoveAt(i);
                        }
                    }
                }

                Assert.Equal(20, scripts.Count);
                Assert.Equal("r90", scripts[0].Call("last"));
                Assert.Equal("r938", scripts[19].Call("last"));
            }
            finally
            {
                scripts.ForEach(s => s.Dispose());
            }

            return null;
        });
    }

    [Fact]
    public void HowDeepAScriptRecursesIsTheHostThreadsStack()
    {
        // Each call takes about half a kilobyte of the thread's stack: a host that wants deep recursion runs the
        // script on a thread with a bigger one; past it, the script gets a StackOverflowException it can catch
        using ASLScript script = ASLScript.Forge("""
            function depth(n: int): int { if (n == 0) { return 0; } const s = "n" + n; return 1 + depth(n - 1) + s.length - s.length; }
            function tooDeep(): string { try { return "" + depth(10000000); } catch (StackOverflowException e) { return "caught"; } }
            return 0;
            """);
        script.Run();
        object? deep = null;
        object? caught = null;
        var big = new Thread(() => { deep = script.Call("depth", 20000); caught = script.Call("tooDeep"); }, 32 << 20);
        big.Start();
        big.Join();
        Assert.Equal(20000, deep);
        Assert.Equal("caught", caught);
        Assert.Equal("caught", script.Call("tooDeep"));
        Assert.Equal(500, script.Call("depth", 500));
    }

    [Theory]
    [InlineData(512)]
    [InlineData(8388608)]
    public void HostArraysKeepTheirElementTypes(long threshold)
    {
        Collecting(threshold, () =>
        {
            using ASLScript script = ASLScript.Forge("""
                function identify(value: any): string { return value.getType() + " " + value[0]; }
                return 0;
                """);
            script.Run();
            Assert.Equal("int[] 3", script.Call("identify", (object)new[] { 3 }));
            Assert.Equal("double[] 2.5", script.Call("identify", (object)new[] { 2.5 }));
            Assert.Equal("float[] 1.5", script.Call("identify", (object)new[] { 1.5f }));
            Assert.Equal("char[] z", script.Call("identify", (object)new[] { 'z' }));
            Assert.Equal("string[] hi", script.Call("identify", (object)new[] { "hi" }));
            Assert.Equal("bool[] true", script.Call("identify", (object)new[] { true }));
            return "ok";
        });
    }

    [Fact]
    public unsafe void DynamicFieldCyclesAreCollectedWithTheirObjects()
    {
        Collecting(512, () =>
        {
            using ASLScript script = ASLScript.Forge("""
                function grow(): int
                {
                    const o: any = {};
                    for (let i = 0; i < 40; i++) o["f" + i] = { value: i };
                    o.self = o;
                    return o.f39.value;
                }
                return 0;
                """);
            script.Run();
            Sweeper.Collect(null);
            long before = Sweeper.Live;
            for (int i = 0; i < 30; i++) Assert.Equal(39, script.Call("grow"));
            Sweeper.Collect(null);
            Assert.True(Sweeper.Live <= before, $"dynamic fields retained {Sweeper.Live - before} bytes");
            return "ok";
        });
    }

    [Fact]
    public void AnObjectOfADisposedScriptSaysSo()
    {
        ASLScript script = ASLScript.Forge("class Hero { public hp = 3; } return 0;");
        script.Run();
        ASLInstance hero = script.Create("Hero");
        script.Dispose();
        Assert.Throws<ObjectDisposedException>(() => hero.Get("hp"));
        Assert.Throws<ObjectDisposedException>(() => hero.Call("toString"));
        Assert.Throws<ObjectDisposedException>(() => hero.Set("hp", 1));
    }

    [Fact]
    public void WhatADisposedScriptLeftWithTheHostNeverReachesTheCollector()
    {
        Collecting(1024, () =>
        {
            var left = new List<object?>();
            for (int i = 0; i < 30; i++)
            {
                using ASLScript script = ASLScript.Forge("""
                    import { List } from System.Collections;
                    class Hero { public name = "h"; public friends = new List<Hero>(); }
                    class Oops extends Exception { public Oops() { super("oops"); } }
                    function party(): List<Hero> { const l = new List<Hero>(); for (let i = 0; i < 20; i++) { const h = new Hero(); h.friends.add(h); l.add(h); } return l; }
                    function fail(): int { throw new Oops(); }
                    function many(): Hero[] { return [new Hero(), new Hero()]; }
                    return 0;
                    """, new ASLOptions { FileName = $"left{i}.asl" });
                script.Run();
                left.Add(script.Call("party"));
                left.Add(script.Create("Hero"));
                left.Add(Assert.Throws<ASLException>(() => script.Call("fail")));
                left.Add(script.Call("many"));
            }

            // Every one of them after its script: a collection marks none of them
            using ASLScript after = ASLScript.Forge("function garbage(): int { let t = 0; for (let i = 0; i < 2000; i++) { t += (\"g\" + i).length; } return t; } return 0;");
            after.Run();
            Assert.Equal(8890, after.Call("garbage"));
            Assert.Throws<ObjectDisposedException>(() => ((ASLInstance)left[1]!).Get("name"));
            GC.KeepAlive(left);
            return null;
        });
    }

    [Fact]
    public void WhatAHostFunctionKeptOfADisposedScriptNeverReachesTheCollector()
    {
        Collecting(1024, () =>
        {
            var kept = new List<Value>();
            for (int i = 0; i < 20; i++)
            {
                using ASLScript script = ASLScript.Forge("""
                    import { List } from System.Collections;
                    class Hero { public name = "h"; public friends = new List<Hero>(); }
                    struct Spot { public hero: Hero; public x: int; public Spot(h: Hero) { self.hero = h; self.x = 1; } }
                    class Bridge { public extern static function keep(h: Hero, all: Hero[], list: List<Hero>, spot: Spot): int; }
                    function give(): int
                    {
                        const h = new Hero();
                        h.friends.add(h);
                        const list = new List<Hero>();
                        list.add(h);
                        return Bridge.keep(h, [h, new Hero()], list, new Spot(h));
                    }
                    return 0;
                    """, new ASLOptions { FileName = $"kept{i}.asl" });
                script.Bind("Bridge.keep", (_, a) => { kept.AddRange(a); return Value.Int(a.Length); });
                script.Run();
                Assert.Equal(4, script.Call("give"));
            }

            // Every script gone, its objects still in the host's hands: their class ids are free and taken again by classes of
            // many more references, and a collection marks none of what was kept (it would read them by those classes)
            var later = new List<ASLScript>();
            try
            {
                for (int i = 0; i < 20; i++)
                {
                    ASLScript next = ASLScript.Forge("""
                        class Wide { public a = "a"; public b = "b"; public c = "c"; public d = "d"; public e = "e"; public f = "f"; public g = "g"; public h = "h"; }
                        class Wider extends Wide { public i = "i"; public j = "j"; public k = "k"; }
                        class Widest extends Wider { public l = "l"; public m = "m"; }
                        function garbage(): int { let t = 0; for (let i = 0; i < 300; i++) { const w = new Widest(); t += (w.a + i).length; } return t; }
                        return 0;
                        """, new ASLOptions { FileName = $"wide{i}.asl" });
                    later.Add(next);
                    next.Run();
                    Assert.Equal(1090, next.Call("garbage"));
                }
            }
            finally
            {
                later.ForEach(s => s.Dispose());
            }

            Assert.Equal(80, kept.Count);
            GC.KeepAlive(kept);
            return null;
        });
    }

    [Fact]
    public void AnObjectOfOneScriptIsNotGivenToAnother()
    {
        using ASLScript one = ASLScript.Forge("class Hero { public hp = 3; } function hp(h: Hero): int { return h.hp; } return 0;");
        using ASLScript two = ASLScript.Forge("class Hero { public hp = 4; } function hp(h: Hero): int { return h.hp; } return 0;");
        one.Run();
        two.Run();
        ASLInstance hero = one.Create("Hero");
        Assert.Equal(3, one.Call("hp", hero));
        Assert.Throws<ArgumentException>(() => two.Call("hp", hero));
    }

    // Runs with a collection after every so many bytes, then puts the usual threshold back
    private static object? Collecting(long bytes, Func<object?> run)
    {
        Sweeper.ForcedThreshold = bytes;
        try
        {
            return run();
        }
        finally
        {
            Sweeper.ForcedThreshold = null;
        }
    }

    private static readonly Dictionary<string, (string Expected, string Source)> Stress = new()
    {
        ["deep_recursion"] = ("1000 500500", """
            function depth(n: int): int { return n == 0 ? 0 : 1 + depth(n - 1); }
            function sum(n: int): long { if (n == 0) { return 0; } const s = "n" + n; return n + sum(n - 1) + s.length - s.length; }
            return depth(1000) + " " + sum(1000);
            """),
        ["too_deep_is_caught_then_the_script_goes_on"] = ("caught 3", """
            function forever(n: int): int { const pad = new int[4]; return forever(n + 1) + pad[0]; }
            let said = "";
            for (let i = 0; i < 3; i++) { try { forever(0); } catch (StackOverflowException e) { said = "caught"; } }
            function small(n: int): int { return n <= 1 ? 1 : small(n - 1) + 1; }
            return said + " " + small(3);
            """),
        ["huge_string"] = ("1000000 2000000 true", """
            import { StringBuilder } from System.Text;
            const b = new StringBuilder();
            for (let i = 0; i < 100000; i++) { b.append("0123456789"); }
            const big = b.toString();
            const twice = big + big;
            return big.length + " " + twice.length + " " + (twice.substring(1999990, 10) == "0123456789");
            """),
        ["string_built_by_plus"] = ("20000 x9999", """
            let t = "";
            for (let i = 0; i < 10000; i++) { t += "ab"; }
            let last = "";
            for (let i = 0; i < 10000; i++) { last = "x" + i; }
            return t.length + " " + last;
            """),
        ["huge_arrays"] = ("5000000 24997500000 100000 s99999", """
            const big = new int[5000000];
            for (let i = 0; i < big.length; i++) { big[i] = i % 10000; }
            let sum = 0L;
            for (let i = 0; i < big.length; i++) { sum += big[i]; }
            const texts = new string[100000];
            for (let i = 0; i < texts.length; i++) { texts[i] = "s" + i; }
            return big.length + " " + sum + " " + texts.length + " " + texts[99999];
            """),
        ["arrays_made_and_dropped"] = ("2000 1999000", """
            let total = 0L;
            let count = 0;
            for (let i = 0; i < 2000; i++) { const a = new long[1000]; a[999] = i; total += a[999]; count++; }
            return count + " " + total;
            """),
        ["big_map"] = ("50000 99999 true false", """
            import { Map } from System.Collections;
            const m = new Map<string, int>();
            for (let i = 0; i < 100000; i++) { m.set("k" + i, i); }
            for (let i = 0; i < 100000; i += 2) { m.removeKey("k" + i); }
            return m.count() + " " + m.get("k99999") + " " + m.has("k1") + " " + m.has("k2");
            """),
        ["list_of_lists"] = ("1000 499500", """
            import { List } from System.Collections;
            const outer = new List<List<int>>();
            for (let i = 0; i < 1000; i++) { const inner = new List<int>(); for (let j = 0; j <= i; j++) { inner.add(j); } outer.add(inner); }
            let sum = 0;
            for (let i = 0; i < outer.count(); i++) { sum += outer[i].count() - 1; }
            return outer.count() + " " + sum;
            """),
        ["cycles_through_closures"] = ("10000 50005000", """
            import { List } from System.Collections;
            class Box { public f: () => int; public n = 0; }
            const fs = new List<() => int>();
            for (let i = 1; i <= 10000; i++) { const b = new Box(); b.n = i; b.f = () => b.n; if (i % 1 == 0) { fs.add(b.f); } }
            let sum = 0;
            for (let i = 0; i < fs.count(); i++) { sum += fs[i](); }
            return fs.count() + " " + sum;
            """),
        ["many_promises"] = ("5000 12502500", """
            async function one(n: int): Promise<int> { await Promise.resolve(0); const s = "p" + n; return n + s.length - s.length; }
            async function main(): Promise<string>
            {
                const all = new Promise<int>[5000];
                for (let i = 0; i < all.length; i++) { all[i] = one(i + 1); }
                const got = await Promise.all(all);
                let sum = 0;
                for (let i = 0; i < got.length; i++) { sum += got[i]; }
                return got.length + " " + sum;
            }
            return main();
            """),
        ["long_await_chain"] = ("20000", """
            async function main(): Promise<int> { let n = 0; for (let i = 0; i < 20000; i++) { n += await Promise.resolve(1); } return n; }
            return main();
            """),
        ["long_iterator"] = ("200000 19999900000", """
            function upTo(n: int): Iterable<long> { for (let i = 0L; i < n; i++) { const s = "i" + i; yield i + s.length - s.length; } }
            let count = 0;
            let sum = 0L;
            foreach (const v in upTo(200000)) { count++; sum += v; }
            return count + " " + sum;
            """),
        ["exceptions_in_a_loop"] = ("10000", """
            let caught = 0;
            for (let i = 0; i < 10000; i++) { try { throw new InvalidOperationException("n" + i); } catch (InvalidOperationException e) { if (e.message().length > 1) { caught++; } } }
            return caught;
            """),
        ["structs_in_arrays_and_lists"] = ("100000 4999950000 6", """
            import { List } from System.Collections;
            struct P { public x: long; public name: string; public P(x: long, name: string) { self.x = x; self.name = name; } }
            const ps = new P[100000];
            for (let i = 0; i < ps.length; i++) { ps[i] = new P(i, "n" + i); }
            const l = new List<P>();
            for (let i = 0; i < 1000; i++) { l.add(new P(i, "l" + i)); }
            let sum = 0L;
            for (let i = 0; i < ps.length; i++) { sum += ps[i].x; }
            return ps.length + " " + sum + " " + ps[99999].name.length;
            """),
    };
}
