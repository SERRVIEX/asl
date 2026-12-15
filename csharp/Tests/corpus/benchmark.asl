module Example
{
    // Every feature the language has, at a size where the interpreter's cost shows. Each phase prints a
    // checksum rather than a time: the harness times the whole run, and a phase that printed a time
    // would make the output differ from the host's by construction.

    public interface IShape { function area(): int; }

    public abstract class Node
    {
        protected id: int;
        public Node(id: int) { self.id = id; }
        public abstract function weight(): int;
        public virtual function adjusted(): int { return self.weight() + 1; }
    }

    public class Leaf extends Node
    {
        public Leaf(id: int) { super(id); }
        public override function weight(): int { return self.id * 2; }
    }

    public class Branch extends Node implements IShape
    {
        private span: int;
        public Branch(id: int, span: int) { super(id); self.span = span; }
        public override function weight(): int { return self.id + self.span; }
        public override function adjusted(): int { return super.adjusted() * 2; }
        public function area(): int { return self.span * self.span; }
    }

    // A generic container, instantiated at three argument types.
    public class Box<T>
    {
        private value: T;
        public Box(value: T) { self.value = value; }
        public function get(): T { return self.value; }
        public function set(value: T) { self.value = value; }
    }

    public class Pair<A, B>
    {
        public first: A;
        public second: B;
        public Pair(first: A, second: B) { self.first = first; self.second = second; }
    }

    public class Util
    {
        public static function identity<T>(value: T): T { return value; }
        public static function count<T>(items: T[]): int { return items.length; }
    }

    public struct Vec
    {
        public x: int;
        public y: int;
        public function dot(other: Vec): int { return self.x * other.x + self.y * other.y; }
    }

    public type Transform = (value: int) => int;

    public class Program
    {
        // The new named-parameter form, called in a loop so its cost is visible too.
        public static function weighted(baseValue: int, { scale = 2, offset = 0 }: { scale?: int, offset?: int }): int
        {
            return baseValue * scale + offset;
        }

        public static function run(): string
        {
            let text = "";

            // 1. Generics: one instantiation per argument type, called a lot.
            let generics = 0;
            const bi = new Box<int>(0);
            const bv = new Box<Vec>(new Vec());
            for (let i = 0; i < 300000; i = i + 1)
            {
                bi.set(i);
                generics = generics + bi.get();
                generics = generics + Util.identity<int>(i);
            }
            const p = new Pair<int, string>(3, "three");
            generics = generics + p.first;
            text = text + "generics=" + generics + "\n";

            // 2. Virtual dispatch through an abstract base, over a mixed array.
            const nodes = new Node[64];
            for (let i = 0; i < 64; i = i + 1)
            {
                if (i % 2 == 0) { nodes[i] = new Leaf(i); }
                else { nodes[i] = new Branch(i, i + 3); }
            }
            let virt = 0;
            for (let round = 0; round < 8000; round = round + 1)
            {
                foreach (const n in nodes) { virt = virt + n.adjusted(); }
            }
            text = text + "virtual=" + virt + "\n";

            // 3. Interface dispatch, which resolves differently from a virtual call.
            const shapes = new IShape[32];
            for (let i = 0; i < 32; i = i + 1) { shapes[i] = new Branch(i, i + 1); }
            let iface = 0;
            for (let round = 0; round < 16000; round = round + 1)
            {
                foreach (const s in shapes) { iface = iface + s.area(); }
            }
            text = text + "interface=" + iface + "\n";

            // 4. Structs: copied by value, no allocation at all.
            let a: Vec; a.x = 3; a.y = 4;
            let b: Vec; b.x = 5; b.y = 6;
            let dots = 0;
            for (let i = 0; i < 1000000; i = i + 1)
            {
                a.x = i;
                dots = dots + a.dot(b);
            }
            text = text + "structs=" + dots + "\n";

            // 5. Delegates: a closure over a captured value, called through the invocation list.
            const factor = 3;
            const scaled: Transform = (value: int) => { return value * factor; };
            let viaDelegate = 0;
            for (let i = 0; i < 500000; i = i + 1) { viaDelegate = viaDelegate + scaled(i); }
            text = text + "delegates=" + viaDelegate + "\n";

            // 6. Named parameters, defaults and all.
            let named = 0;
            for (let i = 0; i < 300000; i = i + 1)
            {
                named = named + weighted(i);
                named = named + weighted(i, {scale: 3});
                named = named + weighted(i, {offset: 1, scale: 4});
            }
            text = text + "named=" + named + "\n";

            // 7. Arrays and allocation: a fresh object per iteration, so the collector works.
            let allocated = 0;
            for (let i = 0; i < 200000; i = i + 1)
            {
                const leaf = new Leaf(i);
                allocated = allocated + leaf.weight();
            }
            text = text + "allocated=" + allocated + "\n";

            // 8. Strings, which allocate the most per operation.
            let strings = 0;
            for (let i = 0; i < 40000; i = i + 1)
            {
                const s = "n" + i;
                strings = strings + s.length;
            }
            text = text + "strings=" + strings + "\n";

            const numbers = new int[1024];
            text = text + "arrays=" + Util.count(numbers) + "," + bv.get().x;
            return text;
        }
    }
}
