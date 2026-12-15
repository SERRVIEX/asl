namespace ASL.Tests.Language;

using ASL.Semantics;
using ASL.Runtime;

/// <summary>Values whose type is decided late or loosely: JSON (written and read, typed and not), `any` (members,
/// indexes, arithmetic, truthiness, conversions), `object`, unions and literal types, object types and literals, and
/// `!` and `?.`. The edges beyond ASLApiTests' one case each. Each case returns what it computed; it has to be exactly
/// this.</summary>
public class AnyTests
{
    private const string Prelude = """
        import { List, Map } from System.Collections;
        import { Numbers } from System.Text;
        import { Exception, NullReferenceException, InvalidCastException } from System;

        """;

    internal const string HostDeclarations = """
        module DynamicHost
        {
            public class Counter
            {
                public extern static function create(): Counter;
                public extern function add(n = 3): int;
                public extern function apply(step: (n: int) => int): int;
            }
        }

        """;

    public static TheoryData<string> Names => new([.. Cases.Keys]);

    public static TheoryData<string> RuntimeCallNames => new([.. RuntimeCalls.Keys]);

    [Fact]
    public void TypedFunctionsDoNotBuildDynamicEntries()
    {
        using ASLScript script = ASLScript.Forge("const f: Func<int, int> = x => x * 2; return f(3);");
        Assert.Empty(script.Module.DynamicParameters);
        Assert.Equal(6, script.Run());
    }

    [Fact]
    public void DynamicEntriesLowerOnTheirFirstCall()
    {
        using ASLScript script = ASLScript.Forge("const f: any = (x = 3) => x * 2; return f();");
        var forge = ((ASL.Forge.ForgeScript)script).Lowered;
        var entries = script.Module.Functions.Where(f => f.Symbol is { } symbol && script.Module.DynamicParameters.ContainsKey(symbol)).ToArray();
        Assert.NotEmpty(entries);
        Assert.All(entries, entry => Assert.Equal(0, forge.CountOf(entry)));
        Assert.Equal("6", script.Run()?.ToString());
        Assert.Contains(entries, entry => forge.CountOf(entry) > 0);
        Assert.Equal("6", script.Run()?.ToString());
    }

    [Theory]
    [MemberData(nameof(RuntimeCallNames))]
    public void RuntimeCallsGiveTheirAnswer(string name)
    {
        (string expected, string source) = RuntimeCalls[name];
        using ASLScript script = ASLScript.Forge(Prelude + source, new ASLOptions { FileName = name + ".asl", Sources = [new SourceFile("dynamic-host.asl", HostDeclarations)] });
        BindHost(script);
        Assert.Equal(expected, script.RunUntilSettled(script.Run())?.ToString());
    }

    private sealed class Counter { public int Value; }

    internal static void BindHost(ASLScript script)
    {
        new Foreign<Counter>(script.Host, "DynamicHost.Counter")
            .Static("create", 0, _ => Foreign.Of(new Counter()))
            .Method("add", 1, (c, a) => Foreign.Of(c.Value += (int)a[0].Bits));
        script.Host.Bind("DynamicHost.Counter.apply", 2, (context, a) => context.Invoke(a[1].Object, Foreign.Of(Foreign.As<Counter>(a[0])!.Value)));
    }

    private static readonly Dictionary<string, (string Expected, string Source)> RuntimeCalls = new()
    {
        ["untyped_arrow_put_in_any"] = ("8", """
            const f: any = x => x + 1;
            return f(7);
            """),
        ["untyped_arrow_passed_to_dynamic_method"] = ("8", """
            class Apply { public function run(f: (x: int) => int): int { return f(7); } }
            const value: any = new Apply();
            return value.run(x => x + 1);
            """),
        ["dynamic_function_ignores_extra_arguments"] = ("8", """
            const typed: (x: int) => int = x => x + 1;
            const f: any = typed;
            return f(7, 100);
            """),
        ["dynamic_method_uses_its_default_argument"] = ("7", """
            class Amount { public function add(n = 7): int { return n; } }
            const value: any = new Amount();
            return value.add();
            """),
        ["dynamic_functions_cross_typed_boundaries"] = ("6 8.5 12", """
            const f: any = x => x * 2;
            const g: (x: int) => int = f;
            const h: any = g;
            const typed: (x: double) => double = (x: double) => x + 0.5;
            const converted: any = typed;
            const back: (x: int) => double = converted;
            return g(3) + " " + back(8) * 2 / 2 + " " + h(6);
            """),
        ["dynamic_arrow_parameters_and_results_are_any"] = ("8 HI 12", """
            const f: any = (x: any) => x + x;
            const apply: any = (step: any, value: any) => step(value);
            return f(4) + " " + apply(x => x.toUpper(), "hi") + " " + apply(x => x * 3, 4);
            """),
        ["dynamic_missing_arguments_are_null_or_zero"] = ("true 0 false true", """
            const f: any = (x: any) => x == null;
            const g: any = (n: int, b: bool, text: string) => n + " " + b + " " + (text == null);
            return f() + " " + g();
            """),
        ["dynamic_defaults_rest_and_extras"] = ("7 0 15 2 9", """
            function defaulted(n = 7): int { return n; }
            function sum(start: int, ...values: int[]): int { foreach (const n in values) { start += n; } return start; }
            const f: (n: int) => int = defaulted;
            const a: any = f;
            class Sum { public function add(start = 2, ...values: int[]): int { foreach (const n in values) { start += n; } return start; } }
            const s: any = new Sum();
            return a() + " " + a(null) + " " + s.add(3, 5, 7) + " " + s.add() + " " + a(9, 99);
            """),
        ["dynamic_numeric_arguments_follow_assignment"] = ("3 258 2.5 4", """
            const f: any = (n: int, b: byte, d: double, l: long) => n + " " + (b + 256) + " " + d + " " + l;
            return f(3.0, (byte)2, 2.5f, 4);
            """),
        ["dynamic_string_number_array_and_delegate_methods"] = ("ABC bc 5 true true 6", """
            const text: any = "abc";
            const number: any = 5;
            const array: any = [1, 2];
            const f: any = x => x * 2;
            return text.toUpper(99) + " " + text.substring(1, 2, 99) + " " + number.toString(99)
                + " " + number.equals(5) + " " + array.equals(array) + " " + f.invoke(3);
            """),
        ["dynamic_list_and_map_methods"] = ("3 8 true 4", """
            const list: any = new List<int>();
            list.add(3.0);
            list.add(8);
            const map: any = new Map<string, int>();
            map.set("x", 4.0);
            return list.get(0) + " " + list.get(1) + " " + map.has("x") + " " + map.get("x");
            """),
        ["dynamic_library_and_extern_methods"] = ("ABC true 4", """
            import { StringBuilder, Regex } from System.Text;
            import { Math } from System;
            const builder: any = new StringBuilder();
            builder.append("AB");
            builder.append("C");
            const pattern: any = Regex.compile("a+");
            const abs: (x: int) => int = Math.abs;
            const f: any = abs;
            return builder.toString() + " " + pattern.isMatch("aaa") + " " + f(-4, 99);
            """),
        ["dynamic_fields_and_overrides_keep_the_receiver"] = ("12 8", """
            class Base { public virtual function run(n = 2): int { return n; } }
            class Derived extends Base { public value = 10; public override function run(n = 2): int { return self.value + n; } }
            const instance: any = new Derived();
            const thing: any = { run: x => x * 2 };
            return instance.run() + " " + thing.run(4);
            """),
        ["dynamic_callbacks_keep_captures_and_struct_values"] = ("12 6", """
            struct Amount { public n: int; public Amount(n: int) { self.n = n; } public function add(step: (x: int) => int): int { self.n++; return step(self.n); } }
            let factor = 2;
            const a: any = new Amount(5);
            const answer = a.add(x => x * factor);
            const b: Amount = a;
            return answer + " " + b.n;
            """),
        ["dynamic_arguments_are_evaluated_once_in_order"] = ("1 123", """
            let trace = 0;
            function next(n: int): int { trace = trace * 10 + n; return n; }
            const f: any = (x: int) => x;
            const result = f(next(1), next(2), next(3));
            return result + " " + trace;
            """),
        ["dynamic_native_object_methods_and_callbacks"] = ("3 7 14", """
            const counter: any = DynamicHost.Counter.create();
            const first = counter.add();
            const second = counter.add(4.0, 99);
            return first + " " + second + " " + counter.apply(n => n * 2);
            """),
        ["dynamic_arrows_can_return_null_or_fall_through"] = ("true true 4", """
            const empty: any = () => null;
            const maybe: any = x => { if (x) { return 4; } };
            return (empty() == null) + " " + (maybe(false) == null) + " " + maybe(true);
            """),
        ["dynamic_arrows_with_many_parameters_and_nested_functions"] = ("15 12", """
            const many: any = (a, b, c, d, e) => a + b + c + d + e;
            const outer: any = x => y => x * y;
            const inner: (y: int) => int = outer(3);
            return many(1, 2, 3, 4, 5) + " " + inner(4);
            """),
        ["dynamic_function_rest_and_defaults"] = ("9 3 0", """
            const sum: any = (start = 3, ...items: int[]) => { foreach (const item in items) { start += item; } return start; };
            return sum(2, 3, 4) + " " + sum() + " " + sum(null);
            """),
        ["dynamic_null_function_keeps_null"] = ("true caught", """
            const value: any = null;
            const f: (x: int) => int = value;
            let message = "";
            try { f(1); } catch (Exception e) { message = "caught"; }
            return (f == null) + " " + message;
            """),
        ["dynamic_bad_arguments_are_catchable"] = ("6", """
            const number: any = (n: int) => n;
            const text: any = (s: string) => s.length;
            const array: any = (a: int[]) => a.length;
            const callback: any = (f: (n: int) => int) => f(1);
            const strings: any = (s: string[]) => s.length;
            class Item { }
            let caught = 0;
            try { number("x"); } catch (Exception e) { caught++; }
            try { text(42); } catch (Exception e) { caught++; }
            try { array("x"); } catch (Exception e) { caught++; }
            try { callback(42); } catch (Exception e) { caught++; }
            try { strings([1]); } catch (Exception e) { caught++; }
            try { strings([new Item()]); } catch (Exception e) { caught++; }
            return caught;
            """),
        ["named_functions_in_any_keep_defaults_and_rest"] = ("3 6", """
            function sum(start = 3, ...items: int[]): int { foreach (const n in items) { start += n; } return start; }
            const f: any = sum;
            return f() + " " + f(1, 2, 3);
            """),
        ["dynamic_functions_keep_their_signature_after_a_typed_view"] = ("7 9", """
            const f: any = (x = 7, ...items: int[]) => { foreach (const n in items) { x += n; } return x; };
            const typed: (x: int) => int = f;
            const again: any = typed;
            return again() + " " + again(2, 3, 4);
            """),
        ["dynamic_inherited_generic_methods"] = ("8 x", """
            class Box<T> { public value: T; public Box(value: T) { self.value = value; } public function get(): T { return self.value; } }
            class NumberBox extends Box<int> { public NumberBox(n: int) { super(n); } }
            const a: any = new NumberBox(8);
            const b: any = new Box<string>("x");
            return a.get() + " " + b.get();
            """),
        ["dynamic_method_overloads_use_the_values_given"] = ("4 hi! 6", """
            class Apply
            {
                public function run(n: int): int { return n * 2; }
                public function run(s: string): string { return s + "!"; }
            }
            const value: any = new Apply();
            return value.run(2) + " " + value.run("hi") + " " + value.run(3, 99);
            """),
        ["dynamic_function_fields_shadow_inherited_methods"] = ("own 4", """
            const value: any = { toString: () => "own", equals: x => x * 2 };
            return value.toString() + " " + value.equals(2);
            """),
        ["overloaded_extern_functions_in_any"] = ("2.5 4", """
            import { Math } from System;
            const f: any = Math.abs;
            return f(-2.5) + " " + f(-4, 99);
            """),
    };

    /// <summary>The cases with what they import, as GcStressTests runs them under collections.</summary>
    internal static Dictionary<string, (string Expected, string Source)> WithPrelude
        => Cases.Concat(RuntimeCalls).ToDictionary(c => c.Key, c => (c.Value.Expected, Prelude + c.Value.Source));

    [Theory]
    [MemberData(nameof(Names))]
    public void EachCaseGivesItsAnswer(string name)
    {
        (string expected, string source) = Cases[name];
        using ASLScript script = ASLScript.Forge(Prelude + source, new ASLOptions { FileName = name + ".asl", Sources = [new SourceFile("dynamic-host.asl", HostDeclarations)] });
        Assert.Equal(expected, script.RunUntilSettled(script.Run())?.ToString());
    }

    [Theory]
    [InlineData("const u: object = 5; const v = u + 1;", "object")]
    [InlineData("const u: object = \"x\"; const n = u.length;", "object")]
    [InlineData("type Card = { title: string }; const c: Card = { title: \"a\", price: 1 };", "price")]
    [InlineData("type Card = { title: string, price: int }; const c: Card = { title: \"a\" };", "price")]
    [InlineData("type Card = { title: string }; const c: Card = { title: 3 };", "title")]
    [InlineData("const o = { a: 1 }; const b = o.b;", "'b'")]
    [InlineData("const mixed = [2, 'c', \"hello\", { name: \"hehe\" }]; return mixed[3].nmae;", "nmae")]
    [InlineData("const t = {}; t.name = \"x\";", "name")]
    [InlineData("type Empty = {}; const t: Empty = {}; t.name = \"x\";", "name")]
    public void AMisuseIsACompileErrorThatNamesWhat(string body, string named)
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
        ["k01_keywords_are_object_keys_and_members"] = ("phone fallback 2 true 3 yes", """
            type PlatformSelect<T> = { ios?: T, default?: T, class: int, null: bool, return: int };
            const options: PlatformSelect<string> = { ios: "phone", default: "fallback", class: 2, null: true, return: 3 };
            const held: any = options;
            held.default = "yes";
            return options.ios + " " + ({ default: "fallback" }).default + " " + options.class
                + " " + options.null + " " + options.return + " " + held.default;
            """),
        ["dynamic_new_fields_do_not_shadow_declared_properties"] = ("true 3 1", """
            class Base { public age: int { get { return 3; } } }
            class C extends Base { }
            const c: any = new C();
            let caught = false;
            try { c.age = 8; } catch (Exception e) { caught = true; }
            c.extra = 1;
            return caught + " " + c.age + " " + c.extra;
            """),
        ["dynamic_added_fields_grow_and_hold_cycles"] = ("40 39 8 true", """
            const o: any = {};
            for (let i = 0; i < 40; i++) o["f" + i] = { value: i };
            o.self = o;
            o.run = (x: int) => x * 2;
            for (let i = 0; i < 200; i++) { const waste = new int[10]; }
            return (Object.keys(o).length - 2) + " " + o.f39.value + " " + o.run(4) + " " + (o.self == o);
            """),
        ["dynamic_class_and_type_handle_added_fields_survive_collection"] = ("ok held", """
            class C { public n = 1; }
            const c: any = new C();
            c.extra = { value: "ok" };
            function attach() { const t: any = typeof(C); t.extra = { value: "held" }; }
            attach();
            for (let i = 0; i < 200; i++) { const waste = new int[10]; }
            const again: any = typeof(C);
            return c.extra.value + " " + again.extra.value;
            """),
        ["inferred_array_keeps_null_in_its_element_type"] = ("int?[] true 3", """
            const values = [null, 3];
            const held: any = values;
            let answer = 0;
            foreach (const value in values) if (value != null) answer += value;
            return values.getType() + " " + (held[0] == null) + " " + answer;
            """),
        ["inferred_mixed_array_narrows_each_kind"] = ("2|c|hello|hehe|", """
            type Named = { name: string };
            const mixed = [2, 'c', "hello", { name: "hehe" }];
            let text = "";
            foreach (const item in mixed)
            {
                if (item is int n) text += n;
                else if (item is char c) text += c;
                else if (item is string s) text += s;
                else if (item is Named o) text += o.name;
                text += "|";
            }
            return text;
            """),
        ["array_get_type_preserves_numeric_widening_and_union"] = ("int[] double[] (int | char | string)[] (int | char | string)[]", """
            const ints = [2, 4, 5];
            const reals = [1, 2.5];
            const mixed = [2, 'c', "hello"];
            const dynamic: any = mixed;
            return ints.getType() + " " + reals.getType() + " " + mixed.getType() + " " + dynamic.getType();
            """),
        ["array_get_type_keeps_dots_inside_literal_union_members"] = ("(\"a.b\" | \"c\")[]", """
            type Key = "a.b" | "c";
            const array: Key[] = ["a.b", "c"];
            const held: any = array;
            return "" + held.getType();
            """),
        ["array_get_type_preserves_declared_and_nested_elements"] = ("bool[] byte[] char[] long[] float[] string[] int[][] any[] Vec[]", """
            struct Vec { public x: int; }
            const arrays: any[] = [new bool[0], new byte[0], new char[0], new long[0], new float[0],
                new string[0], new int[0][], new any[0], new Vec[0]];
            let text = "";
            foreach (const array in arrays) { if (text != "") text += " "; text += array.getType(); }
            return text;
            """),
        ["array_get_type_preserves_library_and_rest_results"] = ("char[] string[] int[] string[] int[]", """
            function rest(...items: int[]): string { const value: any = items; return "" + value.getType(); }
            const chars: any = (char[])"abc";
            const split: any = "a,b".split(",");
            const keys: any = Object.keys({ a: 1 });
            const json: any = JSON.parse("[1,2]");
            return chars.getType() + " " + split.getType() + " " + rest(1, 2) + " " + keys.getType() + " " + json.getType();
            """),
        ["dynamic_char_arrays_format_invalid_code_points_like_boxed_chars"] = ("[\"�\"] �", """
            const array: any = [(char)55296.0];
            return JSON.stringify(array) + " " + array[0];
            """),
        ["dynamic_char_array_items_keep_char_kind"] = ("z char [\"z\"]", """
            const array: any = ['z'];
            return array[0] + " " + array[0].getType() + " " + JSON.stringify(array);
            """),
        ["dynamic_object_adds_fields_shared_by_aliases"] = ("x 7 name,count {\"name\":\"x\",\"count\":7}", """
            const o: any = {};
            const alias: any = o;
            o.name = "x";
            alias["count"] = 3;
            o.count = 7;
            return alias.name + " " + o["count"] + " " + string.join(",", Object.keys(o)) + " " + JSON.stringify(alias);
            """),
        ["dynamic_object_added_fields_can_change_kind_and_print"] = ("{\"base\":1,\"next\":\"text\",\"empty\":null} text", """
            const o: any = { base: 1 };
            o.next = 2;
            o.next = "text";
            o.empty = null;
            return "" + o + " " + o.next;
            """),
        ["dynamic_object_added_references_survive_collection_and_spread"] = ("41 ok value,next,run {\"value\":41,\"next\":{\"name\":\"ok\"}}", """
            const root: any = {};
            root.value = 41;
            root.next = { name: "ok" };
            root.run = (x: int) => x + 1;
            for (let i = 0; i < 200; i++) { const garbage: any = {}; garbage.child = { n: i }; }
            const spread: any = { ...root };
            return spread.value + " " + spread.next.name + " " + string.join(",", Object.keys(spread)) + " " + JSON.stringify(root);
            """),
        ["dynamic_added_fields_fit_a_declared_object_type"] = ("x 3", """
            type Named = { name: string, count: int };
            const o: any = {};
            o.name = "x"; o.count = 3;
            const typed: Named = o;
            return typed.name + " " + typed.count;
            """),
        ["boxed_char_methods_and_json_keep_the_value"] = ("-1 char \"a\"", """
            const c: any = 'a';
            return c.compareTo('b') + " " + c.getType().name + " " + JSON.stringify(c);
            """),
        ["boxed_char_keeps_its_kind"] = ("z 😀 true z", """
            const c: any = 'z'; const face: any = '😀'; const a: char = c;
            return "" + c + " " + face + " " + (c is char) + " " + a;
            """),
        ["boxed_enum_keeps_name_and_equality"] = ("Angry true true true", """
            enum Mood { Calm, Angry = 5 }
            const m: any = Mood.Angry; const n: any = Mood.Angry;
            return "" + m + " " + (m == Mood.Angry) + " " + (m == n) + " " + (m is Mood);
            """),
        ["dynamic_properties_read_write_and_inherit"] = ("4 9 18", """
            class Animal { public legs: int { get; set; } = 4;
            public twice: int { get { return self.legs * 2; } set { self.legs = value / 2; } } }
            class Dog extends Animal { }
            const d: any = new Dog(); const first = d.legs; d.legs = 6; d.twice = 18;
            return "" + first + " " + d.legs + " " + d.twice;
            """),
        ["dynamic_script_indexers_read_write"] = ("7 9", """
            class Grid { public value = 0; public self[x: int, y: int]: int {
            get { return self.value + x + y; } set { self.value = value - x - y; } } }
            const a: any = new List<int> { 1, 2 }; a[0] = 7;
            const g: any = new Grid(); g[1, 2] = 9;
            return "" + a[0] + " " + g[1, 2];
            """),
        ["dynamic_arithmetic_uses_numeric_coercion"] = ("NaN 6.0 0.0 3.0 false false", """
            const s: any = "ab"; const digits: any = "2"; const empty: any = ""; const yes: any = true;
            const nan = s * 3;
            return "" + nan + " " + digits * 3 + " " + empty * 3 + " " + yes * 3 + " " + (nan < 0) + " " + (nan >= 0);
            """),
        ["target_typed_conditional_nullable"] = ("7 null", """
            function choose(give: bool): int? { return give ? 7 : null; }
            return "" + choose(true) + " " + choose(false);
            """),
        ["nullable_into_any_and_back_is_the_same_box"] = ("4 true 2.5 true 7 true 3 null 8", """
            function wrap(x: int?): any { return x; }
            function id<T>(v: T): any { return v; }
            const x: int? = 4; const none: int? = null; const d: double? = 2.5; const b: bool? = true;
            const held: any = x; const empty: any = none; const real: any = d; const flag: any = b;
            const back: int? = id<int?>(7); const gone: int? = id<int?>(null); const typed: double = real;
            return "" + held + " " + (empty == null) + " " + real + " " + flag + " " + back + " " + (gone == null)
                + " " + wrap(3) + " " + wrap(null) + " " + (back! + 1);
            """),
        ["any_into_a_nullable_field_is_its_value_or_null"] = ("5 true 6 true", """
            class Holder { r: int? = null; on: bool? = null; function take(d: any): void { if (d.r != null) { self.r = d.r; } } }
            const d: any = JSON.parse("{\"r\": 5, \"on\": true}");
            const h = new Holder(); h.r = d.r; h.on = d.on;
            const k = new Holder(); k.r = JSON.parse("{}").r;
            const n = new Holder(); n.take(JSON.parse("{}"));
            return "" + h.r + " " + h.on + " " + (h.r! + 1) + " " + (k.r == null && n.r == null);
            """),
        ["optional_spread_is_nullable_once"] = ("null 3", """
            type Item = { title: string, level?: int };
            const a: Item = { title: "a" }; const b: Item = { ...a, title: "b" };
            const c: Item = { ...b, level: 3 }; return "" + b.level + " " + c.level;
            """),
        ["object_type_string_index"] = ("n 8", """
            const o = { name: "n", count: 3 }; const key = "count";
            o[key] = 8; return "" + o["name"] + " " + o[key];
            """),
        ["json_replacer_without_space"] = ("{\"b\":2}", """
            return JSON.stringify({ a: 1, b: 2 }, ["b"]);
            """),
        ["boxed_struct_method"] = ("8", """
            struct Amount
            {
                public value: int;
                public Amount(value: int) { self.value = value; }
                public function add(n: int): int { return self.value + n; }
            }
            const value: any = new Amount(5);
            return value.add(3);
            """),
        // ---- JSON written ----------------------------------------------------------------------------------------
        ["j01_values_written"] = ("1 1.5 2 true null \"q\\\"\\n\\\\é😀\\u0001\" [[1],[2,3]] [] {} [1,2] [\"a\",null] [0.5,2] {\"x\":1,\"y\":{\"z\":[true]}}", """
            const list = new List<int>();
            list.add(1);
            list.add(2);
            return JSON.stringify(1) + " " + JSON.stringify(1.5) + " " + JSON.stringify(2.0) + " " + JSON.stringify(true) + " " + JSON.stringify(null)
                + " " + JSON.stringify("q\"\n\\é😀\u0001") + " " + JSON.stringify([[1], [2, 3]]) + " " + JSON.stringify(new int[0])
                + " " + JSON.stringify({}) + " " + JSON.stringify(list) + " " + JSON.stringify(["a", null]) + " " + JSON.stringify([0.5, 2.0])
                + " " + JSON.stringify({ x: 1, y: { z: [true] } });
            """),
        ["j02_what_json_has_no_number_for"] = ("[null,null,null,0]", """
            return JSON.stringify([0.0 / 0.0, 1.0 / 0.0, -1.0 / 0.0, -0.0]);
            """),
        ["j03_indented_and_filtered"] = ("{\n  \"a\": 1,\n  \"b\": [\n    1,\n    2\n  ],\n  \"c\": {\n    \"d\": true\n  },\n  \"e\": [],\n  \"f\": {}\n} | {\"a\":1,\"c\":{}} | {\n\t\"a\": 1\n}", """
            const o = { a: 1, b: [1, 2], c: { d: true }, e: new int[0], f: {} };
            return JSON.stringify(o, null, 2) + " | " + JSON.stringify(o, ["a", "c"], null) + " | " + JSON.stringify({ a: 1 }, null, "\t");
            """),
        ["j04_objects_by_their_fields"] = ("{\"n\":1,\"label\":null,\"inner\":{\"v\":2}} {\"x\":3,\"y\":4} {\"title\":\"a\"}", """
            class Inner { public v: int = 2; }
            class Box { public n: int = 1; public label: string? = null; public inner: Inner = new Inner(); }
            struct Point { public x: int; public y: int; }
            type Card = { title: string, price?: int };
            let p: Point;
            p.x = 3;
            p.y = 4;
            const card: Card = { title: "a" };
            return JSON.stringify(new Box()) + " " + JSON.stringify(p) + " " + JSON.stringify(card);
            """),

        // ---- JSON read --------------------------------------------------------------------------------------------
        ["j05_values_read"] = ("1 int 1.5 double 100.0 true null aé\n 😀 5 2:x 12345678901234567168 0", """
            const one: int = JSON.parse("1");
            const half: double = JSON.parse(" 1.5 ");
            const big: double = JSON.parse("12345678901234567890");
            const text: string = JSON.parse("\"a\\u00e9\\n\"");
            const face: string = JSON.parse("\"\\ud83d\\ude00\"");
            const list = JSON.parse("[[1, 2], [3]]");
            const nested = JSON.parse("{\"a\": {\"b\": [\"x\"]}}");
            return one + " " + JSON.parse("1").getType().name + " " + half + " " + JSON.parse("1.5").getType().name + " " + JSON.parse("1e2")
                + " " + JSON.parse("true") + " " + JSON.parse("null") + " " + text + " " + face + " " + (list[0][1] + list[1][0])
                + " " + list.length + ":" + nested.a.b[0] + " " + Numbers.fixed(big, 0) + " " + JSON.parse("-0");
            """),
        ["j06_text_that_is_not_json"] = ("11 0 | Unexpected end of JSON input | Unexpected token '1' in JSON at position 1 | Unterminated string in JSON at position 5", """
            const bad = ["", "nul", "[1,]", "{\"a\":1,}", "{'a':1}", "{a:1}", "[1 2]", "\"open", "01", "[] x", "{\"a\" 1}"];
            let refused = 0;
            let accepted = 0;
            const said = new List<string>();
            foreach (const text in bad)
            {
                try { JSON.parse(text); accepted++; }
                catch (Exception e) { refused++; said.add(e.message()); }
            }
            return refused + " " + accepted + " | " + said[0] + " | " + said[8] + " | " + said[7];
            """),
        ["j07_typed_reads"] = ("ann 2 sword 3 1.5 [steel,old] shield 1 null 4 | 'Item' needs 'count' | count", """
            type Item = { name: string, count: int, weight?: double, tags: string[] };
            type Bag = { owner: string, items: Item[], meta?: { slots: int } };
            const text = "{\"owner\": \"ann\", \"extra\": 1, \"meta\": {\"slots\": 4}, \"items\": [{\"name\": \"sword\", \"count\": 3, \"weight\": 1.5, \"tags\": [\"steel\", \"old\"]}, {\"name\": \"shield\", \"count\": 1, \"weight\": null, \"tags\": []}]}";
            const bag: Bag = JSON.parse(text);
            let missing = "";
            try { const i: Item = JSON.parse("{\"name\": \"x\", \"tags\": []}"); } catch (Exception e) { missing = e.message(); }
            let wrong = "";
            try { const i: Item = JSON.parse("{\"name\": \"x\", \"count\": \"three\", \"tags\": []}"); } catch (Exception e) { wrong = e.message(); }
            const first = bag.items[0];
            return bag.owner + " " + bag.items.length + " " + first.name + " " + first.count + " " + first.weight + " [" + ",".join(first.tags) + "] "
                + bag.items[1].name + " " + bag.items[1].count + " " + bag.items[1].weight + " " + bag.meta.slots + " | " + missing
                + " | " + (wrong.indexOf("count") >= 0 ? "count" : wrong);
            """),
        ["j08_round_trip"] = ("true true", """
            const canonical = "{\"a\":[1,2.5,\"x\",true,null],\"b\":{\"c\":\"é\\\"\"}}";
            const again = JSON.stringify(JSON.parse(canonical));
            return (again == canonical) + " " + (JSON.stringify(JSON.parse(JSON.stringify({ deep: [[{ k: 1 }]] }))) == "{\"deep\":[[{\"k\":1}]]}");
            """),

        // ---- any ----------------------------------------------------------------------------------------------------
        ["a01_arithmetic"] = ("3 3.5 2.5 1 x1 1x true false true 7 -2 | NaN", """
            const one: any = 1;
            const two: any = 2;
            const half: any = 0.5;
            const word: any = "x";
            const seven: any = 7;
            return (one + two) + " " + (one + two + half) + " " + (two + half) + " " + (seven % 2) + " " + (word + one) + " " + (one + word)
                + " " + (one < two) + " " + (two < one) + " " + (one == 1) + " " + (seven) + " " + (-two) + " | " + (word - one);
            """),
        ["a02_truthiness"] = ("0:falsy 0.0:falsy :falsy null:falsy false:falsy missing:falsy 0:truthy []:truthy {}:truthy -1:truthy", """
            function judge(label: string, value: any): string { return label + ":" + (value ? "truthy" : "falsy"); }
            const o: any = { a: 1 };
            return judge("0", 0) + " " + judge("0.0", 0.0) + " " + judge("", "") + " " + judge("null", null) + " " + judge("false", false)
                + " " + judge("missing", o.nothing) + " " + judge("0", "0") + " " + judge("[]", new int[0]) + " " + judge("{}", {}) + " " + judge("-1", -1);
            """),
        ["a03_indexes_and_members"] = ("2 x null null 5 1 5 null", """
            const list: any = [1, 2, 3];
            const o: any = { name: "x", n: 1 };
            list[0] = 5;
            return list[1] + " " + o["name"] + " " + o["missing"] + " " + o.missing + " " + list[0] + " " + o["n"] + " " + list["0"]
                + " " + o.missing?.deeper;
            """),
        ["a04_into_a_type"] = ("3 x true | 1", """
            const o: any = { n: 3, s: "x", b: true, half: 1.5 };
            const n: int = o.n;
            const s: string = o.s;
            const b: bool = o.b;
            const truncated: int = o.half;
            return n + " " + s + " " + b + " | " + truncated;
            """),

        // ---- object, unions, narrowing ------------------------------------------------------------------------------
        ["u01_object_narrowed"] = ("6 false x | refused", """
            const u: object = 5;
            const w: object = "x";
            let made = 0;
            if (u is int n) { made = n + 1; }
            let cast = "";
            try { const i = (int)w; cast = "" + i; } catch (InvalidCastException e) { cast = "refused"; }
            return made + " " + (u is string) + " " + (w is string s ? s : "?") + " | " + cast;
            """),
        ["u03_a_conditional_of_literals_is_an_argument_of_their_union"] = ("none auto box-only", """
            type Events = "box-none" | "none" | "box-only" | "auto";
            function pass(e: Events): string { return e; }
            function pass(e: int): string { return "int"; }
            const on = false;
            return pass(on ? "auto" : "none") + " " + pass(!on ? "auto" : "none") + " " + pass(on ? "none" : on ? "auto" : "box-only");
            """),
        ["u02_unions"] = ("wide 3 none text 6 | row column", """
            type Size = "small" | "large" | int;
            type Direction = "row" | "column";
            function describe(s: Size): string
            {
                if (s is int n) { return "" + (n * 3); }
                return s == "large" ? "wide" : "narrow";
            }
            function flip(d: Direction): Direction { return d == "row" ? "column" : "row"; }
            function label(v: string | null): string { return v ?? "none"; }
            const mixed: string | int = "text";
            return describe("large") + " " + describe(1) + " " + label(null) + " " + label(mixed is string t ? t : "?") + " " + describe(2)
                + " | " + flip("column") + " " + flip("row");
            """),
        ["u03_switch_on_a_literal_union"] = ("N S ?", """
            type Compass = "north" | "south" | "east";
            function letter(c: Compass): string
            {
                switch (c)
                {
                    case "north": return "N";
                    case "south": return "S";
                    default: return "?";
                }
            }
            return letter("north") + " " + letter("south") + " " + letter("east");
            """),

        // ---- object types and literals --------------------------------------------------------------------------
        ["o01_structural"] = ("3 4 named=inline 7 true [x,y,n] b 5", """
            type Point = { x: int, y: int, name?: string };
            function sum(p: { x: int, y: int }): int { return p.x + p.y; }
            function make(): Point { return { x: 3, y: 4 }; }
            const p = make();
            const q: Point = { x: 1, y: 2 };
            const r: { x: int, y: int, name?: string } = q;
            const moved = { ...p, y: 9, name: "b" };
            const keys = Object.keys({ x: 1, y: 2, n: 3 });
            return p.x + " " + p.y + " " + (sum(r) == 3 ? "named=inline" : "different") + " " + sum(p) + " " + (p.name == null) + " [" + ",".join(keys) + "] "
                + moved.name + " " + (moved.x + moved.y - 7);
            """),
        ["o02_fields_holding_functions_and_objects"] = ("6 b 1 false true", """
            const tools = { twice: (x: int) => x * 2, label: "b", inner: { depth: 1 } };
            const a = { v: 1 };
            const b = { v: 1 };
            return tools.twice(3) + " " + tools.label + " " + tools.inner.depth + " " + (a == b) + " " + (a == a);
            """),
        ["o03_spread_and_shorthand"] = ("{\"title\":\"x\",\"price\":4,\"rare\":true} {\"a\":2} {\"title\":\"y\",\"price\":3}", """
            type Card = { title: string, price: int, rare?: bool };
            const base: Card = { title: "x", price: 3 };
            const title = "y";
            const price = 3;
            const shorthand: Card = { title, price };
            return JSON.stringify({ ...base, price: 4, rare: true }) + " " + JSON.stringify({ a: 1, ...{ a: 2 } }) + " " + JSON.stringify(shorthand);
            """),

        // ---- ! and ?. -------------------------------------------------------------------------------------------
        ["x01_not_null_and_optional_chains"] = ("3 caught true true 1 xy", """
            class Node { public next: Node? = null; public label: string = "x"; }
            const s: string? = "abc";
            const none: string? = null;
            let refused = "";
            try { const n = none!.length; refused = "" + n; } catch (NullReferenceException e) { refused = "caught"; }
            const a = new Node();
            a.next = new Node();
            const missing: Node? = null;
            let text: string? = null;
            text ??= "x";
            let kept: string? = "y";
            kept ??= "z";
            return s!.length + " " + refused + " " + (missing?.next?.label == null) + " " + (a.next.next?.label == null)
                + " " + (a.next?.label?.length ?? 0) + " " + text + kept;
            """),
    };
}
