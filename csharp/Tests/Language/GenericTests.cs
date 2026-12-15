namespace ASL.Tests.Language;

/// <summary>Generics: classes, structs and methods with type parameters, constraints, statics per instantiation, inference, the root's methods through a constraint on numbers and strings. Each case returns what it computed; it has to be exactly this.</summary>
public class GenericTests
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
        ["inherited_generic_methods_use_declaring_arguments"] = ("1 2", """
            import { List } from System.Collections;
            class Ints extends List<int> { public Ints() { super(); } }
            const items = new Ints(); items.add(1); items.add(2);
            const view: List<int> = items;
            return "" + view.get(0) + " " + view.get(1);
            """),
        ["inherited_generic_interface_methods_keep_arguments"] = ("6 hi", """
            interface IBox<T> { function map<R>(change: Func<T, R>): R; }
            class Box<T> implements IBox<T> {
                public value: T;
                public Box(value: T) { self.value = value; }
                public function map<R>(change: Func<T, R>): R { return change(self.value); }
            }
            class Child extends Box<int> { public Child() { super(3); } }
            const box: IBox<int> = new Child();
            return "" + box.map(x => x * 2) + " " + box.map(x => "hi");
            """),
        ["generic_interface_methods_keep_method_arguments"] = ("6 hi", """
            interface IBox<T> { function map<R>(change: Func<T, R>): R; }
            class Box<T> implements IBox<T> {
                public value: T;
                public Box(value: T) { self.value = value; }
                public function map<R>(change: Func<T, R>): R { return change(self.value); }
            }
            const box: IBox<int> = new Box<int>(3);
            return "" + box.map(x => x * 2) + " " + box.map(x => "hi");
            """),
        ["type_parameter_converts_to_constraint"] = ("9", """
            import { List } from System.Collections;
            class Card { public rank: int; public Card(rank: int) { self.rank = rank; }
            public function compareTo(other: Card): int { return self.rank - other.rank; } }
            function largest<T extends Card>(items: List<T>): T { let best = items[0];
            foreach (const c in items) { if (c.compareTo(best) > 0) { best = c; } } return best; }
            return largest(new List<Card> { new Card(2), new Card(9), new Card(3) }).rank;
            """),
        ["g01_classes_structs_methods_and_constraints"] = ("""n20 2 2 9 zoo 8.0 5 a 2 dog one1 0 true 0.0 2 7""", """
            import { List, Map } from System.Collections;
            import { IComparable } from System;
            class Box<T> { public value: T; public static made = 0; public Box(v: T) { self.value = v; Box.made++; } public function map<U>(f: Func<T, U>): Box<U> { return new Box<U>(f(self.value)); } }
            struct Pair<A, B> { public first: A; public second: B; }
            interface Shape { function area(): double; }
            class Sq implements Shape { public side: double = 2.0; public function area(): double { return self.side * self.side; } }
            class Animal { public virtual function name(): string { return "animal"; } }
            class Dog extends Animal { public override function name(): string { return "dog"; } }
            function biggest<T extends IComparable<T>>(items: List<T>): T { let best = items[0]; foreach (const x in items) { if (x.compareTo(best) > 0) best = x; } return best; }
            function total<S implements Shape>(all: S[]): double { let t = 0.0; foreach (const s in all) t += s.area(); return t; }
            function first<T>(xs: T[]): T { return xs[0]; }
            function pick<T>(a: T, b: T, left: bool): T { return left ? a : b; }
            function names<T extends Animal>(xs: List<T>): string { let s = ""; foreach (const x in xs) s += x.name(); return s; }
            function swap<A, B>(p: Pair<A, B>): Pair<B, A> { let q: Pair<B, A>; q.first = p.second; q.second = p.first; return q; }
            function defaultOf<T>(): T { let v: T; return v; }
            class Node<T> { public value: T; public next: Node<T>? = null; public Node(v: T) { self.value = v; } }
            function count<T>(n: Node<T>?): int { let c = 0; let at = n; while (at != null) { c++; at = at.next; } return c; }
            const b = new Box<int>(20);
            const s = b.map(x => "n" + x);
            const bs = new Box<string>("x");
            const ints = new List<int>(); ints.add(3); ints.add(9); ints.add(4);
            const words = new List<string>(); words.add("pear"); words.add("zoo"); words.add("apple");
            let p: Pair<int, string>; p.first = 1; p.second = "one";
            const q = swap(p);
            const dogs = new List<Dog>(); dogs.add(new Dog());
            const chain = new Node<string>("a"); chain.next = new Node<string>("b");
            const nested = new Map<string, List<Box<int>>>(); nested.set("k", new List<Box<int>>()); nested.get("k").add(new Box<int>(7));
            return s.value + " " + Box<int>.made + " " + Box<string>.made + " " + biggest(ints) + " " + biggest(words) + " " + total([new Sq(), new Sq()])
              + " " + first([5, 6]) + " " + first(["a"]) + " " + pick(1, 2, false) + " " + names(dogs) + " " + q.first + q.second
              + " " + defaultOf<int>() + " " + (defaultOf<string>() == null) + " " + defaultOf<double>() + " " + count(chain) + " " + nested.get("k")[0].value;
            """),
        ["g02_the_root_methods_through_a_type_parameter"] = ("""-1 1 9 truetruefalse true 3s2.5 pear""", """
            import { List } from System.Collections;
            import { IComparable } from System;
            function big<T extends IComparable<T>>(a: T, b: T): T { return a.compareTo(b) >= 0 ? a : b; }
            function eq<T>(a: T, b: T): bool { return a.equals(b); }
            function h<T>(a: T): int { return a.getHashCode(); }
            function t<T>(a: T): string { return a.toString(); }
            let out = "" + "a".compareTo("b") + " " + (3).compareTo(2) + " " + big(3, 9);
            out += " " + eq(1, 1) + eq("x", "x") + eq(1.5, 2.5) + " " + (h("ab") == "ab".getHashCode()) + " " + t(3) + t("s") + t(2.5);
            out += " " + big("pear", "apple");
            return out;
            """),
    };
}
