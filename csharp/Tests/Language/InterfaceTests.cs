namespace ASL.Tests.Language;

/// <summary>Interfaces and dispatch: a struct through an interface (a copy), interfaces extending interfaces, overrides through several levels and super, abstract methods, IEquatable on a struct in a list. Each case returns what it computed; it has to be exactly this.</summary>
public class InterfaceTests
{
    public static TheoryData<string> Names => new([.. Cases.Keys]);

    [Theory]
    [MemberData(nameof(Names))]
    public void EachCaseGivesItsAnswer(string name)
    {
        (string expected, string source) = Cases[name];
        using ASLScript script = ASLScript.Forge(source, new ASLOptions { FileName = name + ".asl" });
        Assert.Equal(expected, script.RunUntilSettled(script.Run())?.ToString());
    }

    internal static readonly Dictionary<string, (string Expected, string Source)> Cases = new()
    {
        ["d01_dispatch"] = ("""2 0 2 0 | top:mid,tally0,mid, | hi top:mid! mid | 8.0 | true true true true""", """
            import { List } from System.Collections;
            import { IEquatable } from System;
            interface Named { function name(): string; }
            interface Greeter extends Named { function greet(): string; }
            interface Counter { function bump(): int; }
            struct Tally implements Counter, Named { public n: int; public function bump(): int { self.n++; return self.n; } public function name(): string { return "tally" + self.n; } }
            class Base implements Greeter { public virtual function name(): string { return "base"; } public virtual function greet(): string { return "hi " + self.name(); } }
            class Mid extends Base { public override function name(): string { return "mid"; } }
            class Top extends Mid { public override function name(): string { return "top:" + super.name(); } public override function greet(): string { return super.greet() + "!"; } }
            abstract class Shape { public abstract function area(): double; public function twice(): double { return self.area() * 2.0; } }
            class Sq extends Shape { public override function area(): double { return 4.0; } }
            struct P implements IEquatable<P> { public x: int; public function equals(o: P): bool { return self.x == o.x; } }
            function viaNamed(n: Named): string { return n.name(); }
            function bumpTwice(c: Counter): int { c.bump(); return c.bump(); }
            let t: Tally;
            const c1 = bumpTwice(t);
            const asCounter: Counter = t;
            asCounter.bump();
            const named: List<Named> = new List<Named>();
            named.add(new Top()); named.add(t); named.add(new Mid());
            let s = "";
            foreach (const n in named) s += n.name() + ",";
            const g: Greeter = new Top();
            let a: P; a.x = 1; let b: P; b.x = 1;
            const ps = new List<P>(); ps.add(a);
            return c1 + " " + t.n + " " + asCounter.bump() + " " + t.n + " | " + s + " | " + g.greet() + " " + viaNamed(new Mid()) + " | " + new Sq().twice() + " | " + a.equals(b) + " " + ps.contains(b) + " " + (g is Named) + " " + (asCounter is Named);
            """),
    };
}
