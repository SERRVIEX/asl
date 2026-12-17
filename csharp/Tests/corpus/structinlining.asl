module Example
{
    public struct Vec
    {
        public x: int; public y: int;
        public Vec(x: int, y: int) { self.x = x; self.y = y; }
        public function addTwice(o: Vec) { self.x += o.x; self.y += o.x; }
        public function same(): Vec { return self; }
        public function swapped(): Vec { let r: Vec; r.x = self.y; return r; }
        public function next(): Vec { self.x++; return new Vec(self.x, self.y); }
        public static operator -(a: Vec): Vec { return new Vec(-a.x, -a.y); }
        public static operator +(a: Vec, b: Vec): Vec { let r = a; r.x += b.x; r.y += b.y; return r; }
    }
    public struct Line { public a: Vec; public b: Vec; public function first(): Vec { return self.a; } public function turned(): Line { let l: Line; l.a = self.b; l.b = self.a; return l; } }
    public class Holder { public v: Vec; public line: Line; public function set(v: Vec) { self.v = v; self.v.x += v.x; } public function get(): Vec { return self.v; } public function clear(o: Vec): int { self.v.x = 0; return o.x; } }
    public class Program
    {
        static function partly(i: int): Vec { let v: Vec; if (i % 2 == 0) { v.x = i; } return v; }
        static function partlyFlat(i: int): Vec { let v: Vec; v.y += i; return v; }
        static function kept(v: Vec): Vec { v.x += 100; return v; }
        static function fails(v: Vec, d: int): Vec { const r = new Vec(v.x / d, v.y); return r; }
        static function text(v: Vec): string { return $"({v.x},{v.y})"; }
        public static function run(): string
        {
            let out = "";
            let v = new Vec(1, 2); v.addTwice(v); out += "alias " + text(v) + "\n";
            for (let i = 0; i < 4; i++) { out += text(partly(i)) + text(partlyFlat(i)) + text(v.swapped()); } out += "\n";
            let w = v.same(); w.x = 50; out += "same " + text(v) + text(w) + "\n";
            const k = kept(v); out += "kept " + text(k) + text(v) + "\n";
            out += "pairs " + text(v.next() + v.next()) + text(v) + text(-v) + "\n";
            let l: Line; l.a = v; l.b = w; l = l.turned(); out += "line " + text(l.a) + text(l.b) + text(l.turned().first()) + "\n";
            const f = l.first(); l.a.x = 7; out += "first " + text(f) + text(l.first()) + "\n";
            const h = new Holder(); h.set(v); h.line = l; const got = h.get(); h.v.y = 9; out += "holder " + text(got) + text(h.get()) + h.clear(h.v) + text(h.line.turned().a) + "\n";
            let last = new Vec(5, 5);
            try { last = fails(v, 1); last = fails(v, 0); } catch (Exception e) { out += "caught " + text(last) + "\n"; }
            let sum = new Vec(0, 0); for (let i = 0; i < 10; i++) { const a = new Vec(i, 1); const b = a + a; sum = sum + b; } out += "sum " + text(sum) + "\n";
            const vs = [v, v + w]; vs[0] = vs[1] + vs[0]; vs[1].addTwice(vs[1]); out += "array " + text(vs[0]) + text(vs[1]) + text(v) + "\n";
            return out;
        }
    }
}
