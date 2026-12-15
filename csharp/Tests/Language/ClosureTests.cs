namespace ASL.Tests.Language;

/// <summary>Closures every way they are written: captured in each kind of loop, nested, over <c>self</c>, calling
/// themselves, sharing a variable, and outliving the frame that made them. Each case returns what it computed.</summary>
public class ClosureTests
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
        ["l18_nested_self_keeps_the_original_instance"] = ("1.5", """
            class Mover {
                private onUpdate: (value: double) => void;
                public later: () => void;
                public function start(onUpdate: (value: double) => void) {
                    self.onUpdate = onUpdate;
                    const go = () => { self.later = () => { self.update(); }; };
                    go();
                }
                private function update() { self.onUpdate(1.5); }
            }
            let got = "";
            const m = new Mover();
            m.start((v: double) => { got = got + v; });
            m.later();
            return got;
            """),
        ["l19_nested_self_survives_deferred_calls_and_collection"] = ("a1.5b2.5", """
            class Mover<T> {
                private label: T;
                private onUpdate: (value: string) => void;
                public later: () => void;
                public Mover(label: T) { self.label = label; }
                public function start(onUpdate: (value: string) => void, value: double): () => void {
                    self.onUpdate = onUpdate;
                    return () => { const go = () => { self.later = () => { self.update(value); }; }; go(); };
                }
                private function update(value: double) { self.onUpdate("" + self.label + value); }
            }
            let got = "";
            const a = new Mover<string>("a");
            const b = new Mover<string>("b");
            const first = a.start((v: string) => { got += v; }, 1.5);
            const second = b.start((v: string) => { got += v; }, 2.5);
            queueMicrotask(() => {
                first();
                second();
                for (let i = 0; i < 300; i++) { const garbage = new string[20]; }
                a.later();
                b.later();
            });
            return Promise.resolve(0).then(n => got);
            """),
        ["l20_a_function_may_take_fewer_parameters_than_it_is_passed"] = ("ab3.0c9.0b5.0 36 5 3 one1 two3 zero1 unary5", """
            type Ev = { nativeEvent: { pageX: double }, timestamp: double };
            type H = (event: Ev) => void;
            function pick(f: (a: int) => int): string { return "one" + f(1); }
            function pick(f: (a: int, b: int) => int): string { return "two" + f(1, 2); }
            function none(f: () => int): string { return "zero" + f(); }
            function none(f: (a: int) => int): string { return "unary" + f(5); }
            let seen = "";
            const a: H = () => { seen += "a"; };
            const b: H = e => { seen += "b" + e.nativeEvent.pageX; };
            const c: H = (e: Ev) => { seen += "c" + e.timestamp; };
            const ev: Ev = { nativeEvent: { pageX: 3.0 }, timestamp: 9.0 };
            a(ev); b(ev); c(ev);
            const held: any = b;
            held(JSON.parse("{\"nativeEvent\":{\"pageX\":5},\"timestamp\":1}"));
            const xs = [1, 2, 3];
            const doubled = xs.map(x => x * 2);
            return seen + " " + doubled.length + doubled[2] + " " + xs.map((x, i) => x + i)[2] + " " + xs.filter(() => true).length
                + " " + pick(n => n) + " " + pick((n, m) => n + m) + " " + none(() => 1) + " " + none(n => n);
            """),
        ["l01_for_let_is_each_iterations_own"] = ("012", """
            import { List } from System.Collections;
            const fs = new List<() => int>();
            for (let i = 0; i < 3; i++) { fs.add(() => i); }
            let t = "";
            foreach (const f in fs) { t += f(); }
            return t;
            """),
        ["l02_foreach_const_is_each_items_own"] = ("abc", """
            import { List } from System.Collections;
            const fs = new List<() => string>();
            foreach (const s in ["a", "b", "c"]) { fs.add(() => s); }
            let t = "";
            foreach (const f in fs) { t += f(); }
            return t;
            """),
        ["l03_while_over_one_variable_shares_it"] = ("333 012", """
            import { List } from System.Collections;
            const shared = new List<() => int>();
            const own = new List<() => int>();
            let j = 0;
            while (j < 3) { const k = j; shared.add(() => j); own.add(() => k); j++; }
            let a = "";
            let b = "";
            foreach (const f in shared) { a += f(); }
            foreach (const f in own) { b += f(); }
            return a + " " + b;
            """),
        ["l04_nested_closures"] = ("6 106", """
            function adder(a: int): (b: int) => (c: int) => int { return (b: int) => (c: int) => a + b + c; }
            const plus100 = adder(100);
            return "" + adder(1)(2)(3) + " " + plus100(4)(2);
            """),
        ["l05_closures_share_their_variable"] = ("2 1 3", """
            type Counter = { inc: () => int, get: () => int };
            function counter(): Counter { let n = 0; return { inc: () => ++n, get: () => n }; }
            const c = counter();
            c.inc();
            c.inc();
            const d = counter();
            d.inc();
            const third = c.inc();
            return "" + (third - 1) + " " + d.get() + " " + c.get();
            """),
        ["l06_a_closure_over_self"] = ("2 7", """
            class Tally
            {
                public n = 0;
                public function maker(): () => void { return () => { self.n++; }; }
                public function adder(by: int): (x: int) => int { return (x: int) => x + by + self.n; }
            }
            const t = new Tally();
            const inc = t.maker();
            inc();
            inc();
            return "" + t.n + " " + t.adder(3)(2);
            """),
        ["l07_a_closure_calling_itself"] = ("120 55", """
            let fact: (n: int) => int = null;
            fact = (n: int) => n <= 1 ? 1 : n * fact(n - 1);
            function fibber(): (n: int) => int { let fib: (n: int) => int = null; fib = (n: int) => n < 2 ? n : fib(n - 1) + fib(n - 2); return fib; }
            return "" + fact(5) + " " + fibber()(10);
            """),
        ["l08_a_write_after_the_closure_is_seen"] = ("50 7", """
            let x = 1;
            const g = () => x * 10;
            x = 5;
            let y = 0;
            const set = (v: int) => { y = v; };
            set(7);
            return "" + g() + " " + y;
            """),
        ["l09_closures_outlive_the_frame_that_made_them"] = ("1000 3890", """
            import { List } from System.Collections;
            function make(i: int): () => int { const text = "x" + i; return () => text.length; }
            const fs = new List<() => int>();
            for (let i = 0; i < 1000; i++) { fs.add(make(i)); }
            let garbage = 0;
            for (let i = 0; i < 5000; i++) { garbage += ("g" + i).length; }
            let sum = 0;
            foreach (const f in fs) { sum += f(); }
            return "" + fs.count() + " " + sum;
            """),
        ["l10_nested_loops_capture_both"] = ("00 01 10 11", """
            import { List } from System.Collections;
            const fs = new List<() => string>();
            for (let i = 0; i < 2; i++) { for (let j = 0; j < 2; j++) { fs.add(() => "" + i + j); } }
            let t = "";
            foreach (const f in fs) { t += (t.length > 0 ? " " : "") + f(); }
            return t;
            """),
    };
}
