module Example
{
    struct Vec { x: float; y: float;
      public function reset() { self = new Vec(); }
      public function become(o: Vec) { self = o; self.x += 1; }
      public function len(): float { return self.x + self.y; }
      public function later(): () => float { return () => self.x * 2; }
      public function swapWith(ref o: Vec) { const t = self; self = o; o = t; }
    }
    struct Named { name: string; at: Vec; tags: string[]; }
    struct Deep { a: Named; n: long; b: Named; c: byte; }
    struct Empty { }
    type Pos = { at: Vec, n: int };
    class Body { pos: Vec; named: Named; hp: int; deep: Deep; nothing: Empty; next: Body?; }
    class Boss extends Body { rage: Vec; title: string; }
    class Cell<T> { value: T; tag: int; static shared: T; public function set(v: T) { self.value = v; } public function get(): T { return self.value; } public function poke(ref r: T, v: T) { r = v; } public function self2() { self.poke(ref self.value, self.value); } }
    struct Two<A, B> { a: A; b: B; }
    interface IShape { function area(): float; }
    struct Sq implements IShape { side: float; public function area(): float { return self.side * self.side; } public function grow() { self.side++; } }
    class Program {
        static said = "";
        static function say(text: string) { Program.said += text + "\n"; }
        static home: Vec; static names: Named; static list: Vec[];
        static function junk(): int { let s = 0; for (let i = 0; i < 40; i++) { const a = new string[20]; a[0] = $"j{i}"; s += a.length; } return s; }
        static function name(n: string, x: float): Named { Program.junk(); const r = new Named(); r.name = n + "!"; r.at.x = x; r.tags = [n, n]; return r; }
        static function bump(ref v: Vec) { Program.junk(); v.x += 1; v.y = v.x * 2; }
        static function rename(ref n: Named, s: string) { Program.junk(); n.name = s + n.name; Program.bump(ref n.at); }
        static function both(a: Vec, b: int): float { return a.x + (float)b; }
        static function at(b: Body): Vec { return b.pos; }
        static function change(b: Body): int { b.pos.x = 100; return 1; }
        static function t(v: Vec): string { return $"({v.x},{v.y})"; }
        static function n(v: Named): string { return $"{v.name}{Program.t(v.at)}{v.tags?.length}"; }
        static function fail(b: Body?): string { try { const v = b!.deep.a.at.x; return $"{v}"; } catch (Exception e) { return e.message(); } }
        static function put(b: Body?): string { try { b!.pos.x = 3; return "ok"; } catch (Exception e) { return e.message(); } }
        static function out(a: Vec[], i: int): string { try { a[i].x = 2; return $"{a[i].y}"; } catch (Exception e) { return e.message(); } }
        public static function main(): string {
            const t = Program.t; const n = Program.n;
            // methods that assign self
            const v = new Vec(); v.x = 3; v.y = 4; v.reset(); Program.say(t(v)); let o = new Vec(); o.x = 5; v.become(o); Program.say(t(v) + t(o));
            v.swapWith(ref o); Program.say(t(v) + t(o));
            const f = v.later(); v.x = 50; Program.say($"{f()}");
            const len = v.len; v.x = 0; Program.say($"{len()}");
            // class fields, derived, deep
            const b = new Boss(); b.hp = 9; b.title = "boss"; b.rage.y = 7; b.deep.b = Program.name("in", 4); b.deep.c = 200; b.deep.n = 1L << 40; b.named = b.deep.b; b.named.at.x++;
            Program.rename(ref b.deep.b, "re"); Program.rename(ref b.named, "x"); Program.junk();
            Program.say($"{n(b.deep.b)} {n(b.named)} {b.deep.c} {b.deep.n} {t(b.rage)} {b.title} {b.hp} {n(b.deep.a)}");
            const body: Body = b; body.pos = b.rage; b.rage.y = 1; Program.say(t(body.pos) + t(b.rage));
            body.next = new Body(); body.next!.pos = body.pos; body.next!.pos.x = 8; Program.say(t(body.pos) + t(body.next!.pos));
            Program.say(Program.fail(null) + " | " + Program.put(null) + " | " + Program.fail(b));
            // value argument read before another argument changes it
            Program.say($"{Program.both(b.pos, Program.change(b))} {Program.both(Program.at(b), Program.change(b))}");
            // arrays
            const arr = new Named[5]; for (let i = 0; i < 5; i++) { arr[i] = Program.name($"a{i}", (float)i); } Program.rename(ref arr[3], "R"); const cp = arr[3]; arr[3].at.x = -1; arr[3].tags[0] = "T";
            Program.junk(); Program.say($"{n(cp)} {n(arr[3])} {cp.tags[0]} {n(arr[4])} {arr.length}");
            Program.say(Program.out(new Vec[2], 1) + " | " + Program.out(new Vec[2], 2));
            const lit = [v, o, v]; lit[0].x = 77; Program.say(t(lit[0]) + t(lit[1]) + t(lit[2])); let sum = 0f; foreach (const e in lit) { sum += e.x; } Program.say($"{sum}");
            const grid = new Vec[2][]; grid[0] = new Vec[2]; grid[0][1].y = 3; grid[1] = lit; Program.say(t(grid[0][1]) + t(grid[1][0]));
            // statics
            Program.home.x = 3; Program.bump(ref Program.home); const h = Program.home; Program.home.y = 0; Program.say(t(h) + t(Program.home)); Program.names = Program.name("st", 1); Program.junk(); Program.rename(ref Program.names, "S"); Program.say(n(Program.names));
            Program.list = new Vec[3]; Program.list[2] = h; Program.bump(ref Program.list[2]); Program.say(t(Program.list[2]));
            // generics
            const c = new Cell<Vec>(); c.value.x = 4; c.set(h); c.value.y++; Program.bump(ref c.value); c.self2(); const got = c.get(); got.x = 0; Program.say(t(c.value) + t(got)); Cell<Vec>.shared = h; Program.bump(ref Cell<Vec>.shared); Program.say(t(Cell<Vec>.shared) + t(h));
            const cn = new Cell<Named>(); cn.value = Program.name("g", 2); Program.junk(); Program.rename(ref cn.value, "G"); Program.say(n(cn.value));
            const two = new Two<Vec, Two<int, Named>>(); two.a.x = 1; two.b.b = cn.value; two.b.a = 6; const tw = two; two.b.b.at.x = 0; Program.bump(ref two.a); Program.say($"{t(tw.a)}{t(two.a)} {n(tw.b.b)} {n(two.b.b)} {tw.b.a}");
            const l = new List<Named>(); for (let i = 0; i < 20; i++) { l.add(Program.name($"l{i}", (float)i)); } const l3 = l[3]; l3.name = "mine"; l[4] = l3; Program.junk(); Program.say(n(l[3]) + n(l[4]) + n(l[19]) + l.count());
            const m = new Map<Vec, Named>(); m.set(h, arr[1]); Program.say(n(m.get(h)) + m.has(v));
            l.sort((p, q) => q.at.x.compareTo(p.at.x)); Program.say(n(l[0]));
            // any, json, spread, equality
            const any1: any = arr[1]; arr[1].name = "changed"; any1.at.x = 12; any1.extra = 5; Program.say($"{any1.name} {any1.at.x} {any1.extra} {n((Named)any1)} {JSON.stringify(any1)}");
            const anyb: any = b; anyb.pos = lit[0]; anyb.rage.x = 6; Program.say(t(b.pos) + t(b.rage) + JSON.stringify(anyb.deep.a)); try { anyb.pos = 5; } catch (Exception e) { Program.say(e.message()); }
            const anya: any = lit; anya[1] = h; const e1 = anya[1]; e1.x = 1; Program.say(t(lit[1]) + $"{anya.length} {anya[0].x}"); try { anya[0] = "s"; } catch (Exception e) { Program.say(e.message()); }
            const j: Pos = { at: h, n: 7 }; j.at.x++; Program.say($"{t(j.at)} {t(h)} {j.n} {JSON.stringify(j)}");
            Program.say($"{lit[0] == lit[0]} {lit[0] == lit[2]} {h == Program.home} {JSON.stringify(lit)} {JSON.stringify(new Empty())} {lit[0]}");
            const sp = { ...arr[2], name: "sp" }; arr[2].at.x = 40; Program.say(JSON.stringify(sp));
            // boxing through interfaces, nullable
            const s = new Sq(); s.side = 2; const i: IShape = s; s.grow(); Program.say($"{i.area()} {s.area()}"); const sh: IShape[] = [s, i]; s.grow(); Program.say($"{sh[0].area()} {sh[1].area()}");
            let maybe: Vec? = null; Program.say($"{maybe == null}"); maybe = h; const un = maybe!; un.x = 0; Program.say(t(maybe!) + t(un));
            const cond = b.hp > 3 ? b.pos : h; cond.x = -5; Program.say(t(cond) + t(b.pos));
            const pk = () => { Program.junk(); b.pos.x++; return b.pos; }; const r1 = pk(); pk(); Program.say(t(r1) + t(b.pos)); return Program.said;
        }
    }
}
