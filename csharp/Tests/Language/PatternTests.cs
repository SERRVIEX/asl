namespace ASL.Tests.Language;

/// <summary>Patterns: in switch expressions and case labels, constants, comparisons, and/or/not, types alone and with a name, null, guards, the order arms are tried in. Each case returns what it computed; it has to be exactly this.</summary>
public class PatternTests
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
        ["p01_every_pattern"] = ("""dead hurt round high boss fine | dog rex cat none animal | a? | 20 | big 7 int str 3 null other | first second | neg int4 s:q nil def | lowthreeother | nnn""", """
            enum Mood { Calm, Angry, Sad }
            class Animal { }
            class Dog extends Animal { public name: string = "rex"; }
            class Cat extends Animal { }
            function hp(n: int, boss: bool): string { return n switch { <= 0 => "dead", < 30 => "hurt", 50 or 60 => "round", > 90 and < 100 => "high", _ when boss => "boss", _ => "fine" }; }
            function kind(a: Animal?): string { return a switch { Dog d => "dog " + d.name, Cat => "cat", null => "none", _ => "animal" }; }
            function mood(m: Mood): string { return m switch { Mood.Calm => "c", Mood.Angry => "a", _ => "?" }; }
            function text(s: string): int { return s switch { "a" => 1, "b" or "c" => 2, _ => 0 }; }
            function anyOf(x: any): string { return x switch { int i when i > 5 => "big " + i, int => "int", string s => "str " + s.length, null => "null", _ => "other" }; }
            function order(n: int): string { return n switch { _ when n > 100 => "first", > 50 => "second", _ => "rest" }; }
            function stmt(x: any): string
            {
                switch (x)
                {
                    case int i when i < 0: return "neg";
                    case int i: return "int" + i;
                    case string s: return "s:" + s;
                    case null: return "nil";
                    default: return "def";
                }
            }
            function fall(n: int): string { let s = ""; switch (n) { case 1: case 2: s = "low"; break; case 3: s = "three"; break; default: s = "other"; break; } return s; }
            function notPat(x: any): string { return x switch { not null and not string => "nn", _ => "n" }; }
            return hp(-1, false) + " " + hp(10, false) + " " + hp(50, false) + " " + hp(95, false) + " " + hp(70, true) + " " + hp(70, false) + " | "
              + kind(new Dog()) + " " + kind(new Cat()) + " " + kind(null) + " " + kind(new Animal()) + " | " + mood(Mood.Angry) + mood(Mood.Sad) + " | "
              + text("c") + text("z") + " | " + anyOf(7) + " " + anyOf(2) + " " + anyOf("abc") + " " + anyOf(null) + " " + anyOf(1.5) + " | " + order(200) + " " + order(60)
              + " | " + stmt(-3) + " " + stmt(4) + " " + stmt("q") + " " + stmt(null) + " " + stmt(2.0) + " | " + fall(2) + fall(3) + fall(9) + " | " + notPat(3) + notPat("s");
            """),
    };
}
