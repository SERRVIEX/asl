module Example
{
    public interface IShaped
    {
        function sides(): int;
    }

    public class Square implements IShaped
    {
        public function sides(): int { return 4; }
        public override function toString(): string { return "Square"; }
    }

    public class Triangle implements IShaped
    {
        public function sides(): int { return 3; }
        public override function toString(): string { return "Triangle"; }
    }

    // A generic class with a plain parameter.
    public class Box<T>
    {
        private value: T;
        public Box(value: T) { self.value = value; }
        public function get(): T { return self.value; }
        public function set(value: T) { self.value = value; }
    }

    // Two parameters, and one used as the other's container.
    public class Pair<A, B>
    {
        public first: A;
        public second: B;
        public Pair(first: A, second: B) { self.first = first; self.second = second; }
        // Formatting a `T` inside the generic's own body: the body is lowered once per instantiation, so
        // `A` is an int here and a string in the next one.
        public function show(): string { return "(" + self.first + ", " + self.second + ")"; }
    }

    // A constrained parameter: only something implementing IShaped fits, and the body may call what the
    // constraint promises.
    public class Holder<T implements IShaped>
    {
        private item: T;
        public Holder(item: T) { self.item = item; }
        public function describe(): int { return self.item.sides(); }
    }

    // A generic type extending another generic type, with the parameter passed through.
    public class Labelled<T> extends Box<T>
    {
        private label: string;
        public Labelled(value: T, label: string) { self.set(value); self.label = label; }
        public function show(): string { return self.label + "=" + self.get(); }
    }

    // Generic methods on a non-generic class: one parameter, two parameters, and one inferred through an
    // array rather than from the argument directly.
    public class Util
    {
        public static function identity<T>(value: T): T { return value; }
        public static function count<T>(items: T[]): int { return items.length; }
        public static function second<A, B>(a: A, b: B): B { return b; }
    }

    public class Program
    {
        public static function run(): string
        {
            let text = "";

            const bi = new Box<int>(7);
            const bs = new Box<string>("hi");
            text = text + "box=" + bi.get() + "," + bs.get() + "\n";

            // The same generic type at two different arguments is two different types.
            bi.set(9);
            text = text + "boxSet=" + bi.get() + "\n";

            const p = new Pair<int, string>(3, "three");
            text = text + "pair=" + p.show() + "\n";

            // Nested: a Box holding a Pair.
            const nested = new Box<Pair<int, string>>(p);
            text = text + "nested=" + nested.get().show() + "\n";

            // Deeper still.
            const deep = new Box<Box<int>>(new Box<int>(42));
            text = text + "deep=" + deep.get().get() + "\n";

            const hs = new Holder<Square>(new Square());
            const ht = new Holder<Triangle>(new Triangle());
            text = text + "constrained=" + hs.describe() + "," + ht.describe() + "\n";

            const l = new Labelled<int>(5, "five");
            text = text + "inherited=" + l.show() + "\n";

            // A generic over an interface type, holding two different implementations.
            const shaped = new Box<IShaped>(new Square());
            const a = shaped.get().sides();
            shaped.set(new Triangle());
            text = text + "generic=" + Util.identity<int>(11) + "," + Util.identity<string>("x") + "\n";
            text = text + "inferred=" + Util.identity(12) + "," + Util.second<int, string>(1, "b") + "\n";
            const numbers = new int[3];
            text = text + "overArray=" + Util.count(numbers) + "\n";

            text = text + "polymorphic=" + a + "," + shaped.get().sides();
            return text;
        }
    }
}
