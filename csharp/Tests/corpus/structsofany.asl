module Example
{
    struct Vec { x: float; y: float; public function reset() { self = new Vec(); } public function add(n: float): float { self.x += n; return self.x; } }
    struct Named { name: string; at: Vec; }
    class Body { pos: Vec; n: Named; list: Vec[]; }
    struct Two<A, B> { a: A; b: B; }
    class Program {
        static said = "";
        static function say(text: string) { Program.said += text + "\n"; }
        public static function main(): string {
     const b = new Body(); b.list = new Vec[2]; const a: any = b;
     a.pos.x = 4; a.n.at.y = 7; a.n.name = "q"; a.list[1].x = 9; a["pos"]["y"] = 2; Program.say($"{b.pos.x} {b.pos.y} {b.n.at.y} {b.n.name} {b.list[1].x}");
     Program.say($"{a.pos.add(3.0)} {b.pos.x}"); a.n.at.reset(); Program.say($"{b.n.at.y}"); a.list[1].add(1); Program.say($"{b.list[1].x}");
     a.pos.x += 10; Program.say($"{b.pos.x}"); const p = a.pos; p.x = 0; Program.say($"{b.pos.x} {p.x}");
     const o = { k: { pos: b.pos } }; const oa: any = o; oa.k.pos.x = 1; Program.say($"{o.k.pos.x} {b.pos.x}");
     const t = new Two<Vec, Named>(); const ta: any = t; ta.a.x = 5; ta.b.at.x = 6; Program.say($"{ta.a.x} {ta.b.at.x} {t.a.x}"); return Program.said;
        }
    }
}
