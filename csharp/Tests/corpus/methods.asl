module Example
{
    // Every way a method can be written in ASL, in one file.
    //
    // The point is coverage, not realism: each section is the smallest program that exercises one
    // declaration form. If a form is missing here, it is missing from the language.

    public type Transform = (value: int) => int;
    // A delegate signature can carry a named group, and the defaults belong to the SIGNATURE: the
    // caller writes what the delegate declares, not what the anonymous method behind it happens to say.
    public type Format = (text: string, { width = 6, pad = "." }: { width?: int, pad?: string }) => string;

    // ---- 1. interfaces: the declaration with no body -------------------------------------------

    public interface INamed
    {
        // Always public, never static, and never a body. An interface method is a requirement.
        function name(): string;
    }

    public interface ICounted extends INamed
    {
        function count(): int;
    }

    // ---- 2. abstract, virtual, override, final -------------------------------------------------

    public abstract class Shape implements ICounted
    {
        protected label: string;

        public Shape(label: string) { self.label = label; }

        // Abstract: no body, and every concrete derived type must supply one. Cannot be private -
        // nothing could then see it to implement it.
        public abstract function sides(): int;

        // Virtual: a body that a derived type may replace.
        public virtual function describe(): string { return self.label + "/" + self.sides(); }

        // Neither: inherited as written, and not replaceable.
        public function perimeter(length: int): int { return self.sides() * length; }

        // Interface requirements, satisfied by ordinary methods.
        public function name(): string { return self.label; }
        public function count(): int { return self.sides(); }
    }

    public class Square extends Shape
    {
        public Square() { super("square"); }
        public override function sides(): int { return 4; }

        // `final override` replaces the base body and closes the chain: nothing below may replace it
        // again, so the call goes direct rather than through the table.
        public final override function describe(): string { return "a square"; }
    }

    public class Triangle extends Shape
    {
        public Triangle() { super("triangle"); }
        public override function sides(): int { return 3; }
        // Describe() is not overridden here, so the virtual one runs.
    }

    // ---- 3. overloading ------------------------------------------------------------------------

    public class Overloads
    {
        // By parameter type.
        public static function show(value: int): string { return "int:" + value; }
        public static function show(value: string): string { return "string:" + value; }
        public static function show(value: bool): string { return "bool:" + (value ? "true" : "false"); }

        // By arity.
        public static function join(a: string): string { return a; }
        public static function join(a: string, b: string): string { return a + b; }

        // By how the parameter is passed. `ref` and `out` differ from by-value, but not from each
        // other - so these two are an overload set and adding an `out int` one would not be.
        public static function pass(value: int): string { return "value:" + value; }
        public static function pass(ref value: int): string { value = value * 2; return "ref:" + value; }
    }

    // ---- 4. parameter forms --------------------------------------------------------------------

    public class Parameters
    {
        // `out`: no value coming in, and the method must assign one before it returns.
        public static function tryHalve(value: int, out half: int): bool
        {
            half = value / 2;
            return value % 2 == 0;
        }

        // `ref`: an alias for the caller's variable, readable and writable.
        public static function swap(ref a: int, ref b: int)
        {
            const t = a;
            a = b;
            b = t;
        }

        // Varargs: `T...` collects everything left, so nothing can follow it.
        public static function total(...values: int[]): int
        {
            let sum = 0;
            foreach (const v in values) { sum = sum + v; }
            return sum;
        }

        // The `{ }` group: optional, and passed the way it is declared - inside braces. A positional
        // argument may not reach into it, and a bare `width: 3` names a POSITIONAL parameter, never a
        // member of the group. That is what keeps the two readings apart when a method has both.
        public static function rect({ width = 1, height = 1, fill = "." }: { width?: int, height?: int, fill?: string }): string
        {
            return width + "x" + height + fill;
        }

        // Positional first, then the group.
        public static function at(x: int, { dx = 0, dy = 0 }: { dx?: int, dy?: int }): string
        {
            return (x + dx) + ":" + dy;
        }

        // The group is written once and may sit ANYWHERE - parameters follow it. Its place in the list
        // is part of the signature; what is inside it is not, so two overloads differing only in their
        // props would be one method twice.
        public static function cell(index: int, { width = 8, bold = false }: { width?: int, bold?: bool }, last: bool): string
        {
            return index + "/" + width + "/" + (bold ? "b" : "-") + (last ? "|" : "");
        }
    }

    // ---- 5. generic methods --------------------------------------------------------------------

    public class Generic
    {
        // One type parameter, inferred from the argument or given explicitly.
        public static function identity<T>(value: T): T { return value; }

        // Two, with the second only reachable explicitly.
        public static function pair<TFirst, TSecond>(first: TFirst, second: TSecond): string
        {
            return first + "&" + second;
        }

        // A generic method on a generic class: the two parameter lists are independent.
        public static function both<T>(value: T, times: int): string
        {
            let text = "";
            for (let i = 0; i < times; i = i + 1) { text = text + value; }
            return text;
        }
    }

    public class Holder<T>
    {
        private value: T;
        public Holder(value: T) { self.value = value; }
        public function get(): T { return self.value; }
        // A static method on a generic type: one per instantiation.
        public static function describe(): string { return "holder"; }
    }

    // ---- 6. constructors -----------------------------------------------------------------------

    public class Point
    {
        public x: int;
        public y: int;

        // Overloaded like any other method, and `super(...)` is how a derived one runs the base's.
        public Point() { self.x = 0; self.y = 0; }
        public Point(x: int, y: int) { self.x = x; self.y = y; }

        public override function toString(): string { return self.x + "," + self.y; }
    }

    public class Window
    {
        public w: int;
        public h: int;
        public title: string;

        // A constructor with a named group. `Window(int, int, string)` would be a different overload;
        // `Window(int w, int h)` would NOT be - a group changes how an argument is written, not what
        // the signature is.
        public Window({ w = 800, h = 600, title = "app" }: { w?: int, h?: int, title?: string })
        {
            self.w = w;
            self.h = h;
            self.title = title;
        }

        public override function toString(): string { return self.w + "x" + self.h + ":" + self.title; }
    }

    // ---- 7. operators and conversions ------------------------------------------------------------

    public struct Money
    {
        public cents: int;

        public Money(cents: int) { self.cents = cents; }

        // A binary operator: a static method the language calls for `a + b`.
        public static operator +(a: Money, b: Money): Money { return new Money(a.cents + b.cents); }
        public static operator -(a: Money, b: Money): Money { return new Money(a.cents - b.cents); }
        public static operator ==(a: Money, b: Money): bool { return a.cents == b.cents; }
        public static operator !=(a: Money, b: Money): bool { return a.cents != b.cents; }

        // Widening loses nothing, so it is allowed to happen on its own.
        public static implicit operator(m: Money): int { return m.cents; }
        // Narrowing does, so it has to be asked for.
        public static explicit operator(m: Money): byte { return (byte)m.cents; }

        public override function toString(): string { return self.cents + "c"; }
    }

    // ---- 8. accessors: methods under another name ------------------------------------------------

    public interface ISized
    {
        // An interface property is a requirement, so its accessors have no body.
        width: int { get; }
        tag: string { get; set; }
    }

    public class Counter implements ISized
    {
        // `get;` and `set;` - the compiler writes the bodies and the field they read.
        public width: int { public get; public set; }
        public tag: string { public get; public set; }
        // Read by everyone, written only in here. An accessor may be LESS reachable than the property
        // and never more.
        public hits: int { public get; private set; }
        // Get-only. Its setter is private and unwritten, so the type can fill it in and nothing outside
        // can tell it from a constant.
        public kind: string { public get; }
        // One side only. A set-only property does something with the value and stores nothing a caller
        // reads back - reading it is a diagnostic, not a zero. It needs a body: an automatic set-only
        // one would store into a field no accessor could read.
        private _note: string;
        public note: string { public set { self._note = "<" + value + ">"; } }
        public shown: string { public get { return self._note; } }

        public Counter()
        {
            self.width = 2;
            self.tag = "c";
            self.kind = "counter";
        }

        public function hit() { self.hits = self.hits + 1; }
    }

    public class Grid
    {
        private cells: int[];
        private _width: int;

        public Grid(width: int)
        {
            self._width = width;
            self.cells = new int[width];
        }

        // A property is a get method and a set method sharing a name.
        public width: int { public get { return self._width; } }

        public first: int {
            public get { return self.cells[0]; }
            public set { self.cells[0] = value; }
        }

        // An indexer is the same pair, called with brackets. ASL spells the receiver `self`.
        public self[index: int]: int
        {
            public get { return self.cells[index]; }
            public set { self.cells[index] = value; }
        }
    }

    // ---- 9. iterators ------------------------------------------------------------------------------

    public class Sequences
    {
        // `yield return` makes the method a state machine: the body runs a step at a time, and the
        // return type is what a `foreach` walks.
        public static function squares(count: int): System.Collections.Iterable<int>
        {
            for (let i = 1; i <= count; i = i + 1)
            {
                yield return i * i;
            }
        }
    }

    // ---- 10. the program ---------------------------------------------------------------------------

    public class Program
    {
        // Recursion.
        private static function factorial(n: int): int
        {
            if (n <= 1) { return 1; }
            return n * factorial(n - 1);
        }

        // Mutual recursion: two methods that only terminate through each other.
        private static function isEven(n: int): bool { if (n == 0) { return true; } return isOdd(n - 1); }
        private static function isOdd(n: int): bool { if (n == 0) { return false; } return isEven(n - 1); }

        // A method taking a delegate, and one returning one.
        private static function apply(value: int, f: Transform): int { return f(value); }
        private static function adder(amount: int): Transform { return (value: int) => { return value + amount; }; }

        // A method returning nothing.
        private static function ignore(value: int) { }

        private static function flag(value: bool): string { return value ? "true" : "false"; }

        public static function run(): string
        {
            let text = "";

            // 1-2. dispatch through the hierarchy
            const square: Shape = new Square();
            const triangle: Shape = new Triangle();
            text = text + "abstract=" + square.sides() + "," + triangle.sides() + "\n";
            text = text + "virtual=" + square.describe() + "," + triangle.describe() + "\n";
            text = text + "inherited=" + square.perimeter(2) + "\n";
            text = text + "interface=" + square.name() + "," + square.count() + "\n";

            // 3. overloads
            text = text + "byType=" + Overloads.show(1) + "," + Overloads.show("x") + "," +
                   Overloads.show(true) + "\n";
            text = text + "byArity=" + Overloads.join("a") + "," + Overloads.join("a", "b") + "\n";
            let passed = 5;
            text = text + "byMode=" + Overloads.pass(passed) + "," + Overloads.pass(ref passed) + "\n";

            // 4. parameter forms
            let half = 0;
            const exact = Parameters.tryHalve(9, out half);
            text = text + "out=" + half + "," + flag(exact) + "\n";
            let a = 1;
            let b = 2;
            Parameters.swap(ref a, ref b);
            text = text + "ref=" + a + "," + b + "\n";
            const ready = new int[2];
            ready[0] = 10;
            ready[1] = 20;
            text = text + "varargs=" + Parameters.total() + "," + Parameters.total(1, 2, 3) + "," +
                   Parameters.total(ready) + "\n";
            text = text + "named=" + Parameters.rect() + "," + Parameters.rect({width: 3}) + "," +
                   Parameters.rect({fill: "#", height: 2}) + "\n";
            text = text + "mixed=" + Parameters.at(10) + "," + Parameters.at(10, {dy: 4, dx: 1}) +
                   "\n";
            text = text + "midGroup=" + Parameters.cell(1, {width: 3}, true) + "," +
                   Parameters.cell(2, {}, false) + "\n";

            // 5. generics
            text = text + "inferred=" + Generic.identity(42) + "," + Generic.identity("s") + "\n";
            text = text + "explicit=" + Generic.identity<int>(7) + "," +
                   Generic.pair<int, string>(1, "b") + "\n";
            text = text + "onGeneric=" + new Holder<int>(3).get() + "," + Holder<string>.describe() +
                   "\n";
            text = text + "repeat=" + Generic.both<string>("ab", 2) + "\n";

            // 6. constructors
            text = text + "ctor=" + new Point() + "," + new Point(1, 2) + "\n";
            text = text + "ctorNamed=" + new Window() + "," + new Window({h: 200, title: "t"}) +
                   "\n";

            // 7. operators and conversions
            const one = new Money(150);
            const two = new Money(50);
            text = text + "operator=" + (one + two) + "," + (one - two) + "\n";
            text = text + "compare=" + flag(one == two) + "," + flag(one != two) + "\n";
            const widened: int = one;
            const narrowed: byte = (byte)two;
            text = text + "conversion=" + widened + "," + narrowed + "\n";

            // 8. accessors
            const grid = new Grid(3);
            grid[0] = 5;
            grid[2] = 7;
            grid.first = grid.first + 1;
            text = text + "property=" + grid.width + "," + grid.first + "\n";
            text = text + "indexer=" + grid[0] + "," + grid[2] + "\n";

            const counter = new Counter();
            counter.hit();
            counter.hit();
            counter.note = "n";
            const sized: ISized = counter;
            text = text + "auto=" + counter.width + "," + counter.kind + "," + counter.hits + "\n";
            text = text + "accessor=" + counter.shown + "," + sized.tag + "\n";

            // 9. iterators
            let sum = 0;
            foreach (const n in Sequences.squares(4)) { sum = sum + n; }
            text = text + "iterator=" + sum + "\n";

            // 10. recursion, delegates, void
            text = text + "recursion=" + factorial(6) + "\n";
            text = text + "mutual=" + flag(isEven(10)) + "," + flag(isOdd(10)) + "\n";
            text = text + "delegate=" + apply(20, adder(2)) + "\n";

            // An anonymous method takes a named group like any other method.
            const fmt: Format = (text: string, { width, pad }: { width: int, pad: string }) => {
                let padded = text;
                while (padded.length < width) { padded = padded + pad; }
                return padded;
            };
            text = text + "anonNamed=" + fmt("ab") + "," + fmt("ab", {width: 4, pad: "-"}) + "\n";
            ignore(1);
            text = text + "void=done";
            return text;
        }
    }
}
