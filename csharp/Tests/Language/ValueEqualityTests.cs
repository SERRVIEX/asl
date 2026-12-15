namespace ASL.Tests.Language;

/// <summary>Equality, hashing and order, as C# has them: a struct equal field by field by default (`==`, `equals`,
/// `getHashCode`, in a Set and a Map), its own overrides when it writes them, a class's overrides in collections,
/// `int?` against values and nulls, `is` patterns on structs, IComparable, IComparer and IEqualityComparer (Set, Map
/// and List.sort), and calls through a generic interface a class gives arguments to. Each case returns what it
/// computed; it has to be exactly this.</summary>
public class ValueEqualityTests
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
        ["e01_struct_fields"] = ("true false true false | true false | true true", """
            struct V { public x: int; public y: int; public V(x: int, y: int) { self.x = x; self.y = y; } }
            const a = new V(1, 2);
            const b = new V(1, 2);
            const c = new V(2, 1);
            return $"{a == b} {a == c} {a.equals(b)} {a.equals(c)} | {a != c} {a != b} | {a.getHashCode() == b.getHashCode()} {a.getHashCode() != c.getHashCode()}";
            """),

        ["e02_struct_in_collections"] = ("2 one true 1 | 1", """
            import { List, Map, Set } from System.Collections;
            struct V { public x: int; public y: int; public V(x: int, y: int) { self.x = x; self.y = y; } }
            const set = new Set<V>();
            set.add(new V(1, 2)); set.add(new V(1, 2)); set.add(new V(3, 4));
            const map = new Map<V, string>();
            map.set(new V(1, 2), "one");
            const list = new List<V>();
            list.add(new V(5, 6)); list.add(new V(1, 2));
            const seen = new Set<V>();
            for (let i = 0; i < 20; i = i + 1) { seen.add(new V(7, 7)); }
            return $"{set.count()} {map.get(new V(1, 2))} {list.contains(new V(1, 2))} {list.indexOf(new V(1, 2))} | {seen.count()}";
            """),

        ["e03_struct_nested_and_mixed_fields"] = ("true false true false", """
            struct Inner { public a: int; public label: string; }
            struct Outer { public inner: Inner; public weight: double; public on: bool; }
            let p: Outer; p.inner.a = 1; p.inner.label = "x"; p.weight = 2.5; p.on = true;
            let q: Outer; q.inner.a = 1; q.inner.label = "x"; q.weight = 2.5; q.on = true;
            let r: Outer; r.inner.a = 1; r.inner.label = "y"; r.weight = 2.5; r.on = true;
            let s: Outer; s.inner.a = 1; s.inner.label = "x"; s.weight = 2.75; s.on = true;
            return $"{p == q} {p == r} {p.getHashCode() == q.getHashCode()} {p.equals(s)}";
            """),

        ["e04_struct_class_fields_use_their_overrides"] = ("true false", """
            class Name
            {
                public text: string;
                public Name(text: string) { self.text = text; }
                public override function equals(other: any): bool { return other is Name n && n.text == self.text; }
                public override function getHashCode(): int { return self.text.getHashCode(); }
            }
            struct Tagged { public name: Name; public n: int; }
            let a: Tagged; a.name = new Name("x"); a.n = 1;
            let b: Tagged; b.name = new Name("x"); b.n = 1;
            let c: Tagged; c.name = new Name("y"); c.n = 1;
            return $"{a == b && a.getHashCode() == b.getHashCode()} {a == c}";
            """),

        ["e05_struct_own_overrides"] = ("true true 7 | 1", """
            import { Set } from System.Collections;
            struct Id
            {
                public value: int;
                public note: string;
                public Id(value: int, note: string) { self.value = value; self.note = note; }
                public override function equals(other: any): bool { return other is Id id && id.value == self.value; }
                public override function getHashCode(): int { return self.value; }
            }
            const a = new Id(7, "first");
            const b = new Id(7, "second");
            const set = new Set<Id>(); set.add(a); set.add(b);
            return $"{a == b} {a.equals(b)} {a.getHashCode()} | {set.count()}";
            """),

        ["e06_generic_struct"] = ("true false", """
            struct Box<T> { public value: T; public Box(value: T) { self.value = value; } }
            const a = new Box<string>("hi");
            const b = new Box<string>("hi");
            const c = new Box<string>("ho");
            return $"{a == b && a.getHashCode() == b.getHashCode()} {a.equals(c)}";
            """),

        ["e07_class_overrides_in_collections"] = ("1 x true 1 | false", """
            import { List, Map, Set } from System.Collections;
            class Key
            {
                public text: string;
                public Key(text: string) { self.text = text; }
                public override function equals(other: any): bool { return other is Key k && k.text == self.text; }
                public override function getHashCode(): int { return self.text.getHashCode(); }
            }
            const set = new Set<Key>(); set.add(new Key("a")); set.add(new Key("a"));
            const map = new Map<Key, string>(); map.set(new Key("k"), "x");
            const list = new List<Key>(); list.add(new Key("z")); list.add(new Key("b"));
            const k = new Key("k");
            const b = new Key("b");
            const sameObjects = new Key("a") == new Key("a");
            return $"{set.count()} {map.get(k)} {list.contains(b)} {list.indexOf(b)} | {sameObjects}";
            """),

        ["e08_nullable_int"] = ("true true false true | true true false | true true", """
            const n: int? = 5;
            const m: int? = 5;
            const o: int? = 6;
            const none: int? = null;
            const alsoNone: int? = null;
            return $"{n == 5} {n == m} {n == o} {n != o} | {none == null} {none == alsoNone} {n == none} | {n.equals(m)} {n.getHashCode() == m.getHashCode()}";
            """),

        ["e09_is_pattern_on_structs"] = ("3 4 | 0 none | true", """
            struct V { public x: int; public y: int; public V(x: int, y: int) { self.x = x; self.y = y; } }
            struct W { public z: int; }
            const boxed: any = new V(3, 4);
            let found = "";
            if (boxed is V v) { found = $"{v.x} {v.y}"; }
            let missed = "none";
            const other: any = "text";
            if (other is W w) { missed = "matched"; }
            let w2: W;
            const zero = !(other is W w3) ? w2.z : 1;
            return $"{found} | {zero} {missed} | {boxed is V}";
            """),

        ["e10_icomparable_sort"] = ("5 12 30 | b c a", """
            import { List } from System.Collections;
            class Age implements IComparable<Age>
            {
                public years: int;
                public Age(years: int) { self.years = years; }
                public function compareTo(other: Age): int { return self.years - other.years; }
                public override function toString(): string { return $"{self.years}"; }
            }
            struct Rank implements IComparable<Rank>
            {
                public name: string;
                public level: int;
                public Rank(name: string, level: int) { self.name = name; self.level = level; }
                public function compareTo(other: Rank): int { return self.level - other.level; }
            }
            const ages = new List<Age>(); ages.add(new Age(30)); ages.add(new Age(5)); ages.add(new Age(12));
            ages.sort();
            const ranks = new List<Rank>(); ranks.add(new Rank("a", 3)); ranks.add(new Rank("b", 1)); ranks.add(new Rank("c", 2));
            ranks.sort();
            return $"{ages.get(0)} {ages.get(1)} {ages.get(2)} | {ranks.get(0).name} {ranks.get(1).name} {ranks.get(2).name}";
            """),

        ["e11_icomparer_sort"] = ("bca | a bb ccc", """
            import { List, IComparer } from System.Collections;
            class P { public name: string; public score: int; public P(name: string, score: int) { self.name = name; self.score = score; } }
            class ByScore implements IComparer<P> { public function compare(left: P, right: P): int { return right.score - left.score; } }
            class ByLength implements IComparer<string> { public function compare(left: string, right: string): int { return left.length - right.length; } }
            const ps = new List<P>(); ps.add(new P("a", 1)); ps.add(new P("b", 3)); ps.add(new P("c", 2));
            ps.sort(new ByScore());
            let order = "";
            foreach (const p in ps) { order = order + p.name; }
            const words = new List<string>(); words.add("ccc"); words.add("a"); words.add("bb");
            words.sort(new ByLength());
            return $"{order} | {words.get(0)} {words.get(1)} {words.get(2)}";
            """),

        ["e12_iequalitycomparer_set_and_map"] = ("42 true 41 2 39 false | 2", """
            import { Map, Set, IEqualityComparer } from System.Collections;
            class NoCase implements IEqualityComparer<string>
            {
                public function equals(left: string, right: string): bool { return left.toLower() == right.toLower(); }
                public function getHashCode(value: string): int { return value.toLower().getHashCode(); }
            }
            const set = new Set<string>(new NoCase());
            set.add("Ana"); set.add("ANA"); set.add("bo");
            const map = new Map<string, int>(new NoCase());
            map.set("Ana", 1); map.set("aNA", 2); map.set("Bo", 3);
            for (let i = 0; i < 40; i = i + 1) { set.add($"k{i}"); map.set($"K{i}", i); }
            const bo = set.contains("BO");
            map.removeKey("BO");
            const plain = new Set<string>(); plain.add("a"); plain.add("A");
            const ana = map.get("ana");
            const last = map.get("k39");
            const gone = map.has("bo");
            return $"{set.count()} {bo} {map.count()} {ana} {last} {gone} | {plain.count()}";
            """),

        ["e13_generic_comparer_class"] = ("2 1", """
            import { Set, IEqualityComparer } from System.Collections;
            class ByText<T> implements IEqualityComparer<T>
            {
                public function equals(left: T, right: T): bool { return left.toString() == right.toString(); }
                public function getHashCode(value: T): int { return value.toString().getHashCode(); }
            }
            const ints = new Set<int>(new ByText<int>()); ints.add(1); ints.add(1); ints.add(2);
            const texts = new Set<string>(new ByText<string>()); texts.add("x"); texts.add("x");
            return $"{ints.count()} {texts.count()}";
            """),

        ["e15_generic_cast_is_checked"] = ("'Other' is not a 'INamed' | x", """
            import { Exception } from System;
            interface INamed { function name(): string; }
            class Other { }
            class X implements INamed { public function name(): string { return "x"; } }
            function cast<T>(value: any): T { return (T)value; }
            let said = "";
            try { cast<INamed>(new Other()); } catch (Exception e) { said = e.message(); }
            return said + " | " + cast<INamed>(new X()).name();
            """),

        ["e14_generic_interface_dispatch"] = ("true 3 | ab", """
            interface ISame<T> { function same(left: T, right: T): bool; }
            interface IMeasure<T> extends ISame<T> { function size(value: T): int; }
            class NoCase implements IMeasure<string>
            {
                public function same(left: string, right: string): bool { return left.toLower() == right.toLower(); }
                public function size(value: string): int { return value.length; }
            }
            interface IJoin<A, B> { function join(a: A, b: B): string; }
            class Joiner<T> implements IJoin<string, T> { public function join(a: string, b: T): string { return a + b.toString(); } }
            const measure: IMeasure<string> = new NoCase();
            const same: ISame<string> = measure;
            const joiner: IJoin<string, string> = new Joiner<string>();
            return same.same("A", "a") + " " + measure.size("abc") + " | " + joiner.join("a", "b");
            """),
        ["e16_a_number_equals_a_boxed_number"] = ("true false false", """
            const boxed: any = 5;
            const n = 5;
            const other: any = "5";
            return n.equals(boxed) + " " + (6).equals(boxed) + " " + n.equals(other);
            """),
    };
}
