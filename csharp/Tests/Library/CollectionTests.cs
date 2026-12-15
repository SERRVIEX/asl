namespace ASL.Tests.Library;

/// <summary>Collections and queries: List, Map, Set, Queue, Stack, PriorityQueue, arrays and jagged arrays, the list's own queries and System.Linq's, sorting (stable, by key, by comparison, by the elements' own order), keys of every kind, empty and missing cases, and changing a collection while walking it. Each case returns what it computed; it has to be exactly this.</summary>
public class CollectionTests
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
        ["map_removal_keeps_insertion_order"] = ("bcade|23546|bcade", """
            import { Map } from System.Collections;
            const m = new Map<string, int>(); m.set("a", 1); m.set("b", 2); m.set("c", 3);
            m.removeKey("a"); m.set("a", 5); m.set("b", 2); m.set("d", 4); m.set("e", 6);
            let keys = ""; let values = ""; let pairs = "";
            foreach (const k in m.keys()) { keys += k; } foreach (const v in m.values()) { values += v; }
            foreach (const p in m) { pairs += p.key; } return keys + "|" + values + "|" + pairs;
            """),
        ["read_only_lists_have_queries"] = ("bc 5 2 2 3 true", """
            import { Map } from System.Collections;
            const m = new Map<string, int>(); m.set("b", 2); m.set("c", 3);
            return "" + m.keys().toList()[0] + m.keys().toList()[1] + " " + m.values().sum(x => x)
            + " " + m.values().where(x => x > 1).count() + " " + m.values().first()
            + " " + m.values().select(x => x + 1).first() + " " + m.values().all(x => x > 0);
            """),
        ["list_basics"] = ("1,2,3 3 true false 1 2 0", """
            import { List } from System.Collections;
            function text<T>(items: List<T>): string { let s = ""; for (let i = 0; i < items.count(); i++) { s += (i > 0 ? "," : "") + items[i]; } return s; }

            const l = new List<int>();
            l.add(1); l.add(2); l.add(3);
            return text(l) + " " + l.count() + " " + l.contains(2) + " " + l.contains(9) + " " + l.indexOf(2) + " " + l.get(1) + " " + new List<int>().count();
            """),
        ["list_insert_remove"] = ("0,1,9,2 0,9,2 9,2 true false 0", """
            import { List } from System.Collections;
            function text<T>(items: List<T>): string { let s = ""; for (let i = 0; i < items.count(); i++) { s += (i > 0 ? "," : "") + items[i]; } return s; }

            const l = new List<int>();
            l.add(0); l.add(1); l.add(2);
            l.insert(2, 9);
            const a = text(l);
            l.removeAt(1);
            const b = text(l);
            const removed = l.remove(0);
            const missing = l.remove(42);
            const c = text(l);
            l.clear();
            return a + " " + b + " " + c + " " + removed + " " + missing + " " + l.count();
            """),
        ["list_initializer_and_index"] = ("5,6,7 50", """
            import { List } from System.Collections;
            function text<T>(items: List<T>): string { let s = ""; for (let i = 0; i < items.count(); i++) { s += (i > 0 ? "," : "") + items[i]; } return s; }

            const l = new List<int> { 5, 6, 7 };
            const m = new List<int>();
            for (let i = 0; i < 100; i++) { m.add(i); }
            m[50] = m[50] * 1;
            return text(l) + " " + m[50];
            """),
        ["list_grows"] = ("10000 9999 49995000", """
            import { List } from System.Collections;
            const l = new List<int>();
            for (let i = 0; i < 10000; i++) { l.add(i); }
            let sum = 0;
            foreach (const v in l) { sum += v; }
            return l.count() + " " + l.last() + " " + sum;
            """),
        ["list_queries"] = ("2,4 8,12,16 true false 3 18 6 2,3", """
            import { List } from System.Collections;
            function text<T>(items: List<T>): string { let s = ""; for (let i = 0; i < items.count(); i++) { s += (i > 0 ? "," : "") + items[i]; } return s; }

            const l = new List<int> { 1, 2, 3, 4 };
            const evens = l.where(x => x % 2 == 0);
            const doubled = l.where(x => x > 1).select(x => x * 4);
            return text(evens) + " " + text(doubled.take(3)) + " " + l.some(x => x > 3) + " " + l.all(x => x > 3) + " "
                + l.count(x => x < 4) + " " + l.sum(x => x * 1 + 2) + " " + (l.first(x => x > 1) * 3) + " " + text(l.skip(1).take(2));
            """),
        ["list_select_with_index"] = ("a0,b1,c2", """
            import { List } from System.Collections;
            function text<T>(items: List<T>): string { let s = ""; for (let i = 0; i < items.count(); i++) { s += (i > 0 ? "," : "") + items[i]; } return s; }

            const l = new List<string> { "a", "b", "c" };
            return text(l.select((s, i) => s + i));
            """),
        ["list_min_max_average"] = ("1.5 c3 c1", """
            import { List } from System.Collections;
            class Item { public name: string; public v: int; public Item(n: string, v: int) { self.name = n; self.v = v; } }
            const l = new List<Item> { new Item("a", 1), new Item("b", 2), new Item("c", 3), new Item("d", 0) };
            const avg = l.average(i => i.v * 1.0);
            return avg + " " + l.maxBy(i => i.v).name + l.maxBy(i => i.v).v + " " + l.minBy(i => i.v * -1.0 + 10).name + "1";
            """),
        ["list_first_or_default_and_find"] = ("-1 2 none 7", """
            import { List } from System.Collections;
            const l = new List<int> { 3, 5, 7 };
            return l.findIndex(x => x > 100) + " " + l.findIndex(x => x == 7) + " " + (l.firstOrDefault(x => x > 100) == 0 ? "none" : "some") + " " + l.find(x => x > 6, 0);
            """),
        ["list_reverse_slice_toarray"] = ("4,3,2,1 3,2 4", """
            import { List } from System.Collections;
            function text<T>(items: List<T>): string { let s = ""; for (let i = 0; i < items.count(); i++) { s += (i > 0 ? "," : "") + items[i]; } return s; }

            const l = new List<int> { 1, 2, 3, 4 };
            l.reverse();
            const s = l.slice(1, 2);
            const a = l.toArray();
            return text(l) + " " + text(s) + " " + a[0];
            """),
        ["sort_numbers_and_strings"] = ("1,2,3,5,9 ant,bee,cat -2,1,10", """
            import { List } from System.Collections;
            function text<T>(items: List<T>): string { let s = ""; for (let i = 0; i < items.count(); i++) { s += (i > 0 ? "," : "") + items[i]; } return s; }

            const n = new List<int> { 5, 1, 9, 3, 2 };
            n.sort();
            const w = new List<string> { "cat", "ant", "bee" };
            w.sort();
            const d = new List<int> { 10, -2, 1 };
            d.sort();
            return text(n) + " " + text(w) + " " + text(d);
            """),
        ["sort_with_comparison"] = ("9,5,3,2,1 cat,bee,mouse", """
            import { List } from System.Collections;
            function text<T>(items: List<T>): string { let s = ""; for (let i = 0; i < items.count(); i++) { s += (i > 0 ? "," : "") + items[i]; } return s; }

            const n = new List<int> { 5, 1, 9, 3, 2 };
            n.sort((a, b) => b - a);
            const w = new List<string> { "mouse", "cat", "bee" };
            w.sort((a, b) => a.length - b.length);
            return text(n) + " " + text(w);
            """),
        ["sort_is_stable"] = ("a1,b1,c1,a2,b2", """
            import { List } from System.Collections;
            function text<T>(items: List<T>): string { let s = ""; for (let i = 0; i < items.count(); i++) { s += (i > 0 ? "," : "") + items[i]; } return s; }

            class P { public name: string; public rank: int; public P(n: string, r: int) { self.name = n; self.rank = r; } public override function toString(): string { return self.name + self.rank; } }
            const l = new List<P> { new P("a", 2), new P("a", 1), new P("b", 1), new P("b", 2), new P("c", 1) };
            l.sort((x, y) => x.rank - y.rank);
            const byName = l.orderBy(p => p.rank * 1.0);
            return text(byName);
            """),
        ["sort_class_by_compare_to"] = ("1,2,3", """
            import { List } from System.Collections;
            function text<T>(items: List<T>): string { let s = ""; for (let i = 0; i < items.count(); i++) { s += (i > 0 ? "," : "") + items[i]; } return s; }

            class Dog { public age: int; public Dog(a: int) { self.age = a; } public function compareTo(other: Dog): int { return self.age - other.age; } public override function toString(): string { return "" + self.age; } }
            const l = new List<Dog> { new Dog(3), new Dog(1), new Dog(2) };
            l.sort();
            return text(l);
            """),
        ["order_by_and_descending"] = ("1,2,3 3,2,1", """
            import { List } from System.Collections;
            function text<T>(items: List<T>): string { let s = ""; for (let i = 0; i < items.count(); i++) { s += (i > 0 ? "," : "") + items[i]; } return s; }

            const l = new List<int> { 2, 3, 1 };
            return text(l.orderBy(x => x * 1.0)) + " " + text(l.orderByDescending(x => x * 1.0));
            """),
        ["sort_every_kind_and_large"] = ("-5000000000,-1,7 -1.5,0.5,2.5 1,200,255 -2.5,0.0,3.0 a,b,c true,false -0.0,0.0,-0.0,1.0 true true true true n1000 1000", """
            import { List } from System.Collections;
            import { Query } from System.Linq;
            function text<T>(items: T[]): string { let s = ""; for (let i = 0; i < items.length; i++) { s += (i > 0 ? "," : "") + items[i]; } return s; }
            class P { public rank: int; public at: int; public P(r: int, a: int) { self.rank = r; self.at = a; } public function compareTo(other: P): int { return self.rank - other.rank; } }
            function stable(items: List<P>, down: bool): bool
            {
                for (let i = 1; i < items.count(); i++)
                {
                    const by = down ? items[i].rank - items[i - 1].rank : items[i - 1].rank - items[i].rank;
                    if (by > 0 || (by == 0 && items[i - 1].at > items[i].at)) { return false; }
                }
                return true;
            }

            const longs: long[] = [7, -5000000000, -1];
            const doubles: double[] = [2.5, -1.5, 0.5];
            const bytes: byte[] = [255, 1, 200];
            const floats: float[] = [3.0f, -2.5f, 0.0f];
            const words: string[] = ["c", "a", "b"];
            const zeros: double[] = [1.0, -0.0, 0.0, -0.0];
            const empty = new List<string>(); empty.add("z"); empty.add(null); empty.add("y"); empty.sort();

            const some = new List<P>();
            let seed: long = 7;
            for (let i = 0; i < 1000; i++) { seed = (seed * 1103515245 + 12345) & 0x7FFFFFFF; some.add(new P((int)(seed % 50), i)); }
            const own = some.toList(); own.sort();
            const compared = some.toList(); compared.sort((a, b) => b.rank - a.rank);
            compared.sort((a, b) => b.rank - a.rank);
            let asked = 0;
            const by = some.orderBy(p => { asked++; return p.rank * 1.0; });
            return text(longs.sort()) + " " + text(doubles.sort()) + " " + text(bytes.sort()) + " " + text(floats.sort()) + " " + text(words.sort())
                + " " + (empty[0] == null) + "," + (empty[1] == "z") + " " + text(zeros.sort())
                + " " + stable(own, false) + " " + stable(compared, true) + " " + stable(by, false) + " " + stable(Query.orderBy(some, p => p.rank), false)
                + " n" + compared.count() + " " + asked;
            """),
        ["map_basics"] = ("2 1 0 true false 2 missing", """
            import { Map } from System.Collections;
            const m = new Map<string, int>();
            m.set("a", 1); m.set("b", 2); m.set("a", 0);
            let found = 0;
            const ok = m.tryGet("b", out found, -1);
            return m.count() + " " + m.getOr("zz", 1) + " " + m.get("a") + " " + m.has("a") + " " + m.has("c") + " " + found + " " + (m.removeKey("zz") ? "removed" : "missing");
            """),
        ["map_index_and_initializer"] = ("3 7 2", """
            import { Map } from System.Collections;
            const m = new Map<string, int> { ["x"] = 3, ["y"] = 4 };
            m["y"] = 7;
            m["x"] += 0;
            return m["x"] + " " + m["y"] + " " + m.count();
            """),
        ["map_keys_values_sorted"] = ("a,b,c 1,2,3", """
            import { Map, List } from System.Collections;
            function text<T>(items: List<T>): string { let s = ""; for (let i = 0; i < items.count(); i++) { s += (i > 0 ? "," : "") + items[i]; } return s; }

            const m = new Map<string, int>();
            m.set("c", 3); m.set("a", 1); m.set("b", 2);
            const keys = new List<string>(); foreach (const k in m.keys()) { keys.add(k); }
            const values = new List<int>(); foreach (const v in m.values()) { values.add(v); }
            keys.sort(); values.sort();
            return text(keys) + " " + text(values);
            """),
        ["map_int_and_class_keys"] = ("ten 2 same", """
            import { Map } from System.Collections;
            class Id { public v: int; public Id(v: int) { self.v = v; } public override function equals(other: any): bool { return other is Id o && o.v == self.v; } public override function getHashCode(): int { return self.v; } }
            const byInt = new Map<int, string>();
            byInt.set(10, "ten"); byInt.set(-5, "neg");
            const byId = new Map<Id, string>();
            byId.set(new Id(1), "first"); byId.set(new Id(2), "second");
            byId.set(new Id(1), "same");
            return byInt.get(10) + " " + byId.count() + " " + byId.get(new Id(1));
            """),
        ["map_many_and_remove"] = ("500 250", """
            import { Map } from System.Collections;
            const m = new Map<int, int>();
            for (let i = 0; i < 500; i++) { m.set(i, i * i); }
            const before = m.count();
            for (let i = 0; i < 500; i += 2) { m.removeKey(i); }
            let ok = true;
            for (let i = 1; i < 500; i += 2) { if (m.get(i) != i * i) { ok = false; } }
            return before + " " + (ok ? m.count() : -1);
            """),
        ["set_basics"] = ("3 true false 2", """
            import { Set } from System.Collections;
            const s = new Set<string>();
            s.add("a"); s.add("b"); s.add("a"); s.add("c");
            const before = s.count();
            s.remove("b");
            return before + " " + s.contains("a") + " " + s.contains("b") + " " + s.count();
            """),
        ["queue_stack"] = ("1,2,3 3,2,1 2 9", """
            import { Queue, Stack } from System.Collections;
            const q = new Queue<int>(); q.enqueue(1); q.enqueue(2); q.enqueue(3);
            let a = ""; while (q.count() > 0) { a += (a.length > 0 ? "," : "") + q.dequeue(); }
            const s = new Stack<int>(); s.push(1); s.push(2); s.push(3);
            let b = ""; while (s.count() > 0) { b += (b.length > 0 ? "," : "") + s.pop(); }
            const q2 = new Queue<int>(); q2.enqueue(2); q2.enqueue(5);
            const s2 = new Stack<int>(); s2.push(4); s2.push(9);
            return a + " " + b + " " + q2.peek() + " " + s2.peek();
            """),
        ["priority_queue"] = ("boss,elite,grunt", """
            import { PriorityQueue } from System.Collections;
            const p = new PriorityQueue<string>();
            p.enqueue("grunt", 5); p.enqueue("boss", 1); p.enqueue("elite", 3);
            let t = ""; while (p.count() > 0) { t += (t.length > 0 ? "," : "") + p.dequeue(); }
            return t;
            """),
        ["empty_collection_faults"] = ("queue stack list", """
            import { Queue, Stack, List } from System.Collections;
            let t = "";
            try { new Queue<int>().dequeue(); } catch (Exception e) { t += "queue"; }
            try { new Stack<int>().pop(); } catch (Exception e) { t += " stack"; }
            try { new List<int>().first(); } catch (Exception e) { t += " list"; }
            return t;
            """),
        ["arrays_and_jagged"] = ("3 0 5,6 2 9", """
            const a = [1, 2, 3];
            const zeros = new int[4];
            const rows = new int[2][];
            rows[0] = [5, 6];
            rows[1] = new int[2];
            rows[1][1] = 9;
            return a.length + " " + zeros[3] + " " + rows[0][0] + "," + rows[0][1] + " " + rows.length + " " + rows[1][1];
            """),
        ["array_of_strings_and_objects"] = ("b 2 null", """
            class P { public n = 2; }
            const words = ["a", "b"];
            const ps = new P[2];
            ps[0] = new P();
            return words[1] + " " + ps[0].n + " " + (ps[1] == null ? "null" : "set");
            """),
        ["linq_group_by"] = ("even:2,4 odd:1,3,5", """
            import { List, Map } from System.Collections;
            import { Query } from System.Linq;
            function text<T>(items: List<T>): string { let s = ""; for (let i = 0; i < items.count(); i++) { s += (i > 0 ? "," : "") + items[i]; } return s; }

            const groups = Query.groupBy(new List<int> { 1, 2, 3, 4, 5 }, x => x % 2 == 0 ? "even" : "odd");
            return "even:" + text(groups.get("even")) + " odd:" + text(groups.get("odd"));
            """),
        ["linq_fold_distinct_zip"] = ("15 1,2,3 1a,2b", """
            import { List } from System.Collections;
            import { Query } from System.Linq;
            function text<T>(items: List<T>): string { let s = ""; for (let i = 0; i < items.count(); i++) { s += (i > 0 ? "," : "") + items[i]; } return s; }

            const total = Query.fold(new List<int> { 1, 2, 3, 4, 5 }, 0, (acc, x) => acc + x);
            const unique = Query.distinct(new List<int> { 1, 2, 1, 3, 2 });
            const pairs = Query.zip(new List<int> { 1, 2, 3 }, new List<string> { "a", "b" }, (n, s) => "" + n + s);
            return total + " " + text(unique) + " " + text(pairs);
            """),
        ["linq_chunk_flatten_concat"] = ("2 1,2,3,4,5 2", """
            import { List } from System.Collections;
            import { Query } from System.Linq;
            function text<T>(items: List<T>): string { let s = ""; for (let i = 0; i < items.count(); i++) { s += (i > 0 ? "," : "") + items[i]; } return s; }

            const chunks = Query.chunk(new List<int> { 1, 2, 3, 4, 5 }, 3);
            const flat = Query.flatten(chunks, c => c);
            return chunks.count() + " " + text(flat) + " " + chunks[1].count();
            """),
        ["linq_on_iterators_and_sets"] = ("1,4,9 2", """
            import { List, Set } from System.Collections;
            import { Query } from System.Linq;
            function text<T>(items: List<T>): string { let s = ""; for (let i = 0; i < items.count(); i++) { s += (i > 0 ? "," : "") + items[i]; } return s; }

            function upTo(n: int): Iterable<int> { for (let i = 1; i <= n; i++) { yield i; } }
            const squares = Query.map(upTo(3), x => x * x);
            const s = new Set<int>(); s.add(1); s.add(2); s.add(3);
            return text(squares) + " " + Query.where(s, x => x > 1).count();
            """),
        ["generic_collections_of_collections"] = ("2 3 x", """
            import { List, Map } from System.Collections;
            const byTeam = new Map<string, List<string>>();
            byTeam.set("red", new List<string> { "a", "b" });
            byTeam.set("blue", new List<string> { "x", "y", "z" });
            return byTeam.get("red").count() + " " + byTeam.get("blue").count() + " " + byTeam.get("blue")[0];
            """),
        ["collections_hold_structs"] = ("3 9", """
            import { List } from System.Collections;
            struct Cell { public x: int; public y: int; public Cell(x: int, y: int) { self.x = x; self.y = y; } }
            const l = new List<Cell>();
            l.add(new Cell(1, 2)); l.add(new Cell(3, 4));
            let c = l[1];
            c.x = 99;
            const back = l[1];
            return back.x + " " + (l[0].x + l[1].x + 5);
            """),
        ["change_while_walking_list_is_live"] = ("walked 4", """
            import { List } from System.Collections;
            const l = new List<int> { 1, 2, 3 };
            try { foreach (const x in l) { if (x == 2) { l.add(4); } } return "walked " + l.count(); }
            catch (InvalidOperationException e) { return "InvalidOperationException"; }
            """),
        ["change_while_walking_map_walks_a_snapshot"] = ("walked 4", """
            import { Map } from System.Collections;
            const m = new Map<int, int>();
            m.set(1, 1); m.set(2, 2);
            try { foreach (const [k, v] in m) { m.set(k + 100, v); } return "walked " + m.count(); }
            catch (InvalidOperationException e) { return "InvalidOperationException"; }
            """),
        ["walking_a_copy_is_fine"] = ("1,2,3,2", """
            import { List } from System.Collections;
            function text<T>(items: List<T>): string { let s = ""; for (let i = 0; i < items.count(); i++) { s += (i > 0 ? "," : "") + items[i]; } return s; }

            const l = new List<int> { 1, 2, 3 };
            foreach (const x in l.toList()) { if (x == 2) { l.add(2); } }
            return text(l);
            """),
        ["r01_arrays_are_iterables"] = ("2 10 10 0 3 [1,2,3]", """
            import { Query } from System.Linq;
            import { Iterable } from System.Collections;
            function total(xs: Iterable<int>): int { let t = 0; foreach (const x in xs) { t += x; } return t; }
            function joined<T>(xs: Iterable<T>): string { let t = ""; foreach (const x in xs) { t += (t.length > 0 ? "," : "") + x; } return t; }
            const xs = [1, 2, 3, 4];
            const empty: int[] = [];
            return "" + Query.where([1, 2, 3], (x: int) => x > 1).count() + " " + total(xs) + " " + total([5, 5]) + " " + total(empty)
                + " " + Query.toList(["a", "b", "c"]).count() + " [" + joined([1, 2, 3]) + "]";
            """),
    };

    private static readonly Dictionary<string, (string Says, string Source)> Errors = new()
    {
        ["error_wrong_element_type"] = ("string", """
            import { List } from System.Collections;
            const l = new List<int>();
            l.add("x");
            return 0;
            """),
        ["error_map_wrong_key"] = ("int", """
            import { Map } from System.Collections;
            const m = new Map<string, int>();
            m.set(5, 5);
            return 0;
            """),
    };
}
