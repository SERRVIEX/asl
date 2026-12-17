module Example
{
    import { List } from System.Collections;
    struct Vec { x: float; y: float; }
    struct Two<A, B> { a: A; b: B; }
    struct Count { x: int; public function get(): int { return self.x; } public function add(n: int) { self.x += n; } }
    class Box<T> { v: T; public function get(): T { return self.v; } }
    class Body { pos: Vec; pair: Two<Vec, int>; }
    class Program {
        static said = "";
        static function say(text: string) { Program.said += text + "\n"; }
        static f = Program.twice;
        static function twice(a: int): int { return a * 2; }
        static function t(v: Vec): string { return $"({v.x},{v.y})"; }
        static function bump(ref v: Vec) { v.x += 1; }
        static function both(a: Vec, b: int): float { return a.x + (float)b; }
        static function twiceRead(a: Vec, b: int): float { let s = 0f; for (let i = 0; i < 2; i++) { s += a.x; } return s + (float)b; }
        static function change(b: Body): int { b.pos.x = 100; return 1; }
        static function write(ref v: Vec): int { v.x = 100; return 1; }
        static function calls() {
            // An argument is what it was when it was read, whatever the ones after it do
            const b = new Body(); Program.say($"{Program.both(b.pos, Program.change(b))}"); b.pos.x = 0; Program.say($"{Program.twiceRead(b.pos, Program.change(b))}");
            let v = new Vec(); Program.say($"{Program.both(v, Program.write(ref v))}"); v.x = 0; Program.say($"{Program.twiceRead(v, Program.write(ref v))}");
            const a = new Vec[1]; Program.say($"{Program.twiceRead(a[0], Program.write(ref a[0]))} {a[0].x}");
            const both: (a: Vec, b: int) => float = Program.both; v.x = 2; Program.say($"{both(v, Program.write(ref v))}");
        }
        static function nested() {
            // A generic struct given to another one is there from the start, and so is what it holds
            const two = new Two<Vec, Two<int, Vec>>(); two.a.x = 1; two.b.a = 6; const h = new Vec(); h.y = 5; two.b.b = h;
            const was = two; two.b.b.x = 3; Program.bump(ref two.a); Program.say($"{Program.t(two.a)}{Program.t(was.a)}{Program.t(two.b.b)}{Program.t(was.b.b)}{was.b.a}");
            const many = new Two<int, Two<Vec, int>>[2]; many[1].b.a.x = 4; Program.bump(ref many[1].b.a); Program.say($"{Program.t(many[0].b.a)}{Program.t(many[1].b.a)}");
            const b = new Body(); Program.bump(ref b.pair.a); b.pos = b.pair.a; Program.say($"{Program.t(b.pair.a)}{Program.t(b.pos)}");
        }
        static function methods() {
            // A method kept as a value, its type its own; a struct's keeps the struct as it was
            const twice = Program.twice; Program.say($"{twice(1)} {Program.f(2)}");
            const b = new Box<string>(); b.v = "q"; const g = b.get; Program.say(g());
            const l = new List<int>(); const add = l.add; add(4); add(5); Program.say($"{l.count()}");
            const c = new Count(); c.x = 3; const a = c.add; const r = c.get; a(5); c.x = 9; Program.say($"{r()} {c.x}");
            const o = { f: Program.twice, n: 1 }; Program.say($"{o.f(7)}");
        }
        public static function main(): string { Program.calls(); Program.nested(); Program.methods(); return Program.said;
        }
    }
}
