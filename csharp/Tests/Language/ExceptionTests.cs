namespace ASL.Tests.Language;

/// <summary>Exceptions: throw, try, catch and finally in every combination, catch order by type, rethrow, causes, the script's own exception classes, run-time faults (division, null, index, cast, format, missing key, depth) as exceptions a script catches, and exceptions crossing closures, iterators, async functions and constructors. Each case returns what it computed; it has to be exactly this.</summary>
public class ExceptionTests
{
    public static TheoryData<string> Names => new([.. Cases.Keys]);

    public static TheoryData<string> Mistakes => new([.. Errors.Keys]);

    [Theory]
    [MemberData(nameof(Names))]
    public void EachCaseGivesItsAnswer(string name)
    {
        (string expected, string source) = Cases[name];
        using ASLScript script = ASLScript.Forge(source, new ASLOptions { FileName = name + ".asl" });
        Assert.Equal(expected, script.RunUntilSettled(script.Run())?.ToString());
    }

    [Theory]
    [MemberData(nameof(Mistakes))]
    public void EachMistakeIsACompileErrorSayingWhat(string name)
    {
        (string says, string source) = Errors[name];
        ASLCompileException failed = Assert.Throws<ASLCompileException>(() => ASLScript.Forge(source, new ASLOptions { FileName = name + ".asl" }));
        Assert.Contains(says, failed.Message, StringComparison.Ordinal);
    }

    internal static readonly Dictionary<string, (string Expected, string Source)> Cases = new()
    {
        ["dynamic_index_fault_leaves_the_delegate"] = ("caught caught caught", """
            class Plain { public value = 3; }
            function attempt(work: Func<string>): string {
                try { return work(); } catch (Exception e) { return "caught"; }
            }
            const value: any = new Plain();
            const missing: any = null;
            const items: any = [1];
            return attempt(() => "" + value[0]) + " " + attempt(() => "" + missing[0])
                + " " + attempt(() => { items[5] = 9; return "missed"; });
            """),
        ["throw_and_catch"] = ("caught: boom", """
            try { throw new Exception("boom"); }
            catch (Exception e) { return "caught: " + e.message(); }
            """),
        ["catch_order_by_type"] = ("format arg base", """
            function kind(n: int): string {
                try {
                    if (n == 0) { throw new FormatException("f"); }
                    if (n == 1) { throw new ArgumentException("a"); }
                    throw new Exception("e");
                }
                catch (FormatException e) { return "format"; }
                catch (ArgumentException e) { return "arg"; }
                catch (Exception e) { return "base"; }
            }
            return kind(0) + " " + kind(1) + " " + kind(2);
            """),
        ["base_catches_derived"] = ("out of range caught as argument", """
            try { throw new OutOfRangeException("x"); }
            catch (ArgumentException e) { return "out of range caught as argument"; }
            """),
        ["uncaught_type_goes_outward"] = ("outer:io", """
            try {
                try { throw new IOException("io"); }
                catch (FormatException e) { return "inner"; }
            }
            catch (IOException e) { return "outer:" + e.message(); }
            """),
        ["finally_always_runs"] = ("t,f | t,c,f | t,f,ret", """
            let a = "";
            try { a += "t"; } finally { a += ",f"; }
            let b = "";
            try { b += "t"; throw new Exception("x"); } catch (Exception e) { b += ",c"; } finally { b += ",f"; }
            let c = "";
            function f(): string { try { c += "t"; return "ret"; } finally { c += ",f"; } }
            const r = f();
            return a + " | " + b + " | " + c + "," + r;
            """),
        ["finally_on_break_and_continue"] = ("0f1f2ff|0f2f", """
            let a = "";
            for (let i = 0; i < 5; i++) { try { if (i == 3) { break; } a += i; } finally { a += "f"; } }
            let b = "";
            for (let i = 0; i < 3; i++) { try { if (i == 1) { continue; } b += i; } finally { if (i != 1) { b += "f"; } } }
            return a + "|" + b;
            """),
        ["finally_when_nothing_catches"] = ("finally ran, then caught outside", """
            let said = "";
            try {
                try { throw new Exception("x"); }
                finally { said = "finally ran"; }
            }
            catch (Exception e) { said += ", then caught outside"; }
            return said;
            """),
        ["rethrow"] = ("inner saw it, outer got: again", """
            let said = "";
            try {
                try { throw new InvalidOperationException("again"); }
                catch (InvalidOperationException e) { said = "inner saw it"; throw; }
            }
            catch (InvalidOperationException e) { said += ", outer got: " + e.message(); }
            return said;
            """),
        ["throw_new_from_catch_with_cause"] = ("Save failed <- disk full", """
            class SaveFailed extends Exception { public SaveFailed(m: string) { super(m); } }
            try {
                try { throw new IOException("disk full"); }
                catch (IOException e) { throw new SaveFailed("Save failed").because(e); }
            }
            catch (SaveFailed e) { return e.message() + " <- " + e.cause().message(); }
            """),
        ["own_exception_class_fields"] = ("NotEnoughGold: need 5 have 2 (missing 3)", """
            class NotEnoughGold extends Exception {
                public need: int; public have: int;
                public NotEnoughGold(need: int, have: int) { super("need " + need + " have " + have); self.need = need; self.have = have; }
            }
            try { throw new NotEnoughGold(5, 2); }
            catch (NotEnoughGold e) { return e.getType().name + ": " + e.message() + " (missing " + (e.need - e.have) + ")"; }
            """),
        ["own_exception_hierarchy"] = ("game game:quest", """
            class GameError extends Exception { public GameError(m: string) { super(m); } }
            class QuestError extends GameError { public QuestError(m: string) { super(m); } }
            let t = "";
            try { throw new QuestError("q"); } catch (GameError e) { t += "game"; }
            try { throw new QuestError("quest"); } catch (QuestError e) { t += " game:" + e.message(); } catch (GameError e) { t += " wrong"; }
            return t;
            """),
        ["catch_without_name_and_bare"] = ("typed bare", """
            let t = "";
            try { throw new FormatException("x"); } catch (FormatException) { t += "typed"; }
            try { throw new Exception("y"); } catch { t += " bare"; }
            return t;
            """),
        ["exception_to_string"] = ("InvalidOperationException: nope", """
            try { throw new InvalidOperationException("nope"); }
            catch (Exception e) { return e.toString(); }
            """),
        ["nested_try_in_finally"] = ("a b c", """
            let t = "";
            try { t += "a"; }
            finally {
                try { throw new Exception("inside finally"); }
                catch (Exception e) { t += " b"; }
                t += " c";
            }
            return t;
            """),
        ["exception_in_constructor"] = ("bad: hp below zero", """
            class Mob { public hp: int; public Mob(hp: int) { if (hp < 0) { throw new ArgumentException("hp below zero"); } self.hp = hp; } }
            try { const m = new Mob(-1); return "made"; }
            catch (ArgumentException e) { return "bad: " + e.message(); }
            """),
        ["exception_through_calls"] = ("deep:3", """
            function a(n: int): int { if (n == 0) { throw new Exception("deep"); } return a(n - 1) + 1; }
            try { a(3); return "no"; } catch (Exception e) { return e.message() + ":3"; }
            """),
        ["fault_divide_by_zero"] = ("DivideByZeroException 0", """
            let t = "";
            const zero = 0;
            try { const x = 5 / zero; t = "no"; } catch (DivideByZeroException e) { t = "DivideByZeroException"; }
            let r = 1;
            try { r = 5 % zero; } catch (DivideByZeroException e) { r = 0; }
            return t + " " + r;
            """),
        ["fault_double_division_is_not"] = ("no fault: true", """
            const zero = 0.0;
            return "no fault: " + ((1.0 / zero) > 1000000.0);
            """),
        ["fault_null"] = ("NullReferenceException", """
            class P { public n = 1; public function get(): int { return self.n; } }
            let p: P = null;
            try { const v = p.get(); return "no"; } catch (NullReferenceException e) { return "NullReferenceException"; }
            """),
        ["fault_null_field"] = ("null field", """
            class P { public n = 1; }
            let p: P = null;
            try { const v = p.n; return "no"; } catch (NullReferenceException e) { return "null field"; }
            """),
        ["fault_index"] = ("array list", """
            import { List } from System.Collections;
            let t = "";
            const xs = [1, 2, 3];
            try { const v = xs[5]; t = "no"; } catch (Exception e) { t = "array"; }
            const list = new List<int>();
            try { const v = list[0]; t += " no"; } catch (Exception e) { t += " list"; }
            return t;
            """),
        ["fault_negative_index"] = ("negative", """
            const xs = [1, 2, 3];
            const i = -1;
            try { const v = xs[i]; return "no " + v; } catch (Exception e) { return "negative"; }
            """),
        ["fault_cast"] = ("InvalidCastException", """
            const thing: any = "text";
            try { const n = (int)thing; return "no"; } catch (InvalidCastException e) { return "InvalidCastException"; }
            """),
        ["fault_format"] = ("FormatException", """
            try { const n = int.parse("12x"); return "no"; } catch (FormatException e) { return "FormatException"; }
            """),
        ["fault_missing_key"] = ("missing", """
            import { Map } from System.Collections;
            const m = new Map<string, int>();
            try { const v = m.get("none"); return "no"; } catch (Exception e) { return "missing"; }
            """),
        ["fault_stack_overflow"] = ("too deep", """
            function forever(n: int): int { return forever(n + 1) + 1; }
            try { forever(0); return "no"; } catch (StackOverflowException e) { return "too deep"; }
            """),
        ["fault_new_array_negative"] = ("negative length", """
            const n = -1;
            try { const xs = new int[n]; return "no"; } catch (Exception e) { return "negative length"; }
            """),
        ["fault_then_script_goes_on"] = ("1 2 3", """
            let t = "";
            for (let i = 1; i <= 3; i++) { try { if (i == 2) { const z = 0; const x = 1 / z; } } catch (Exception e) { } t += (t.length > 0 ? " " : "") + i; }
            return t;
            """),
        ["through_a_closure"] = ("from lambda", """
            const f: () => void = () => { throw new Exception("from lambda"); };
            try { f(); return "no"; } catch (Exception e) { return e.message(); }
            """),
        ["through_list_callback"] = ("callback threw at 2", """
            import { List } from System.Collections;
            const list = new List<int>();
            list.add(1); list.add(2); list.add(3);
            try { list.forEach(x => { if (x == 2) { throw new Exception("callback threw at " + x); } }); return "no"; }
            catch (Exception e) { return e.message(); }
            """),
        ["through_an_iterator"] = ("1,2,stopped: three", """
            function items(): Iterable<int> { yield 1; yield 2; throw new Exception("three"); }
            let t = "";
            try { foreach (const x in items()) { t += x + ","; } } catch (Exception e) { t += "stopped: " + e.message(); }
            return t;
            """),
        ["iterator_catches_its_own"] = ("1,99,3,", """
            function items(): Iterable<int> { for (let i = 1; i <= 3; i++) { try { if (i == 2) { throw new Exception("x"); } yield i; } catch (Exception e) { yield 99; } } }
            let t = "";
            foreach (const x in items()) { t += x + ","; }
            return t;
            """),
        ["through_async"] = ("async: no", """
            async function fails(): Promise<int> { await Promise.resolve(0); throw new InvalidOperationException("no"); }
            async function main(): Promise<string> { try { await fails(); return "yes"; } catch (InvalidOperationException e) { return "async: " + e.message(); } }
            return main();
            """),
        ["async_finally_after_await"] = ("try,finally,caught", """
            let t = "";
            async function work(): Promise<void> { try { t += "try"; await Promise.delay(1); throw new Exception("x"); } finally { t += ",finally"; } }
            async function main(): Promise<string> { try { await work(); } catch (Exception e) { t += ",caught"; } return t; }
            return main();
            """),
        ["assert_fails"] = ("AssertionFailed: hp must be positive", """
            import { Debug } from System.Diagnostics;
            try { Debug.assert(false, "hp must be positive"); return "no"; }
            catch (Exception e) { return e.getType().name + ": " + e.message(); }
            """),
        ["finally_nested_on_return"] = ("inner,outer r", """
            let t = "";
            function f(): string { try { try { return "r"; } finally { t += "inner"; } } finally { t += ",outer"; } }
            const r = f();
            return t + " " + r;
            """),
        ["finally_return_value_taken_first"] = ("1 2", """
            let n = 1;
            function f(): int { try { return n; } finally { n = 2; } }
            const got = f();
            return got + " " + n;
            """),
        ["finally_break_out_of_nested_tries"] = ("a,b,c|after", """
            let t = "";
            while (true) {
                try { try { t += "a"; break; } finally { t += ",b"; } } finally { t += ",c"; }
            }
            return t + "|after";
            """),
        ["finally_continue_in_while"] = ("1f2f3f", """
            let t = "";
            let i = 0;
            while (i < 3) { i++; try { t += i; continue; } finally { t += "f"; } }
            return t;
            """),
        ["finally_only_inner_loop_on_break"] = ("x,in|out", """
            let t = "";
            try {
                for (let i = 0; i < 3; i++) { try { t += "x"; break; } finally { t += ",in"; } }
            } finally { t += "|out"; }
            return t;
            """),
        ["finally_in_async_early_return"] = ("cleanup done", """
            let log = "";
            async function f(): Promise<string> { try { await Promise.delay(1); return "done"; } finally { log = "cleanup"; } }
            async function main(): Promise<string> { const r = await f(); return log + " " + r; }
            return main();
            """),
        ["finally_in_iterator_yield_break"] = ("1,closed", """
            let t = "";
            function items(): Iterable<int> { try { yield 1; yield break; } finally { t += "closed"; } }
            foreach (const x in items()) { t += x + ","; }
            return t;
            """),
        ["finally_throwing_replaces"] = ("from finally", """
            try {
                try { throw new Exception("from try"); }
                finally { throw new Exception("from finally"); }
            }
            catch (Exception e) { return e.message(); }
            """),
        ["return_from_catch_runs_finally"] = ("caught,finally c", """
            let t = "";
            function f(): string { try { throw new Exception("x"); } catch (Exception e) { t += "caught"; return "c"; } finally { t += ",finally"; } }
            const r = f();
            return t + " " + r;
            """),
    };

    private static readonly Dictionary<string, (string Says, string Source)> Errors = new()
    {
        ["error_throw_not_exception"] = ("exception", """
            throw "text";
            """),
        ["error_catch_not_exception"] = ("exception", """
            try { } catch (int e) { }
            return 0;
            """),
        ["error_rethrow_outside_catch"] = ("throw", """
            function f() { throw; }
            return 0;
            """),
        ["error_unknown_exception_type"] = ("Nope", """
            try { } catch (NopeException e) { }
            return 0;
            """),
    };
}
