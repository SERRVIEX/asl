namespace ASL.Tests.Language;

using ASL.Forge;

/// <summary><c>@Inline</c>: a call to such a method is its answer pasted at the call site. What it gives is what the
/// call gave (a branching answer, an instance method reading <c>self</c>, a static one), its receiver and arguments
/// evaluated once each and in the order written; refused, and called as before, for a method that reaches itself, a
/// virtual one and one whose body is more than one <c>return</c>. Each case returns what it computed; it has to be
/// exactly this.</summary>
public class InlineTests
{
    private const string Prelude = """
        import { Inline } from System;
        import { List } from System.Collections;

        class Log
        {
            public static said = new List<string>();
            public static function say(word: string, value: int): int { Log.said.add(word); return value; }
        }

        class Mob
        {
            public hp = 10;
            public static made = 0;
            public static function make(): Mob { Mob.made = Mob.made + 1; return new Mob(); }
            @Inline public function clamp(v: int, lo: int, hi: int): int { return v < lo ? lo : (v > hi ? hi : v); }
            @Inline public function plus(v: int): int { return self.hp + v; }
            @Inline public function twice(v: int): int { return self.plus(v) + self.plus(v); }
            @Inline public static function fact(n: int): int { return n <= 1 ? 1 : n * Mob.fact(n - 1); }
            @Inline public virtual function kind(): string { return "mob"; }
            @Inline public static function sign(v: int): int { if (v < 0) { return -1; } return v > 0 ? 1 : 0; }
            @Inline public static function both(a: bool, b: bool): bool { return a && b; }
        }

        class Boss extends Mob
        {
            public override function kind(): string { return "boss"; }
        }

        """;

    private static readonly Dictionary<string, (string Expected, string Source)> Cases = new()
    {
        ["branching answers"] = ("0,7,12", """
            const m = new Mob();
            return $"{m.clamp(-5, 0, 12)},{m.clamp(7, 0, 12)},{m.clamp(99, 0, 12)}";
            """),
        ["self is the receiver"] = ("15,30", """
            const m = new Mob();
            const other = new Mob();
            other.hp = 5;
            return $"{m.plus(5)},{other.twice(10)}";
            """),
        ["each argument once, in order"] = ("3,a b c", """
            const m = new Mob();
            const v = m.clamp(Log.say("a", 30), Log.say("b", 0), Log.say("c", 3));
            return $"{v},{Log.said.join(" ")}";
            """),
        ["the receiver once"] = ("16,1", """
            const v = Mob.make().plus(6);
            return $"{v},{Mob.made}";
            """),
        ["a method that reaches itself"] = ("120", """
            return $"{Mob.fact(5)}";
            """),
        ["a virtual method dispatches"] = ("boss", """
            const m: Mob = new Boss();
            return m.kind();
            """),
        ["a body of more than a return"] = ("-1,0,1", """
            return $"{Mob.sign(-4)},{Mob.sign(0)},{Mob.sign(9)}";
            """),
        ["every argument evaluated, as a call does"] = ("false,a b", """
            const v = Mob.both(Log.say("a", 0) == 1, Log.say("b", 1) == 1);
            return $"{v},{Log.said.join(" ")}";
            """),
    };

    public static TheoryData<string> Names => new([.. Cases.Keys]);

    [Theory]
    [MemberData(nameof(Names))]
    public void EachCaseGivesItsAnswer(string name)
    {
        (string expected, string source) = Cases[name];
        using ASLScript script = ASLScript.Forge(Prelude + source, new ASLOptions { FileName = name + ".asl" });
        Assert.Equal(expected, script.RunUntilSettled(script.Run())?.ToString());
    }

    [Fact]
    public void TheCallIsGone()
    {
        const string source = """
            import { Inline } from System;

            class Range
            {
                @Inline public static function clamp(v: int, lo: int, hi: int): int { return v < lo ? lo : (v > hi ? hi : v); }
                public static function plain(v: int, lo: int, hi: int): int { return v < lo ? lo : (v > hi ? hi : v); }
            }

            function pasted(v: int): int { return Range.clamp(v, 0, 9); }
            function called(v: int): int { return Range.plain(v, 0, 9); }
            """;
        using ASLScript script = ASLScript.Forge(source, new ASLOptions { FileName = "inline-listing.asl", Listings = true });
        Assert.Equal(9, script.Call<int>("pasted", 12));
        Assert.Equal(9, script.Call<int>("called", 12));
        Dictionary<string, string> listings = ForgeListing.Of(script).ToDictionary(item => item.Name, item => item.Listing);
        string pasted = listings.Single(item => item.Key.EndsWith("pasted", StringComparison.Ordinal)).Value;
        string called = listings.Single(item => item.Key.EndsWith("called", StringComparison.Ordinal)).Value;
        Assert.Contains("plain", called, StringComparison.Ordinal);
        Assert.DoesNotContain("clamp", pasted, StringComparison.Ordinal);
    }
}
