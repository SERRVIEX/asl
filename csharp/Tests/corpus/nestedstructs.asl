module Example
{
    import { List, Map } from System.Collections;
    public struct Pair { public x: int; public y: int; }
    public struct Branch { public left: Pair; public right: Pair; public name: string; }
    public struct Deep { public branch: Branch; public tag: byte; public ratio: float; }
    public class Holder { public deep: Deep; public items: Pair[]; public Holder() { self.items = new Pair[3]; } }
    public struct WithClass { public holder: Holder; public pair: Pair; }
    public class Node { public value: Pair; public next: Node; }

    public class Program
    {
        private static shared: Branch;
        static function bump(ref p: Pair) { p.x += 10; }
        static function byValue(p: Pair): int { p.x = 999; return p.x; }
        static function make(n: int): Branch { let b = new Branch(); b.left.x = n; b.right.y = n * 2; b.name = "n" + n; return b; }
        public static function run(): string
        {
            let out = "";
            const arr = new Branch[4];
            arr[1].left.x = 5; arr[1].name = "one";
            let copy = arr[1]; copy.left.x = 7; copy.name = "copy";
            out += $"array copy {arr[1].left.x} {copy.left.x} {arr[1].name} {copy.name}\n";
            arr[2] = arr[1]; arr[2].left.x = 8;
            out += $"element copy {arr[1].left.x} {arr[2].left.x}\n";
            arr[3].left = arr[2].left; arr[3].left.y = 3;
            out += $"inner copy {arr[2].left.y} {arr[3].left.x} {arr[3].left.y}\n";
            bump(ref arr[1].left);
            out += $"ref inner {arr[1].left.x} value {byValue(arr[1].left)} {arr[1].left.x}\n";
            const h = new Holder(); h.deep.branch.right.y = 4; h.deep.tag = 250; h.deep.ratio = 0.5f;
            let d = h.deep; d.branch.right.y = 44; d.tag += 10;
            out += $"class {h.deep.branch.right.y} {d.branch.right.y} {h.deep.tag} {d.tag} {d.ratio}\n";
            let w = new WithClass(); w.holder = h; let w2 = w; w2.holder.deep.tag = 9; w2.pair.x = 1;
            out += $"shared class {w.holder.deep.tag} own pair {w.pair.x}\n";
            h.items[2].x = 6; bump(ref h.items[2]); out += $"items {h.items[2].x}\n";
            const list = new List<Branch>(); for (let i = 0; i < 20; i++) { list.add(make(i)); }
            let first = list[3]; first.left.x = 100; out += $"list {list[3].left.x} {list[3].name} {list[19].right.y}\n";
            const map = new Map<string, Deep>(); map.set("a", h.deep); let got = map.get("a"); got.branch.right.y = 77;
            out += $"map {map.get("a").branch.right.y} {got.branch.right.y}\n";
            let a: any = arr[1]; arr[1].left.x = 1; out += $"any {a.left.x} {a.name}\n";
            shared = make(6); let s = shared; s.left.x = 0; out += $"static {shared.left.x}\n";
            const grid = new Pair[3][]; for (let i = 0; i < 3; i++) { grid[i] = new Pair[2]; grid[i][1].y = i; } out += $"jagged {grid[2][1].y}\n";
            let pick = () => { copy.left.x++; return copy.left.x; }; pick(); out += $"closure {copy.left.x}\n";
            let total = 0; foreach (const b in arr) { total += b.left.x; } out += $"foreach {total}\n";
            let n: Node = null; for (let i = 0; i < 5; i++) { const m = new Node(); m.value.x = i; m.next = n; n = m; } out += $"nodes {n.value.x} {n.next.value.x}\n";
            return out;
        }
    }
}
