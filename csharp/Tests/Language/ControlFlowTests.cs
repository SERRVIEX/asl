namespace ASL.Tests.Language;

/// <summary>Control flow: if, while, do, for, foreach over arrays, lists, maps, sets, strings and iterators, nested break and continue, switch statements, switch expressions and their patterns, the conditional operators. Each case returns what it computed; it has to be exactly this.</summary>
public class ControlFlowTests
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
        ["if_else_chain"] = ("neg zero small big", """
            function kind(n: int): string { if (n < 0) { return "neg"; } else if (n == 0) { return "zero"; } else if (n < 10) { return "small"; } else { return "big"; } }
            return kind(-1) + " " + kind(0) + " " + kind(5) + " " + kind(50);
            """),
        ["if_without_braces"] = ("ab", """
            let t = "";
            if (true) t += "a";
            if (false) t += "x"; else t += "b";
            return t;
            """),
        ["while_and_do"] = ("10 1 3", """
            let i = 0;
            while (i < 10) { i++; }
            let once = 0;
            do { once++; } while (false);
            let n = 0;
            do { n++; } while (n < 3);
            return i + " " + once + " " + n;
            """),
        ["for_forms"] = ("0123 9876 0,2,4 15", """
            let a = "";
            for (let i = 0; i < 4; i++) { a += i; }
            let b = "";
            for (let i = 9; i > 5; i--) { b += i; }
            let c = "";
            for (let i = 0; i <= 4; i += 2) { c += (i > 0 ? "," : "") + i; }
            let s = 0;
            for (let i = 1; ; i++) { s += i; if (i == 5) { break; } }
            return a + " " + b + " " + c + " " + s;
            """),
        ["for_with_two_variables"] = ("0:9 1:8 2:7", """
            let t = "";
            for (let i = 0, j = 9; i < 3; i++, j--) { t += (i > 0 ? " " : "") + i + ":" + j; }
            return t;
            """),
        ["foreach_array_and_list"] = ("6 abc", """
            import { List } from System.Collections;
            let sum = 0;
            foreach (const n in [1, 2, 3]) { sum += n; }
            const words = new List<string>();
            words.add("a"); words.add("b"); words.add("c");
            let joined = "";
            foreach (const w in words) { joined += w; }
            return sum + " " + joined;
            """),
        ["foreach_map_pairs"] = ("a=1 b=2", """
            import { Map, List } from System.Collections;
            const m = new Map<string, int>();
            m.set("a", 1); m.set("b", 2);
            const parts = new List<string>();
            foreach (const [k, v] in m) { parts.add(k + "=" + v); }
            foreach (const pair in m) { if (pair.key == "zz") { parts.add("?"); } }
            parts.sort();
            return parts[0] + " " + parts[1];
            """),
        ["foreach_set_and_queue"] = ("3 6", """
            import { Set, Queue } from System.Collections;
            const s = new Set<int>();
            s.add(1); s.add(2); s.add(2); s.add(3);
            let count = 0;
            foreach (const x in s) { count++; }
            const q = new Queue<int>();
            q.enqueue(1); q.enqueue(2); q.enqueue(3);
            let total = 0;
            foreach (const x in q) { total += x; }
            return count + " " + total;
            """),
        ["foreach_string_chars"] = ("h-i-! 3", """
            let t = "";
            let n = 0;
            foreach (const c in "hi!") { t += (n > 0 ? "-" : "") + c; n++; }
            return t + " " + n;
            """),
        ["foreach_iterator"] = ("1,4,9,", """
            function squares(n: int): Iterable<int> { for (let i = 1; i <= n; i++) { yield i * i; } }
            let t = "";
            foreach (const s in squares(3)) { t += s + ","; }
            return t;
            """),
        ["foreach_empty_and_null_safe"] = ("0", """
            import { List } from System.Collections;
            let n = 0;
            foreach (const x in new int[0]) { n++; }
            foreach (const x in new List<int>()) { n++; }
            return "" + n;
            """),
        ["break_continue_nested"] = ("0,1 0,2 1,1 1,2 3", """
            let t = "";
            let found = 0;
            for (let i = 0; i < 3; i++) {
                if (i == 2) { break; }
                for (let j = 0; j < 4; j++) {
                    if (j == 0) { continue; }
                    if (j == 3) { break; }
                    t += (t.length > 0 ? " " : "") + i + "," + j;
                }
            }
            foreach (const x in [1, 2, 3, 4, 5]) { if (x % 2 == 0) { continue; } found++; }
            return t + " " + found;
            """),
        ["return_from_nested_loops"] = ("2,3", """
            function find(target: int): string {
                for (let i = 0; i < 5; i++) { for (let j = 0; j < 5; j++) { if (i * j == target) { return i + "," + j; } } }
                return "none";
            }
            return find(6);
            """),
        ["while_break_continue"] = ("13579", """
            let t = "";
            let i = 0;
            while (true) { i++; if (i > 9) { break; } if (i % 2 == 0) { continue; } t += i; }
            return t;
            """),
        ["switch_ints_strings_enums"] = ("one many default go stop", """
            enum Light { Red, Green }
            function num(n: int): string { switch (n) { case 1: return "one"; case 2: case 3: return "many"; default: return "default"; } }
            function light(l: Light): string { switch (l) { case Light.Green: return "go"; case Light.Red: return "stop"; } return "?"; }
            return num(1) + " " + num(3) + " " + num(9) + " " + light(Light.Green) + " " + light(Light.Red);
            """),
        ["switch_strings_and_break"] = ("A B none", """
            function grade(s: string): string {
                let said = "none";
                switch (s) {
                    case "a": said = "A"; break;
                    case "b": { said = "B"; break; }
                    default: break;
                }
                return said;
            }
            return grade("a") + " " + grade("b") + " " + grade("z");
            """),
        ["switch_in_loop_break_continue"] = ("1 3", """
            let t = "";
            for (let i = 0; i < 5; i++) {
                switch (i) { case 0: continue; case 2: continue; case 4: break; default: t += (t.length > 0 ? " " : "") + i; break; }
            }
            return t;
            """),
        ["switch_expression_relational"] = ("dead hurt fine boss", """
            function state(hp: int, boss: bool): string { return hp switch { <= 0 => "dead", < 30 => "hurt", _ when boss => "boss", _ => "fine" }; }
            return state(0, false) + " " + state(10, false) + " " + state(90, false) + " " + state(90, true);
            """),
        ["switch_expression_values_and_or"] = ("low low mid high", """
            function band(n: int): string { return n switch { 1 or 2 => "low", 3 => "mid", _ => "high" }; }
            return band(1) + " " + band(2) + " " + band(3) + " " + band(7);
            """),
        ["switch_expression_strings_enums"] = ("red! 2", """
            enum Mood { Calm, Angry, Sad }
            function colour(m: Mood): string { return m switch { Mood.Angry => "red!", Mood.Sad => "blue", _ => "grey" }; }
            function code(s: string): int { return s switch { "a" => 1, "b" => 2, _ => 0 }; }
            return colour(Mood.Angry) + " " + code("b");
            """),
        ["switch_expression_types"] = ("int:5 text:hi other", """
            function show(v: any): string { return v switch { int n => "int:" + n, string s => "text:" + s, _ => "other" }; }
            return show(5) + " " + show("hi") + " " + show(2.5);
            """),
        ["switch_expression_no_match_fault"] = ("caught", """
            function pick(n: int): string { return n switch { 1 => "one", 2 => "two" }; }
            try { const p = pick(9); return "no " + p; } catch (Exception e) { return "caught"; }
            """),
        ["is_patterns_in_if"] = ("int 7 text hi none", """
            function look(v: any): string {
                if (v is int n) { return "int " + n; }
                if (v is string s && s.length > 0) { return "text " + s; }
                return "none";
            }
            return look(7) + " " + look("hi") + " " + look(null);
            """),
        ["conditional_operators"] = ("b 5 x 7 3", """
            const a = 3;
            let maybe: string = null;
            let n: int? = null;
            let filled: string = null;
            filled ??= "x";
            const len = maybe?.length ?? 5;
            return (a > 2 ? "b" : "c") + " " + len + " " + filled + " " + (n ?? 7) + " " + (a < 0 ? -1 : a > 5 ? 1 : a);
            """),
        ["short_circuit"] = ("1 0", """
            let calls = 0;
            function hit(): bool { calls++; return true; }
            const x = false && hit();
            const y = true || hit();
            const z = true && hit();
            let misses = 0;
            const w = false && (misses++ > 0);
            return calls + " " + misses;
            """),
        ["loop_closures_capture_each_pass"] = ("0 1 2", """
            import { List } from System.Collections;
            const fs = new List<() => int>();
            foreach (const x in [0, 1, 2]) { fs.add(() => x); }
            return fs[0]() + " " + fs[1]() + " " + fs[2]();
            """),
        ["deep_nesting"] = ("27", """
            let n = 0;
            for (let a = 0; a < 3; a++) { for (let b = 0; b < 3; b++) { for (let c = 0; c < 3; c++) { if ((a + b + c) >= 0) { n++; } } } }
            return "" + n;
            """),
        ["async_and_iterator_loops"] = ("1,2,3 6", """
            function upTo(n: int): Iterable<int> { let i = 1; while (i <= n) { yield i; i++; } }
            async function sum(n: int): Promise<int> { let s = 0; for (let i = 1; i <= n; i++) { if (i == 2) { await Promise.resolve(0); continue; } s += i; } return s + 2; }
            async function main(): Promise<string> {
                let t = "";
                foreach (const v in upTo(3)) { t += (t.length > 0 ? "," : "") + v; }
                return t + " " + await sum(3);
            }
            return main();
            """),
        ["switch_type_pattern_with_guard"] = ("big:12 small:3 word:ab", """
            function size(v: any): string { return v switch { int n when n > 10 => "big:" + n, int n => "small:" + n, string s => "word:" + s, _ => "?" }; }
            return size(12) + " " + size(3) + " " + size("ab");
            """),
        ["foreach_string_in_async"] = ("a.b.c", """
            async function dotted(s: string): Promise<string> { let t = ""; foreach (const c in s) { await Promise.resolve(0); t += (t.length > 0 ? "." : "") + c; } return t; }
            return dotted("abc");
            """),
        ["null_assign_nullable_number"] = ("5 2", """
            let a: int? = null;
            a ??= 5;
            let b: int? = 2;
            b ??= 9;
            return a + " " + b;
            """),
        // A bool local set by a compare and read at a loop's head: the loop going round reads it again,
        // so the compare's write is kept even where the first test is lowered as compare-and-branch
        ["bool_flag_from_a_compare_steers_a_loop"] = ("3 3 [[x[[y[", """
            function count(at: int): int
            {
                let n = 0;
                let open = at >= 0;
                while (open)
                {
                    n = n + 1;
                    if (n == 3) { open = false; }
                }
                return n;
            }
            class Reader
            {
                chars: char[];
                at: int;
                log: string;
                Reader() { self.chars = [',', 'x', ',', 'y', '}']; self.at = 0; self.log = ""; }
                function peek(): char { return self.at < self.chars.length ? self.chars[self.at] : '#'; }
                function next(): char { const c = self.chars[self.at]; self.at = self.at + 1; return c; }
                function run(): string
                {
                    let open = self.peek() != '}';
                    while (open)
                    {
                        self.log = self.log + "[";
                        if (self.peek() == ',') { self.next(); }
                        else if (self.peek() == '}') { open = false; }
                        else { self.log = self.log + self.next(); }
                    }
                    return self.log;
                }
            }
            function counted(at: int): int
            {
                let n = 0;
                let open = at >= 0;
                while (open)
                {
                    n = n + 1;
                    if (n == 1) { at = at + 1; }
                    else if (n == 3) { open = false; }
                }
                return n;
            }
            return count(0) + " " + counted(0) + " " + new Reader().run();
            """),
    };

    private static readonly Dictionary<string, (string Says, string Source)> Errors = new()
    {
        ["error_break_outside_loop"] = ("'break' is only inside a loop or a switch", """
            function f() { break; }
            return 0;
            """),
        ["error_continue_outside_loop"] = ("'continue' is only inside a loop", """
            function f() { continue; }
            return 0;
            """),
        ["error_condition_not_bool"] = ("bool", """
            const n = 3;
            if (n) { }
            return 0;
            """),
        ["error_missing_return"] = ("not every path returns a value", """
            function f(n: int): int { if (n > 0) { return 1; } }
            return 0;
            """),
        ["error_switch_case_wrong_type"] = ("string", """
            const n = 3;
            switch (n) { case "a": break; }
            return 0;
            """),
        ["error_foreach_not_iterable"] = ("foreach", """
            const n = 3;
            foreach (const x in n) { }
            return 0;
            """),
    };
}
