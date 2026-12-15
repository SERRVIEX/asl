namespace ASL.Tests.Language;

/// <summary>Functions every way they are written: defaults, rest and ref parameters, props, overloads by count and
/// by type, generic functions and classes, function values and closures, function types written in place, async
/// functions (generic too) and iterators. Each case returns what it computed; it has to be exactly this.</summary>
public class FunctionTests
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

    [Fact]
    public void AnOverrideOfAPlainMethodIsAnError()
    {
        ASLCompileException failed = Assert.Throws<ASLCompileException>(() => ASLScript.Forge("""
            class A { public function hit(): int { return 1; } }
            class B extends A { public override function hit(): int { return 2; } }
            return 0;
            """));
        Assert.Contains("'hit' overrides 'A.hit', which is not virtual", failed.Message, StringComparison.Ordinal);
    }

    [Fact]
    public void AnOverrideOfNothingIsAnError()
    {
        ASLCompileException failed = Assert.Throws<ASLCompileException>(() => ASLScript.Forge("""
            class A { public override function nothing(): int { return 1; } }
            return 0;
            """));
        Assert.Contains("'nothing' overrides nothing", failed.Message, StringComparison.Ordinal);
    }

    [Fact]
    public void AnAsyncFunctionWrittenInPlaceGivesBackItsPromise()
    {
        using ASLScript script = ASLScript.Forge("""
            const f = async () => { await Promise.resolve(0); return 4; };
            return f();
            """);
        Assert.Equal(4, script.RunUntilSettled(script.Run()));
    }

    [Fact]
    public void FunctionsDeclaredInsideOthersSeeTheirLocalsAndCallThemselves()
    {
        using ASLScript script = ASLScript.Forge("""
            async function slow(v: int): Promise<int> { await Promise.delay(1); return v; }
            function outer(n: int): string {
                let count = 0;
                function bump(by: int): int { count += by; return count; }
                bump(n); bump(2);
                function fact(k: int): int { return k <= 1 ? 1 : k * fact(k - 1); }
                function isEven(k: int): bool { return k == 0 ? true : !isEven(k - 1); }
                function hello() { count += 100; }
                hello();
                const f = (x: int): string => $"<{x}>";
                const g = (x: int): double => x;
                const h = (x: int): int? => x > 0 ? x : null;
                return $"{count} {fact(5)} {f(3)} {isEven(4)} {g(3) / 2} {h(-1) ?? 9}";
            }
            async function main(): Promise<string> {
                async function load(k: int): Promise<int> { return k + await slow(1); }
                async function down(k: int): Promise<int> { return k == 0 ? 0 : 1 + await down(k - 1); }
                return outer(3) + " " + (await load(4)) + " " + (await down(3));
            }
            return main();
            """);
        Assert.Equal("105 120 <3> true 1.5 9 5 3", script.RunUntilSettled(script.Run()));
    }

    [Theory]
    [InlineData("function f(): int { function down(k: int) { return k == 0 ? 0 : down(k - 1); } return down(2); } return f();")]
    [InlineData("function f(): int { const g = (x: int): string => x; return 0; } return f();")]
    [InlineData("function f(): int { const g = async (x: int): int => x; return 0; } return f();")]
    [InlineData("function f(): int { function g<T>(x: T): T { return x; } return 0; } return f();")]
    public void FunctionsDeclaredInsideOthersAreChecked(string source)
        => Assert.Throws<ASLCompileException>(() => ASLScript.Forge(source));

    internal static readonly Dictionary<string, (string Expected, string Source)> Cases = new()
    {
        ["r05_extern_function_values_in_coalescing_expressions"] = ("0.25 0.75 0.5 0.25 0.25", """
            import { Easing, EasingFunction } from React.Native;
            type Config = { easing?: EasingFunction };
            const c: Config = {};
            const e = c.easing ?? Easing.linear;
            const filled: Config = { easing: (n: double) => 1.0 - n };
            const kept = filled.easing ?? Easing.linear;
            const held: any = e;
            const fallback = c.easing ?? (n: double) => n * 2;
            const empty = null ?? Easing.linear;
            return e(0.25) + " " + kept(0.25) + " " + fallback(0.25) + " " + held(0.25) + " " + empty(0.25);
            """),
        ["r01_any_prefers_a_value_over_an_updater"] = ("4.5 text 7.0", """
            class State<T> {
                public type Updater = (current: T) => T;
                public value: T;
                public State(value: T) { self.value = value; }
                public function set(change: Updater) { self.value = change(self.value); }
                public function set(next: T) { self.value = next; }
            }
            const number = new State<double>(0);
            const text = new State<string>("");
            const e: any = { x: 4.5, text: "text" };
            number.set(e.x);
            text.set(e.text);
            const first = number.value;
            number.set(x => x + 2.5);
            return first + " " + text.value + " " + number.value;
            """),
        ["r02_overloads_check_typed_arrow_results"] = ("sync:5 async:6 sync:7", """
            type Reducer<S, P> = (state: S, action: P) => S;
            type AsyncReducer<S, P> = (state: S, action: P) => Promise<S>;
            function useAction<S, P>(action: AsyncReducer<S, P>, state: S, payload: P): string { return "async:6"; }
            function useAction<S, P>(action: Reducer<S, P>, state: S, payload: P): string { return "sync:" + action(state, payload); }
            return useAction<int, int>((t: int, a: int) => t + a, 2, 3) + " "
                + useAction<int, int>((t: int, a: int) => Promise.resolve(t + a), 2, 4) + " "
                + useAction<int, int>((t: int, a: int) => { if (a > 0) { return t + a; } return t; }, 3, 4);
            """),
        ["r03_function_aliases_are_structural"] = ("2 7 9 11", """
            type Effect = () => void;
            type Transform<T> = (value: T) => T;
            type Other = (n: int) => int;
            let calls = 0;
            const inferred = () => { calls++; };
            const effect: Effect = inferred;
            function run(effect: Effect) { effect(); }
            run(inferred);
            effect();
            const transform: Transform<int> = (x: int) => x + 1;
            const other: Other = transform;
            const back: Transform<int> = other;
            const held: any = back;
            const again: Other = held;
            return calls + " " + other(6) + " " + back(8) + " " + again(10);
            """),
        ["r04_function_conversion_adapts_parameters_and_results"] = ("5.0 6.0 1", """
            type Wide = (value: double) => int;
            type Narrow = (value: int) => double;
            const wide: Wide = (value: double) => (int)value + 1;
            const narrow: Narrow = wide;
            const held: any = narrow;
            const again: Narrow = held;
            let count = 0;
            const returning = () => { count++; return 7; };
            const effect: Action = returning;
            effect();
            return narrow(4) + " " + again(5) + " " + count;
            """),
        ["a01_defaults"] = ("hi ann! hi bob?", """
            function greet(name: string, mark = "!"): string { return "hi " + name + mark; }
            return greet("ann") + " " + greet("bob", "?");
            """),
        ["a02_optional"] = ("none x", """
            function label(text?: string): string { return text ?? "none"; }
            return label() + " " + label("x");
            """),
        ["a03_rest"] = ("0 6 10", """
            function sum(...values: int[]): int { let s = 0; foreach (const v in values) { s += v; } return s; }
            return sum() + " " + sum(1, 2, 3) + " " + sum(10);
            """),
        ["a04_ref_out"] = ("1 6", """
            function fill(out a: int, ref b: int) { a = 1; b = b * 2; }
            let a = 0;
            let b = 3;
            fill(out a, ref b);
            return a + " " + b;
            """),
        ["a05_recursion"] = ("120 832040", """
            function fact(n: int): long { return n <= 1 ? 1 : n * fact(n - 1); }
            function fib(n: int): int { return n < 2 ? n : fib(n - 1) + fib(n - 2); }
            return fact(5) + " " + fib(30);
            """),
        ["a06_inferred_return"] = ("6 text 2.5", """
            function three() { return 6; }
            function word() { return "text"; }
            function half(x: double) { return x / 2; }
            return three() + " " + word() + " " + half(5);
            """),
        ["a07_props"] = ("a:3 b:5", """
            type CardProps = { label: string, width?: int };
            function card({ label, width = 3 }: CardProps): string { return label + ":" + width; }
            return card({ label: "a" }) + " " + card({ width: 5, label: "b" });
            """),
        ["a08_shape_param"] = ("rat lv1 orc lv5 2", """
            type Spawn = { mob: string, level?: int };
            function spawn(s: Spawn): string { return s.mob + " lv" + (s.level ?? 1); }
            function count(all: Spawn[]): int { return all.length; }
            const orc: Spawn = { mob: "orc" };
            return spawn({ mob: "rat" }) + " " + spawn({ ...orc, level: 5 }) + " " + count([{ mob: "a" }, { mob: "b" }]);
            """),
        ["b01_overload_arity"] = ("one two three", """
            function f(a: int): string { return "one"; }
            function f(a: int, b: int): string { return "two"; }
            function f(a: int, b: int, c: int): string { return "three"; }
            return f(1) + " " + f(1, 2) + " " + f(1, 2, 3);
            """),
        ["b02_overload_types"] = ("int string double bool", """
            function kind(v: int): string { return "int"; }
            function kind(v: string): string { return "string"; }
            function kind(v: double): string { return "double"; }
            function kind(v: bool): string { return "bool"; }
            return kind(1) + " " + kind("x") + " " + kind(1.5) + " " + kind(true);
            """),
        ["b03_overload_classes"] = ("animal dog animal", """
            class Animal { }
            class Dog extends Animal { }
            class Cat extends Animal { }
            function who(a: Animal): string { return "animal"; }
            function who(d: Dog): string { return "dog"; }
            return who(new Animal()) + " " + who(new Dog()) + " " + who(new Cat());
            """),
        ["b04_overload_widening"] = ("long double", """
            function n(v: long): string { return "long"; }
            function n(v: double): string { return "double"; }
            const i = 5;
            return n(i) + " " + n(2.5);
            """),
        ["b05_overload_methods"] = ("i:1 s:a i+s:2b", """
            class P {
                public function put(v: int): string { return "i:" + v; }
                public function put(v: string): string { return "s:" + v; }
                public function put(v: int, w: string): string { return "i+s:" + v + w; }
            }
            const p = new P();
            return p.put(1) + " " + p.put("a") + " " + p.put(2, "b");
            """),
        ["b06_overload_static_and_ctor"] = ("0,0 3,0 3,4", """
            class Point {
                public x: int; public y: int;
                public Point() { }
                public Point(x: int) { self.x = x; }
                public Point(x: int, y: int) { self.x = x; self.y = y; }
                public function text(): string { return self.x + "," + self.y; }
            }
            return new Point().text() + " " + new Point(3).text() + " " + new Point(3, 4).text();
            """),
        ["c01_generic_inferred"] = ("5 x true", """
            function same<T>(v: T): T { return v; }
            return same(5) + " " + same("x") + " " + same(true);
            """),
        ["c02_generic_explicit"] = ("3 ab", """
            function pair<A, B>(a: A, b: B): string { return "" + a + b; }
            function first<T>(items: T[]): T { return items[0]; }
            return first<int>([3, 4]) + " " + pair<string, string>("a", "b");
            """),
        ["c03_generic_func_param"] = ("2,4,6 1,2,3", """
            import { List } from System.Collections;
            function map<T, R>(items: T[], f: Func<T, R>): List<R> {
                const made = new List<R>();
                foreach (const x in items) { made.add(f(x)); }
                return made;
            }
            function join<T>(items: List<T>): string { let s = ""; for (let i = 0; i < items.count(); i++) { s += (i > 0 ? "," : "") + items[i]; } return s; }
            return join(map([1, 2, 3], x => x * 2)) + " " + join(map(["a", "bb", "ccc"], s => s.length));
            """),
        ["c04_generic_constraint"] = ("rex woof tom meow", """
            class Animal { public name: string; public Animal(n: string) { self.name = n; } public virtual function sound(): string { return "?"; } }
            class Dog extends Animal { public Dog(n: string) { super(n); } public override function sound(): string { return "woof"; } }
            class Cat extends Animal { public Cat(n: string) { super(n); } public override function sound(): string { return "meow"; } }
            function speak<T extends Animal>(a: T): string { return a.name + " " + a.sound(); }
            return speak(new Dog("rex")) + " " + speak(new Cat("tom"));
            """),
        ["c05_generic_class"] = ("7 hi 2", """
            class Box<T> {
                public value: T;
                public Box(v: T) { self.value = v; }
                public function get(): T { return self.value; }
                public static function of(v: T): Box<T> { return new Box<T>(v); }
                public function map<R>(f: Func<T, R>): Box<R> { return new Box<R>(f(self.value)); }
            }
            return new Box<int>(7).get() + " " + Box<string>.of("hi").get() + " " + new Box<string>("ab").map(s => s.length).get();
            """),
        ["c06_generic_recursion"] = ("3", """
            function depth<T>(items: T[], n: int): int { return n == 0 ? 0 : 1 + depth(items, n - 1); }
            return "" + depth([1], 3);
            """),
        ["c07_generic_struct_values"] = ("1.5 9", """
            function biggest<T>(a: T, b: T, more: Func<T, T, bool>): T { return more(a, b) ? a : b; }
            return biggest(1.5, 0.5, (a, b) => a > b) + " " + biggest(2, 9, (a, b) => a > b);
            """),
        ["c08_struct_through_its_constraint"] = ("true 8 1 true P5 true true 1 true", """
            import { List, Queue } from System.Collections;
            struct P implements IEquatable<P>, IComparable<P>
            {
                public x: int;
                public P(x: int) { self.x = x; }
                public function equals(other: P): bool { return self.x % 10 == other.x % 10; }
                public function compareTo(other: P): int { return (self.x % 10) - (other.x % 10); }
                public override function toString(): string { return "P" + self.x; }
            }
            function same<T extends IEquatable<T>>(a: T, b: T): bool { return a.equals(b); }
            function order<T extends IComparable<T>>(a: T, b: T): int { return a.compareTo(b); }
            function find<T extends IEquatable<T>>(xs: T[], v: T): int { for (let i = 0; i < xs.length; i++) { if (xs[i].equals(v)) { return i; } } return -1; }
            function show<T>(a: T): string { return a.toString(); }
            function plain<T>(a: T, b: T): bool { return a.equals(b); }
            const l = new List<P>();
            l.add(new P(1));
            l.add(new P(22));
            const q = new Queue<P>();
            q.enqueue(new P(4));
            return "" + same(new P(3), new P(13)) + " " + order(new P(19), new P(1)) + " " + find([new P(1), new P(22)], new P(2))
                + " " + same(4, 4) + " " + show(new P(5)) + " " + plain(new P(7), new P(17)) + " " + l.contains(new P(12))
                + " " + l.indexOf(new P(32)) + " " + q.contains(new P(14));
            """),
        ["c09_methods_called_on_an_any"] = ("HELLO ell true woof ... 8 42 rex HI THERE [an int has no method 'fetch' taking 1 argument] 3", """
            class Animal { public name = "a"; public virtual function speak(): string { return "..."; } public function rename(n: string) { self.name = n; } }
            class Dog extends Animal { public override function speak(): string { return "woof"; } public function fetch(times: int): int { return times * 2; } }
            struct P { public x: int; public P(x: int) { self.x = x; } public function twice(): int { return self.x * 2; } }
            const t: any = "Hello";
            const d: any = new Dog();
            const a: any = new Animal();
            const p: any = new P(21);
            const n: any = 5;
            let missing = "";
            try { n.fetch(1); } catch (InvalidOperationException e) { missing = e.message(); }
            d.rename("rex");
            const parsed: any = JSON.parse("{\"label\": \"hi there\"}");
            const times: any = 4;
            return t.toUpper() + " " + t.substring(1, 3) + " " + t.startsWith("He") + " " + d.speak() + " " + a.speak() + " " + d.fetch(times)
                + " " + p.twice() + " " + d.name + " " + parsed.label.toUpper() + " [" + missing + "] " + t.split("l").length;
            """),
        ["c10_methods_called_on_an_any_across_awaits"] = ("ABab ABC", """
            async function later(v: any): Promise<string> { return v.toUpper() + (await Promise.resolve(v)).toLower(); }
            async function main(): Promise<string> { const w: any = "abc"; return (await later("Ab")) + " " + (await Promise.resolve(w)).toUpper(); }
            return main();
            """),
        ["c11_functions_held_in_an_any"] = ("1 2.5 hi ann 42 12 2 [the value was not boxed] [1.0] ['{ go: Func<int, int>, label: string }' has no method 'nope' taking 1 argument] ['label' is a string, not a function, and cannot be called] 2 7", """
            class Hero { public name = "ann"; }
            struct P { public x: int; public P(x: int) { self.x = x; } }
            function onPress(handler: any, times: int): int { let t = 0; for (let i = 0; i < times; i++) { t += handler(i); } return t; }
            const f: any = () => 1;
            const add: any = (a: int, b: double) => a + b;
            const greet: any = (h: Hero) => "hi " + h.name;
            const sum: any = (p: P) => p.x * 2;
            const say: any = (s: string) => { };
            const o: any = { go: (n: int) => n * 3, label: "x" };
            const parsed: any = JSON.parse("{\"n\": 2}");
            let k = 0;
            const counter: any = () => { k++; return k; };
            let wrong = "";
            try { add("x", 1); } catch (InvalidCastException e) { wrong = e.message(); }
            let count = "";
            count = "" + add(1);
            let missing = "";
            try { o.nope(1); } catch (InvalidOperationException e) { missing = e.message(); }
            let notFn = "";
            try { o.label(); } catch (InvalidOperationException e) { notFn = e.message(); }
            counter();
            counter();
            say("q");
            return "" + f() + " " + add(2, 0.5) + " " + greet(new Hero()) + " " + sum(new P(21)) + " " + o.go(4) + " " + k
                + " [" + wrong + "] [" + count + "] [" + missing + "] [" + notFn + "] " + parsed.n + " " + onPress((i: int) => i + 3, 2);
            """),
        ["d01_arrows"] = ("4 7 9", """
            const twice: Func<int, int> = x => x * 2;
            const add: Func<int, int, int> = (a, b) => { return a + b; };
            const square = (x: int) => x * x;
            return twice(2) + " " + add(3, 4) + " " + square(3);
            """),
        ["d02_closure_mutates"] = ("3", """
            let count = 0;
            const bump = () => { count++; };
            bump(); bump(); bump();
            return "" + count;
            """),
        ["d03_closures_in_loop"] = ("0,1,2", """
            import { List } from System.Collections;
            const fs = new List<Func<int>>();
            for (let i = 0; i < 3; i++) { fs.add(() => i); }
            return fs[0]() + "," + fs[1]() + "," + fs[2]();
            """),
        ["d04_returning_closures"] = ("15 3", """
            function adder(n: int): Func<int, int> { return x => x + n; }
            function counter(): Func<int> { let c = 0; return () => { c++; return c; }; }
            const next = counter();
            next(); next();
            return adder(10)(5) + " " + next();
            """),
        ["d05_method_values"] = ("8 hey! 3", """
            class Shout { public mark: string; public Shout(m: string) { self.mark = m; } public function say(s: string): string { return s + self.mark; } }
            function cube(x: int): int { return x * x * x; }
            const f: Func<int, int> = cube;
            const say: Func<string, string> = new Shout("!").say;
            const abs: Func<int, int> = Math.abs;
            return f(2) + " " + say("hey") + " " + abs(-3);
            """),
        ["d06_lambda_self"] = ("15", """
            class Hero {
                public hp = 10;
                public function healer(): Action { return () => { self.hp += 5; }; }
            }
            const h = new Hero();
            h.healer()();
            return "" + h.hp;
            """),
        ["d07_nested_lambdas"] = ("9", """
            const make: Func<int, Func<int, int>> = a => b => a * b;
            return "" + make(3)(3);
            """),
        ["d08_type_alias_function"] = ("6 ok", """
            type Op = (a: int, b: int) => int;
            type Done = () => void;
            function run(op: Op): int { return op(2, 3); }
            let said = "";
            const done: Done = () => { said = "ok"; };
            done();
            return run((a, b) => a * b) + " " + said;
            """),
        ["d09_inline_function_type"] = ("6", """
            function apply(f: (x: int) => int, v: int): int { return f(v); }
            return "" + apply(x => x * 2, 3);
            """),
        ["d10_recursive_lambda"] = ("120", """
            let fact: Func<int, int> = null;
            fact = n => n <= 1 ? 1 : n * fact(n - 1);
            return "" + fact(5);
            """),
        ["e01_async_basic"] = ("3 done", """
            async function three(): Promise<int> { await Promise.resolve(0); return 3; }
            async function nothing(): Promise<void> { await Promise.delay(1); }
            async function main(): Promise<string> { const v = await three(); await nothing(); return v + " done"; }
            return main();
            """),
        ["e02_async_args"] = ("a! b? 6", """
            async function mark(s: string, m = "!"): Promise<string> { await Promise.resolve(0); return s + m; }
            async function sum(...vs: int[]): Promise<int> { await Promise.resolve(0); let t = 0; foreach (const v in vs) { t += v; } return t; }
            async function main(): Promise<string> { return (await mark("a")) + " " + (await mark("b", "?")) + " " + (await sum(1, 2, 3)); }
            return main();
            """),
        ["e03_async_props"] = ("orc:2", """
            type Hit = { who: string, damage?: int };
            async function hit({ who, damage = 2 }: Hit): Promise<string> { await Promise.resolve(0); return who + ":" + damage; }
            async function main(): Promise<string> { return await hit({ who: "orc" }); }
            return main();
            """),
        ["e04_async_overloads"] = ("int:1 str:a", """
            async function load(v: int): Promise<string> { await Promise.resolve(0); return "int:" + v; }
            async function load(v: string): Promise<string> { await Promise.resolve(0); return "str:" + v; }
            async function main(): Promise<string> { return (await load(1)) + " " + (await load("a")); }
            return main();
            """),
        ["e05_async_generic_function"] = ("5 b", """
            async function first<T>(items: T[]): Promise<T> { await Promise.resolve(0); return items[0]; }
            async function main(): Promise<string> { return (await first([5, 6])) + " " + (await first(["b", "c"])); }
            return main();
            """),
        ["e06_async_generic_class"] = ("boxed 7", """
            class Box<T> {
                public value: T;
                public Box(v: T) { self.value = v; }
                public async function later(): Promise<T> { await Promise.resolve(0); return self.value; }
            }
            async function main(): Promise<string> { return (await new Box<string>("boxed").later()) + " " + (await new Box<int>(7).later()); }
            return main();
            """),
        ["e07_async_static_instance"] = ("s1 i2", """
            class Svc {
                public n = 2;
                public static async function stat(): Promise<string> { await Promise.resolve(0); return "s1"; }
                public async function inst(): Promise<string> { await Promise.resolve(0); return "i" + self.n; }
            }
            async function main(): Promise<string> { return (await Svc.stat()) + " " + (await new Svc().inst()); }
            return main();
            """),
        ["e08_async_recursion"] = ("15", """
            async function sumTo(n: int): Promise<int> { if (n == 0) { return 0; } await Promise.resolve(0); return n + await sumTo(n - 1); }
            async function main(): Promise<string> { return "" + await sumTo(5); }
            return main();
            """),
        ["e09_async_with_lambdas"] = ("2,4,6 3", """
            import { List } from System.Collections;
            async function main(): Promise<string> {
                const list = new List<int>();
                list.add(1); list.add(2); list.add(3);
                await Promise.resolve(0);
                const doubled = list.select(x => x * 2);
                let count = 0;
                list.forEach(x => { count++; });
                await Promise.delay(1);
                return doubled[0] + "," + doubled[1] + "," + doubled[2] + " " + count;
            }
            return main();
            """),
        ["e10_async_generic_with_func"] = ("6", """
            async function apply<T>(v: T, f: Func<T, T>): Promise<T> { await Promise.resolve(0); return f(v); }
            async function main(): Promise<string> { return "" + await apply(3, x => x * 2); }
            return main();
            """),
        ["e11_async_no_return_type"] = ("5", """
            async function five() { await Promise.resolve(0); return 5; }
            async function main(): Promise<string> { return "" + await five(); }
            return main();
            """),
        ["f01_iterator"] = ("0,1,2,", """
            function upTo(n: int): Iterable<int> { for (let i = 0; i < n; i++) { yield i; } }
            let t = "";
            foreach (const v in upTo(3)) { t += v + ","; }
            return t;
            """),
        ["f02_iterator_generic"] = ("12ab", """
            function each<T>(items: T[]): Iterable<T> { foreach (const x in items) { yield x; } }
            let t = "";
            foreach (const n in each([1, 2])) { t += n; }
            foreach (const s in each(["a", "b"])) { t += s; }
            return t;
            """),
        ["f03_iterator_generic_class"] = ("ab", """
            class Bag<T> {
                public items: T[];
                public Bag(items: T[]) { self.items = items; }
                public function all(): Iterable<T> { foreach (const x in self.items) { yield x; } }
            }
            let t = "";
            foreach (const s in new Bag<string>(["a", "b"]).all()) { t += s; }
            return t;
            """),
        ["g01_virtual"] = ("derived base", """
            class A { public virtual function name(): string { return "base"; } }
            class B extends A { public override function name(): string { return "derived"; } }
            const x: A = new B();
            return x.name() + " " + new A().name();
            """),
        ["h01_inline_types_everywhere"] = ("6 hi! 3 7", """
            let twice: (x: int) => int = x => x * 2;
            class Btn { public onPress: () => void = null; public label: (s: string) => string = s => s + "!"; }
            function maker(): (n: int) => int { return n => n + 1; }
            const fs: ((x: int) => int)[] = [x => x + 1, x => x * 3];
            let hit = 0;
            const b = new Btn();
            b.onPress = () => { hit = 7; };
            b.onPress();
            return twice(3) + " " + b.label("hi") + " " + fs[1](1) + " " + hit;
            """),
        ["h02_inline_generic"] = ("2,4 a!,b!", """
            import { List } from System.Collections;
            function map<T, R>(items: T[], f: (x: T) => R): List<R> { const made = new List<R>(); foreach (const x in items) { made.add(f(x)); } return made; }
            const n = map([1, 2], x => x * 2);
            const s = map(["a", "b"], x => x + "!");
            return n[0] + "," + n[1] + " " + s[0] + "," + s[1];
            """),
        ["h03_higher_order"] = ("10 30", """
            function twice(f: (x: int) => int): (x: int) => int { return x => f(f(x)); }
            function compose(f: (x: int) => int, g: (x: int) => int): (x: int) => int { return x => g(f(x)); }
            return twice(x => x + 5)(0) + " " + compose(x => x + 5, x => x * 3)(5);
            """),
        ["h04_overload_by_function"] = ("ints words", """
            function run(f: (x: int) => int): string { return "ints"; }
            function run(f: (s: string) => string, tag: string): string { return "words"; }
            return run(x => x + 1) + " " + run(s => s + "!", "t");
            """),
        ["h05_generic_overloads"] = ("one:5 two:5,x", """
            function show<T>(a: T): string { return "one:" + a; }
            function show<T, U>(a: T, b: U): string { return "two:" + a + "," + b; }
            return show(5) + " " + show(5, "x");
            """),
        ["h06_default_with_generic"] = ("[x] <x>", """
            function wrap<T>(v: T, open = "[", close = "]"): string { return open + v + close; }
            return wrap("x") + " " + wrap("x", "<", ">");
            """),
        ["h07_generic_struct"] = ("3,4 7.0", """
            struct Pair<T> { public a: T; public b: T; }
            function make<T>(a: T, b: T): Pair<T> { let p: Pair<T>; p.a = a; p.b = b; return p; }
            const p = make(3, 4);
            const q = make(3.5, 3.5);
            return p.a + "," + p.b + " " + (q.a + q.b);
            """),
        ["h08_async_generic_props"] = ("orc x2", """
            type Job<T> = { item: T, times?: int };
            async function run<T>(job: Job<T>): Promise<string> { await Promise.resolve(0); return job.item + " x" + (job.times ?? 1); }
            async function main(): Promise<string> { return await run<string>({ item: "orc", times: 2 }); }
            return main();
            """),
        ["h09_async_generic_iterator_mix"] = ("6", """
            function each<T>(items: T[]): Iterable<T> { foreach (const x in items) { yield x; } }
            async function total(items: int[]): Promise<int> { let s = 0; foreach (const v in each(items)) { await Promise.resolve(0); s += v; } return s; }
            async function main(): Promise<string> { return "" + await total([1, 2, 3]); }
            return main();
            """),
        ["h10_async_inferred_void"] = ("ran", """
            let said = "";
            async function work() { await Promise.delay(1); said = "ran"; }
            async function main(): Promise<string> { await work(); return said; }
            return main();
            """),
        ["h12_generic_class_static_and_closure"] = ("2 6", """
            class Counter<T> {
                public static made = 0;
                public items: T[];
                public Counter(items: T[]) { self.items = items; Counter<T>.made++; }
                public function sum(f: (x: T) => int): int { let s = 0; foreach (const x in self.items) { s += f(x); } return s; }
            }
            new Counter<int>([1]); new Counter<int>([2]);
            const c = new Counter<string>(["a", "bb", "ccc"]);
            return Counter<int>.made + " " + c.sum(s => s.length);
            """),
        ["h13_closure_over_param_and_loop"] = ("0-1-2|10", """
            import { List } from System.Collections;
            function makers(base: int): List<() => int> { const all = new List<() => int>(); for (let i = 0; i < 3; i++) { all.add(() => base + i); } return all; }
            const m = makers(0);
            const k = makers(10);
            return m[0]() + "-" + m[1]() + "-" + m[2]() + "|" + k[0]();
            """),
        ["h14_method_group_overload"] = ("8 x!", """
            class Ops { public static function dbl(x: int): int { return x * 2; } public static function bang(s: string): string { return s + "!"; } }
            function apply<T>(v: T, f: (x: T) => T): T { return f(v); }
            return apply(4, Ops.dbl) + " " + apply("x", Ops.bang);
            """),
        ["h15_optional_function_param"] = ("none 5", """
            function maybe(f?: (x: int) => int): string { return f == null ? "none" : "" + f(5); }
            return maybe() + " " + maybe(x => x);
            """),
    };
}
