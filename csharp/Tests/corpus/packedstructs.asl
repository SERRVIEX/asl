// A struct's values take what their types do, side by side: every size, next to every other, wherever a struct can be.
module Example
{
    import System.Collections;

    enum Mood { Calm, Angry = 7 }

    struct Cell
    {
        flag: bool; small: byte; count: int; speed: float; mark: char; big: long; wide: double; name: string; mood: Mood; last: bool;
        public Cell(n: int)
        {
            self.flag = n % 2 == 0; self.small = (byte)(250 + n); self.count = -n * 1000003; self.speed = (float)n * 0.1f; self.mark = (char)(65 + n);
            self.big = 5000000000L * n; self.wide = n / 3.0; self.name = $"n{n}"; self.mood = Mood.Angry; self.last = n > 1;
        }
        public function text(): string
        {
            return $"{self.flag} {self.small} {self.count} {self.speed} {self.mark} {self.big} {self.wide} {self.name} {(int)self.mood} {self.last}";
        }
        public function grow() { self.small += 10; self.count--; self.speed *= 2.0f; self.big++; self.last = !self.last; }
    }

    struct Tiny { a: byte; b: bool; c: byte; }
    struct Vec { x: float; y: float; z: float; }
    struct Nest { on: bool; tiny: Tiny; at: Vec; cell: Cell; end: byte; }
    struct Pair<A, B> { first: A; second: B; }

    class Holder
    {
        before: byte = 1; nest: Nest; tiny: Tiny; at: Vec; after: byte = 2;
        static shared: Nest; static lone: Vec;
    }

    class Program
    {
        static said = "";
        static function say(text: string) { Program.said += text + "\n"; }
        static function vec(v: Vec): string { return $"({v.x} {v.y} {v.z})"; }
        static function tiny(t: Tiny): string { return $"<{t.a} {t.b} {t.c}>"; }
        static function nest(n: Nest): string { return $"{n.on} {Program.tiny(n.tiny)} {Program.vec(n.at)} {n.cell.text()} {n.end}"; }

        static function makeVec(n: double): Vec { let v = new Vec(); v.x = (float)n; v.y = v.x * 1.1f; v.z = -v.x; return v; }
        static function makeTiny(n: int): Tiny { let t = new Tiny(); t.a = (byte)n; t.b = n > 2; t.c = (byte)(n * 100); return t; }
        static function makeNest(n: int): Nest
        {
            let made = new Nest();
            made.on = true; made.tiny = Program.makeTiny(n); made.at = Program.makeVec(n); made.cell = new Cell(n); made.end = 255;
            Program.touch(made);
            return made;
        }

        static function touch(n: Nest) { n.end = 0; n.cell.count = 0; n.at.x = 99.0f; }
        static function bumpByte(ref b: byte) { b += 7; }
        static function bumpInt(ref i: int) { i = i * 2 + 1; }
        static function bumpFloat(ref f: float) { f = f / 3.0f; }
        static function bumpFlag(ref f: bool) { f = !f; }
        static function bumpLong(ref l: long) { l += 4000000000L; }
        static function bumpWide(ref d: double) { d /= 7.0; }
        static function bumpName(ref s: string) { s += "!"; }
        static function bumpVec(ref v: Vec) { v.y += 1.5f; v = Program.makeVec(v.y); }
        static function bumpCell(ref c: Cell)
        {
            Program.bumpByte(ref c.small); Program.bumpInt(ref c.count); Program.bumpFloat(ref c.speed); Program.bumpFlag(ref c.flag);
            Program.bumpLong(ref c.big); Program.bumpWide(ref c.wide); Program.bumpName(ref c.name); Program.bumpFlag(ref c.last);
        }

        static function arrays()
        {
            const cells = new Cell[4]; for (let i = 0; i < cells.length; i++) { cells[i] = new Cell(i); }
            for (let i = 0; i < cells.length; i++) { cells[i].grow(); cells[i].small++; cells[i].speed += 0.1f; }
            Program.bumpCell(ref cells[1]);
            const copy = cells[2]; cells[2].count = 5; cells[3] = copy;
            foreach (const one in cells) { Program.say(one.text()); }

            const tinies = new Tiny[5]; for (let i = 0; i < tinies.length; i++) { tinies[i] = Program.makeTiny(i); }
            tinies[2].b = true; tinies[3].a = 77; Program.bumpByte(ref tinies[4].c); Program.bumpFlag(ref tinies[0].b);
            let text = ""; foreach (const one in tinies) { text += Program.tiny(one); } Program.say(text);

            const points = new Vec[3]; for (let i = 0; i < points.length; i++) { points[i] = Program.makeVec(i + 0.3); }
            points[1].x += points[2].y * points[0].z; Program.bumpFloat(ref points[2].z); Program.bumpVec(ref points[0]);
            text = ""; foreach (const one in points) { text += Program.vec(one); } Program.say(text);

            const nests = new Nest[2]; nests[1] = Program.makeNest(3); nests[0].cell = nests[1].cell; nests[0].at = points[1];
            nests[0].cell.mark = 'z'; nests[1].tiny.c = 9; nests[1].at.z += 1.0f; Program.bumpCell(ref nests[1].cell);
            foreach (const one in nests) { Program.say(Program.nest(one)); }
        }

        static function holders()
        {
            const h = new Holder(); h.nest = Program.makeNest(2); h.tiny = h.nest.tiny; h.at = h.nest.at; h.tiny.b = true; h.at.y++;
            h.nest.cell.grow(); Program.bumpFloat(ref h.at.x); Program.bumpByte(ref h.tiny.a); Program.bumpCell(ref h.nest.cell);
            Program.say($"{h.before} {h.after} {Program.tiny(h.tiny)} {Program.vec(h.at)} {Program.nest(h.nest)}");
            const all = [h, new Holder()]; all[1].at.z = 4.5f; all[1].tiny.c = 3;
            let sum = 0.0; for (let i = 0; i < all.length; i++) { sum += all[i].at.z; sum += all[i].tiny.c + (all[i].nest.on ? 1 : 0) + all[i].nest.cell.count % 10; } Program.say($"{sum}");

            Holder.shared = h.nest; Holder.shared.at.x = 0.25f; Holder.shared.cell.mark = (char)88; Holder.lone = Holder.shared.at; Holder.lone.y -= 0.5f;
            Program.bumpVec(ref Holder.shared.at); Program.bumpFloat(ref Holder.lone.z);
            Program.say(Program.nest(Holder.shared)); Program.say(Program.vec(Holder.lone)); Program.say(Program.nest(h.nest));
        }

        static function locals()
        {
            let a = Program.makeNest(4); let b = a; b.tiny.a = 1; b.at.x = 1.0f / 3.0f; b.cell.speed = b.at.x; a.cell = b.cell; a.cell.last = false;
            Program.bumpCell(ref b.cell); Program.bumpVec(ref b.at);
            Program.say(Program.nest(a)); Program.say(Program.nest(b)); Program.say($"{a == b} {a.at == a.at} {a.cell == b.cell}");
            let v = new Vec(); for (let i = 0; i < 5; i++) { const w = Program.makeVec(i); v.x += w.x; v.y += w.y; v.z = v.x * w.z; } Program.say(Program.vec(v));
            let t = Program.makeTiny(255); t.a++; t.c--; Program.say(Program.tiny(t));
            const closed = () => { v.x++; t.b = !t.b; return Program.vec(v) + Program.tiny(t); }; closed(); Program.say(closed());
        }

        static function loose()
        {
            let held: any = Program.makeNest(5); const back = (Nest)held; Program.say(Program.nest(back));
            held.at.y = 2.5; held.tiny.a = (byte)12; held.cell.count = 8; held.end = (byte)3; Program.say($"{held.at.y} {held.tiny.a} {held.cell.count} {held.end} {held.cell.mark}");
            Program.say(Program.nest((Nest)held)); Program.say(JSON.stringify(held));

            const list = new List<Cell>(); list.add(new Cell(1)); list.add(new Cell(2)); let first = list[0]; first.grow(); list[1] = first; Program.say(list[0].text()); Program.say(list[1].text());
            const map = new Map<string, Vec>(); map.set("a", Program.makeVec(0.7)); map.set("b", map.get("a")); Program.say(Program.vec(map.get("b")));
            const set = new Set<Tiny>(); set.add(Program.makeTiny(3)); set.add(Program.makeTiny(3)); set.add(Program.makeTiny(1)); Program.say($"{set.count()}");
            let pair = new Pair<Tiny, Vec>(); pair.first = Program.makeTiny(6); pair.second = Program.makeVec(6); let other = pair; other.first.a = 0; other.second.z = 0.5f;
            Program.say($"{Program.tiny(pair.first)}{Program.vec(pair.second)}{Program.tiny(other.first)}{Program.vec(other.second)}");
        }

        public static function main(): string { Program.arrays(); Program.holders(); Program.locals(); Program.loose(); return Program.said; }
    }
}
