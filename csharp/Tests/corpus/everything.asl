module Example
{
    // Everything ASL does, each a check against the answer written beside it: values and their comparisons,
    // operators, text, classes and what they can do (inheritance, abstract, virtual, statics, properties,
    // indexers, operators, conversions), interfaces, generics, structs, enums, any, object, unions, object
    // types, JSON, closures, control flow, exceptions, generators and collections. It prints one line a
    // section and every check that gave something else, so its golden says each section passed.
    import { List, Map, Set, Queue, Stack } from System.Collections;
    import { Math, Random, DateTime } from System;
    import { StringBuilder, Strings, Numbers, Regex } from System.Text;
    import { SHA256, MD5, SHA1, CRC32 } from System.Security;
    import { Path } from System.IO;
    import { Uri } from System.Net;

    // ---- the checker ---------------------------------------------------------------------------------

    public class Check
    {
        public static checks = 0;
        public static failed = 0;
        public static report = "";

        // Compared as text, so what a value prints is checked with it
        public static function eq(label: string, actual: string, expected: string)
        {
            Check.checks++;
            if (actual != expected)
            {
                Check.failed++;
                Check.report = Check.report + "  FAIL " + label + ": got [" + actual + "] expected [" + expected + "]\n";
            }
        }

        // The same through an any: what it holds printed when it runs
        public static function same(label: string, actual: any, expected: string)
        {
            Check.eq(label, "" + actual, expected);
        }

        // A check that may throw: what it threw is what it gave
        public static function attempt(label: string, work: Func<string>, expected: string)
        {
            let actual = "";
            try { actual = work(); }
            catch (Exception e) { actual = "threw " + e.message(); }
            Check.eq(label, actual, expected);
        }

        public static function yes(label: string, condition: bool)
        {
            Check.eq(label, condition ? "true" : "false", "true");
        }

        public static function no(label: string, condition: bool)
        {
            Check.eq(label, condition ? "true" : "false", "false");
        }

        // A section's line: how many checks it made, and whether all passed
        public static function section(name: string, from: int, failedBefore: int): string
        {
            const made = Check.checks - from;
            const bad = Check.failed - failedBefore;
            return name + ": " + made + " checks, " + (bad == 0 ? "all pass" : bad + " FAILED") + "\n";
        }
    }

    // ---- classes ------------------------------------------------------------------------------------

    public interface INamed
    {
        function name(): string;
    }

    public interface ISpeaker extends INamed
    {
        function speak(): string;
    }

    public interface IScored
    {
        function score(): int;
    }

    public abstract class Animal implements ISpeaker
    {
        public static made = 0;
        protected _name: string;
        public legs: int { get; set; } = 4;
        public kind: string { get { return "animal"; } }

        public Animal(name: string) { self._name = name; Animal.made++; }

        public function name(): string { return self._name; }
        public abstract function speak(): string;
        public virtual function describe(): string { return self._name + " says " + self.speak(); }
        public override function toString(): string { return "Animal(" + self._name + ")"; }
    }

    public class Dog extends Animal implements IScored
    {
        public tricks: int = 0;

        public Dog(name: string) { super(name); }
        public Dog(name: string, tricks: int) { super(name); self.tricks = tricks; }

        public override function speak(): string { return "woof"; }
        public function score(): int { return 10 + self.tricks; }
        public override function toString(): string { return "Dog(" + self._name + ")"; }
    }

    public class Puppy extends Dog
    {
        public Puppy(name: string) { super(name, 1); self.legs = 4; }
        public override function speak(): string { return "yip"; }
        public override function describe(): string { return "little " + super.describe(); }
    }

    public class Bird extends Animal
    {
        public Bird(name: string) { super(name); self.legs = 2; }
        public override function speak(): string { return "tweet"; }
    }

    // Equality, hashing and ordering of its own
    public class Card
    {
        public rank: int;
        public suit: string;
        public Card(rank: int, suit: string) { self.rank = rank; self.suit = suit; }
        public override function equals(other: any): bool
        {
            if (other is Card c) { return c.rank == self.rank && c.suit == self.suit; }
            return false;
        }
        public override function getHashCode(): int { return self.rank * 31 + self.suit.length; }
        public function compareTo(other: Card): int { return self.rank - other.rank; }
        public override function toString(): string { return self.rank + self.suit; }
    }

    // Properties, an indexer, statics
    public class Grid
    {
        private cells: int[];
        public static created: int { get; private set; } = 0;
        public width: int { get; private set; }
        public size: int { get { return self.cells.length; } }

        public Grid(width: int, height: int) { self.width = width; self.cells = new int[width * height]; Grid.created++; }

        public self[x: int, y: int]: int
        {
            get { return self.cells[y * self.width + x]; }
            set { self.cells[y * self.width + x] = value; }
        }
    }

    // A struct with operators and conversions
    public struct Vec
    {
        public x: int;
        public y: int;
        public Vec(x: int, y: int) { self.x = x; self.y = y; }
        public function length2(): int { return self.x * self.x + self.y * self.y; }
        public static operator +(a: Vec, b: Vec): Vec { return new Vec(a.x + b.x, a.y + b.y); }
        public static operator *(a: Vec, k: int): Vec { return new Vec(a.x * k, a.y * k); }
        public static operator -(a: Vec): Vec { return new Vec(-a.x, -a.y); }
        public static operator ==(a: Vec, b: Vec): bool { return a.x == b.x && a.y == b.y; }
        public static operator !=(a: Vec, b: Vec): bool { return !(a == b); }
        public override function toString(): string { return "(" + self.x + "," + self.y + ")"; }
    }

    public struct Money
    {
        public cents: int;
        public Money(cents: int) { self.cents = cents; }
        public static operator +(a: Money, b: Money): Money { return new Money(a.cents + b.cents); }
        public static implicit operator(m: Money): int { return m.cents; }
        public static explicit operator(m: Money): byte { return (byte)m.cents; }
    }

    public enum Mood { Calm, Happy = 4, Angry }

    public flags Perm { None = 0, Read = 1, Write = 2, Run = 4 }

    // Generics: classes, constraints, methods, a generic interface closed over its implementer
    public class Box<T>
    {
        public value: T;
        public Box(value: T) { self.value = value; }
        public function map<U>(f: (v: T) => U): Box<U> { return new Box<U>(f(self.value)); }
        public override function toString(): string { return "Box(" + self.value + ")"; }
    }

    public interface ICopy<T> { function copy(): T; }

    public class Sheep extends Animal implements ICopy<Sheep>
    {
        public Sheep(name: string) { super(name); }
        public override function speak(): string { return "baa"; }
        public function copy(): Sheep { return new Sheep(self._name + "'"); }
    }

    public class Kennel<T extends Animal implements IScored>
    {
        private items = new List<T>();
        public function add(item: T) { self.items.add(item); }
        public function total(): int { let sum = 0; foreach (const a in self.items) { sum += a.score(); } return sum; }
        public function names(): string { return string.join(",", self.items.select(a => a.name()).toArray()); }
    }

    public static class Gen
    {
        public static function first<T>(items: T[]): T { return items[0]; }
        public static function swap<A, B>(a: A, b: B): string { return "" + b + a; }
        public static function largest<T extends Card>(items: List<T>): T
        {
            let best = items[0];
            foreach (const c in items) { if (c.compareTo(best) > 0) { best = c; } }
            return best;
        }
    }

    public type Direction = "row" | "column";
    public type Size = "small" | "large" | int;
    public type Item = { title: string, price: int, rare?: bool, level?: int };
    public type Shop = { cards: Item[], count: int };
    public type PadProps = { width?: int, fill?: string };
    public type Op = (a: int, b: int) => int;

    public class GameError extends Exception
    {
        public code: int;
        public GameError(message: string, code: int) { super(message); self.code = code; }
    }

    // ---- the program ---------------------------------------------------------------------------------

    public class Program
    {
        public static function run(): string
        {
            let out = "";
            out = out + Program.values();
            out = out + Program.operators();
            out = out + Program.text();
            out = out + Program.classes();
            out = out + Program.interfaces();
            out = out + Program.generics();
            out = out + Program.structs();
            out = out + Program.enums();
            out = out + Program.anys();
            out = out + Program.unions();
            out = out + Program.objects();
            out = out + Program.closures();
            out = out + Program.flow();
            out = out + Program.collections();
            out = out + Program.library();
            out = out + "total: " + Check.checks + " checks, " + Check.failed + " failed\n";
            return out + Check.report;
        }

        // Every kind of value, and comparing it with itself and with the others
        public static function values(): string
        {
            const from = Check.checks;
            const before = Check.failed;

            const b: byte = 255;
            const i = 42;
            const l = 42L;
            const f = 1.5f;
            const d = 1.5;
            const c = 'A';
            const s = "text";
            const t = true;
            Check.eq("byte", "" + b, "255");
            Check.eq("int", "" + i, "42");
            Check.eq("long", "" + l, "42");
            Check.eq("float", "" + f, "1.5");
            Check.eq("double", "" + d, "1.5");
            Check.eq("double whole", "" + 3.0, "3.0");
            Check.eq("char", "" + c, "A");
            Check.eq("bool", "" + t, "true");
            Check.eq("hex", "" + 0xFF, "255");
            Check.eq("binary", "" + 0b1010, "10");
            Check.eq("separators", "" + 1_000_000, "1000000");

            // the same value across kinds
            Check.yes("int == long", i == l);
            Check.yes("int == double", 42 == 42.0);
            Check.yes("float == double", f == d);
            Check.yes("char == int", c == 65);
            Check.yes("byte == int", b == 255);
            Check.no("int != double fraction", 42 == 42.5);
            Check.yes("int < double", 1 < 1.5);
            Check.yes("long > int", 5000000000L > 2000000000);
            Check.yes("char order", 'a' < 'b');
            Check.yes("string ==", s == "te" + "xt");
            Check.no("string case", s == "Text");
            Check.yes("bool ==", t == !false);

            // limits
            Check.eq("int max", "" + int.maxValue, "2147483647");
            Check.eq("int min", "" + int.minValue, "-2147483648");
            Check.eq("int wraps", "" + (int.maxValue + 1), "-2147483648");
            Check.eq("long max", "" + long.maxValue, "9223372036854775807");
            Check.eq("byte wraps", "" + (byte)(b + 1), "0");
            Check.eq("int division", "" + (7 / 2), "3");
            Check.eq("int division negative", "" + (-7 / 2), "-3");
            Check.eq("remainder", "" + (-7 % 3), "-1");
            Check.eq("double division", "" + (7 / 2.0), "3.5");
            Check.eq("float third", "" + (1f / 3f), "0.33333334");
            Check.eq("double tenth", "" + (0.1 + 0.2), "0.30000000000000004");
            Check.eq("NaN", "" + (0.0 / 0.0), "NaN");
            Check.eq("Infinity", "" + (1.0 / 0.0), "Infinity");
            Check.eq("-Infinity", "" + (-1.0 / 0.0), "-Infinity");
            Check.no("NaN never equals itself", double.NaN == double.NaN);
            const nan = 0.0 / 0.0;
            Check.yes("NaN != itself", nan != nan);

            // conversions
            Check.eq("double to int truncates", "" + (int)3.99, "3");
            Check.eq("negative to int truncates", "" + (int)-3.99, "-3");
            Check.eq("int to char", "" + (char)66, "B");
            Check.eq("char to int", "" + (int)'a', "97");
            Check.eq("long to int", "" + (int)4294967297L, "1");
            Check.eq("int to double", "" + (double)7, "7.0");
            Check.eq("parse int", "" + int.parse("-12"), "-12");
            Check.eq("parse double", "" + double.parse("2.5"), "2.5");
            Check.eq("parse bool", "" + bool.parse("true"), "true");
            let parsed: int;
            Check.no("tryParse fails", int.tryParse("12x", out parsed));
            Check.yes("tryParse works", int.tryParse("77", out parsed));
            Check.eq("tryParse value", "" + parsed, "77");
            let threw = false;
            try { int.parse(" 1"); } catch (FormatException e) { threw = true; }
            Check.yes("parse is strict", threw);

            // nullable values
            let maybe: int? = null;
            Check.yes("nullable null", maybe == null);
            Check.eq("nullable fallback", "" + (maybe ?? 9), "9");
            maybe = 3;
            Check.eq("nullable set", "" + (maybe! + 1), "4");
            let none: string = null;
            Check.eq("null string joins as nothing", "[" + none + "]", "[]");
            let nothing: int? = null;
            Check.eq("null int writes null", "[" + nothing + "]", "[null]");
            none ??= "filled";
            Check.eq("??=", none, "filled");

            // inference: the type is the value's
            const inferred = 2 * 3.0;
            Check.eq("inferred double", "" + inferred, "6.0");
            const sum = 1 + 2L;
            Check.eq("inferred long", "" + (sum * 3000000000L), "9000000000");
            return Check.section("values", from, before);
        }

        public static function operators(): string
        {
            const from = Check.checks;
            const before = Check.failed;
            let x = 5;
            Check.eq("postfix", "" + x++, "5");
            Check.eq("after postfix", "" + x, "6");
            Check.eq("prefix", "" + ++x, "7");
            Check.eq("prefix down", "" + --x, "6");
            x += 4; Check.eq("+=", "" + x, "10");
            x -= 3; Check.eq("-=", "" + x, "7");
            x *= 2; Check.eq("*=", "" + x, "14");
            x /= 4; Check.eq("/=", "" + x, "3");
            x %= 2; Check.eq("%=", "" + x, "1");
            x <<= 4; Check.eq("<<=", "" + x, "16");
            x >>= 2; Check.eq(">>=", "" + x, "4");
            x |= 3; Check.eq("|=", "" + x, "7");
            x &= 5; Check.eq("&=", "" + x, "5");
            x ^= 1; Check.eq("^=", "" + x, "4");
            Check.eq("~", "" + ~0, "-1");
            Check.eq(">>", "" + (-16 >> 2), "-4");
            Check.eq(">>>", "" + (-16 >>> 28), "15");
            Check.eq("precedence", "" + (2 + 3 * 4), "14");
            Check.eq("parentheses", "" + ((2 + 3) * 4), "20");
            Check.eq("unary minus", "" + -(-3), "3");
            Check.eq("ternary", (x > 3 ? "big" : "small"), "big");
            Check.eq("nested ternary", (x > 10 ? "a" : x > 3 ? "b" : "c"), "b");

            // short circuits: the right side not run
            let ran = 0;
            const f1 = false && (ran++ > 0);
            const t1 = true || (ran++ > 0);
            Check.eq("&& and || short-circuit", "" + ran + f1 + t1, "0falsetrue");
            Check.yes("!", !(1 > 2));

            // ?. and ??
            let dog: Dog = null;
            Check.eq("?. on null", "" + (dog?.name() ?? "none"), "none");
            dog = new Dog("rex");
            Check.eq("?. on value", "" + (dog?.name() ?? "none"), "rex");
            const legs = dog?.legs;
            Check.eq("?. int member", "" + legs, "4");

            // string + anything
            Check.eq("string + int", "a" + 1 + 2, "a12");
            Check.eq("int + int + string", 1 + 2 + "a", "3a");
            Check.eq("string + double", "x" + 2.5, "x2.5");
            Check.eq("string + char", "x" + 'y', "xy");
            Check.eq("string + bool", "x" + false, "xfalse");
            Check.eq("char + int", "" + ('a' + 1), "98");
            return Check.section("operators", from, before);
        }

        public static function text(): string
        {
            const from = Check.checks;
            const before = Check.failed;
            const s = "Hello, World";
            Check.eq("length", "" + s.length, "12");
            Check.eq("substring", s.substring(7), "World");
            Check.eq("substring len", s.substring(0, 5), "Hello");
            Check.eq("indexOf", "" + s.indexOf("o"), "4");
            Check.eq("indexOf missing", "" + s.indexOf("z"), "-1");
            Check.yes("contains", s.contains("lo, W"));
            Check.yes("startsWith", s.startsWith("Hell"));
            Check.yes("endsWith", s.endsWith("rld"));
            Check.eq("replace", s.replace("l", "L"), "HeLLo, WorLd");
            Check.eq("toUpper", s.toUpper(), "HELLO, WORLD");
            Check.eq("toLower", s.toLower(), "hello, world");
            Check.eq("trim", "  a b  ".trim(), "a b");
            Check.eq("split", "" + "a,b,,c".split(",").length, "4");
            Check.eq("join", string.join("-", ["x", "y", "z"]), "x-y-z");
            Check.eq("charAt", "" + s.charAt(1), "e");
            Check.eq("index", "" + s[4], "o");
            Check.eq("emoji length", "" + "😀a".length, "2");
            Check.eq("emoji index", "" + "😀a"[1], "a");
            Check.eq("substring outside", "[" + s.substring(50, 2) + "]", "[]");
            Check.yes("isEmpty", string.isEmpty(""));
            Check.yes("compare less", Strings.compare("apple", "banana") < 0);
            Check.eq("compare same", "" + Strings.compare("a", "a"), "0");
            let chars = "";
            foreach (const ch in "abc") { chars = chars + ch + "."; }
            Check.eq("foreach chars", chars, "a.b.c.");
            Check.yes("isLetter", char.isLetter('q'));
            Check.yes("isDigit", char.isDigit('7'));
            Check.eq("char toUpper", "" + char.toUpper('q'), "Q");

            // interpolation and formats
            const hp = 7;
            const max = 10;
            Check.eq("interpolation", $"hp {hp} of {max}", "hp 7 of 10");
            Check.eq("expression inside", $"{hp * 2 + 1}", "15");
            Check.eq("width", $"[{hp,4}]", "[   7]");
            Check.eq("left width", $"[{hp,-4}]", "[7   ]");
            Check.eq("N0", $"{1234567:N0}", "1,234,567");
            Check.eq("0.00", $"{3.14159:0.00}", "3.14");
            Check.eq("D3", $"{7:D3}", "007");
            Check.eq("P0", $"{0.25:P0}", "25%");
            Check.eq("raw", """a "quoted" b""", "a \"quoted\" b");
            Check.eq("escapes", "tab\there".length + "", "8");

            const sb = new StringBuilder();
            sb.append("a");
            sb.append(1);
            sb.append('c');
            Check.eq("StringBuilder", sb.toString(), "a1c");
            return Check.section("text", from, before);
        }

        public static function classes(): string
        {
            const from = Check.checks;
            const before = Check.failed;
            const made = Animal.made;
            const rex = new Dog("rex");
            const ace = new Dog("ace", 3);
            const bit = new Puppy("bit");
            const tweety = new Bird("tweety");
            Check.eq("static counted", "" + (Animal.made - made), "4");
            Check.eq("virtual", rex.speak(), "woof");
            Check.eq("override", bit.speak(), "yip");
            Check.eq("super call", bit.describe(), "little bit says yip");
            Check.eq("base calls override", tweety.describe(), "tweety says tweet");
            Check.eq("overloaded constructor", "" + ace.tricks, "3");
            Check.eq("constructor chain", "" + bit.tricks, "1");
            Check.eq("auto property start", "" + rex.legs, "4");
            Check.eq("auto property set", "" + tweety.legs, "2");
            Check.eq("property with body", rex.kind, "animal");
            Check.eq("toString", "" + rex, "Dog(rex)");
            Check.eq("inherited toString", "" + tweety, "Animal(tweety)");
            Check.eq("toString explicit", bit.toString(), "Dog(bit)");

            // held as its base, it is still itself
            const zoo: Animal[] = [rex, bit, tweety];
            let sounds = "";
            foreach (const a in zoo) { sounds = sounds + a.speak() + " "; }
            Check.eq("dispatch through base", sounds, "woof yip tweet ");

            // is, as, casts
            const some: Animal = bit;
            Check.yes("is own class", some is Puppy);
            Check.yes("is base", some is Dog);
            Check.yes("is root", some is Animal);
            Check.no("is sibling", some is Bird);
            Check.yes("is interface", some is IScored);
            Check.no("bird is not scored", (tweety as Animal) is IScored);
            Check.eq("as works", "" + ((some as Dog) != null), "true");
            Check.eq("as fails to null", "" + ((some as Bird) == null), "true");
            if (some is Dog dd) { Check.eq("is names it", "" + dd.tricks, "1"); }
            Check.eq("cast", "" + ((Dog)some).score(), "11");
            let castFailed = false;
            try { const b = (Bird)some; } catch (InvalidCastException e) { castFailed = true; }
            Check.yes("bad cast throws", castFailed);

            // reference equality, and equality of one's own
            const rex2 = rex;
            Check.yes("same reference", rex == rex2);
            Check.no("different objects", rex == new Dog("rex"));
            const c1 = new Card(10, "h");
            const c2 = new Card(10, "h");
            const c3 = new Card(3, "s");
            Check.yes("equals overridden", c1.equals(c2));
            Check.no("equals other", c1.equals(c3));
            Check.no("== is still reference", c1 == c2);
            Check.yes("hash agrees", c1.getHashCode() == c2.getHashCode());
            const cards = new List<Card> { c1, c3, new Card(7, "d") };
            cards.sort();
            Check.eq("sorted by compareTo", "" + cards[0] + cards[1] + cards[2], "3s7d10h");
            Check.yes("list contains by equals", cards.contains(new Card(7, "d")));
            const seen = new Set<Card>();
            seen.add(c1);
            Check.yes("set by equals", seen.contains(c2));

            // properties, indexer, statics
            const created = Grid.created;
            const g = new Grid(3, 2);
            g[2, 1] = 9;
            g[0, 0] = 1;
            Check.eq("indexer", "" + g[2, 1] + g[0, 0] + g[1, 1], "910");
            Check.eq("computed property", "" + g.size, "6");
            Check.eq("private set", "" + g.width, "3");
            Check.eq("static property", "" + (Grid.created - created), "1");

            // object initializer
            const fido = new Dog("fido") { tricks = 5 };
            Check.eq("initializer", "" + fido.score(), "15");

            // exceptions of one's own
            try { throw new GameError("bad", 7); }
            catch (GameError e) { Check.eq("own exception", e.message() + e.code, "bad7"); }
            return Check.section("classes", from, before);
        }

        public static function speakAll(items: ISpeaker[]): string
        {
            let all = "";
            foreach (const s in items) { all = all + s.name() + ":" + s.speak() + " "; }
            return all;
        }

        public static function interfaces(): string
        {
            const from = Check.checks;
            const before = Check.failed;
            const rex = new Dog("rex");
            const dolly = new Sheep("dolly");
            const speakers: ISpeaker[] = [rex, dolly];
            Check.eq("through interface", Program.speakAll(speakers), "rex:woof dolly:baa ");
            const named: INamed = dolly;
            Check.eq("inherited interface", named.name(), "dolly");
            Check.yes("interface is", named is ISpeaker);
            Check.yes("interface to class", named is Sheep);
            const scored: IScored = new Puppy("p");
            Check.eq("interface on subclass", "" + scored.score(), "11");
            const copy = dolly.copy();
            Check.eq("generic interface", copy.name(), "dolly'");
            const copier: ICopy<Sheep> = dolly;
            Check.eq("generic interface held", copier.copy().copy().name(), "dolly''");
            Check.no("copy is new", copy == dolly);
            const list = new List<INamed> { rex, dolly };
            Check.eq("interface list", string.join(",", list.select(n => n.name()).toArray()), "rex,dolly");
            return Check.section("interfaces", from, before);
        }

        public static function generics(): string
        {
            const from = Check.checks;
            const before = Check.failed;
            const bi = new Box<int>(4);
            const bs = bi.map<string>(v => "n" + v);
            Check.eq("generic class", "" + bi, "Box(4)");
            Check.eq("generic method", "" + bs, "Box(n4)");
            Check.eq("generic map inferred", "" + bi.map(v => v * 2.5).value, "10.0");
            const nested = new Box<Box<string>>(new Box<string>("in"));
            Check.eq("nested generic", nested.value.value, "in");
            const kennel = new Kennel<Dog>();
            kennel.add(new Dog("a", 1));
            kennel.add(new Puppy("b"));
            Check.eq("constrained generic", "" + kennel.total(), "22");
            Check.eq("constrained members", kennel.names(), "a,b");
            Check.eq("generic function", Gen.first(["x", "y"]), "x");
            Check.eq("generic function int", "" + (Gen.first([5, 6]) + 1), "6");
            Check.eq("two parameters", Gen.swap(1, "b"), "b1");
            Check.eq("constraint on method", "" + Gen.largest(new List<Card> { new Card(2, "c"), new Card(9, "d"), new Card(4, "s") }), "9d");
            const pairs = new Map<string, List<int>>();
            pairs["odd"] = new List<int> { 1, 3 };
            pairs["odd"].add(5);
            Check.eq("generic in generic", "" + pairs["odd"].count(), "3");
            const boxes = new List<Box<int>>();
            for (let i = 0; i < 3; i++) { boxes.add(new Box<int>(i * i)); }
            Check.eq("list of generic", "" + boxes.sum(b => b.value), "5");
            return Check.section("generics", from, before);
        }

        public static function bump(v: Vec): Vec { v.x = v.x + 100; return v; }
        public static function bumpRef(ref v: Vec) { v.x = v.x + 100; }

        public static function structs(): string
        {
            const from = Check.checks;
            const before = Check.failed;
            const a = new Vec(1, 2);
            let b = a;
            b.x = 10;
            Check.eq("struct copied", "" + a + b, "(1,2)(10,2)");
            const bumped = Program.bump(a);
            Check.eq("passed by value", "" + a + bumped, "(1,2)(101,2)");
            let r = new Vec(1, 1);
            Program.bumpRef(ref r);
            Check.eq("ref", "" + r, "(101,1)");
            const zero = new Vec();
            Check.eq("zero struct", "" + zero, "(0,0)");
            Check.eq("operator +", "" + (a + new Vec(3, 4)), "(4,6)");
            Check.eq("operator * int", "" + (a * 3), "(3,6)");
            Check.eq("unary operator", "" + -a, "(-1,-2)");
            Check.yes("operator ==", a == new Vec(1, 2));
            Check.yes("operator !=", a != b);
            Check.eq("method", "" + new Vec(3, 4).length2(), "25");
            const arr = new Vec[2];
            arr[1].y = 5;
            Check.eq("array of structs", "" + arr[0] + arr[1], "(0,0)(0,5)");
            const list = new List<Vec> { a };
            let got = list[0];
            got.x = 50;
            Check.eq("list keeps its copy", "" + list[0], "(1,2)");
            const m = new Money(5);
            Check.eq("own operator", "" + (m + new Money(2)).cents, "7");
            Check.eq("implicit conversion", "" + (m + 7), "12");
            const asInt: int = m;
            Check.eq("implicit to int", "" + asInt, "5");
            Check.eq("explicit conversion", "" + (byte)new Money(258), "2");
            return Check.section("structs", from, before);
        }

        public static function enums(): string
        {
            const from = Check.checks;
            const before = Check.failed;
            const m = Mood.Happy;
            Check.eq("enum name", "" + m, "Happy");
            Check.eq("enum value", "" + (int)m, "4");
            Check.eq("enum next", "" + (int)Mood.Angry, "5");
            Check.eq("enum first", "" + (int)Mood.Calm, "0");
            Check.yes("enum ==", m == Mood.Happy);
            Check.yes("enum order", Mood.Calm < Mood.Angry);
            Check.eq("int to enum", "" + (Mood)5, "Angry");
            let said = "";
            switch (m)
            {
                case Mood.Calm: said = "calm"; break;
                case Mood.Happy: said = "happy"; break;
                default: said = "other"; break;
            }
            Check.eq("switch on enum", said, "happy");
            let p = Perm.Read | Perm.Run;
            Check.eq("flags value", "" + (int)p, "5");
            Check.yes("flag set", (p & Perm.Run) != Perm.None);
            Check.no("flag not set", (p & Perm.Write) != Perm.None);
            p = p | Perm.Write;
            Check.eq("flag added", "" + (int)p, "7");
            p = p & ~Perm.Read;
            Check.eq("flag removed", "" + (int)p, "6");
            return Check.section("enums", from, before);
        }

        // ---- any: everything done to it worked out when it runs ----------------------------------------

        public static function twice(x: int): int { return x * 2; }
        public static function greet(name: string, mark = "!"): string { return "hi " + name + mark; }
        public static function total(...values: int[]): int { let s = 0; foreach (const v in values) { s += v; } return s; }
        public static function apply(f: any, value: any): any { return f(value); }

        public static function anys(): string
        {
            const from = Check.checks;
            const before = Check.failed;

            // every kind of value held, printed and compared
            let a: any = 5;
            Check.same("any int", a, "5");
            Check.same("any int + 1", a + 1, "6");
            Check.same("any int * double", a * 1.5, "7.5");
            Check.yes("any == int", a == 5);
            Check.yes("any < int", a < 6);
            a = "five";
            Check.same("any string", a, "five");
            Check.same("any string length", a.length, "4");
            Check.same("any string method", a.toUpper(), "FIVE");
            Check.same("any string + any", a + a, "fivefive");
            Check.yes("any string ==", a == "five");
            a = 2.5;
            Check.same("any double", a, "2.5");
            a = true;
            Check.same("any bool", a, "true");
            Check.yes("any bool condition", a ? true : false);
            a = 'z';
            Check.same("any char", a, "z");
            a = 7L;
            Check.same("any long", a + 1, "8");
            a = null;
            Check.same("any null", a, "null");
            Check.yes("any null == null", a == null);
            a = [1, 2, 3];
            Check.same("any array length", a.length, "3");
            Check.same("any array index", a[1], "2");
            a[1] = 20;
            Check.same("any array write", a[1], "20");
            Check.same("any array prints", a, "[1,20,3]");

            Check.same("array real type through any", a.getType(), "int[]");
            const realArray = [1, 2.5];
            Check.eq("array numeric common type", "" + realArray.getType(), "double[]");
            const inferred = [2, 'c', "hello", { name: "hehe" }];
            const dynamicInferred: any = inferred;
            Check.eq("array union type", "" + inferred.getType(), "(int | char | string | { name: string })[]");
            Check.same("array union type through any", dynamicInferred.getType(), "(int | char | string | { name: string })[]");
            let inferredText = "";
            foreach (const item in inferred)
            {
                if (item is int n) inferredText += n;
                else if (item is char c) inferredText += c;
                else if (item is string text) inferredText += text;
                else if (item is { name: string } named) inferredText += named.name;
                inferredText += "|";
            }
            Check.eq("array union narrowing", inferredText, "2|c|hello|hehe|");
            const growing: any = {};
            const sameGrowing: any = growing;
            growing.name = "x";
            sameGrowing["count"] = 3;
            Check.same("added field through alias", sameGrowing.name, "x");
            Check.same("added indexed field", growing.count, "3");
            Check.eq("added fields in keys", string.join(",", Object.keys(growing)), "name,count");
            Check.eq("added fields in JSON", JSON.stringify(growing), "{\"name\":\"x\",\"count\":3}");
            Check.same("added fields print", growing, "{\"name\":\"x\",\"count\":3}");

            // a class through any: fields, properties, methods, virtual dispatch, inheritance
            let pet: any = new Puppy("bit");
            Check.same("any method", pet.speak(), "yip");
            Check.same("any inherited method", pet.name(), "bit");
            Check.same("any super chain", pet.describe(), "little bit says yip");
            Check.same("any field", pet.tricks, "1");
            pet.tricks = 4;
            Check.same("any field write", pet.score(), "14");
            Check.same("any property", pet.legs, "4");
            pet.legs = 3;
            Check.same("any property write", pet.legs, "3");
            Check.same("any computed property", pet.kind, "animal");
            Check.same("any toString", pet, "Dog(bit)");
            Check.same("any missing member", pet.wings, "null");
            Check.yes("any is class", pet is Dog);
            Check.yes("any is interface", pet is ISpeaker);
            const typed: Dog = pet;
            Check.eq("any into a type", typed.name(), "bit");
            let wrong = false;
            try { const bird: Bird = pet; } catch (InvalidCastException e) { wrong = true; }
            Check.yes("any into the wrong type throws", wrong);

            // a struct through any is a copy
            const v = new Vec(1, 2);
            let av: any = v;
            Check.same("any struct field", av.x, "1");
            Check.same("any struct method", av.length2(), "5");
            av.x = 9;
            Check.eq("any struct is a copy", "" + v.x, "1");

            // collections through any
            const list: any = new List<int> { 3, 1, 2 };
            Check.same("any list count", list.count(), "3");
            list.add(0);
            list.sort();
            Check.eq("any list index", "" + list[0] + list[3], "03");
            const g2: any = new Grid(2, 2);
            g2[1, 1] = 7;
            Check.same("any multiple indices", g2[1, 1], "7");
            Check.same("any list query", list.where(x => x > 1).count(), "2");
            const map: any = new Map<string, int>();
            map.set("k", 4);
            Check.same("any map", map.get("k"), "4");
            Check.same("any map has", map.has("q"), "false");

            // functions held in any: typed functions, arrows, defaults, rest, extra and missing arguments
            const f: any = Program.twice;
            Check.same("any function call", f(21), "42");
            const g: any = x => x * 3;
            Check.same("any untyped arrow", g(5), "15");
            Check.same("any nonnumeric multiplication", g("ab"), "NaN");
            Check.yes("double.isNaN", double.isNaN(g("ab")));
            const h: any = (x, y) => "" + x + y;
            Check.same("any missing argument is null", h(1), "1null");
            Check.same("any extra argument ignored", h(1, 2, 3), "12");
            const gr: any = Program.greet;
            Check.same("any default used", gr("ada"), "hi ada!");
            Check.same("any default given", gr("ada", "?"), "hi ada?");
            const tot: any = Program.total;
            Check.same("any rest", tot(1, 2, 3, 4), "10");
            Check.same("any rest none", tot(), "0");
            Check.same("function through any parameter", Program.apply(x => x + "!", "go"), "go!");
            const back: (x: int) => int = f;
            Check.eq("any back into a function type", "" + back(4), "8");
            const ret: any = () => { };
            Check.same("any omitted return", ret(), "null");
            let nullCall = false;
            try { const nf: any = null; nf(1); } catch (NullReferenceException e) { nullCall = true; }
            Check.yes("calling a null any throws", nullCall);

            // any in a list, sorted out by is
            const mixed = new List<any> { 1, "two", 3.0, new Dog("d"), null, true };
            let kinds = "";
            foreach (const m in mixed)
            {
                if (m is int) { kinds = kinds + "i"; }
                else if (m is string) { kinds = kinds + "s"; }
                else if (m is double) { kinds = kinds + "d"; }
                else if (m is Animal) { kinds = kinds + "a"; }
                else if (m == null) { kinds = kinds + "n"; }
                else { kinds = kinds + "?"; }
            }
            Check.eq("is on list of any", kinds, "isdan?");

            // object: nothing done until it is narrowed
            const u: object = "secret";
            let ulen = -1;
            if (u is string us) { ulen = us.length; }
            Check.eq("object narrowed", "" + ulen, "6");
            const un: object = 12;
            Check.eq("object cast", "" + ((int)un + 1), "13");
            return Check.section("any", from, before);
        }

        // ---- unions, narrowing, object types, JSON -------------------------------------------------

        public static function size(s: Size): string
        {
            if (s is int n) { return "n" + (n + 1); }
            return "s" + s;
        }

        public static function unions(): string
        {
            const from = Check.checks;
            const before = Check.failed;
            let dir: Direction = "row";
            Check.yes("string union ==", dir == "row");
            Check.eq("string union length", "" + dir.length, "3");
            dir = "column";
            Check.eq("string union set", dir, "column");
            Check.eq("union int", Program.size(4), "n5");
            Check.eq("union string", Program.size("small"), "ssmall");
            let sz: Size = "large";
            Check.yes("union == literal", sz == "large");
            sz = 12;
            Check.yes("union == number", sz == 12);
            let ms: string | null = null;
            Check.yes("string or null", ms == null);
            ms = "x";
            Check.eq("narrowed after set", "" + ms.length, "1");

            // narrowing of nullable values
            let n: int? = Program.maybeNumber(true);
            let narrowed = 0;
            if (n != null) { narrowed = n + 1; }
            Check.eq("narrowed by != null", "" + narrowed, "8");
            const animal: Animal = new Dog("nd", 2);
            if (animal is Dog) { Check.eq("narrowed by is", "" + animal.tricks, "2"); }
            const early = Program.earlyReturn(null) + Program.earlyReturn(5);
            Check.eq("narrowed after early return", early, "none6");
            Check.eq("narrowed on the right of &&", "" + (n != null && n > 3), "true");
            return Check.section("unions", from, before);
        }

        public static function maybeNumber(give: bool): int? { return give ? 7 : null; }
        public static function earlyReturn(x: int?): string { if (x == null) { return "none"; } return "" + (x + 1); }

        public static function objects(): string
        {
            const from = Check.checks;
            const before = Check.failed;
            const card: Item = { title: "Wheat", price: 3 };
            Check.eq("object field", card.title + card.price, "Wheat3");
            Check.yes("optional missing", card.rare == null);
            Check.eq("optional fallback", "" + (card.level ?? 1), "1");
            Check.no("optional bool as condition", card.rare ? true : false);
            const rare: Item = { ...card, price: 9, rare: true };
            Check.eq("spread and override", rare.title + rare.price + rare.rare, "Wheat9true");
            Check.eq("spread leaves the original", "" + card.price, "3");
            const title = "Corn";
            const price = 2;
            const short: Item = { title, price };
            Check.eq("shorthand", short.title + short.price, "Corn2");
            const loose = { d: 23, name: "n", inner: { deep: true } };
            Check.eq("literal type", "" + (loose.d + 1) + loose.inner.deep, "24true");
            Check.eq("keys", string.join(",", Object.keys(loose)), "d,name,inner");
            Check.same("member by name", loose["name"], "n");
            Check.eq("object prints as JSON", "" + card, "{\"title\":\"Wheat\",\"price\":3}");
            const rows = [{ n: 1 }, { n: 2 }];
            Check.eq("array of objects", "" + (rows[0].n + rows[1].n), "3");
            const tools = { double: (x: int) => x * 2 };
            Check.eq("function field", "" + tools.double(5), "10");
            const asItem: Item = Program.describeItem({ title: "Hay", price: 1, level: 3 });
            Check.eq("structural parameter", "" + asItem.level, "3");

            // JSON
            const parsed = JSON.parse("{\"cards\":[{\"title\":\"A\",\"price\":2},{\"title\":\"B\",\"price\":5}],\"count\":2,\"ok\":true,\"none\":null}");
            Check.same("JSON read", parsed.cards[1].title, "B");
            Check.same("JSON number", parsed.cards[0].price + parsed.cards[1].price, "7");
            Check.same("JSON bool", parsed.ok, "true");
            Check.same("JSON null", parsed.none, "null");
            Check.same("JSON missing", parsed.nothing, "null");
            const shop: Shop = JSON.parse("{\"cards\":[{\"title\":\"A\",\"price\":2}],\"count\":1}");
            Check.eq("JSON into a type", shop.cards[0].title + shop.count, "A1");
            let badJson = "";
            try { const bad: Shop = JSON.parse("{\"cards\":[]}"); } catch (Exception e) { badJson = "threw"; }
            Check.eq("JSON missing field throws", badJson, "threw");
            let syntax = "";
            try { JSON.parse("{oops"); } catch (Exception e) { syntax = e.message(); }
            Check.yes("JSON syntax error says where", syntax.startsWith("Unexpected token"));
            Check.eq("stringify object", JSON.stringify({ a: 1, b: "x", c: [1, 2] }), "{\"a\":1,\"b\":\"x\",\"c\":[1,2]}");
            Check.eq("stringify list", JSON.stringify(new List<int> { 1, 2 }), "[1,2]");
            Check.eq("stringify struct", JSON.stringify(new Vec(1, 2)), "{\"x\":1,\"y\":2}");
            Check.eq("stringify NaN", JSON.stringify([0.0 / 0.0]), "[null]");
            Check.eq("stringify string escapes", JSON.stringify("a\"b\n"), "\"a\\\"b\\n\"");
            Check.eq("stringify keeps keys", JSON.stringify({ a: 1, b: 2 }, ["b"]), "{\"b\":2}");
            Check.eq("stringify indents", JSON.stringify({ a: 1 }, null, 2), "{\n  \"a\": 1\n}");
            const round: any = JSON.parse(JSON.stringify({ x: 1.5, s: "q", list: [true, false] }));
            Check.same("JSON round trip", round.x + round.s + round.list[1], "1.5qfalse");
            return Check.section("objects", from, before);
        }

        public static function describeItem(item: Item): Item { return item; }

        // ---- closures and functions ----------------------------------------------------------------

        public static function counter(): Func<int>
        {
            let n = 0;
            return () => { n++; return n; };
        }

        public static function closures(): string
        {
            const from = Check.checks;
            const before = Check.failed;
            const c1 = Program.counter();
            const c2 = Program.counter();
            c1(); c1();
            Check.eq("closure keeps its state", "" + c1() + c2(), "31");
            let shared = 1;
            const addShared = () => { shared += 10; };
            addShared();
            Check.eq("closure shares the variable", "" + shared, "11");
            const fs = new List<Func<int>>();
            for (let i = 0; i < 3; i++) { fs.add(() => i); }
            Check.eq("for gives each pass its own", "" + fs[0]() + fs[1]() + fs[2](), "012");
            const words = ["a", "b"];
            const gs = new List<Func<string>>();
            foreach (const w in words) { gs.add(() => w); }
            Check.eq("foreach gives each pass its own", gs[0]() + gs[1](), "ab");
            const twice: Func<int, int> = x => x * 2;
            const add: Func<int, int, int> = (p, q) => { return p + q; };
            const square = (x: int) => x * x;
            Check.eq("Func", "" + twice(4) + add(1, 2) + square(5), "8325");
            const op: Op = (p, q) => p - q;
            Check.eq("function type", "" + op(9, 4), "5");
            let said = "";
            const say: Action<string> = s => { said = said + s; };
            say("x"); say("y");
            Check.eq("Action", said, "xy");
            const compose = (f: Func<int, int>, g: Func<int, int>) => (x: int) => g(f(x));
            Check.eq("functions returning functions", "" + compose(twice, square)(3), "36");
            const named: Func<int, int> = Program.twice;
            Check.eq("method as a value", "" + named(6), "12");
            const floor: Func<double, double> = Math.floor;
            Check.eq("library function as a value", "" + floor(2.7), "2.0");
            Check.eq("recursion", "" + Program.fib(20), "6765");
            Check.eq("default parameter", Program.greet("x"), "hi x!");
            Check.eq("rest parameter", "" + Program.total(1, 2, 3), "6");
            Check.eq("rest from array", "" + Program.total([4, 5]), "9");
            let outA: int;
            let refB = 1;
            Program.fill(out outA, ref refB);
            Check.eq("out and ref", "" + outA + refB, "12");
            Check.eq("props destructured", Program.pad("x", { width: 4 }), "x...");
            Check.eq("props defaults", Program.pad("x", { }), "x.......");
            Check.eq("props given", Program.pad("x", { width: 3, fill: "-" }), "x--");
            return Check.section("closures", from, before);
        }

        public static function fib(n: int): int { return n < 2 ? n : Program.fib(n - 1) + Program.fib(n - 2); }
        public static function fill(out a: int, ref b: int) { a = 1; b++; }
        public static function pad(text: string, { width = 8, fill = "." }: PadProps): string
        {
            let s = text;
            while (s.length < width) { s = s + fill; }
            return s;
        }

        // ---- control flow, switch, exceptions, generators ------------------------------------------

        public static function grade(hp: int, boss: bool): string
        {
            return hp switch { <= 0 => "dead", < 30 => "hurt", 50 or 60 => "half", _ when boss => "boss", _ => "fine" };
        }

        public static function numbers(n: int): Iterable<int>
        {
            for (let i = 1; i <= n; i++) { yield i * i; }
        }

        public static function guarded(log: List<string>): Iterable<int>
        {
            try { yield 1; yield 2; yield 3; }
            finally { log.add("closed"); }
        }

        public static function flow(): string
        {
            const from = Check.checks;
            const before = Check.failed;
            let s = "";
            for (let i = 0; i < 10; i++)
            {
                if (i == 2) { continue; }
                if (i == 5) { break; }
                s = s + i;
            }
            Check.eq("for continue break", s, "0134");
            let w = 0;
            while (w < 5) { w += 2; }
            Check.eq("while", "" + w, "6");
            let d = 10;
            do { d++; } while (d < 5);
            Check.eq("do runs once", "" + d, "11");
            let nested = "";
            for (let i = 0; i < 3; i++) { for (let j = 0; j < 3; j++) { if (j > i) { break; } nested = nested + i + j + " "; } }
            Check.eq("nested loops", nested, "00 10 11 20 21 22 ");
            let sw = "";
            foreach (const word in ["a", "bb", "ccc", "zz"])
            {
                switch (word)
                {
                    case "a": sw = sw + "1"; break;
                    case "bb":
                    case "ccc": sw = sw + "2"; break;
                    default: sw = sw + "x"; break;
                }
            }
            Check.eq("switch on strings, falling into one", sw, "122x");
            Check.eq("switch expression", Program.grade(-1, false) + Program.grade(10, false) + Program.grade(50, false) + Program.grade(80, true) + Program.grade(80, false), "deadhurthalfbossfine");

            // exceptions
            let log = "";
            try { log = log + "t"; throw new InvalidOperationException("boom"); }
            catch (ArgumentException e) { log = log + "wrong"; }
            catch (InvalidOperationException e) { log = log + "c:" + e.message(); }
            finally { log = log + "f"; }
            Check.eq("try catch finally", log, "tc:boomf");
            Check.eq("finally on return", Program.returnsThroughFinally(), "ret");
            Check.eq("finally ran", Program.finallyLog, "F");
            let caught = "";
            try { const z = 0; const q = 5 / z; } catch (DivideByZeroException e) { caught = "div"; }
            try { const arr = new int[2]; arr[5] = 1; } catch (Exception e) { caught = caught + ",index"; }
            try { let dd: Dog = null; dd.speak(); } catch (NullReferenceException e) { caught = caught + ",null"; }
            Check.eq("runtime faults are exceptions", caught, "div,index,null");
            let rethrown = "";
            try { try { throw new FormatException("inner"); } catch (FormatException e) { throw new GameError("outer:" + e.message(), 2); } }
            catch (GameError e) { rethrown = e.message(); }
            Check.eq("throw from catch", rethrown, "outer:inner");
            let general = "";
            try { throw new GameError("g", 1); } catch (Exception e) { general = e is GameError ? "own" : "other"; }
            Check.eq("caught as its base", general, "own");

            // generators
            let squares = "";
            foreach (const sq in Program.numbers(4)) { squares = squares + sq + " "; }
            Check.eq("yield", squares, "1 4 9 16 ");
            const glog = new List<string>();
            foreach (const v in Program.guarded(glog)) { if (v == 2) { break; } }
            Check.eq("break closes the generator", string.join(",", glog.toArray()), "closed");
            let lazy = 0;
            foreach (const v in Program.numbers(1000000)) { lazy = v; if (v > 50) { break; } }
            Check.eq("generators are lazy", "" + lazy, "64");
            return Check.section("flow", from, before);
        }

        public static finallyLog = "";
        public static function returnsThroughFinally(): string
        {
            try { return "ret"; }
            finally { Program.finallyLog = Program.finallyLog + "F"; }
        }

        // ---- collections and the library -----------------------------------------------------------

        public static function collections(): string
        {
            const from = Check.checks;
            const before = Check.failed;
            const list = new List<int> { 5, 3, 8, 1 };
            list.add(4);
            list.insert(0, 9);
            Check.eq("list add insert", string.join(",", list.toArray()), "9,5,3,8,1,4");
            list.removeAt(1);
            list.remove(8);
            Check.eq("list remove", string.join(",", list.toArray()), "9,3,1,4");
            Check.eq("indexOf contains", "" + list.indexOf(1) + list.contains(4) + list.contains(7), "2truefalse");
            list.sort();
            Check.eq("sort", string.join(",", list.toArray()), "1,3,4,9");
            list.sort((a, b) => b - a);
            Check.eq("sort by", string.join(",", list.toArray()), "9,4,3,1");
            list.reverse();
            Check.eq("reverse", string.join(",", list.toArray()), "1,3,4,9");
            Check.eq("first last", "" + list.first() + list.last(), "19");
            Check.eq("where select", string.join(",", list.where(x => x > 2).select(x => x * 10).toArray()), "30,40,90");
            Check.eq("select with index", string.join(",", list.select((x, i) => x + i).toArray()), "1,4,6,12");
            Check.eq("some all", "" + list.some(x => x > 8) + list.all(x => x > 0) + list.all(x => x > 1), "truetruefalse");
            Check.eq("count sum", "" + list.count(x => x % 2 == 1) + " " + list.sum(x => x), "3 17");
            Check.eq("average", "" + list.average(x => x), "4.25");
            Check.eq("minBy maxBy", "" + list.minBy(x => Math.abs(x - 5)) + list.maxBy(x => x), "49");
            Check.eq("orderBy", string.join(",", new List<string> { "ccc", "a", "bb" }.orderBy(s => s.length).toArray()), "a,bb,ccc");
            Check.eq("orderByDescending", string.join(",", new List<int> { 2, 9, 4 }.orderByDescending(x => x).toArray()), "9,4,2");
            Check.eq("take skip", string.join(",", list.skip(1).take(2).toArray()), "3,4");
            Check.eq("find", "" + list.findIndex(x => x == 4) + list.find(x => x > 3, -1) + list.find(x => x > 99, -1), "24-1");
            Check.eq("firstOrDefault", "" + new List<int>().firstOrDefault(x => true), "0");
            Check.eq("slice", string.join(",", list.slice(1, 2).toArray()), "3,4");
            let each = 0;
            list.forEach(x => { each += x; });
            Check.eq("forEach", "" + each, "17");
            let outOfRange = false;
            try { const bad = list[10]; } catch (Exception e) { outOfRange = true; }
            Check.yes("list index out of range throws", outOfRange);

            const m = new Map<string, int> { ["a"] = 1 };
            m["b"] = 2;
            m.set("c", 3);
            Check.eq("map get", "" + m["a"] + m.get("b") + m.getOr("z", 0), "120");
            Check.eq("map has count", "" + m.has("c") + m.has("z") + m.count(), "truefalse3");
            m.removeKey("a");
            let pairs = "";
            foreach (const p in m) { pairs = pairs + p.key + "=" + p.value + " "; }
            Check.eq("map in order", pairs, "b=2 c=3 ");
            const keys = string.join("", m.keys().toList());
            const valueSum = m.values().sum(v => v);
            Check.eq("map keys values", keys + "|" + valueSum, "bc|5");
            let found: int;
            Check.eq("tryGet", "" + m.tryGet("c", out found, -1) + found, "true3");
            const byObject = new Map<Card, string>();
            byObject.set(new Card(1, "h"), "one");
            Check.eq("map key by equals", byObject.getOr(new Card(1, "h"), "none"), "one");

            const set = new Set<int>();
            set.add(1); set.add(2); set.add(1);
            Check.eq("set unique", "" + set.count(), "2");
            const q = new Queue<string>();
            q.enqueue("a"); q.enqueue("b");
            Check.eq("queue", q.dequeue() + q.peek(), "ab");
            const st = new Stack<string>();
            st.push("a"); st.push("b");
            Check.eq("stack", st.pop() + st.peek(), "ba");

            const grid = new int[3][];
            for (let i = 0; i < 3; i++) { grid[i] = new int[i + 1]; }
            grid[2][2] = 7;
            Check.eq("jagged array", "" + grid[2].length + grid[2][2], "37");
            const counts = new int[4];
            counts[1] += 3;
            counts[1]++;
            Check.eq("array defaults and compound", string.join(",", counts), "0,4,0,0");
            const narrow = new byte[1];
            narrow[0] = 250;
            narrow[0] += 10;
            Check.eq("byte array wraps", "" + narrow[0], "4");

            // Math
            Check.eq("abs min max", "" + Math.abs(-3) + Math.min(2, 5) + Math.max(2, 5), "325");
            Check.eq("clamp", "" + Math.clamp(15, 0, 10) + Math.clamp(-1, 0, 10), "100");
            Check.eq("floor ceil", "" + Math.floor(-1.5) + " " + Math.ceil(-1.5), "-2.0 -1.0");
            Check.eq("round halves away", "" + Math.round(2.5) + " " + Math.round(-2.5), "3.0 -3.0");
            Check.eq("sqrt pow", "" + Math.sqrt(16.0) + " " + Math.pow(2.0, 10.0), "4.0 1024.0");
            Check.eq("lerp", "" + Math.lerp(0.0, 10.0, 0.25), "2.5");
            Check.eq("floorToInt", "" + Math.floorToInt(-0.5), "-1");
            Check.eq("PI", "" + Math.PI(), "3.141592653589793");
            return Check.section("collections", from, before);
        }

        // ---- the library, and more through any -----------------------------------------------------

        public static function kindOf(value: any): string
        {
            return value switch { int n when n > 100 => "big int", int => "int", string s => "string " + s.length, Animal a => "animal " + a.name(), null => "null", _ => "other" };
        }

        public static function library(): string
        {
            const from = Check.checks;
            const before = Check.failed;
            Check.eq("Random seeded", "" + (new Random(0).nextLong() == (long)0xe220a8397b1dcdafL), "true");
            const r1 = new Random(42);
            const r2 = new Random(42);
            Check.yes("Random repeats from its seed", r1.nextInt() == r2.nextInt() && r1.range(0, 100) == r2.range(0, 100));
            let inRange = true;
            const rr = new Random(7);
            for (let i = 0; i < 1000; i++) { const v = rr.range(3, 9); if (v < 3 || v >= 9) { inRange = false; } }
            Check.yes("Random range [min, max)", inRange);
            Check.eq("SHA256", SHA256.ofText("abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
            Check.eq("MD5", MD5.ofText("abc"), "900150983cd24fb0d6963f7d28e17f72");
            Check.eq("SHA1", SHA1.ofText("abc"), "a9993e364706816aba3e25717850c26c9cd0d89d");
            Check.eq("CRC32", CRC32.hexOfText("abc"), "352441c2");
            Check.eq("padLeft", Strings.padLeft("a", 4, "xy"), "xyxa");
            Check.eq("fixed rounds half away", Numbers.fixed(0.125, 2), "0.13");
            Check.eq("fixed on the exact value", Numbers.fixed(9.995, 2), "9.99");
            Check.eq("Path", Path.withoutExtension("a/b.tar.gz"), "a/b.tar");
            const day = DateTime.fromParts(2026, 10, 13, 12, 30, 0);
            Check.eq("DateTime", "" + day, "2026-10-13T12:30:00Z");
            Check.eq("DateTime parts", "" + day.year() + "-" + day.month() + "-" + day.day(), "2026-10-13");
            Check.eq("DateTime addDays", "" + day.addDays(20).month(), "11");
            Check.eq("DateTime carries over", "" + DateTime.fromParts(2026, 13, 1, 0, 0, 0).year(), "2027");
            Check.eq("day name", day.dayName({ }), "Tuesday");
            Check.eq("day name in French", day.dayName({ language: "fr" }), "mardi");
            Check.eq("format", day.format("dddd, d MMMM yyyy", { language: "en" }), "Tuesday, 13 October 2026");
            let ok = false;
            const parsedDay = DateTime.parse("2026-02-28T23:00:00Z", out ok);
            Check.eq("DateTime parse", "" + ok + parsedDay.addDays(1).day(), "true1");
            const rx = Regex.compile("[0-9]+");
            Check.yes("Regex match", rx.isMatch("abc123"));
            Check.eq("Regex replace", rx.replace("a1b22c", "#"), "a#b#c");
            let uriOk = false;
            const uri = Uri.parse("HTTPS://Example.COM:8080/a/b?x=1&y=two#top", out uriOk);
            Check.eq("Uri", "" + uriOk + uri.scheme + " " + uri.host + " " + uri.port, "truehttps example.com 8080");
            Check.eq("Uri query", uri.queryValues()["y"], "two");

            // more through any: indexers, enums, generics, interfaces, statics, switch with patterns
            const mood: any = Mood.Angry;
            Check.same("any enum", mood, "Angry");
            Check.yes("any enum ==", mood == Mood.Angry);
            const box: any = new Box<string>("q");
            Check.same("any generic field", box.value, "q");
            Check.same("any generic method", box.map(v => v + "!").value, "q!");
            const named: INamed = new Sheep("s");
            const anyNamed: any = named;
            Check.same("any from interface", anyNamed.speak(), "baa");
            Check.eq("switch patterns", Program.kindOf(500) + "|" + Program.kindOf(5) + "|" + Program.kindOf("abc") + "|" + Program.kindOf(new Dog("w")) + "|" + Program.kindOf(null) + "|" + Program.kindOf(2.5),
                "big int|int|string 3|animal w|null|other");
            Check.eq("typeof", "" + typeof(Dog), "Dog");
            Check.eq("getType", "" + new Puppy("t").getType(), "Puppy");
            const anyNum: any = 3;
            const typedNum: int = anyNum;
            const typedDouble: double = anyNum;
            Check.eq("any number into kinds", "" + typedNum + " " + typedDouble, "3 3.0");
            const compared: any = 2.0;
            Check.yes("any double == int", compared == 2);
            Check.yes("any int == any double", anyNum > compared);
            return Check.section("library", from, before);
        }
    }
}
