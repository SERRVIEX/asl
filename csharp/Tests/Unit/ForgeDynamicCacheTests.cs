namespace ASL.Tests.Unit;

using ASL.Forge;

/// <summary>Hot dynamic sites must keep resolving the current receiver, arguments, and mutable members.</summary>
public class ForgeDynamicCacheTests
{
    public static TheoryData<string, string, string> Cases => new()
    {
        {
            "polymorphic_fields_and_computed_names", "900 9 changed 7 true",
            """
            class Left { public value = 3; }
            class Right { public padding = "pad"; public value = 6; }
            function read(target: any): any { return target.value; }
            function write(target: any, value: any) { target.value = value; }
            function key(target: any, name: string): any { return target[name]; }
            const left: any = new Left();
            const right: any = new Right();
            let sum = 0;
            for (let i = 0; i < 100; i++) { sum += read(left); sum += read(right); }
            write(left, 9);
            const thing: any = { a: 7, b: "before" };
            key(thing, "b");
            thing.b = "changed";
            const missing = key(thing, "extra") == null;
            thing.extra = 7;
            return sum + " " + read(left) + " " + key(thing, "b") + " " + key(thing, "extra") + " " + missing;
            """
        },
        {
            "own_callable_mutation_shadows_a_cached_method", "base first second 8",
            """
            class Base { public function run(): string { return "base"; } }
            function call(target: any): any { return target.run(); }
            const target: any = new Base();
            let answer = call(target);
            for (let i = 0; i < 20; i++) { call(target); }
            target.run = () => "first";
            answer += " " + call(target);
            target.run = () => "second";
            answer += " " + call(target);
            function invoke(f: any): any { return f(2); }
            const two: any = (x: int) => x * 2;
            const four: any = (x: int) => x * 4;
            for (let i = 0; i < 20; i++) { invoke(two); }
            return answer + " " + invoke(four);
            """
        },
        {
            "overloads_defaults_rest_and_arity", "6 hi! 7 12 23",
            """
            class Choose
            {
                public function run(n = 7): int { return n; }
                public function run(s: string): string { return s + "!"; }
                public function apply(f: (x: int) => int): int { return f(2); }
                public function apply(f: (x: int, y: int) => int): int { return f(2, 3); }
            }
            function run(target: any, value: any): any { return target.run(value); }
            function apply(target: any, f: any): any { return target.apply(f); }
            function spread(f: any, args: any[]): any { return f(...args); }
            function sum(start = 7, ...values: int[]): int
            { foreach (const value in values) { start += value; } return start; }
            const target: any = new Choose();
            for (let i = 0; i < 20; i++) { run(target, i); }
            const a = run(target, 6);
            const b = run(target, "hi");
            const f: any = sum;
            const c = spread(f, []);
            const d = spread(f, [3, 4, 5]);
            const one: (x: int) => int = x => x * 10;
            const two: (x: int, y: int) => int = (x, y) => x * 10 + y;
            for (let i = 0; i < 20; i++) { apply(target, one); }
            return a + " " + b + " " + c + " " + d + " " + apply(target, two);
            """
        },
        {
            "boxed_long_overloads_follow_int_range", "int any any int int",
            """
            class Choose
            {
                public function run(value: int): string { return "int"; }
                public function run(value: any): string { return "any"; }
            }
            function call(target: any, value: long): any { return target.run(value); }
            const target: any = new Choose();
            for (let i = 0; i < 20; i++) { call(target, 7L); }
            return call(target, 7L) + " " + call(target, 2147483648L) + " "
                + call(target, -2147483649L) + " " + call(target, 2147483647L) + " " + call(target, -2147483648L);
            """
        },
        {
            "reference_array_overloads_follow_mutated_elements", "strings nodes strings",
            """
            class Node { }
            class Choose
            {
                public function run(values: string[]): string { return "strings"; }
                public function run(values: Node[]): string { return "nodes"; }
            }
            function call(target: any, values: any): any { return target.run(values); }
            const target: any = new Choose();
            const values: any[] = ["a"];
            let answer = call(target, values);
            for (let i = 0; i < 20; i++) { call(target, values); }
            values[0] = new Node();
            answer += " " + call(target, values);
            values[0] = "b";
            return answer + " " + call(target, values);
            """
        },
        {
            "properties_overrides_and_null_faults", "109 204 1",
            """
            import { NullReferenceException } from System;
            class Base
            {
                public stored = 0;
                public value: int { public get { return self.stored; } public set { self.stored = value; } }
                public virtual function run(n = 4): int { return self.stored + n; }
            }
            class Derived extends Base { public override function run(n = 4): int { return self.stored + n + 100; } }
            function set(target: any, n: int) { target.value = n; }
            function get(target: any): any { return target.value; }
            function call(target: any): any { return target.run(); }
            const a: any = new Base();
            const b: any = new Derived();
            for (let i = 0; i < 100; i++) { set(a, i); set(b, i + 1); get(a); get(b); call(a); call(b); }
            set(a, 105);
            let caught = 0;
            try { get(null); } catch (NullReferenceException e) { caught++; }
            return call(a) + " " + call(b) + " " + caught;
            """
        },
    };

    [Theory]
    [MemberData(nameof(Cases))]
    public void WarmSitesKeepDynamicSemantics(string name, string expected, string source)
    {
        using ASLScript script = ASLScript.Forge(source, new ASLOptions { FileName = name + ".asl" });
        Assert.Equal(expected, script.Run()?.ToString());
        Sweeper.ForcedThreshold = 256;
        try { Assert.Equal(expected, script.Run()?.ToString()); }
        finally { Sweeper.ForcedThreshold = null; }
    }

    [Fact]
    public void DisposedScriptsAndReusedTypeNumbersDoNotReuseResolutions()
    {
        using ASLScript retained = ASLScript.Forge("""
            class Item { public value = 5; public function run(): int { return 8; } }
            function read(target: any): any { return target.value + target.run(); }
            function run(): int { const item: any = new Item(); return read(item); }
            """);
        for (int i = 0; i < 16; i++)
        {
            Assert.Equal(13, retained.Call<int>("run"));
            using ASLScript fresh = ASLScript.Forge($$"""
                class Item
                {
                    public padding = "pad";
                    public value = {{i}};
                    public function run(): int { return {{i + 2}}; }
                }
                function read(target: any): any { return target.value + target.run(); }
                const item: any = new Item();
                let sum = 0;
                for (let n = 0; n < 20; n++) { sum += read(item); }
                return sum;
                """);
            Assert.Equal((2 * i + 2) * 20, fresh.Run());
        }
        Assert.Equal(13, retained.Call<int>("run"));
    }
}
