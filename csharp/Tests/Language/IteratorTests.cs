namespace ASL.Tests.Language;

/// <summary>Iterators every way they are written: <c>yield</c> in try/finally, a loop left early (its finally runs),
/// nested generators, yield inside switch and loops, laziness, two walks of one generator, and what a generator throws.
/// Each case returns what it computed.</summary>
public class IteratorTests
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
        ["close_throw_does_not_replace_body_throw"] = ("fbody", """
            let log = "";
            function gen(): Iterable<int> { try { yield 1; } finally { log += "f"; throw new InvalidOperationException("close"); } }
            try { foreach (const v in gen()) { throw new InvalidOperationException("body"); } }
            catch (InvalidOperationException e) { log += e.message(); }
            return log;
            """),
        ["close_generic_generator_in_async_loop"] = ("af", """
            let log = "";
            function gen<T>(value: T): Iterable<T> { try { yield value; yield value; } finally { log += "f"; } }
            async function walk(): Promise<string>
            {
                foreach (const value in gen("a")) { await Promise.resolve(0); log += value; break; }
                return log;
            }
            return walk();
            """),
        ["close_yields_once_and_later_next_finishes_pending_return"] = ("1a|b3c", """
            let log = "";
            function gen(): Iterable<int>
            {
                try { yield 1; }
                finally { log += "a"; yield 2; log += "b"; yield 3; log += "c"; }
                log += "bad";
            }
            const values = gen();
            foreach (const v in values) { log += v; break; }
            const before = log;
            log = "";
            foreach (const v in values) { log += v; }
            return before + "|" + log;
            """),
        ["close_while_suspended_in_finally"] = ("1a2", """
            let log = "";
            function gen(): Iterable<int>
            {
                try { yield 1; }
                finally { log += "a"; yield 2; log += "b"; yield 3; log += "c"; }
                log += "bad";
            }
            foreach (const v in gen()) { log += v; if (v == 2) { break; } }
            return log;
            """),
        ["close_keeps_loop_body_finally_before_generator"] = ("123bfcaught", """
            let log = "";
            function gen(): Iterable<int> { try { yield 1; } finally { log += "f"; } }
            try
            {
                foreach (const v in gen())
                {
                    try { for (let n = 1; n <= 3; n++) { log += n; if (n == 3) { break; } } break; }
                    finally { log += "b"; throw new InvalidOperationException("body cleanup"); }
                }
            }
            catch (InvalidOperationException e) { log += "caught"; }
            return log;
            """),
        ["close_on_break_and_no_later_resume"] = ("1f", """
            let log = "";
            function gen(): Iterable<int> { try { yield 1; log += "bad"; yield 2; } finally { log += "f"; } }
            const values = gen();
            foreach (const v in values) { log += v; break; }
            foreach (const v in values) { log += "bad"; }
            return log;
            """),
        ["close_on_return_runs_inside_out"] = ("7 ifo", """
            let log = "";
            function gen(): Iterable<int> { try { try { yield 7; } finally { log += "i"; } } finally { log += "f"; } }
            function first(): int { try { foreach (const v in gen()) { return v; } return 0; } finally { log += "o"; } }
            const value = first();
            return "" + value + " " + log;
            """),
        ["close_on_body_throw"] = ("fcaught", """
            let log = "";
            function gen(): Iterable<int> { try { yield 1; } finally { log += "f"; } }
            try { foreach (const v in gen()) { throw new InvalidOperationException("body"); } }
            catch (InvalidOperationException e) { log += "caught"; }
            return log;
            """),
        ["close_nested_generators"] = ("1io", """
            let log = "";
            function inner(): Iterable<int> { try { yield 1; yield 2; } finally { log += "i"; } }
            function outer(): Iterable<int> { try { foreach (const v in inner()) { yield v; } } finally { log += "o"; } }
            foreach (const v in outer()) { log += v; break; }
            return log;
            """),
        ["close_throw_replaces_return_once"] = ("fclose", """
            let log = "";
            function gen(): Iterable<int> { try { yield 1; } finally { log += "f"; throw new InvalidOperationException("close"); } }
            const values = gen();
            function first(): int { foreach (const v in values) { return v; } return 0; }
            try { first(); } catch (InvalidOperationException e) { log += e.message(); }
            foreach (const v in values) { log += "bad"; }
            return log;
            """),
        ["continue_keeps_generator_open"] = ("123f", """
            let log = "";
            function gen(): Iterable<int> { try { yield 1; yield 2; yield 3; } finally { log += "f"; } }
            foreach (const v in gen()) { log += v; if (v < 3) { continue; } }
            return log;
            """),
        ["i01_finally_runs_when_it_ends"] = ("12 f", """
            let log = "";
            function gen(): Iterable<int> { try { yield 1; yield 2; } finally { log += "f"; } }
            let t = "";
            foreach (const v in gen()) { t += v; }
            return t + " " + log;
            """),
        ["i04_nested_generators"] = ("001012", """
            function inner(n: int): Iterable<int> { for (let i = 0; i < n; i++) { yield i; } }
            function outer(): Iterable<int> { for (let n = 1; n <= 3; n++) { foreach (const v in inner(n)) { yield v; } } }
            let t = "";
            foreach (const v in outer()) { t += v; }
            return t;
            """),
        ["i05_yield_inside_switch"] = ("zotzo", """
            function kinds(xs: int[]): Iterable<string>
            {
                foreach (const x in xs)
                {
                    switch (x % 3)
                    {
                        case 0: yield "z"; break;
                        case 1: yield "o"; break;
                        default: yield "t"; break;
                    }
                }
            }
            let t = "";
            foreach (const k in kinds([0, 1, 2, 3, 4])) { t += k; }
            return t;
            """),
        ["i06_yield_in_while_with_continue"] = ("246", """
            function evens(n: int): Iterable<int> { let i = 0; while (i < n) { i++; if (i % 2 == 1) { continue; } yield i; } }
            let t = "";
            foreach (const v in evens(7)) { t += v; }
            return t;
            """),
        ["i07_a_generator_is_walked_once"] = ("012", """
            function count(n: int): Iterable<int> { for (let i = 0; i < n; i++) { yield i; } }
            const g = count(3);
            let t = "";
            foreach (const v in g) { t += v; }
            foreach (const v in g) { t += v; }
            return t;
            """),
        ["i08_nothing_runs_until_it_is_walked"] = ("0 1 1", """
            let calls = 0;
            function g(): Iterable<int> { calls++; yield 1; }
            const it = g();
            const before = calls;
            let t = 0;
            foreach (const v in it) { t += v; }
            return "" + before + " " + calls + " " + t;
            """),
        ["i09_what_a_generator_throws_reaches_the_loop"] = ("1caught f", """
            let log = "";
            function bad(): Iterable<int> { try { yield 1; throw new InvalidOperationException("no"); } finally { log += "f"; } }
            let t = "";
            try { foreach (const v in bad()) { t += v; } } catch (InvalidOperationException e) { t += "caught"; }
            return t + " " + log;
            """),
        ["i10_a_generator_of_strings_over_a_closure"] = ("a1,b2,c3", """
            function labelled(xs: string[], tag: (i: int) => string): Iterable<string> { for (let i = 0; i < xs.length; i++) { yield xs[i] + tag(i); } }
            let t = "";
            foreach (const s in labelled(["a", "b", "c"], (i: int) => "" + (i + 1))) { t += (t.length > 0 ? "," : "") + s; }
            return t;
            """),
    };
}
