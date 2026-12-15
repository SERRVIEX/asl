namespace ASL.Tests.Language;

/// <summary>Async functions, promises and the event loop: the language's one way to wait.</summary>
public class AsyncTests
{
    private static object? Settled(string source, ASLOptions? options = null)
    {
        using ASLScript script = ASLScript.Forge(source, options);
        return script.RunUntilSettled(script.Run());
    }

    [Fact]
    public void AwaitsInsideExpressionsKeepTheirOrderAndValues()
    {
        object? said = Settled("""
            async function slow(v: int): Promise<int> { await Promise.delay(1); return v; }
            function sum(a: int, b: int, c: int): int { return a + b + c; }

            async function main(): Promise<string> {
                let t = "";
                t += "args=" + sum(await slow(1), 10 + await slow(2), await slow(3)) + ";";
                const yes = true;
                t += "and=" + (yes && await slow(5) > 4) + ";";
                t += "or=" + (false || await slow(0) == 0) + ";";
                t += "cond=" + (yes ? await slow(7) : await slow(8)) + ";";
                const cells = new int[3];
                cells[await slow(1)] = await slow(9);
                t += "store=" + cells[1] + ";";
                switch (await slow(2)) { case 2: t += "switch=two;"; break; default: t += "switch=other;"; break; }
                let n = 0;
                while (await slow(n) < 3) { n++; }
                t += "while=" + n;
                return t;
            }
            return main();
            """);
        Assert.Equal("args=16;and=true;or=true;cond=7;store=9;switch=two;while=3", said);
    }

    [Fact]
    public void LoopsAndLocalsSurviveEveryAwait()
    {
        object? said = Settled("""
            import { List } from System.Collections;
            async function slow(v: int): Promise<int> { await Promise.delay(1); return v; }

            async function main(): Promise<string> {
                const list = new List<int>();
                list.add(1);
                list.add(2);
                let nested = 0;
                foreach (const a in list) { foreach (const c in [10, 20]) { nested += a * (await slow(c)); } }

                let counted = 0;
                for (let i = 0; i < 10; i++) { if (i == 2) { continue; } if (await slow(i) == 5) { break; } counted += i; }

                let calls = 0;
                const bump = () => { calls++; };
                bump();
                await slow(1);
                bump();
                return "nested=" + nested + " for=" + counted + " closure=" + calls;
            }
            return main();
            """);
        Assert.Equal("nested=90 for=8 closure=2", said);
    }

    [Fact]
    public void AnAsyncMethodSeesItsObject()
    {
        object? said = Settled("""
            class Hero {
                public hp = 10;
                public async function heal(by: int): Promise<int> { await Promise.resolve(0); self.hp += by; return self.hp; }
            }
            async function main(): Promise<string> {
                const hero = new Hero();
                const healed = await hero.heal(5);
                return healed + "," + hero.hp;
            }
            return main();
            """);
        Assert.Equal("15,15", said);
    }

    [Fact]
    public void RejectionsAreCaughtWhereTheyAreAwaited()
    {
        object? said = Settled("""
            async function fail(): Promise<int> { await Promise.resolve(0); throw new InvalidOperationException("x"); }
            async function slow(v: int): Promise<int> { await Promise.delay(1); return v; }
            async function main(): Promise<string> {
                let t = "";
                try { await fail(); t += "not caught;"; }
                catch (InvalidOperationException e) { await slow(1); t += "caught=" + e.message() + ";"; }
                finally { t += "finally;"; }
                return t;
            }
            return main();
            """);
        Assert.Equal("caught=x;finally;", said);
    }

    [Fact]
    public void PromisesChainRaceAndCarryNothing()
    {
        object? said = Settled("""
            async function slow(v: int): Promise<int> { await Promise.delay(1); return v; }
            async function fail(): Promise<int> { await Promise.resolve(0); throw new InvalidOperationException("x"); }
            async function nothing(): Promise<void> { await Promise.resolve(0); }
            async function main(): Promise<string> {
                let t = "";
                await nothing();
                t += "race=" + (await Promise.race([slow(30), Promise.resolve(2)])) + ";";
                const chained = await fail().then(v => v + 1).catch(e => -5).finally(() => { t += "fin;"; });
                t += "chain=" + chained + ";";
                t += "plain=" + (await 5) + ";";
                const made = await new Promise<string>((resolve, reject) => { resolve("a"); resolve("b"); reject(new Exception("c")); });
                t += "once=" + made;
                return t;
            }
            return main();
            """);
        Assert.Equal("race=2;fin;chain=-5;plain=5;once=a", said);
    }

    [Fact]
    public void ARejectionNobodyHandlesIsReported()
    {
        var output = new StringWriter();
        Settled("""
            async function fails(): Promise<int> { await Promise.resolve(0); throw new InvalidOperationException("nobody listens"); }
            async function main(): Promise<int> { fails(); await Promise.delay(5); return 1; }
            return main();
            """, new ASLOptions { Output = output });
        Assert.Contains("unhandled promise rejection", output.ToString(), StringComparison.Ordinal);
        Assert.Contains("nobody listens", output.ToString(), StringComparison.Ordinal);
    }

    [Fact]
    public void AwaitWhereItCannotStopSaysSo()
    {
        ASLCompileException failed = Assert.Throws<ASLCompileException>(() => ASLScript.Forge("""
            class Box { public function take(v: int): int { return v; } }
            async function slow(): Promise<int> { return 1; }
            async function a(box: Box): Promise<int> { return box?.take(await slow()) ?? 0; }
            async function b(): Promise<int> { const f = () => { const v = await slow(); }; return 1; }
            return 0;
            """));
        Assert.Contains("'await' cannot be used here", failed.Message, StringComparison.Ordinal);
        Assert.Contains("a function written inside another is not async itself", failed.Message, StringComparison.Ordinal);
    }

    [Fact]
    public void AVirtualCallInsideATryRunsTheOverride()
    {
        using ASLScript script = ASLScript.Forge("""
            class Base { public virtual function name(): string { return "base"; } }
            class Derived extends Base { public override function name(): string { return "derived"; } }
            interface INamed { function named(): string; }
            class Tag implements INamed { public function named(): string { return "tag"; } }
            const b: Base = new Derived();
            const i: INamed = new Tag();
            let t = "";
            try { t = b.name() + "," + i.named(); } catch (Exception e) { t = "threw"; }
            return t;
            """);
        Assert.Equal("derived,tag", script.Run());
    }

    [Fact]
    public void AClassExtendingAGenericInstantiationGetsItsFieldsSet()
    {
        using ASLScript script = ASLScript.Forge("""
            class Holder<T> { public items: T[] = null; public count = 7; public label = "held"; }
            class Plain extends Holder<string> { }
            const made = new Plain();
            return made.count + " " + made.label + " " + (made.items == null);
            """);
        Assert.Equal("7 held True", script.Run()?.ToString()?.Replace("true", "True", StringComparison.Ordinal));
    }

    [Fact]
    public void ACatchInAnIteratorReadsItsException()
    {
        using ASLScript script = ASLScript.Forge("""
            function numbers(): Iterable<int> {
                for (let i = 0; i < 3; i++) {
                    try { if (i == 1) { throw new FormatException("one"); } yield i; }
                    catch (FormatException e) { yield e.message().length * 100; }
                }
            }
            let t = "";
            foreach (const n in numbers()) { t += n + ","; }
            return t;
            """);
        Assert.Equal("0,300,2,", script.Run());
    }

    [Fact]
    public void AKeywordNamesAMethod()
    {
        using ASLScript script = ASLScript.Forge("""
            class Store { public function delete(key: string): string { return "deleted " + key; } }
            return new Store().delete("a");
            """);
        Assert.Equal("deleted a", script.Run());
    }

    [Fact]
    public void AsyncArrowsAwaitWhatTheyCaptureAndGiveBackTheirPromise()
    {
        Assert.Equal("12;13;1;42;7;5;3;5", Settled("""
            import { List } from System.Collections;
            async function slow(v: int): Promise<int> { await Promise.delay(1); return v; }
            function later(f: () => Promise<int>): Promise<int> { return f(); }
            function fire(f: () => void): void { f(); }

            class Counter {
                n: int = 0;
                function bumpLater(): Promise<int> { return later(async () => { self.n += await slow(5); return self.n; }); }
            }

            async function main(): Promise<string> {
                let t = "";
                const base = 10;
                const a = await later(async () => { const x = await slow(2); return x + base; });
                t += a + ";";
                const b = await later(async () => base + await slow(3));
                t += b + ";";
                let hits = 0;
                fire(async () => { hits += await slow(1); });
                await slow(1); await slow(1); await slow(1);
                t += hits + ";";
                const f = async (k: int) => { await slow(1); return k * 2; };
                t += (await f(21)) + ";";
                const g = async () => { return await slow(7); };
                t += (await g()) + ";";
                const c = new Counter();
                t += (await c.bumpLater()) + ";";
                const list = new List<int>();
                const add = async (v: int) => { for (let i = 0; i < v; i++) { list.add(await slow(i)); } };
                await add(3);
                t += list.count() + ";";
                const p = slow(4).then(async v => v + await slow(1));
                t += (await p);
                return t;
            }
            return main();
            """));
    }

    [Fact]
    public void AsyncArrowsGoWhereFunctionsAreTaken()
    {
        Assert.Equal("6;3;ab1;10;boom", Settled("""
            import { List } from System.Collections;
            async function slow(v: int): Promise<int> { await Promise.delay(1); return v; }
            function handle(f: (e: any) => void): void { f(5); }
            function keep<T>(f: T): T { return f; }
            function twice<T>(v: T, f: (x: T) => Promise<T>): Promise<T> { return f(v); }

            async function main(): Promise<string> {
                let t = "";
                let got = 0;
                handle(async (e: any) => { const n: int = e; got = n + await slow(1); });
                handle(async e => { got += 10; });
                await slow(1); await slow(1);
                t += got + ";";
                const k = keep(async () => { return await slow(3); });
                t += (await k()) + ";";
                t += (await twice("ab", async s => s + await slow(1))) + ";";
                const outer = 4;
                const nest = async () => { const inner = async () => outer + await slow(1); return (await inner()) * 2; };
                t += (await nest()) + ";";
                try { await (async () => { await slow(1); throw new Exception("boom"); })(); } catch (Exception e) { t += e.message(); }
                return t;
            }
            return main();
            """));
        Assert.Equal("caught:boom;c2:b2;5", Settled("""
            async function slow(v: int): Promise<int> { await Promise.delay(1); return v; }
            async function main(): Promise<string> {
                let t = "";
                const boom = async () => { await slow(1); throw new Exception("boom"); };
                try { await boom(); t += "no;"; } catch (Exception e) { t += "caught:" + e.message() + ";"; }
                try { await (async () => { await slow(1); throw new Exception("b2"); })(); t += "no2;"; } catch (Exception e) { t += "c2:" + e.message() + ";"; }
                const r = await (async () => 5)();
                t += r;
                return t;
            }
            return main();
            """));
    }

    [Fact]
    public void ThenTakesAFunctionThatGivesNothing()
    {
        object? said = Settled("""
            let log = "";
            async function main(): Promise<string>
            {
                await Promise.resolve(3).then(n => { log += "v" + n; });
                await Promise.reject<int>(new Exception("no")).then(n => { log += "never"; }).catch(e => { log += " caught"; return null; });
                return log;
            }
            return main();
            """);
        Assert.Equal("v3 caught", said);
    }

    [Fact]
    public void AVariableReadInItsOwnInitializerNeedsItsType()
    {
        ASLCompileException failed = Assert.Throws<ASLCompileException>(() => ASLScript.Forge("""
            let ticks = 0;
            const id = setInterval(() => { ticks++; clearInterval(id); }, 1);
            """));
        Assert.Contains("ASL320", failed.Message, StringComparison.Ordinal);

        Assert.Equal("1", Settled("""
            let ticks = 0;
            const id: int = setInterval(() => { ticks++; clearInterval(id); }, 1);
            return Promise.delay(20).then(n => "" + ticks);
            """));
    }

    [Fact]
    public void AnAwaitInAFunctionThatIsNotAsyncIsAnError()
    {
        Assert.Throws<ASLCompileException>(() => ASLScript.Forge("""
            async function slow(v: int): Promise<int> { await Promise.delay(1); return v; }
            function run(f: () => void): void { f(); }
            const f = async () => { run(() => { const x = await slow(1); }); };
            """));
        Assert.Throws<ASLCompileException>(() => ASLScript.Forge("const g: () => int = async () => 1;"));
    }
}
