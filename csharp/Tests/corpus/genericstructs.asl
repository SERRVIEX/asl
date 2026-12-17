module Example
{
    import { List } from System.Collections;
    public struct Vec { public x: float; public y: float; }
    public struct Pair<T> { public first: T; public second: T; public count: int; }
    public struct S { public p: Pair<Vec>; public q: int; }
    public class C { public p: Pair<Vec>; public l: Pair<int>; }
    public class Program
    {
        public static function run(): string
        {
            let out = "";
            let v = new Vec(); v.x = 1.0f;
            let arr = [v, v]; arr[0].x = 5.0f; out += $"{v.x} {arr[0].x} {arr[1].x}\n";
            let s0 = new S(); s0.q = 1; const sa = [s0.p]; 
            const h = new Vec[2]; const lit = [h[0], h[1]]; lit[0].x = 3.0f; out += $"{h[0].x} {lit[0].x}\n";
            const list = new List<Vec>(); list.add(h[0]); list.add(h[0]); list[0] = v; out += $"{list[0].x} {list[1].x} {h[0].x}\n";
            let p: Pair<Vec>; p.count = 2; out += $"{p.count}\n";
            try { p.second.x = 2.0f; out += $"{p.second.x}\n"; } catch (Exception e) { out += e.message() + "\n"; }
            let s = new S(); s.q = 3;
            try { s.p.second.x = 2.0f; out += $"{s.p.second.x}\n"; } catch (Exception e) { out += e.message() + "\n"; }
            const c = new C(); c.l.second = 4;
            try { c.p.second.x = 2.0f; out += $"{c.p.second.x} {c.l.second}\n"; } catch (Exception e) { out += e.message() + "\n"; }
            const ps = new Pair<Vec>[2];
            try { ps[1].second.x = 2.0f; out += $"{ps[1].second.x}\n"; } catch (Exception e) { out += e.message() + "\n"; }
            let np = new Pair<Vec>(); np.second.y = 8.0f; s.p = np; np.second.y = 9.0f; let t = s; t.p.second.y = 10.0f; out += $"{s.p.second.y} {t.p.second.y}\n";
            return out;
        }
    }
}
