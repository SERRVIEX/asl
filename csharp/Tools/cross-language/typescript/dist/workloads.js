// Direct ports of Tests/corpus/*.asl. All setup, allocation and checksums stay inside each run.
// ASL int arithmetic wraps at 32 bits. BigInt.asIntN preserves signed long overflow and shifts.
const i64 = (value) => BigInt.asIntN(64, value);
class SplitMix {
    state = 0x2545f4914f6cdd1dn;
    next() {
        this.state = i64(this.state + -7046029254386353131n);
        let z = this.state;
        z = i64((z ^ (z >> 30n)) * -4658895280553007687n);
        z = i64((z ^ (z >> 27n)) * -7723592293110705685n);
        z ^= z >> 31n;
        return Number(z & 0x3fffffffn);
    }
}
class FeatureNode {
    id;
    constructor(id) {
        this.id = id;
    }
    adjusted() { return (this.weight() + 1) | 0; }
}
class Leaf extends FeatureNode {
    weight() { return Math.imul(this.id, 2); }
}
class FeatureBranch extends FeatureNode {
    span;
    constructor(id, span) {
        super(id);
        this.span = span;
    }
    weight() { return (this.id + this.span) | 0; }
    adjusted() { return Math.imul(super.adjusted(), 2); }
    area() { return Math.imul(this.span, this.span); }
}
class Box {
    value;
    constructor(value) {
        this.value = value;
    }
    get() { return this.value; }
    set(value) { this.value = value; }
}
class Pair {
    first;
    second;
    constructor(first, second) {
        this.first = first;
        this.second = second;
    }
}
class Vec {
    x = 0;
    y = 0;
    dot(other) { return (Math.imul(this.x, other.x) + Math.imul(this.y, other.y)) | 0; }
}
const identity = (value) => value;
const countItems = (items) => items.length;
function weighted(baseValue, { scale = 2, offset = 0 } = {}) {
    return (Math.imul(baseValue, scale) + offset) | 0;
}
export function benchmark() {
    let text = "";
    let generics = 0;
    const bi = new Box(0);
    const bv = new Box(new Vec());
    for (let i = 0; i < 300000; i++) {
        bi.set(i);
        generics = (generics + bi.get()) | 0;
        generics = (generics + identity(i)) | 0;
    }
    const p = new Pair(3, "three");
    generics = (generics + p.first) | 0;
    text += "generics=" + generics + "\n";
    const nodes = new Array(64);
    for (let i = 0; i < 64; i++)
        nodes[i] = i % 2 === 0 ? new Leaf(i) : new FeatureBranch(i, i + 3);
    let virt = 0;
    for (let round = 0; round < 8000; round++)
        for (const n of nodes)
            virt = (virt + n.adjusted()) | 0;
    text += "virtual=" + virt + "\n";
    const shapes = new Array(32);
    for (let i = 0; i < 32; i++)
        shapes[i] = new FeatureBranch(i, i + 1);
    let iface = 0;
    for (let round = 0; round < 16000; round++)
        for (const s of shapes)
            iface = (iface + s.area()) | 0;
    text += "interface=" + iface + "\n";
    const a = new Vec();
    a.x = 3;
    a.y = 4;
    const b = new Vec();
    b.x = 5;
    b.y = 6;
    let dots = 0;
    for (let i = 0; i < 1000000; i++) {
        a.x = i;
        dots = (dots + a.dot(b)) | 0;
    }
    text += "structs=" + dots + "\n";
    const factor = 3;
    const scaled = (value) => Math.imul(value, factor);
    let viaDelegate = 0;
    for (let i = 0; i < 500000; i++)
        viaDelegate = (viaDelegate + scaled(i)) | 0;
    text += "delegates=" + viaDelegate + "\n";
    let named = 0;
    for (let i = 0; i < 300000; i++) {
        named = (named + weighted(i)) | 0;
        named = (named + weighted(i, { scale: 3 })) | 0;
        named = (named + weighted(i, { offset: 1, scale: 4 })) | 0;
    }
    text += "named=" + named + "\n";
    let allocated = 0;
    for (let i = 0; i < 200000; i++) {
        const leaf = new Leaf(i);
        allocated = (allocated + leaf.weight()) | 0;
    }
    text += "allocated=" + allocated + "\n";
    let strings = 0;
    for (let i = 0; i < 40000; i++) {
        const s = "n" + i;
        strings = (strings + s.length) | 0;
    }
    text += "strings=" + strings + "\n";
    const numbers = new Int32Array(1024);
    return text + "arrays=" + countItems(numbers) + "," + bv.get().x;
}
class TreeNode {
    left;
    right;
    constructor(left, right) {
        this.left = left;
        this.right = right;
    }
}
function buildTree(depth) {
    if (depth <= 0)
        return new TreeNode(null, null);
    return new TreeNode(buildTree(depth - 1), buildTree(depth - 1));
}
function countTree(node) {
    if (node.left === null)
        return 1;
    return 1 + countTree(node.left) + countTree(node.right);
}
export function binarytrees() {
    const minDepth = 4, maxDepth = 16;
    const stretch = maxDepth + 1;
    let text = "stretch " + stretch + ": " + countTree(buildTree(stretch)) + "\n";
    const longLived = buildTree(maxDepth);
    for (let depth = minDepth; depth <= maxDepth; depth += 2) {
        const rounds = 1 << (maxDepth - depth + minDepth);
        let total = 0;
        for (let i = 0; i < rounds; i++)
            total = (total + countTree(buildTree(depth))) | 0;
        text += rounds + " trees of depth " + depth + ": " + total + "\n";
    }
    return text + "long-lived " + maxDepth + ": " + countTree(longLived);
}
export function bulkcopy() {
    const values = new Int32Array(32768);
    for (let i = 0; i < values.length; i++)
        values[i] = i * 3 - 7;
    let checksum = 0;
    for (let pass = 0; pass < 64; pass++) {
        const part = values.slice(pass, values.length - pass);
        const copied = new Int32Array(part.length + values.length);
        copied.set(part);
        copied.set(values, part.length);
        checksum += copied.length + copied[0] + copied[part.length - 1] + copied[part.length] + copied[copied.length - 1];
    }
    return String(checksum);
}
export function bulkfill() {
    const values = new Int32Array(65536);
    let checksum = 0;
    for (let pass = 0; pass < 256; pass++) {
        values.fill(pass);
        checksum += values[0] + values[values.length - 1];
    }
    return String(checksum);
}
class Entity {
    state;
    constructor(state) {
        this.state = state;
    }
    score() { return this.state; }
}
class Drifter extends Entity {
    update(tick) { this.state = (this.state + tick) | 0; }
}
class Spinner extends Entity {
    turn = 1;
    update(tick) { this.turn = -this.turn; this.state = (this.state + Math.imul(this.turn, tick)) | 0; }
    score() { return (this.state + this.turn) | 0; }
}
class Decayer extends Entity {
    update(tick) { this.state = (this.state - (this.state >> 6) + tick) | 0; }
}
class Counter extends Entity {
    seen = 0;
    update(tick) { this.seen++; this.state ^= tick; }
    score() { return (this.state + this.seen) | 0; }
}
class Sleeper extends Entity {
    update(_tick) { }
}
export function dispatch() {
    const count = 200000, ticks = 200;
    const world = new Array(count);
    for (let i = 0; i < count; i++) {
        const kind = i % 5;
        if (kind === 0)
            world[i] = new Drifter(i);
        else if (kind === 1)
            world[i] = new Spinner(i);
        else if (kind === 2)
            world[i] = new Decayer(i);
        else if (kind === 3)
            world[i] = new Counter(i);
        else
            world[i] = new Sleeper(i);
    }
    for (let tick = 1; tick <= ticks; tick++)
        for (let i = 0; i < count; i++)
            world[i].update(tick);
    let checksum = 0;
    // The ASL long is masked to 32 bits every iteration; multiplication stays exactly representable.
    for (let i = 0; i < count; i++)
        checksum = (checksum * 31 + world[i].score()) >>> 0;
    return "entities=" + count + " ticks=" + ticks + "\nchecksum=" + checksum;
}
class First {
    value = 3;
    add(n) { return (this.value + n) | 0; }
}
class Second {
    padding = 99;
    value = 7;
    add(n) { return (this.value + n) | 0; }
}
export function dynamiclookup() {
    // ASL explicitly uses any here; preserve this one intentionally dynamic TS site.
    const values = [new First(), new Second()];
    let checksum = 0;
    for (let i = 0; i < 100000; i++) {
        const item = values[i % 2];
        const field = item.value;
        const called = item.add(i);
        checksum += (field + called) | 0;
    }
    return String(checksum);
}
export function mandelbrot() {
    const size = 1600, limit = 50;
    let inside = 0, checksum = 0;
    for (let py = 0; py < size; py++) {
        const y0 = py * 2.0 / size - 1.0;
        for (let px = 0; px < size; px++) {
            const x0 = px * 3.0 / size - 2.0;
            let x = 0.0, y = 0.0, step = 0;
            while (step < limit) {
                const xx = x * x, yy = y * y;
                if (xx + yy > 4.0)
                    break;
                y = 2.0 * x * y + y0;
                x = xx - yy + x0;
                step++;
            }
            if (step === limit)
                inside++;
            checksum = (checksum * 31 + step) >>> 0;
        }
    }
    return "size=" + size + "x" + size + "\ninside=" + inside + "\nchecksum=" + checksum;
}
class Body {
    x = 0;
    y = 0;
    z = 0;
    vx = 0;
    vy = 0;
    vz = 0;
    mass = 0;
}
// Mirror the ASL static roots: the most recent arrays remain live between calls.
let retainedBodies;
let retainedSortValues;
export function nbody() {
    const count = 5, steps = 1000000;
    const bodies = retainedBodies = Array.from({ length: count }, () => new Body());
    const pi = 3.141592653589793, solarMass = 4.0 * pi * pi, daysPerYear = 365.24;
    bodies[0].mass = solarMass;
    bodies[1].x = 4.84143144246472090;
    bodies[1].y = -1.16032004402742839;
    bodies[1].z = -0.103622044471123109;
    bodies[1].vx = 0.00166007664274403694 * daysPerYear;
    bodies[1].vy = 0.00769901118419740425 * daysPerYear;
    bodies[1].vz = -0.0000690460016972063023 * daysPerYear;
    bodies[1].mass = 0.000954791938424326609 * solarMass;
    bodies[2].x = 8.34336671824457987;
    bodies[2].y = 4.12479856412430479;
    bodies[2].z = -0.403523417114321381;
    bodies[2].vx = -0.00276742510726862411 * daysPerYear;
    bodies[2].vy = 0.00499852801234917238 * daysPerYear;
    bodies[2].vz = 0.0000230417297573763929 * daysPerYear;
    bodies[2].mass = 0.000285885980666130812 * solarMass;
    bodies[3].x = 12.8943695621391310;
    bodies[3].y = -15.1111514016986312;
    bodies[3].z = -0.223307578892655734;
    bodies[3].vx = 0.00296460137564761618 * daysPerYear;
    bodies[3].vy = 0.00237847173959480950 * daysPerYear;
    bodies[3].vz = -0.0000296589568540237556 * daysPerYear;
    bodies[3].mass = 0.0000436624404335156298 * solarMass;
    bodies[4].x = 15.3796971148509165;
    bodies[4].y = -25.9193146099879641;
    bodies[4].z = 0.179258772950371181;
    bodies[4].vx = 0.00268067772490389322 * daysPerYear;
    bodies[4].vy = 0.00162824170038242295 * daysPerYear;
    bodies[4].vz = -0.0000951592254519715870 * daysPerYear;
    bodies[4].mass = 0.0000515138902046611451 * solarMass;
    let px = 0.0, py = 0.0, pz = 0.0;
    for (let i = 0; i < count; i++) {
        px += bodies[i].vx * bodies[i].mass;
        py += bodies[i].vy * bodies[i].mass;
        pz += bodies[i].vz * bodies[i].mass;
    }
    bodies[0].vx = -px / solarMass;
    bodies[0].vy = -py / solarMass;
    bodies[0].vz = -pz / solarMass;
    function energy() {
        let total = 0.0;
        for (let i = 0; i < count; i++) {
            total += 0.5 * bodies[i].mass * (bodies[i].vx * bodies[i].vx + bodies[i].vy * bodies[i].vy + bodies[i].vz * bodies[i].vz);
            for (let j = i + 1; j < count; j++) {
                const dx = bodies[i].x - bodies[j].x, dy = bodies[i].y - bodies[j].y, dz = bodies[i].z - bodies[j].z;
                total -= bodies[i].mass * bodies[j].mass / Math.sqrt(dx * dx + dy * dy + dz * dz);
            }
        }
        return total;
    }
    function advance(step) {
        for (let i = 0; i < count; i++) {
            for (let j = i + 1; j < count; j++) {
                const dx = bodies[i].x - bodies[j].x, dy = bodies[i].y - bodies[j].y, dz = bodies[i].z - bodies[j].z;
                const square = dx * dx + dy * dy + dz * dz;
                const distance = Math.sqrt(square);
                const magnitude = step / (square * distance);
                const takeI = bodies[j].mass * magnitude, takeJ = bodies[i].mass * magnitude;
                bodies[i].vx -= dx * takeI;
                bodies[i].vy -= dy * takeI;
                bodies[i].vz -= dz * takeI;
                bodies[j].vx += dx * takeJ;
                bodies[j].vy += dy * takeJ;
                bodies[j].vz += dz * takeJ;
            }
        }
        for (let i = 0; i < count; i++) {
            bodies[i].x += step * bodies[i].vx;
            bodies[i].y += step * bodies[i].vy;
            bodies[i].z += step * bodies[i].vz;
        }
    }
    const before = Math.trunc(energy() * 1000000000.0);
    for (let step = 0; step < steps; step++)
        advance(0.01);
    const after = Math.trunc(energy() * 1000000000.0);
    return "steps=" + steps + "\nenergy-before=" + before + "\nenergy-after=" + after;
}
function place(columns, leftward, rightward, full) {
    if (columns === full)
        return 1;
    let found = 0;
    let free = full & ~(columns | leftward | rightward);
    while (free !== 0) {
        const square = free & -free;
        free -= square;
        found += place(columns | square, ((leftward | square) << 1) & full, (rightward | square) >> 1, full);
    }
    return found;
}
export function nqueens() {
    let text = "", total = 0;
    for (let n = 8; n <= 14; n++) {
        const full = (1 << n) - 1;
        const found = place(0, 0, 0, full);
        text += n + " queens: " + found + "\n";
        total += found;
    }
    return text + "total=" + total;
}
class Player {
    backing = 0;
    scale = 0;
    get health() { return this.backing; }
    set health(value) { this.backing = value; }
    get scaled() { return Math.imul(this.scale, 2); }
    set scaled(value) { this.scale = value; }
}
export function properties() {
    const p = new Player();
    let plain = 0;
    for (let i = 0; i < 2000000; i++) {
        p.health = i;
        plain += p.health;
    }
    let computed = 0;
    for (let i = 0; i < 2000000; i++) {
        p.scaled = i;
        computed += p.scaled;
    }
    return "plain=" + plain + "\ncomputed=" + computed;
}
export function sort() {
    const count = 3000000;
    const values = retainedSortValues = new Int32Array(count);
    function swap(a, b) { const held = values[a]; values[a] = values[b]; values[b] = held; }
    function middle(low, high) {
        const mid = low + Math.trunc((high - low) / 2);
        if (values[mid] < values[low])
            swap(mid, low);
        if (values[high] < values[low])
            swap(high, low);
        if (values[high] < values[mid])
            swap(high, mid);
        return values[mid];
    }
    function quicksort(low, high) {
        while (low < high) {
            if (high - low < 16) {
                for (let i = low + 1; i <= high; i++) {
                    const held = values[i];
                    let j = i - 1;
                    while (j >= low && values[j] > held) {
                        values[j + 1] = values[j];
                        j--;
                    }
                    values[j + 1] = held;
                }
                return;
            }
            const pivot = middle(low, high);
            let left = low, right = high;
            while (left <= right) {
                while (values[left] < pivot)
                    left++;
                while (values[right] > pivot)
                    right--;
                if (left <= right) {
                    swap(left, right);
                    left++;
                    right--;
                }
            }
            if (right - low < high - left) {
                quicksort(low, right);
                low = left;
            }
            else {
                quicksort(left, high);
                high = right;
            }
        }
    }
    const random = new SplitMix();
    for (let i = 0; i < count; i++)
        values[i] = random.next();
    let before = 0;
    for (let i = 0; i < count; i += 4096)
        before += values[i];
    quicksort(0, count - 1);
    let misordered = 0, after = 0;
    for (let i = 0; i < count; i++) {
        if (i > 0 && values[i - 1] > values[i])
            misordered++;
        if ((i & 4095) === 0)
            after += values[i];
    }
    return "count=" + count + "\nmisordered=" + misordered + "\nbefore=" + before + "\nafter=" + after
        + "\nfirst=" + values[0] + " last=" + values[count - 1];
}
class HeapNode {
    value = 0;
    next = null;
}
export function stress() {
    function numbers(rounds) {
        let total = 0n;
        for (let i = 1; i <= rounds; i++) {
            total += BigInt(i);
            total ^= BigInt(Math.imul(i, 3));
            total += BigInt(i % 7);
        }
        return total;
    }
    function arrays(size) {
        const values = new Int32Array(size);
        for (let i = 0; i < values.length; i++)
            values[i] = Math.imul(i, 31) % 1000;
        let total = 0;
        for (const v of values)
            total += v;
        let low = 0, high = values.length - 1;
        while (low < high) {
            const swap = values[low];
            values[low] = values[high];
            values[high] = swap;
            low++;
            high--;
        }
        return total + values[0];
    }
    function heap(rounds) {
        let kept = new HeapNode();
        kept.value = 1;
        let total = 0;
        for (let i = 0; i < rounds; i++) {
            const temporary = new HeapNode();
            temporary.value = i;
            temporary.next = kept;
            total += temporary.value;
            if (i % 1000 === 0)
                kept = temporary;
        }
        return total + kept.value;
    }
    return "numbers=" + numbers(2000000) + "\narrays=" + arrays(1000000) + "\nheap=" + heap(300000);
}
class StoragePair {
    x = 0;
    y = 0;
}
class StorageBranch {
    left = new StoragePair();
    right = new StoragePair();
}
export function structstorage() {
    let checksum = 0;
    for (let pass = 0; pass < 64; pass++) {
        // JavaScript has no native inline value structs: preserve the nested field structure.
        const values = Array.from({ length: 4096 }, () => new StorageBranch());
        values[pass].left.x = pass;
        values[pass].right.y = pass * 2;
        checksum += values.length + values[pass].left.x + values[pass].right.y;
    }
    return String(checksum);
}
export function wordcount() {
    const words = 1000000, distinct = 20000;
    const counts = new Map();
    const random = new SplitMix();
    for (let i = 0; i < words; i++) {
        const pick = random.next() % distinct;
        const word = "w" + pick;
        if (counts.has(word))
            counts.set(word, counts.get(word) + 1);
        else
            counts.set(word, 1);
    }
    let total = 0, present = 0;
    for (let i = 0; i < distinct; i++) {
        const word = "w" + i;
        if (counts.has(word)) {
            present++;
            total += counts.get(word);
        }
    }
    const report = [];
    for (let i = 0; i < 200; i++)
        report.push("w", String(i), "=", String(counts.get("w" + i)), ";");
    const joined = report.join("");
    return "words=" + words + "\ndistinct=" + counts.size + "\npresent=" + present + "\ntotal=" + total
        + "\nreport-length=" + joined.length + "\nreport-head=" + joined.substring(0, 40);
}
export const workloads = {
    benchmark, binarytrees, bulkcopy, bulkfill, dispatch, dynamiclookup, mandelbrot,
    nbody, nqueens, properties, sort, stress, structstorage, wordcount,
};
