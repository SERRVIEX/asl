namespace ASL.Tests.Language;

/// <summary>Classes and their kin: fields, constructors, statics, inheritance and super, abstract and virtual, interfaces, structs, enums, properties, indexers, operators, conversions and casts, generic constraints. Each case returns what it computed; it has to be exactly this.</summary>
public class ClassTests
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

    [Fact]
    public void ScriptsWithTheSameUnionWrittenAlikeEachHaveTheirOwn()
    {
        // Each script's `Circle | Square` is of its own Circle and Square, though the two are written the same
        for (int i = 0; i < 3; i++)
        {
            using ASLScript script = ASLScript.Forge($$"""
                class Circle { public name = "c{{i}}"; }
                class Square { public name = "s{{i}}"; }
                const flip = true;
                const shape: Circle | Square = flip ? new Circle() : new Square();
                return shape.name;
                """);
            Assert.Equal("c" + i, script.Run());
        }
    }

    internal static readonly Dictionary<string, (string Expected, string Source)> Cases = new()
    {
        ["property_name_first_auto_typed_and_any"] = ("1 7 9", """
            class Person { public age: int { get; set; } = 1; }
            const person = new Person();
            const initial = person.age;
            person.age = 7;
            const loose: any = person;
            const typed = loose.age;
            loose.age = 9;
            return initial + " " + typed + " " + person.age;
            """),
        ["property_name_first_computed_typed_and_any"] = ("6 12 15", """
            class Box
            {
                private count = 2;
                public size: int { get { return self.count * 3; } set { self.count = value; } }
            }
            const box = new Box();
            const first = box.size;
            box.size = 4;
            const loose: any = box;
            const second = loose.size;
            loose.size = 5;
            return first + " " + second + " " + box.size;
            """),
        ["property_name_first_private_set_and_static"] = ("2 2 2", """
            class Counter
            {
                public width: int { get; private set; } = 1;
                public static created: int { get; private set; } = 0;
                public Counter() { Counter.created++; }
                public function grow() { self.width++; }
            }
            const counter = new Counter();
            const loose: any = counter;
            loose.grow();
            const other = new Counter();
            return counter.width + " " + loose.width + " " + Counter.created;
            """),
        ["property_name_first_interface_abstract_and_override"] = ("8 8 8", """
            interface Sized { size: int { get; } }
            abstract class Base implements Sized { public abstract size: int { get; } }
            class Box extends Base { public override size: int { get { return 8; } } }
            const box: Base = new Box();
            const contract: Sized = box;
            const loose: any = box;
            return box.size + " " + contract.size + " " + loose.size;
            """),
        ["struct_always_has_zero_constructor"] = ("0 0 7", """
            struct Vec { public x: int; public y: int;
            public Vec(x: int) { self.x = x; self.y = 4; } }
            const zero = new Vec(); const v = new Vec(7); return "" + zero.x + " " + zero.y + " " + v.x;
            """),
        ["class_fields_and_defaults"] = ("orc 10 0 true", """
            class Mob { public name = "orc"; public hp: int = 10; public xp: int; public alive = true; }
            const m = new Mob();
            return m.name + " " + m.hp + " " + m.xp + " " + m.alive;
            """),
        ["class_constructors_overloaded"] = ("a:1 b:7 c:2", """
            class Item {
                public name: string; public count: int;
                public Item(name: string) { self.name = name; self.count = 1; }
                public Item(name: string, count: int) { self.name = name; self.count = count; }
                public Item(count: int) { self.name = "c"; self.count = count; }
                public function text(): string { return self.name + ":" + self.count; }
            }
            return new Item("a").text() + " " + new Item("b", 7).text() + " " + new Item(2).text();
            """),
        ["class_statics"] = ("3 9 hi", """
            class Counter {
                public static made = 0;
                public static function make(): Counter { Counter.made++; return new Counter(); }
                public static function square(x: int): int { return x * x; }
            }
            static class Words { public static function hi(): string { return "hi"; } }
            Counter.make(); Counter.make(); Counter.make();
            return Counter.made + " " + Counter.square(3) + " " + Words.hi();
            """),
        ["class_references_shared"] = ("2 2", """
            class Box { public n = 0; }
            const a = new Box();
            const b = a;
            b.n = 2;
            return a.n + " " + b.n;
            """),
        ["class_null_and_compare"] = ("true false true", """
            class P { }
            let p: P = null;
            const q = new P();
            const r = q;
            return (p == null) + " " + (q == new P()) + " " + (q == r);
            """),
        ["inherit_three_levels_super"] = ("animal:rex dog:rex puppy:rex woof!", """
            class Animal { public name: string; public Animal(n: string) { self.name = n; } public virtual function describe(): string { return "animal:" + self.name; } public virtual function sound(): string { return "..."; } }
            class Dog extends Animal { public Dog(n: string) { super(n); } public override function describe(): string { return super.describe() + " dog:" + self.name; } public override function sound(): string { return "woof"; } }
            class Puppy extends Dog { public Puppy(n: string) { super(n); } public override function describe(): string { return super.describe() + " puppy:" + self.name; } public override function sound(): string { return super.sound() + "!"; } }
            const a: Animal = new Puppy("rex");
            return a.describe() + " " + a.sound();
            """),
        ["inherit_fields_and_protected"] = ("12", """
            class Base { protected hp = 10; public function heal(): int { return self.hp; } }
            class Hero extends Base { public Hero() { self.hp += 2; } }
            return "" + new Hero().heal();
            """),
        ["inherit_field_initializers_order"] = ("base:1 derived:2 ctor:3", """
            class A { public log = "base:1"; }
            class B extends A { public more = " derived:2"; public B() { self.log = self.log + self.more + " ctor:3"; } }
            return new B().log;
            """),
        ["abstract_class"] = ("circle 3 square 4", """
            abstract class Shape { public abstract function name(): string; public abstract function area(): int; public function text(): string { return self.name() + " " + self.area(); } }
            class Circle extends Shape { public override function name(): string { return "circle"; } public override function area(): int { return 3; } }
            class Square extends Shape { public override function name(): string { return "square"; } public override function area(): int { return 4; } }
            const all: Shape[] = [new Circle(), new Square()];
            return all[0].text() + " " + all[1].text();
            """),
        ["virtual_dispatch_in_array"] = ("1,2,1", """
            class A { public virtual function v(): int { return 1; } }
            class B extends A { public override function v(): int { return 2; } }
            const xs: A[] = [new A(), new B(), new A()];
            return xs[0].v() + "," + xs[1].v() + "," + xs[2].v();
            """),
        ["to_string_override"] = ("Point(1,2) and Point(3,4)", """
            class Point { public x: int; public y: int; public Point(x: int, y: int) { self.x = x; self.y = y; } public override function toString(): string { return "Point(" + self.x + "," + self.y + ")"; } }
            return new Point(1, 2) + " and " + new Point(3, 4).toString();
            """),
        ["equals_override"] = ("true false", """
            class Id { public v: int; public Id(v: int) { self.v = v; } public override function equals(other: any): bool { return other is Id o && o.v == self.v; } }
            return new Id(3).equals(new Id(3)) + " " + new Id(3).equals(new Id(4));
            """),
        ["interface_basic"] = ("woof meow", """
            interface ISpeaker { function speak(): string; }
            class Dog implements ISpeaker { public function speak(): string { return "woof"; } }
            class Cat implements ISpeaker { public function speak(): string { return "meow"; } }
            const all: ISpeaker[] = [new Dog(), new Cat()];
            return all[0].speak() + " " + all[1].speak();
            """),
        ["interface_many_and_is"] = ("true true false run swim", """
            interface IRun { function run(): string; }
            interface ISwim { function swim(): string; }
            class Duck implements IRun, ISwim { public function run(): string { return "run"; } public function swim(): string { return "swim"; } }
            class Rock { }
            const d: any = new Duck();
            return (d is IRun) + " " + (d is ISwim) + " " + (new Rock() is IRun) + " " + (d as IRun).run() + " " + (d as ISwim).swim();
            """),
        ["interface_generic"] = ("3 ab", """
            interface IStore<T> { function put(v: T); function count(): int; function first(): T; }
            class Bag<T> implements IStore<T> { private items: T[] = new T[8]; private n = 0; public function put(v: T) { self.items[self.n] = v; self.n++; } public function count(): int { return self.n; } public function first(): T { return self.items[0]; } }
            const ints: IStore<int> = new Bag<int>();
            ints.put(1); ints.put(2); ints.put(3);
            const words: IStore<string> = new Bag<string>();
            words.put("ab");
            return ints.count() + " " + words.first();
            """),
        ["interface_inherited_by_subclass"] = ("hi", """
            interface IHi { function hi(): string; }
            class A implements IHi { public virtual function hi(): string { return "base"; } }
            class B extends A { public override function hi(): string { return "hi"; } }
            const h: IHi = new B();
            return h.hi();
            """),
        ["struct_copies"] = ("1 5", """
            struct Vec { public x: int; public y: int; }
            let a: Vec;
            a.x = 1;
            let b = a;
            b.x = 5;
            return a.x + " " + b.x;
            """),
        ["struct_zero_and_methods"] = ("0,0 3,4 7", """
            struct Vec {
                public x: int; public y: int;
                public function move(dx: int, dy: int) { self.x += dx; self.y += dy; }
                public function sum(): int { return self.x + self.y; }
                public function text(): string { return self.x + "," + self.y; }
            }
            let v: Vec;
            const before = v.text();
            v.move(3, 4);
            return before + " " + v.text() + " " + v.sum();
            """),
        ["struct_passed_by_value"] = ("1 1", """
            struct Cell { public n: int; }
            function bump(c: Cell): int { c.n = c.n + 100; return 1; }
            let c: Cell;
            c.n = 1;
            bump(c);
            return c.n + " " + 1;
            """),
        // A struct local kept in a function's frame (not on the heap) is still a value everywhere it goes
        ["struct_locals_in_a_frame_stay_values"] = ("copy 1.0 2.0,list 1.0 5.0,make 3.0 6.0,twice 3.0 6.0,ref 99.0,method 20.0,boxed 20.0 1.0,closure 7.0,arr 0.0 3.0,reset 0.0,loop 0.0,loop 1.0,loop 2.0", """
            import { List } from System.Collections;
            struct V { public x: double; public y: double; public function bump(): void { self.x += 10; } }
            function make(n: double): V { const v = new V(); v.x = n; v.y = n * 2; return v; }
            function twice(v: V): V { v.x *= 2; return v; }
            function setRef(ref v: V): void { v.x = 99; }
            function run(): string {
            const out = new List<string>();
            const a = new V(); a.x = 1;
            let b = a; b.x = 2;
            out.add($"copy {a.x} {b.x}");
            const list = new List<V>(); list.add(a); a.x = 5;
            out.add($"list {list[0].x} {a.x}");
            const m = make(3); out.add($"make {m.x} {m.y}");
            const t = twice(m); out.add($"twice {m.x} {t.x}");
            let r = new V(); setRef(ref r); out.add($"ref {r.x}");
            let c = new V(); c.bump(); c.bump(); out.add($"method {c.x}");
            const boxed: any = c; c.x = 1; out.add($"boxed {boxed.x} {c.x}");
            const f = () => c.x; c.x = 7; out.add($"closure {f()}");
            const arr = [new V(), new V()]; let e = arr[0]; e.x = 3; out.add($"arr {arr[0].x} {e.x}");
            let z = new V(); z.x = 4; z = new V(); out.add($"reset {z.x}");
            for (let i = 0; i < 3; i++) { const w = new V(); w.x += i; out.add($"loop {w.x}"); }
            return string.join(",", out);
            }
            return run();
            """),
        ["struct_in_array_and_class"] = ("2 9", """
            struct Cell { public n: int; }
            class Grid { public cells: Cell[] = new Cell[3]; public pos: Cell; }
            const g = new Grid();
            g.cells[1].n = 2;
            g.pos.n = 9;
            return g.cells[1].n + " " + g.pos.n;
            """),
        ["struct_constructor"] = ("3,4", """
            struct Vec { public x: int; public y: int; public Vec(x: int, y: int) { self.x = x; self.y = y; } }
            const v = new Vec(3, 4);
            return v.x + "," + v.y;
            """),
        ["string_enums_are_their_texts"] = ("calm angry true a {\"mood\":\"angry\"} Two", """
            enum Mood { Calm = "calm", Angry = "angry" }
            enum Num { One = 1, Two = 2 }
            function say(m: Mood): string { return $"{m}"; }
            const m = Mood.Angry;
            const s: string = m;
            const back = Mood.Calm == "calm";
            let t = "";
            switch (m) { case Mood.Calm: t = "c"; break; case Mood.Angry: t = "a"; break; }
            return $"{say(Mood.Calm)} {s} {back} {t} {JSON.stringify({ mood: m })} {Num.Two}";
            """),
        ["enum_values_and_casts"] = ("0 4 5 true Angry", """
            enum Mood { Calm, Angry = 4, Furious }
            const m = Mood.Angry;
            return (int)Mood.Calm + " " + (int)m + " " + (int)Mood.Furious + " " + (m == Mood.Angry) + " " + m;
            """),
        ["enum_from_int_and_switch"] = ("hot", """
            enum Heat { Cold, Warm, Hot }
            const h = (Heat)2;
            switch (h) { case Heat.Cold: return "cold"; case Heat.Hot: return "hot"; default: return "warm"; }
            """),
        ["enum_as_field_and_param"] = ("Warm", """
            enum Heat { Cold, Warm, Hot }
            class Room { public heat = Heat.Cold; public function warm() { self.heat = Heat.Warm; } }
            function show(h: Heat): string { return "" + h; }
            const r = new Room();
            r.warm();
            return show(r.heat);
            """),
        ["property_auto"] = ("5 1", """
            class P { public hp: int { public get; public set; } = 1; public lives: int { public get; public set; } = 1; }
            const p = new P();
            p.hp = 5;
            return p.hp + " " + p.lives;
            """),
        ["property_computed_and_setter"] = ("12 <hi>", """
            class P {
                private _w = 3;
                private _note = "";
                public area: int { public get { return self._w * 4; } }
                public note: string { public get { return self._note; } public set { self._note = "<" + value + ">"; } }
            }
            const p = new P();
            p.note = "hi";
            return p.area + " " + p.note;
            """),
        ["property_private_set"] = ("2", """
            class Score { public points: int { public get; private set; } public function add() { self.points = self.points + 2; } }
            const s = new Score();
            s.add();
            return "" + s.points;
            """),
        ["property_compound_assignment"] = ("15 7", """
            class P { public hp: int { public get; public set; } = 10; }
            const p = new P();
            p.hp += 5;
            let q = new P();
            q.hp -= 3;
            return p.hp + " " + q.hp;
            """),
        ["property_static"] = ("2", """
            class Game { private static _level = 1; public static level: int { public get { return Game._level; } public set { Game._level = value; } } }
            Game.level = 2;
            return "" + Game.level;
            """),
        ["property_in_interface"] = ("7", """
            interface IHas { size: int { get; } }
            class Thing implements IHas { public size: int { public get { return 7; } } }
            const h: IHas = new Thing();
            return "" + h.size;
            """),
        ["indexer_get_set"] = ("1,9,3 3", """
            class Row {
                private cells: int[] = [1, 2, 3];
                public self[i: int]: int { public get { return self.cells[i]; } public set { self.cells[i] = value; } }
                public function count(): int { return self.cells.length; }
            }
            const r = new Row();
            r[1] = 9;
            return r[0] + "," + r[1] + "," + r[2] + " " + r.count();
            """),
        ["indexer_string_key_and_compound"] = ("hp=12", """
            import { Map } from System.Collections;
            class Stats {
                private values = new Map<string, int>();
                public self[key: string]: int { public get { return self.values.getOr(key, 0); } public set { self.values.set(key, value); } }
            }
            const s = new Stats();
            s["hp"] = 10;
            s["hp"] += 2;
            return "hp=" + s["hp"];
            """),
        ["indexers_told_apart_by_type"] = ("B a! named xk=v; | B named yk=v;", """
            class Box {
                items: string[] = ["a", "b", "c"];
                names = "";
                public self[index: int]: string { public get { return self.items[index]; } public set { self.items[index] = value; } }
                public self[name: string]: string { public get { return "named " + name + self.names; } public set { self.names = self.names + name + "=" + value + ";"; } }
            }
            const b = new Box();
            b[1] = "B";
            b["k"] = "v";
            b[0] += "!";
            const d: any = b;
            return b[1] + " " + b[0] + " " + b["x"] + " | " + d[1] + " " + d["y"];
            """),
        ["operators_arithmetic_and_compare"] = ("4,6 -2,-2 true false 2,4", """
            struct Vec {
                public x: int; public y: int;
                public Vec(x: int, y: int) { self.x = x; self.y = y; }
                public static operator +(a: Vec, b: Vec): Vec { return new Vec(a.x + b.x, a.y + b.y); }
                public static operator -(a: Vec, b: Vec): Vec { return new Vec(a.x - b.x, a.y - b.y); }
                public static operator *(a: Vec, k: int): Vec { return new Vec(a.x * k, a.y * k); }
                public static operator ==(a: Vec, b: Vec): bool { return a.x == b.x && a.y == b.y; }
                public static operator !=(a: Vec, b: Vec): bool { return !(a == b); }
                public function text(): string { return self.x + "," + self.y; }
            }
            const a = new Vec(1, 2);
            const b = new Vec(3, 4);
            return (a + b).text() + " " + (a - b).text() + " " + (a == new Vec(1, 2)) + " " + (a != new Vec(1, 2)) + " " + (a * 2).text();
            """),
        ["operators_compound_and_class"] = ("15", """
            class Money {
                public cents: int;
                public Money(c: int) { self.cents = c; }
                public static operator +(a: Money, b: Money): Money { return new Money(a.cents + b.cents); }
            }
            let m = new Money(5);
            m += new Money(10);
            return "" + m.cents;
            """),
        ["operators_unary"] = ("-3 4", """
            struct N {
                public v: int;
                public N(v: int) { self.v = v; }
                public static operator -(a: N): N { return new N(-a.v); }
                public static operator ++(a: N): N { return new N(a.v + 1); }
            }
            let n = new N(3);
            const neg = -n;
            n++;
            return neg.v + " " + n.v;
            """),
        ["numeric_widening_narrowing"] = ("300 44 3 -3 1.5 255 97 b", """
            const i = 300;
            const l: long = i;
            const b = (byte)i;
            const d = 3.99;
            const trunc = (int)d;
            const neg = (int)-3.99;
            const f = (double)3 / 2;
            const back = (byte)-1;
            const code = (int)'a';
            const ch = (char)98;
            return l + " " + b + " " + trunc + " " + neg + " " + f + " " + back + " " + code + " " + ch;
            """),
        ["user_conversions"] = ("250 250 7", """
            class Money {
                public cents: int;
                public Money(c: int) { self.cents = c; }
                public static implicit operator(m: Money): int { return m.cents; }
                public static explicit operator(m: Money): byte { return (byte)m.cents; }
            }
            const m = new Money(250);
            const n: int = m;
            const small = (byte)new Money(263);
            return n + " " + (int)m + " " + small;
            """),
        ["is_as_and_patterns"] = ("dog:rex null true false", """
            class Animal { public name = "?"; }
            class Dog extends Animal { public Dog() { self.name = "rex"; } }
            class Cat extends Animal { }
            const a: Animal = new Dog();
            const c: Animal = new Cat();
            let said = "";
            if (a is Dog d) { said = "dog:" + d.name; }
            const asDog = c as Dog;
            return said + " " + (asDog == null ? "null" : "dog") + " " + (a is Animal) + " " + (c is Dog);
            """),
        ["cast_failure_is_catchable"] = ("caught InvalidCastException", """
            class A { } class B extends A { } class C extends A { }
            const a: A = new B();
            try { const c = (C)a; return "no"; }
            catch (InvalidCastException e) { return "caught InvalidCastException"; }
            """),
        ["any_to_and_from"] = ("5 hi 3.5 true", """
            const xs: any[] = [5, "hi", 3.5, true];
            const n: int = xs[0];
            const s: string = xs[1];
            const d: double = xs[2];
            const b: bool = xs[3];
            return n + " " + s + " " + d + " " + b;
            """),
        ["any_holding_objects"] = ("rex 2", """
            class Dog { public name = "rex"; public function legs(): int { return 4; } }
            const thing: any = new Dog();
            const back = (Dog)thing;
            const list: any = [1, 2];
            return back.name + " " + list.length;
            """),
        ["generic_class_constraint"] = ("2 orc,rat", """
            import { List } from System.Collections;
            class Entity { public name: string; public Entity(n: string) { self.name = n; } }
            class Mob extends Entity { public Mob(n: string) { super(n); } }
            class Repo<T extends Entity> {
                private items = new List<T>();
                public function add(e: T) { self.items.add(e); }
                public function count(): int { return self.items.count(); }
                public function names(): string { let s = ""; for (let i = 0; i < self.items.count(); i++) { s += (i > 0 ? "," : "") + self.items[i].name; } return s; }
            }
            const r = new Repo<Mob>();
            r.add(new Mob("orc")); r.add(new Mob("rat"));
            return r.count() + " " + r.names();
            """),
        ["generic_interface_constraint"] = ("3", """
            interface IScored { function score(): int; }
            class Hit implements IScored { public v: int; public Hit(v: int) { self.v = v; } public function score(): int { return self.v; } }
            function best<T implements IScored>(items: T[]): int { let b = 0; foreach (const x in items) { if (x.score() > b) { b = x.score(); } } return b; }
            return "" + best([new Hit(1), new Hit(3), new Hit(2)]);
            """),
        ["generic_class_inheritance"] = ("7 8", """
            class Box<T> { public value: T; public Box(v: T) { self.value = v; } public virtual function get(): T { return self.value; } }
            class IntBox extends Box<int> { public IntBox(v: int) { super(v); } public override function get(): int { return self.value + 1; } }
            const b: Box<int> = new IntBox(7);
            return new IntBox(7).value + " " + b.get();
            """),
        ["nested_generic_types"] = ("3", """
            import { List, Map } from System.Collections;
            const m = new Map<string, List<int>>();
            m.set("a", new List<int>());
            m.get("a").add(1); m.get("a").add(2); m.get("a").add(3);
            return "" + m.get("a").count();
            """),
        ["u01_object_unions_from_a_choice"] = ("1 b is b SECOND a circle {\"kind\":\"a\",\"x\":1} meow", """
            type A = { kind: "a", x: int, label: string };
            type B = { kind: "b", y: string, label: string };
            class Circle { public r = 2; public name = "circle"; }
            class Square { public side = 3; public name = "square"; }
            class Animal { public virtual function speak(): string { return "..."; } }
            class Dog extends Animal { public override function speak(): string { return "woof"; } }
            class Cat extends Animal { public override function speak(): string { return "meow"; } }
            function pick(c: bool): A | B { return c ? { kind: "a", x: 1, label: "first" } : { kind: "b", y: "s", label: "second" }; }
            const flip = true;
            const v = flip ? { kind: "a", x: 1 } : { kind: "b", y: "s" };
            const w = flip ? { n: 1, s: "x" } : { n: 2, s: "y" };
            const n: int = w.n;
            const u = pick(false);
            const shape: Circle | Square = flip ? new Circle() : new Square();
            const k = u.kind;
            let says = "";
            if (u.kind == "b") { says = "is b"; }
            const pet = flip ? new Cat() : new Dog();
            return "" + n + " " + k + " " + says + " " + u.label.toUpper() + " " + v.kind + " " + shape.name + " " + JSON.stringify(v) + " " + pet.speak();
            """),
        ["u02_generic_object_types_by_their_fields"] = ("int 2 | text X | int 5 | text HI | a1 | b6 | n8", """
            type Box<T> = { value: T };
            type Pair<A, B> = { first: A, second: B };
            function show(b: Box<int>): string { return "int " + (b.value + 1); }
            function show(b: Box<string>): string { return "text " + b.value.toUpper(); }
            function both(p: Pair<int, string>): string { return p.second + p.first; }
            function both(p: Pair<string, int>): string { return p.first + (p.second * 2); }
            function take(b: Box<string>): string { return b.value; }
            function deep(b: Box<Box<int>>): int { return b.value.value; }
            const n = { value: 4 };
            const t = { value: "hi" };
            const named = { value: "n", tag: "t" };
            const inner = { value: { value: 8 } };
            return show({ value: 1 }) + " | " + show({ value: "x" }) + " | " + show(n) + " | " + show(t)
                + " | " + both({ first: 1, second: "a" }) + " | " + both({ first: "b", second: 3 }) + " | " + take(named) + deep(inner);
            """),
        ["s01_statics_of_a_generic_hold_their_declared_values"] = ("5 5 string K true false 3 7", """
            class K { }
            class Box<T>
            {
                public static n: int = 5;
                public static name: string = typeof(T).name;
                public static isText: bool = Box<T>.decide();
                public static made = 0;
                private static function decide(): bool { return typeof(T) == typeof(string); }
                public Box() { Box<T>.made++; }
            }
            class Plain { public static n: int = 7; }
            new Box<string>();
            new Box<string>();
            new Box<string>();
            return "" + Box<string>.n + " " + Box<K>.n + " " + Box<string>.name + " " + Box<K>.name + " " + Box<string>.isText + " " + Box<K>.isText
                + " " + Box<string>.made + " " + Plain.n;
            """),
    };

    private static readonly Dictionary<string, (string Says, string Source)> Errors = new()
    {
        ["string_enum_takes_only_its_texts"] = ("\"happy\" is not", """
            enum Mood { Calm = "calm", Angry = "angry" }
            const m: Mood = "happy";
            return m;
            """),
        ["string_enum_takes_no_plain_string"] = ("string is not", """
            enum Mood { Calm = "calm", Angry = "angry" }
            function f(s: string): Mood { return s; }
            return f("calm");
            """),
        ["enum_of_texts_and_numbers"] = ("all texts or all numbers", """
            enum Mood { Calm = "calm", Angry = 2 }
            return 1;
            """),
        ["generic_object_type_of_another_argument"] = ("'{ value: int }' is not a 'Box<string>': its 'value' is a 'int', not a 'string'", """
            type Box<T> = { value: T };
            const wrong = { value: 3 };
            const s: Box<string> = wrong;
            return 0;
            """),
        ["error_new_abstract"] = ("abstract", """
            abstract class Shape { public abstract function area(): int; }
            const s = new Shape();
            return 0;
            """),
        ["error_missing_abstract"] = ("area", """
            abstract class Shape { public abstract function area(): int; }
            class Bad extends Shape { }
            return 0;
            """),
        ["error_missing_interface_member"] = ("speak", """
            interface ISpeaker { function speak(): string; }
            class Mute implements ISpeaker { }
            return 0;
            """),
        ["error_private_field"] = ("private", """
            class A { private secret = 1; }
            return new A().secret;
            """),
        ["error_private_set"] = ("points", """
            class Score { public points: int { public get; private set; } }
            const s = new Score();
            s.points = 5;
            return 0;
            """),
        ["error_extends_final"] = ("final", """
            final class Sealed { }
            class More extends Sealed { }
            return 0;
            """),
        ["error_constraint_not_met"] = ("Entity", """
            class Entity { }
            class Repo<T extends Entity> { }
            const r = new Repo<string>();
            return 0;
            """),
        ["error_unknown_member"] = ("has no", """
            class A { public x = 1; }
            return new A().y;
            """),
        ["error_wrong_constructor_args"] = ("A", """
            class A { public A(n: int) { } }
            const a = new A("x");
            return 0;
            """),
        ["error_narrowing_needs_cast"] = ("cast", """
            const big: long = 5;
            const small: int = big;
            return 0;
            """),
        ["error_static_class_new"] = ("static", """
            static class Util { public static function f(): int { return 1; } }
            const u = new Util();
            return 0;
            """),
        ["error_struct_extends"] = ("struct", """
            class A { }
            struct S extends A { }
            return 0;
            """),
    };
}
