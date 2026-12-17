module Example
{
    import { List, Map } from System.Collections;
    public struct Vec
    {
        public x: float; public y: float; public name: string;
        public Vec(x: float, y: float) { self.x = x; self.y = y; self.name = "v"; }
        public function plus(o: Vec): Vec { return new Vec(self.x + o.x, self.y + o.y); }
        public function grow(k: float) { self.x *= k; self.y *= k; self.name += "!"; }
        public static operator +(a: Vec, b: Vec): Vec { return new Vec(a.x + b.x, a.y + b.y); }
    }
    public struct Box { public low: Vec; public high: Vec; public id: int; public tag: string; }
    public struct Deep { public box: Box; public at: Vec; public n: byte; }
    public struct Pair<T> { public first: T; public second: T; public count: int; }
    public class Base { public a: Vec; public k: int; }
    public class Derived extends Base { public b: Box; public m: int; }
    public class Program
    {
        static origin: Vec;
        static home: Deep;
        static early: Vec = Program.home.at;
        static function swap(ref a: Vec, ref b: Vec) { const t = a; a = b; b = t; }
        static function bump(ref x: float) { x += 10.0f; }
        static function inner(d: Deep): Vec { d.box.low.grow(2.0f); return d.box.low; }
        static function whole(d: Deep): Deep { let e = d; e.box.high = e.box.low; e.at.x = 9.0f; e.n = (byte)250; e.n++; return e; }
        static function middle(d: Deep): Box { return d.box; }
        static function again(i: int): Deep { let d = new Deep(); if (i > 0) { d = Program.again(i - 1); d.box.id += i; d.at.name = d.at.name + i; } return d; }
        static function text(v: Vec): string { return $"({v.x},{v.y},{v.name})"; }
        static function show(d: Deep): string { return $"[{text(d.box.low)} {text(d.box.high)} {d.box.id} {d.box.tag} {text(d.at)} {d.n}]"; }
        static function caught(ds: Deep[], i: int): string
        {
            let d = new Deep(); d.at.x = 1.0f;
            try { d.at.x = 2.0f; d = ds[i]; d.at.x = 3.0f; d.box = ds[i + 1].box; } catch (Exception e) { d.at.y = 5.0f; }
            return show(d);
        }
        static function made(n: int): string { let s = ""; for (let i = 0; i < n; i++) { const v = new Vec(); s += v.x; const w = new Vec((float)i, (float)i); s += w.y; let z = new Box(); z.id += i; z.low.x += 1.0f; s += z.id + " " + z.low.x + ";"; } return s; }
        public static function run(): string
        {
            let out = "";
            let d = new Deep(); d.box.low = new Vec(1.0f, 2.0f); d.box.high = new Vec(3.0f, 4.0f); d.box.tag = "t"; d.at = d.box.low + d.box.high;
            out += "start " + show(d) + "\n";
            swap(ref d.box.low, ref d.box.high); out += "swap " + show(d) + "\n";
            bump(ref d.box.low.x); bump(ref d.at.y); out += "ref " + show(d) + "\n";
            out += "inner " + text(inner(d)) + " " + show(d) + "\n";
            const e = whole(d); out += "whole " + show(e) + " " + show(d) + "\n";
            const m = middle(e); out += "middle " + text(m.low) + m.tag + "\n";
            out += "again " + show(again(3)) + "\n";
            const ds = new Deep[3]; ds[0] = d; ds[1] = ds[0]; ds[1].box.low = e.at; ds[2].at = ds[1].box.low; ds[2].box = ds[0].box;
            foreach (const one in ds) { out += "array " + show(one) + "\n"; }
            out += "caught " + caught(ds, 0) + caught(ds, 2) + caught(ds, 7) + "\n";
            const h = new Derived(); h.b = d.box; h.a = h.b.high; h.b.low.x = 77.0f; h.a.grow(3.0f); h.m = 3; h.k = 4;
            out += "class " + text(h.a) + text(h.b.low) + text(h.b.high) + h.m + h.k + text(d.box.low) + "\n";
            swap(ref h.a, ref d.at); out += "mixed " + text(h.a) + text(d.at) + "\n";
            const list = new List<Deep>(); list.add(d); list.add(e); list[0] = list[1]; out += "list " + show(list[0]) + "\n";
            const p = new Pair<Vec>(); p.first = d.at; p.second.x = 5.0f; let q = p; q.first.x = -1.0f; q.count++; out += "generic " + text(p.first) + text(q.first) + text(q.second) + q.count + "\n";
            const pd = new Pair<Deep>(); pd.second = d; let pe = pd; pe.second.box.low = pe.second.at; pe.first = pe.second; out += "generic deep " + show(pe.first) + show(pd.second) + "\n";
            const any1: any = d.box; d.box.id = 99; out += "any " + any1.id + any1.low.x + " " + ((Box)any1).high.x + "\n";
            Program.origin = d.at; Program.home = e; Program.home.box.low = Program.origin; const s1 = Program.home; out += "static " + show(s1) + text(Program.early) + "\n";
            const f = (): Vec => { d.at.x += 1.0f; return d.at; }; f(); out += "closure " + text(f()) + text(d.at) + "\n";
            const jag = [[d.at], [d.at, e.at]]; jag[1][0].x = 0.5f; out += "jagged " + jag[0][0].x + " " + jag[1][0].x + "\n";
            out += "made " + made(3) + "\n";
            const maybe: Vec? = d.at; if (maybe != null) { let sure: Vec = maybe; sure.x = 6.0f; out += "maybe " + maybe.x + " " + sure.x + "\n"; }
            return out;
        }
    }
}
