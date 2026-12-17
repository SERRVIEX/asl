module Example
{
    import { Exception } from System;

    // Functions that call themselves, return before they have anything to do, or are small enough to be part of their
    // callers: each of these in turn, with faults and throws from the places a compiled call takes a short way through
    public class Node
    {
        public value: int;
        public next: Node;
        public children: Node[];
        public Node(value: int, next: Node) { self.value = value; self.next = next; }
        public function sum(): int { if (self.next == null) { return self.value; } return self.value + self.next.sum(); }
        public virtual function weight(depth: int): int { if (depth <= 0) { return self.value; } return self.weight(depth - 1) + 1; }
    }

    public class Heavy extends Node
    {
        public Heavy(value: int) { super(value, null); }
        public override function weight(depth: int): int { if (depth <= 0) { return self.value * 10; } return super.weight(depth - 1) + 5; }
    }

    public class Program
    {
        static steps: int = 0;

        // Calls itself; the other is the same instructions, calling this one
        static function climb(n: int): int { if (n <= 0) { return 1; } return climb(n - 1) + n; }
        static function start(n: int): int { if (n <= 0) { return 2; } return climb(n - 1) + n; }

        // The first thing it reads may not be there
        static function length(node: Node): int { if (node.next == null) { return 1; } return 1 + length(node.next); }
        static function count(nodes: Node[], at: int): int { if (nodes[at] == null) { return at; } return count(nodes, at + 1); }

        // Returns before it allocates, holds references through its calls
        static function chain(n: int): Node { if (n == 0) { return null; } const rest = chain(n - 1); return new Node(n, rest); }
        static function tree(n: int): Node
        {
            if (n < 0) { return null; }
            const made = new Node(n, null);
            made.children = new Node[2];
            made.children[0] = tree(n - 1);
            made.children[1] = tree(n - 2);
            return made;
        }
        static function total(node: Node): int
        {
            if (node == null) { return 0; }
            return node.value + total(node.children[0]) + total(node.children[1]);
        }

        static function fail(n: int): int { if (n == 0) { throw new Exception("at the end"); } return fail(n - 1) + 1; }
        static function mend(n: int): int
        {
            if (n == 0) { return 0; }
            try { if (n % 3 == 0) { return fail(n); } return mend(n - 1) + 1; }
            catch (Exception e) { Program.steps++; return mend(n - 1) + 100; }
        }

        static function forever(n: int): int { if (n < 0) { return n; } return forever(n + 1) + 1; }
        static function even(n: int): bool { if (n == 0) { return true; } return odd(n - 1); }
        static function odd(n: int): bool { if (n == 0) { return false; } return even(n - 1); }

        static function clamp(v: int, low: int, high: int): int { if (v < low) { return low; } if (v > high) { return high; } return v; }
        static function mix(a: double, b: double, t: float): double { if (t <= 0.0f) { return a; } if (t >= 1.0f) { return b; } return a + (b - a) * t; }
        static function half(x: float, n: int): float { if (n == 0) { return x; } return half(x * 0.5f, n - 1); }
        static function pick(n: int): string { switch (n) { case 0: return "none"; case 1: return "one"; default: return pick(n - 2) + "+two"; } }
        static function gcd(a: long, b: long): long { if (b == 0) { return a; } return gcd(b, a % b); }
        static function divide(a: int, b: int): int { if (a / b < 1) { return 0; } return divide(a - b, b) + 1; }

        static function tried(name: string, what: () => int): string
        {
            try { return $"{name} {what()}\n"; }
            catch (Exception e) { return $"{name} {e.getType()}: {e.message()}\n"; }
        }

        public static function run(): string
        {
            let out = $"climb {climb(10)} {climb(0)} {start(10)} {start(0)}\n";
            const list = chain(20);
            out += $"chain {length(list)} {list.sum()} {total(tree(12))}\n";
            out += tried("null", () => length(null));
            const some = new Node[4]; some[0] = list; some[1] = list;
            out += $"count {count(some, 0)} {count(some, 3)}\n";
            some[2] = list; some[3] = list;
            out += tried("past", () => count(some, 0));
            out += tried("thrown", () => fail(5));
            out += $"mended {mend(10)} {Program.steps}\n";
            out += tried("deep", () => forever(0));
            out += tried("after", () => climb(100));
            out += $"even {even(40)} {odd(40)} {even(41)}\n";
            let all = 0; for (let i = -5; i < 20; i++) { all += clamp(i, 0, 9) * (i + 6); }
            out += $"clamp {all} {mix(1.0, 3.0, 0.25f)} {mix(1.0, 3.0, 2.0f)} {half(10.0f, 5)}\n";
            out += $"weights {new Node(3, null).weight(4)} {new Heavy(3).weight(4)} {new Heavy(3).weight(0)}\n";
            out += $"pick {pick(0)} {pick(5)} {gcd(1071, 462)} {divide(20, 2)} {divide(5, 2)}\n";
            out += tried("zero", () => divide(5, 0));
            return out;
        }
    }
}
