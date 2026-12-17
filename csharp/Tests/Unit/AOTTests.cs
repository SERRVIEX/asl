namespace ASL.Tests.Unit;

using System.Text.RegularExpressions;
using ASL.AOT;
using ASL.Forge;

/// <summary>Scripts compiled ahead of time (<see cref="ForgeAOT"/>): the same results as interpreted, and what was not
/// compiled, or has changed since, interpreted beside it. <see cref="HostCode"/> runs the whole suite so.</summary>
public unsafe class AOTTests
{
    private const string Shipped = """
        import { List } from System.Collections;
        interface IShape { function area(): double; }
        class Square implements IShape { public side: double; public Square(s: double) { self.side = s; } public function area(): double { return self.side * self.side; } }
        class Circle implements IShape { public r: double; public Circle(r: double) { self.r = r; } public function area(): double { return Math.sqrt(self.r) * 3.0; } }
        function fib(n: int): int { return n < 2 ? n : fib(n - 1) + fib(n - 2); }
        function risky(n: int): int { if (n % 3 == 0) { throw new InvalidOperationException("three"); } return 10 / (n - 4); }
        function guarded(n: int): string { try { return "" + risky(n); } catch (Exception e) { return e.message(); } finally { seen++; } }
        function apply(f: Func<int, int>, n: int): int { let t = 0; for (let i = 0; i < n; i++) { t += f(i); } return t; }
        async function later(n: int): Promise<int> { await Promise.resolve(); return n * 2; }
        let seen = 0;
        const shapes: IShape[] = [new Square(2.0), new Circle(16.0)];
        let total = 0.0;
        foreach (const shape in shapes) { total += shape.area(); }
        let text = $"{fib(15)} {total}";
        for (let i = 1; i < 6; i++) { text += " " + guarded(i); }
        const items = new List<string>(); for (let i = 0; i < 40; i++) { items.add("n" + i); }
        text += " " + seen + " " + items[39] + " " + apply(x => x * x, 10) + " " + (-7 % 3) + " " + (1 << 33) + " ";
        async function end(): Promise<string> { return text + await later(21); }
        return end();
        """;

    // Calls every way compiled code makes them: to functions that keep no frame and ones that do, through a class, an
    // interface and a function value, with more parameters than a processor passes in registers, throwing on every road back
    private const string Calls = """
        interface INamed { function name(): string; }
        class Base implements INamed { public next: Base; public weight: int; public Base(w: int) { self.weight = w; } public virtual function heavy(): int { return self.weight; } public function name(): string { return "b" + self.weight; } }
        class Twice extends Base { public Twice(w: int) { super(w); } public override function heavy(): int { return self.weight * 2; } }
        class Broken extends Base { public Broken() { super(1); } public override function heavy(): int { throw new InvalidOperationException("broken"); } }
        function many(a: int, b: double, c: long, d: bool, e: double, f: int, g: string, h: int, i: double, j: int, k: long): string { return $"{a} {b} {c} {d} {e} {f} {g} {h} {i} {j} {k}"; }
        function half(x: double): double { return x / 2.0; }
        function quarter(x: double): double { return half(half(x)); }
        function divide(a: int, b: int): int { return a / b; }
        function through(a: int, b: int): int { return divide(a, b) + 1; }
        function heavyOf(b: Base): int { return b.heavy(); }
        function chain(n: int): Base { if (n == 0) { return null; } const made = n % 2 == 0 ? new Twice(n) : new Base(n); made.next = chain(n - 1); return made; }
        function sum(b: Base): int { if (b == null) { return 0; } return heavyOf(b) + sum(b.next); }
        function even(n: int): bool { return n == 0 ? true : odd(n - 1); }
        function odd(n: int): bool { return n == 0 ? false : even(n - 1); }
        function swap(ref a: int, ref b: int) { const t = a; a = b; b = t; }
        function tried(f: Func<int>): string { try { return "" + f(); } catch (Exception e) { return e.message(); } }
        let text = many(1, 2.5, 3L, true, -0.5, 6, "seven", 8, 9.25, 10, 11L) + " " + quarter(10.0) + " " + through(7, 2);
        text += " | " + tried(() => through(1, 0)) + " | " + tried(() => heavyOf(null)) + " | " + tried(() => heavyOf(new Broken())) + " | " + tried(() => heavyOf(new Twice(4)));
        let total = 0;
        for (let i = 0; i < 30; i++) { total += sum(chain(100)); }
        text += " | " + total + " " + even(1001) + " " + odd(1001);
        let a = 1; let b = 2; swap(ref a, ref b); text += " " + a + b;
        const named: INamed = chain(3); text += " " + named.name(); const loose: any = named; text += loose.name();
        function down(n: int): int { return down(n + 1) + 1; }
        for (let i = 0; i < 2; i++) { text += " " + tried(() => down(0)); }
        return text + " " + tried(() => through(9, 3));
        """;

    private const string CallsGive = "1 2.5 3 true -0.5 6 seven 8 9.25 10 11 2.5 4 | divided by zero | 'heavy' was called on a null | broken | 8"
        + " | 228000 false true 21 b3b3 calls nested too deep calls nested too deep 4";

    private static (string Result, int Compiled, int All) Run(string source)
    {
        using ASLScript script = ASLScript.Forge(source, new ASLOptions { FileName = "shipped.asl" });
        string result = script.RunUntilSettled(script.Run())?.ToString() ?? "null";
        var callees = ((ForgeScript)script).Lowered.Lowered().Select(one => ((ForgeCallee*)one.Callee)->Compiled != null).ToArray();
        return (result, callees.Count(compiled => compiled), callees.Length);
    }

    private static void Compile(string source)
    {
        using ASLScript script = ASLScript.Forge(source, new ASLOptions { FileName = "shipped.asl" });
        string name = HostCode.NextName();
        HostCode.Register(ForgeAOT.Generate([script], name), name);
    }

    [Fact]
    public void ShippedCodeRunsCompiledAndAnAddonBesideItInterpreted()
    {
        string interpreted = Run(Shipped).Result;
        Compile(Shipped);

        (string result, int compiled, int all) = Run(Shipped);
        Assert.Equal(interpreted, result);
        Assert.Equal(all, compiled);

        // An addon with the same functions but one: that one is interpreted, called from compiled code and calling it
        string changed = Shipped.Replace("fib(n - 1) + fib(n - 2)", "fib(n - 2) + fib(n - 1) + 1");
        (result, compiled, all) = Run(changed);
        Assert.Equal(Regex.Replace(interpreted, "^610", "1596"), result);
        if (ForgeCompiled.Missing is null) Assert.InRange(compiled, 1, all - 1);
    }

    [Fact]
    public void CompiledFunctionsCallEachOther()
    {
        Assert.Equal(CallsGive, Run(Calls).Result);
        Compile(Calls);
        long threshold = Sweeper.ForcedThreshold ?? 0;
        try
        {
            // Collected often: what a function without a frame holds must not be missed
            Sweeper.ForcedThreshold = 4096;
            (string result, int compiled, int all) = Run(Calls);
            Assert.Equal(CallsGive, result);
            Assert.Equal(all, compiled);
        }
        finally
        {
            Sweeper.ForcedThreshold = threshold == 0 ? null : threshold;
        }
    }

    [Fact]
    public void ACompiledLoopStopsAtTheTimeLimit()
    {
        const string Endless = "function spin(): int { let i = 0; while (true) { i = (i * 31 + 7) % 1000; } return i; } return spin();";
        Compile(Endless);
        using ASLScript script = ASLScript.Forge(Endless, new ASLOptions { FileName = "endless.asl", TimeLimit = TimeSpan.FromMilliseconds(50) });
        Assert.Throws<ASLLimitException>(() => script.Run());
    }

    [Fact]
    public void CompiledRecursionStopsBeforeTheStackEnds()
    {
        const string Deep = "function down(n: int): int { return down(n + 1) + 1; } return down(0);";
        Compile(Deep);
        using ASLScript script = ASLScript.Forge(Deep, new ASLOptions { FileName = "deep.asl" });
        Exception compiled = Assert.ThrowsAny<Exception>(() => script.Run());
        Assert.Contains("deep", compiled.Message, StringComparison.OrdinalIgnoreCase);
    }

    [Fact]
    public void TheSameProgramIsWrittenTheSameEveryTime()
    {
        static string Written()
        {
            using ASLScript script = ASLScript.Forge(Shipped, new ASLOptions { FileName = "shipped.asl" });
            return ForgeAOT.Generate([script], "Same");
        }

        Assert.Equal(Written(), Written());
    }
}
