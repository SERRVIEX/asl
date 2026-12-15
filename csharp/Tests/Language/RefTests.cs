namespace ASL.Tests.Language;

using ASL.Semantics;

/// <summary>References, as C# has them: an <c>in</c> parameter (given by reference, read and never written: written
/// at the call or left out, a value that is no variable given through a copy, a method of the struct run on a copy, the
/// caller's later writes seen through it), and ref locals (<c>ref p = ref items[i];</c>: another name for a local, a
/// parameter, a field, a struct's field or an array's element, packed ones too, reads and writes going there;
/// <c>ref final</c> only read). And what the compiler refuses: writing through an <c>in</c> or a <c>ref final</c>,
/// a <c>ref</c> to what is read-only or no variable, one an anonymous function would hold, one in an async function;
/// a <c>ref</c>, <c>out</c> or <c>in</c> parameter used by an anonymous function, or taken by an async function or an iterator.
/// Each case returns what it computed; it has to be exactly this.</summary>
public class RefTests
{
    private const string Prelude = """
        struct V
        {
            public x: int;
            public y: int;
            public function bump(): int { self.x = self.x + 100; return self.x; }
        }

        class Box
        {
            public v: V;
            public n = 1;
            public p: int { get; set; }
        }

        """;

    private static readonly Dictionary<string, (string Expected, string Source)> Cases = new()
    {
        ["in reads the struct, written at the call or not"] = ("3 3", """
            function sum(in v: V): int { return v.x + v.y; }
            const a = new V(); a.x = 1; a.y = 2;
            return $"{sum(a)} {sum(in a)}";
            """),
        ["in runs a method on a copy"] = ("101 1", """
            function poke(in v: V): int { return v.bump(); }
            const a = new V(); a.x = 1;
            return $"{poke(a)} {a.x}";
            """),
        ["in takes values that are no variable"] = ("42 4 8 6.0", """
            function twice(in n: int): int { return n * 2; }
            function half(in d: double): double { return d / 2; }
            const a = new V(); a.x = 1;
            const ns = [3, 4];
            return $"{twice(21)} {twice(a.x + 1)} {twice(ns[1])} {half(12)}";
            """),
        ["in sees the caller's variable, not a copy"] = ("50", """
            function seen(in v: V, ref w: V): int { w.x = 50; return v.x; }
            let a = new V();
            return $"{seen(a, ref a)}";
            """),
        ["in reaches array elements and fields"] = ("7 9", """
            function sum(in v: V): int { return v.x + v.y; }
            const vs: V[] = [new V(), new V()]; vs[1].x = 7;
            const b = new Box(); b.v.y = 9;
            return $"{sum(vs[1])} {sum(b.v)}";
            """),
        ["ref local of a struct element"] = ("9 1", """
            const vs: V[] = [new V(), new V()];
            ref r = ref vs[0];
            r.x = 9; r.y = 1;
            return $"{vs[0].x} {vs[0].y}";
            """),
        ["ref local of a packed element, in a loop"] = ("16 4", """
            const ns = [3, 4];
            ref e = ref ns[0];
            e = e + 10;
            for (let i = 0; i < 3; i++) { e++; }
            return $"{ns[0]} {ns[1]}";
            """),
        ["ref local of a field and of a struct's field"] = ("42 3", """
            const b = new Box();
            ref f = ref b.n;
            f = 42;
            ref s = ref b.v;
            s.x = 3;
            return $"{b.n} {b.v.x}";
            """),
        ["ref local of a local and of a ref local"] = ("5 6", """
            function go(): string
            {
                let a = new V();
                ref l = ref a;
                l.y = 5;
                let n = 1;
                ref m = ref n;
                ref m2 = ref m;
                m2 = 6;
                return $"{a.y} {n}";
            }
            return go();
            """),
        ["ref local of a parameter"] = ("8", """
            function set(ref n: int): void { ref m = ref n; m = 8; }
            let k = 0;
            set(ref k);
            return $"{k}";
            """),
        ["ref local passed on by ref and in"] = ("11 22", """
            function inc(ref n: int): void { n++; }
            function twice(in n: int): int { return n * 2; }
            const ns = [10];
            ref e = ref ns[0];
            inc(ref e);
            return $"{ns[0]} {twice(e)}";
            """),
        ["ref final reads, methods on a copy"] = ("7 107 7", """
            const vs: V[] = [new V(), new V()]; vs[1].x = 7;
            ref final ro = ref vs[1];
            return $"{ro.x} {ro.bump()} {vs[1].x}";
            """),
        ["ref local names what it named when declared"] = ("5 0", """
            const ns = [0, 0];
            let i = 0;
            ref e = ref ns[i];
            i = 1;
            e = 5;
            return $"{ns[0]} {ns[1]}";
            """),
    };

    public static TheoryData<string> Names => new([.. Cases.Keys]);

    [Theory]
    [MemberData(nameof(Names))]
    public void EachCaseGivesItsAnswer(string name)
    {
        (string expected, string source) = Cases[name];
        using ASLScript script = ASLScript.Forge(Prelude + source, new ASLOptions { FileName = "ref.asl" });
        Assert.Equal(expected, script.RunUntilSettled(script.Run())?.ToString());
    }

    [Theory]
    [InlineData("function w(in v: V): void { v.x = 1; }", "ASL425")]
    [InlineData("function w(in n: int): void { n = 2; }", "ASL425")]
    [InlineData("function w(in n: int): void { n++; }", "ASL425")]
    [InlineData("function w(in b: Box): void { b = new Box(); }", "ASL425")]
    [InlineData("function inc(ref n: int): void { n++; } function w(in n: int): void { inc(ref n); }", "ASL439")]
    [InlineData("function w(in v: V): void { ref q = ref v; }", "ASL439")]
    [InlineData("function w(in v: V): int { ref final q = ref v; q.x = 4; return q.x; }", "ASL425")]
    [InlineData("function w(b: Box): void { ref q = ref b.p; }", "ASL439")]
    [InlineData("function w(): void { ref q = ref 3; }", "ASL439")]
    [InlineData("function w(): void { const k = 1; ref q = ref k; }", "ASL439")]
    [InlineData("function w(): void { let k = 1; ref q = ref k; const f = () => q; }", "ASL440")]
    [InlineData("async function w(): Promise<int> { let k = 1; ref q = ref k; return q; }", "ASL440")]
    [InlineData("function w(): void { let k = 1; ref q: double = ref k; }", "ASL423")]
    [InlineData("function f(v: V): int { return v.x; } function w(): int { const a = new V(); return f(in a); }", "ASL429")]
    [InlineData("function f(ref n: int): int { const g = () => n + 1; return g(); }", "ASL440")]
    [InlineData("function f(in n: int): int { const g = () => n + 1; return g(); }", "ASL440")]
    [InlineData("function f(out n: int): void { const g = () => { n = 1; }; n = 2; }", "ASL440")]
    [InlineData("function f(ref n: int): int { function inner(): int { return n; } return inner(); }", "ASL440")]
    [InlineData("const h = (in x: int) => x;", "ASL440")]
    [InlineData("async function a(ref n: int): Promise<int> { return n; }", "ASL440")]
    [InlineData("async function a(in n: int): Promise<int> { return n; }", "ASL440")]
    [InlineData("async function a(out n: int): Promise<int> { n = 1; return n; }", "ASL440")]
    [InlineData("function it(ref n: int): Iterable<int> { yield n; }", "ASL440")]
    [InlineData("function it(in n: int): Iterable<int> { yield n; }", "ASL440")]
    [InlineData("function w(): void { let k = 1; ref readonly q = ref k; }", "ASL227")]
    public void WhatIsOnlyReadIsNotWritten(string declarations, string code)
    {
        Assert.Contains(Diagnose(declarations), d => d.Severity >= Severity.Error && d.Format().Contains(code, StringComparison.Ordinal));
    }

    [Theory]
    [InlineData("function w(in b: Box): void { b.n = 2; }")]
    [InlineData("function w(in xs: int[]): void { xs[0] = 2; }")]
    [InlineData("function w(in v: V): int { ref final q = ref v; return q.x; }")]
    [InlineData("function w(): void { const vs: V[] = [new V()]; ref final q = ref vs[0]; }")]
    [InlineData("function f(ref n: int): int { const k = n; const g = () => k + 1; return g(); }")]
    public void AReferenceToAnObjectStillWritesItsFields(string declarations)
    {
        Assert.DoesNotContain(Diagnose(declarations), d => d.Severity >= Severity.Error);
    }

    private static IReadOnlyList<Diagnostic> Diagnose(string declarations)
    {
        try
        {
            using ASLScript script = ASLScript.Forge(Prelude + declarations + "\nreturn 0;", new ASLOptions { FileName = "ref.asl" });
            return script.Warnings;
        }
        catch (ASLCompileException failed)
        {
            return failed.Errors;
        }
    }
}
