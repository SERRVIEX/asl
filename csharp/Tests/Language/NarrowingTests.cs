namespace ASL.Tests.Language;

using ASL.Semantics;

/// <summary>Narrowing: what a check proves about a variable is known where control can only arrive having passed it
/// (`x != null`, `x is T`, early returns, `&&`, `||`, `?:`, loops, assignments), and is forgotten where it may no longer
/// hold (a write, a loop's next turn, a function written inside). Each case returns what it computed; it has to be
/// exactly this.</summary>
public class NarrowingTests
{
    private const string Prelude = """
        import { List } from System.Collections;
        import { Exception, InvalidCastException, NullReferenceException } from System;

        """;

    public static TheoryData<string> Names => new([.. Cases.Keys]);

    /// <summary>The cases with what they import, as GcStressTests runs them under collections.</summary>
    internal static Dictionary<string, (string Expected, string Source)> WithPrelude
        => Cases.ToDictionary(c => c.Key, c => (c.Value.Expected, Prelude + c.Value.Source));

    [Theory]
    [MemberData(nameof(Names))]
    public void EachCaseGivesItsAnswer(string name)
    {
        (string expected, string source) = Cases[name];
        using ASLScript script = ASLScript.Forge(Prelude + source, new ASLOptions { FileName = name + ".asl" });
        Assert.Equal(expected, script.RunUntilSettled(script.Run())?.ToString());
    }

    // Where nothing is proved, or what was proved no longer holds, the declared type is what it is
    [Theory]
    [InlineData("function f(x: int?): int { return x + 1; }", "'int?'")]
    [InlineData("function f(x: int?): int { if (x != null) { } return x + 1; }", "'int?'")]
    [InlineData("function f(x: int?): int { if (x != null) { x = null; return x + 1; } return 0; }", "'int?'")]
    [InlineData("function f(x: int?): int { if (x == null) { x = 1; } else { x = null; } return x + 1; }", "'int?'")]
    [InlineData("function f(x: int?): int { if (x == null) return 0; while (true) { const y = x + 1; x = null; } }", "'int?'")]
    [InlineData("function f(x: int?): int { if (x == null) return 0; let g = () => x + 1; return 0; }", "'int?'")]
    [InlineData("function f(x: int?): int { if (x != null || x == 3) { return x + 1; } return 0; }", "'int?'")]
    [InlineData("function f(u: string | int): int { if (u is string) { return 0; } return u.length; }", "'int'")]
    [InlineData("class A { } class B extends A { public function b(): int { return 1; } } function f(a: A): int { if (a is B) { } return a.b(); }", "'A'")]
    [InlineData("function f(x: int?): int { switch (1) { case 1: if (x == null) break; return x; case 2: return x + 1; } return 0; }", "'int?'")]
    public void WhatIsNotProvedIsNotKnown(string body, string named)
    {
        var compilation = new Compilation();
        compilation.AddSource(new SourceFile("m.asl", body + " return 0;"));
        compilation.Declare();
        compilation.BindBodies();
        List<string> errors = [.. compilation.Diagnostics.Items.Where(d => d.Severity >= Severity.Error).Select(d => d.Format())];
        Assert.NotEmpty(errors);
        Assert.Contains(named, errors[0], StringComparison.Ordinal);
    }

    private static readonly Dictionary<string, (string Expected, string Source)> Cases = new()
    {
        // ---- null ----------------------------------------------------------------------------------------------
        ["n01_not_null_in_the_branch"] = ("5 0 5 0", """
            function inThen(x: int?): int { if (x != null) { return x + 1; } return 0; }
            function inElse(x: int?): int { if (x == null) { return 0; } else { return x + 1; } }
            return inThen(4) + " " + inThen(null) + " " + inElse(4) + " " + inElse(null);
            """),
        ["n02_after_an_early_exit"] = ("5 -1 | 3 skipped 3 6 | 9", """
            function early(x: int?): int { if (x == null) return -1; return x + 1; }
            function inLoop(all: List<int?>): string
            {
                let text = "";
                let sum = 0;
                foreach (const v in all) { if (v == null) { text = text + "skipped "; continue; } sum = sum + v; text = text + v + " "; }
                return text + sum;
            }
            function thrown(x: int?): int { if (x == null) throw new Exception("none"); return x * 3; }
            const all = new List<int?>();
            all.add(3);
            all.add(null);
            all.add(3);
            return early(4) + " " + early(null) + " | " + inLoop(all) + " | " + thrown(3);
            """),
        ["n03_and_or_and_conditional"] = ("5 0 0 | 0 0 4 | 7 0", """
            function and(x: int?): int { return x != null && x > 2 ? x : 0; }
            function or(x: int?): int { if (x == null || x < 0) return 0; return x; }
            function cond(x: int?): int { return x == null ? 0 : x + 2; }
            return and(5) + " " + and(1) + " " + and(null) + " | " + or(null) + " " + or(-3) + " " + or(4) + " | " + cond(5) + " " + cond(null);
            """),
        ["n04_not_and_nested"] = ("6 0 | 3 0", """
            function not(x: int?): int { if (!(x == null)) { return x * 2; } return 0; }
            function both(a: int?, b: int?): int { if (a != null) { if (b != null) { return a + b; } } return 0; }
            return not(3) + " " + not(null) + " | " + both(1, 2) + " " + both(1, null);
            """),
        ["n05_assigned"] = ("6 2 | 3", """
            function given(): int { let x: int? = null; x = 5; return x + 1; }
            function loop(): int
            {
                let x: int? = null;
                let n = 0;
                while (n < 3) { if (x == null) { x = n; } else { x = x + 1; } n++; }
                return x ?? -5;
            }
            function joined(flag: bool): int { let x: int? = null; if (flag) { x = 1; } else { x = 2; } return x + 1; }
            return given() + " " + loop() + " | " + joined(false);
            """),
        ["n06_while_condition"] = ("3 2", """
            function count(start: int?): int
            {
                let x: int? = start;
                let steps = 0;
                while (x != null && x > 0) { x = x - 1; steps++; }
                return steps;
            }
            return count(3) + " " + count(2);
            """),

        // ---- flags and fields ----------------------------------------------------------------------------------
        ["f01_optional_fields"] = ("30 -1 | rare true plain | 7", """
            type Card = { title: string, level?: int, rare?: bool };
            function level(c: Card): int { if (c.level == null) return -1; return c.level * 10; }
            function rare(c: Card): string { if (c.rare) { const r: bool = c.rare; return "rare " + r; } return "plain"; }
            function nested(c: { inner: Card }): int { if (c.inner.level != null) { return c.inner.level + 4; } return 0; }
            return level({ title: "a", level: 3 }) + " " + level({ title: "b" }) + " | " + rare({ title: "a", rare: true }) + " " + rare({ title: "b" })
                + " | " + nested({ inner: { title: "c", level: 3 } });
            """),
        ["f02_self_fields"] = ("12 none", """
            class Counter
            {
                public best: int? = null;
                public function record(n: int) { if (self.best == null || n > self.best) self.best = n; }
                public function text(): string { if (self.best != null) { return "" + (self.best + 2); } return "none"; }
            }
            const c = new Counter();
            c.record(4);
            c.record(10);
            c.record(7);
            return c.text() + " " + new Counter().text();
            """),
        ["f03_a_field_written_elsewhere_is_caught_not_read_wrong"] = ("caught", """
            type Box = { v?: int };
            function clear(b: Box) { b.v = null; }
            function read(b: Box): string
            {
                if (b.v == null) return "none";
                clear(b);
                try { return "" + (b.v + 1); } catch (Exception e) { return "caught"; }
            }
            return read({ v: 1 });
            """),

        // ---- types -----------------------------------------------------------------------------------------------
        ["t01_unions"] = ("HI n3 | 4 large", """
            function shout(u: string | int): string { if (u is string) { return u.toUpper(); } return "n" + (u + 1); }
            type Size = "small" | "large" | int;
            function describe(s: Size): string { if (s is int) { return "" + (s * 2); } return s; }
            return shout("hi") + " " + shout(2) + " | " + describe(2) + " " + describe("large");
            """),
        ["t02_classes"] = ("woof animal | 2", """
            class Animal { public function name(): string { return "animal"; } }
            class Dog extends Animal { public function bark(): string { return "woof"; } }
            interface Shape { function sides(): int; }
            class Line implements Shape { public function sides(): int { return 1; } public function ends(): int { return 2; } }
            function speak(a: Animal): string { if (a is Dog) { return a.bark(); } return a.name(); }
            function ends(s: Shape): int { if (!(s is Line)) return 0; return s.ends(); }
            return speak(new Dog()) + " " + speak(new Animal()) + " | " + ends(new Line());
            """),
        ["t03_any"] = ("6 HELLO 0", """
            function twice(x: any): any
            {
                if (x is int) { const n: int = x; return n * 2; }
                if (x is string) { return x.toUpper(); }
                return 0;
            }
            return twice(3) + " " + twice("hello") + " " + twice(1.5);
            """),

        // ---- where it stops ----------------------------------------------------------------------------------------
        ["s01_a_function_inside_knows_constants"] = ("4 2", """
            function make(seed: int?): int
            {
                const known: int? = seed;
                if (known == null) return 0;
                const add = (k: int) => known + k;
                return add(1);
            }
            function later(): int
            {
                let x: int? = 1;
                const set = () => { x = null; };
                if (x == null) return 0;
                set();
                return x ?? 2;
            }
            return make(3) + " " + later();
            """),
    };
}
