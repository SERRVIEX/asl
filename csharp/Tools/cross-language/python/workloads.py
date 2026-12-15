"""Faithful ports of Tests/corpus/{name}.asl; no benchmark results are cached.

Python classes model ASL reference types. Slot classes model fixed-field structs;
Python has no inline value type, so nested struct payloads remain Python objects.
The only fixed-width emulation is where the source can actually overflow.
"""

import math


def int32(value):
    value &= 0xFFFFFFFF
    return value if value < 0x80000000 else value - 0x100000000


def int64(value):
    value &= 0xFFFFFFFFFFFFFFFF
    return value if value < 0x8000000000000000 else value - 0x10000000000000000


class BenchNode:
    def __init__(self, id):
        self.id = id

    def weight(self):
        raise NotImplementedError

    def adjusted(self):
        return self.weight() + 1


class BenchLeaf(BenchNode):
    def weight(self):
        return self.id * 2


class BenchBranch(BenchNode):
    def __init__(self, id, span):
        super().__init__(id)
        self.span = span

    def weight(self):
        return self.id + self.span

    def adjusted(self):
        return super().adjusted() * 2

    def area(self):
        return self.span * self.span


class Box:
    def __init__(self, value):
        self.value = value

    def get(self):
        return self.value

    def set(self, value):
        self.value = value


class BenchPair:
    def __init__(self, first, second):
        self.first = first
        self.second = second


class Util:
    @staticmethod
    def identity(value):
        return value

    @staticmethod
    def count(items):
        return len(items)


class Vec:
    __slots__ = ("x", "y")

    def __init__(self, x=0, y=0):
        self.x = x
        self.y = y

    def dot(self, other):
        # The ASL argument is read-only: sharing it here preserves its semantics.
        return self.x * other.x + self.y * other.y


def weighted(base_value, *, scale=2, offset=0):
    return base_value * scale + offset


def benchmark():
    text = ""
    generics = 0
    bi = Box(0)
    bv = Box(Vec())
    for i in range(300000):
        bi.set(i)
        generics = int32(generics + bi.get())
        generics = int32(generics + Util.identity(i))
    p = BenchPair(3, "three")
    generics = int32(generics + p.first)
    text += f"generics={generics}\n"

    nodes = [None] * 64
    for i in range(64):
        if i % 2 == 0:
            nodes[i] = BenchLeaf(i)
        else:
            nodes[i] = BenchBranch(i, i + 3)
    virt = 0
    for round_ in range(8000):
        for node in nodes:
            virt += node.adjusted()
    text += f"virtual={virt}\n"

    shapes = [None] * 32
    for i in range(32):
        shapes[i] = BenchBranch(i, i + 1)
    iface = 0
    for round_ in range(16000):
        for shape in shapes:
            iface += shape.area()
    text += f"interface={iface}\n"

    a = Vec(3, 4)
    b = Vec(5, 6)
    dots = 0
    for i in range(1000000):
        a.x = i
        dots = int32(dots + a.dot(b))
    text += f"structs={dots}\n"

    factor = 3
    scaled = lambda value: value * factor
    via_delegate = 0
    for i in range(500000):
        via_delegate = int32(via_delegate + scaled(i))
    text += f"delegates={via_delegate}\n"

    named = 0
    for i in range(300000):
        named = int32(named + weighted(i))
        named = int32(named + weighted(i, scale=3))
        named = int32(named + weighted(i, offset=1, scale=4))
    text += f"named={named}\n"

    allocated = 0
    for i in range(200000):
        leaf = BenchLeaf(i)
        allocated = int32(allocated + leaf.weight())
    text += f"allocated={allocated}\n"

    strings = 0
    for i in range(40000):
        s = "n" + str(i)
        strings += len(s)
    text += f"strings={strings}\n"
    numbers = [0] * 1024
    return text + f"arrays={Util.count(numbers)},{bv.get().x}"


class TreeNode:
    def __init__(self, left, right):
        self.left = left
        self.right = right


def tree_build(depth):
    if depth <= 0:
        return TreeNode(None, None)
    return TreeNode(tree_build(depth - 1), tree_build(depth - 1))


def tree_count(node):
    if node.left is None:
        return 1
    return 1 + tree_count(node.left) + tree_count(node.right)


def binarytrees():
    min_depth = 4
    max_depth = 16
    stretch = max_depth + 1
    text = f"stretch {stretch}: {tree_count(tree_build(stretch))}\n"
    long_lived = tree_build(max_depth)
    for depth in range(min_depth, max_depth + 1, 2):
        rounds = 1 << (max_depth - depth + min_depth)
        total = 0
        for i in range(rounds):
            total += tree_count(tree_build(depth))
        text += f"{rounds} trees of depth {depth}: {total}\n"
    return text + f"long-lived {max_depth}: {tree_count(long_lived)}\n"


def bulkcopy():
    values = [0] * 32768
    for i in range(len(values)):
        values[i] = i * 3 - 7
    checksum = 0
    for pass_ in range(64):
        part = values[pass_:len(values) - pass_]
        copied = part + values
        checksum += (len(copied) + copied[0] + copied[len(part) - 1]
                     + copied[len(part)] + copied[len(copied) - 1])
    return checksum


def bulkfill():
    values = [0] * 65536
    checksum = 0
    for pass_ in range(256):
        # Python has no list.fill; slice assignment preserves the destination.
        values[:] = [pass_] * len(values)
        checksum += values[0] + values[len(values) - 1]
    return checksum


class Entity:
    def __init__(self, seed):
        self.state = seed

    def update(self, tick):
        raise NotImplementedError

    def score(self):
        return self.state


class Drifter(Entity):
    def update(self, tick):
        self.state = self.state + tick


class Spinner(Entity):
    def __init__(self, seed):
        super().__init__(seed)
        self.turn = 1

    def update(self, tick):
        self.turn = 0 - self.turn
        self.state = self.state + self.turn * tick

    def score(self):
        return self.state + self.turn


class Decayer(Entity):
    def update(self, tick):
        self.state = self.state - (self.state >> 6) + tick


class Counter(Entity):
    def __init__(self, seed):
        super().__init__(seed)
        self.seen = 0

    def update(self, tick):
        self.seen += 1
        self.state = self.state ^ tick

    def score(self):
        return self.state + self.seen


class Sleeper(Entity):
    def update(self, tick):
        pass


def dispatch():
    count = 200000
    ticks = 200
    world = [None] * count
    for i in range(count):
        kind = i % 5
        if kind == 0:
            world[i] = Drifter(i)
        elif kind == 1:
            world[i] = Spinner(i)
        elif kind == 2:
            world[i] = Decayer(i)
        elif kind == 3:
            world[i] = Counter(i)
        else:
            world[i] = Sleeper(i)
    for tick in range(1, ticks + 1):
        for i in range(count):
            world[i].update(tick)
    checksum = 0
    for i in range(count):
        checksum = (checksum * 31 + world[i].score()) & 0xFFFFFFFF
    return f"entities={count} ticks={ticks}\nchecksum={checksum}\n"


class First:
    def __init__(self):
        self.value = 3

    def add(self, n):
        return self.value + n


class Second:
    def __init__(self):
        self.padding = 99
        self.value = 7

    def add(self, n):
        return self.value + n


def dynamiclookup():
    values = [First(), Second()]
    checksum = 0
    for i in range(100000):
        item = values[i % 2]
        field = item.value
        called = item.add(i)
        checksum += field + called
    return checksum


def mandelbrot():
    size = 1600
    limit = 50
    inside = 0
    checksum = 0
    for py in range(size):
        y0 = float(py) * 2.0 / float(size) - 1.0
        for px in range(size):
            x0 = float(px) * 3.0 / float(size) - 2.0
            x = 0.0
            y = 0.0
            step = 0
            while step < limit:
                xx = x * x
                yy = y * y
                if xx + yy > 4.0:
                    break
                y = 2.0 * x * y + y0
                x = xx - yy + x0
                step += 1
            if step == limit:
                inside += 1
            checksum = (checksum * 31 + step) & 0xFFFFFFFF
    return f"size={size}x{size}\ninside={inside}\nchecksum={checksum}\n"


class Body:
    __slots__ = ("x", "y", "z", "vx", "vy", "vz", "mass")

    def __init__(self):
        self.x = self.y = self.z = self.vx = self.vy = self.vz = self.mass = 0.0


_bodies = None


def nbody_setup():
    global _bodies
    pi = 3.141592653589793
    solar_mass = 4.0 * pi * pi
    days_per_year = 365.24
    _bodies = [Body() for i in range(5)]
    bodies = _bodies
    bodies[0].mass = solar_mass
    bodies[1].x = 4.84143144246472090
    bodies[1].y = -1.16032004402742839
    bodies[1].z = -0.103622044471123109
    bodies[1].vx = 0.00166007664274403694 * days_per_year
    bodies[1].vy = 0.00769901118419740425 * days_per_year
    bodies[1].vz = -0.0000690460016972063023 * days_per_year
    bodies[1].mass = 0.000954791938424326609 * solar_mass
    bodies[2].x = 8.34336671824457987
    bodies[2].y = 4.12479856412430479
    bodies[2].z = -0.403523417114321381
    bodies[2].vx = -0.00276742510726862411 * days_per_year
    bodies[2].vy = 0.00499852801234917238 * days_per_year
    bodies[2].vz = 0.0000230417297573763929 * days_per_year
    bodies[2].mass = 0.000285885980666130812 * solar_mass
    bodies[3].x = 12.8943695621391310
    bodies[3].y = -15.1111514016986312
    bodies[3].z = -0.223307578892655734
    bodies[3].vx = 0.00296460137564761618 * days_per_year
    bodies[3].vy = 0.00237847173959480950 * days_per_year
    bodies[3].vz = -0.0000296589568540237556 * days_per_year
    bodies[3].mass = 0.0000436624404335156298 * solar_mass
    bodies[4].x = 15.3796971148509165
    bodies[4].y = -25.9193146099879641
    bodies[4].z = 0.179258772950371181
    bodies[4].vx = 0.00268067772490389322 * days_per_year
    bodies[4].vy = 0.00162824170038242295 * days_per_year
    bodies[4].vz = -0.0000951592254519715870 * days_per_year
    bodies[4].mass = 0.0000515138902046611451 * solar_mass
    px = py = pz = 0.0
    for i in range(5):
        px += bodies[i].vx * bodies[i].mass
        py += bodies[i].vy * bodies[i].mass
        pz += bodies[i].vz * bodies[i].mass
    bodies[0].vx = -px / solar_mass
    bodies[0].vy = -py / solar_mass
    bodies[0].vz = -pz / solar_mass


def nbody_energy():
    bodies = _bodies
    total = 0.0
    for i in range(5):
        total = total + 0.5 * bodies[i].mass * (
            bodies[i].vx * bodies[i].vx + bodies[i].vy * bodies[i].vy
            + bodies[i].vz * bodies[i].vz)
        for j in range(i + 1, 5):
            dx = bodies[i].x - bodies[j].x
            dy = bodies[i].y - bodies[j].y
            dz = bodies[i].z - bodies[j].z
            total = total - bodies[i].mass * bodies[j].mass / math.sqrt(dx * dx + dy * dy + dz * dz)
    return total


def nbody_advance(step):
    bodies = _bodies
    for i in range(5):
        for j in range(i + 1, 5):
            dx = bodies[i].x - bodies[j].x
            dy = bodies[i].y - bodies[j].y
            dz = bodies[i].z - bodies[j].z
            square = dx * dx + dy * dy + dz * dz
            distance = math.sqrt(square)
            magnitude = step / (square * distance)
            take_i = bodies[j].mass * magnitude
            take_j = bodies[i].mass * magnitude
            bodies[i].vx = bodies[i].vx - dx * take_i
            bodies[i].vy = bodies[i].vy - dy * take_i
            bodies[i].vz = bodies[i].vz - dz * take_i
            bodies[j].vx = bodies[j].vx + dx * take_j
            bodies[j].vy = bodies[j].vy + dy * take_j
            bodies[j].vz = bodies[j].vz + dz * take_j
    for i in range(5):
        bodies[i].x = bodies[i].x + step * bodies[i].vx
        bodies[i].y = bodies[i].y + step * bodies[i].vy
        bodies[i].z = bodies[i].z + step * bodies[i].vz


def nbody():
    steps = 1000000
    nbody_setup()
    before = int(nbody_energy() * 1000000000.0)
    for step in range(steps):
        nbody_advance(0.01)
    after = int(nbody_energy() * 1000000000.0)
    return f"steps={steps}\nenergy-before={before}\nenergy-after={after}\n"


def queen_place(columns, leftward, rightward, full):
    if columns == full:
        return 1
    found = 0
    free = full & ~(columns | leftward | rightward)
    while free != 0:
        square = free & -free
        free -= square
        found += queen_place(columns | square, ((leftward | square) << 1) & full,
                             (rightward | square) >> 1, full)
    return found


def nqueens():
    text = ""
    total = 0
    for n in range(8, 15):
        full = (1 << n) - 1
        found = queen_place(0, 0, 0, full)
        text += f"{n} queens: {found}\n"
        total += found
    return text + f"total={total}\n"


class Player:
    def __init__(self):
        self.backing = 0
        self.scale = 0

    @property
    def health(self):
        return self.backing

    @health.setter
    def health(self, value):
        self.backing = value

    @property
    def scaled(self):
        return self.scale * 2

    @scaled.setter
    def scaled(self, value):
        self.scale = value


def properties():
    player = Player()
    plain = 0
    for i in range(2000000):
        player.health = i
        plain += player.health
    computed = 0
    for i in range(2000000):
        player.scaled = i
        computed += player.scaled
    return f"plain={plain}\ncomputed={computed}"


_sort_values = None


def sort_swap(a, b):
    values = _sort_values
    held = values[a]
    values[a] = values[b]
    values[b] = held


def sort_middle(low, high):
    values = _sort_values
    mid = low + (high - low) // 2
    if values[mid] < values[low]:
        sort_swap(mid, low)
    if values[high] < values[low]:
        sort_swap(high, low)
    if values[high] < values[mid]:
        sort_swap(high, mid)
    return values[mid]


def sort_range(low, high):
    values = _sort_values
    while low < high:
        if high - low < 16:
            for i in range(low + 1, high + 1):
                held = values[i]
                j = i - 1
                while j >= low and values[j] > held:
                    values[j + 1] = values[j]
                    j -= 1
                values[j + 1] = held
            return
        pivot = sort_middle(low, high)
        left = low
        right = high
        while left <= right:
            while values[left] < pivot:
                left += 1
            while values[right] > pivot:
                right -= 1
            if left <= right:
                sort_swap(left, right)
                left += 1
                right -= 1
        if right - low < high - left:
            sort_range(low, right)
            low = left
        else:
            sort_range(left, high)
            high = right


def sort():
    global _sort_values
    count = 3000000
    _sort_values = [0] * count
    values = _sort_values
    state = 0x2545F4914F6CDD1D
    for i in range(count):
        state = int64(state + -7046029254386353131)
        z = state
        z = int64((z ^ (z >> 30)) * -4658895280553007687)
        z = int64((z ^ (z >> 27)) * -7723592293110705685)
        z = z ^ (z >> 31)
        values[i] = z & 0x3FFFFFFF
    before = 0
    for i in range(0, count, 4096):
        before += values[i]
    sort_range(0, count - 1)
    misordered = 0
    after = 0
    for i in range(count):
        if i > 0 and values[i - 1] > values[i]:
            misordered += 1
        if (i & 4095) == 0:
            after += values[i]
    return (f"count={count}\nmisordered={misordered}\nbefore={before}\nafter={after}\n"
            f"first={values[0]} last={values[count - 1]}\n")


class StressNode:
    def __init__(self):
        self.value = 0
        self.next = None


def stress_numbers(rounds):
    total = 0
    for i in range(1, rounds + 1):
        total += i
        total = total ^ (i * 3)
        total += i % 7
    return total


def stress_arrays(size):
    values = [0] * size
    for i in range(len(values)):
        values[i] = (i * 31) % 1000
    total = 0
    for value in values:
        total += value
    low = 0
    high = len(values) - 1
    while low < high:
        swap = values[low]
        values[low] = values[high]
        values[high] = swap
        low += 1
        high -= 1
    return total + values[0]


def stress_heap(rounds):
    kept = StressNode()
    kept.value = 1
    total = 0
    for i in range(rounds):
        temporary = StressNode()
        temporary.value = i
        temporary.next = kept
        total += temporary.value
        if i % 1000 == 0:
            kept = temporary
    return total + kept.value


def stress():
    # The source defines structs(), but run() does not call it.
    text = ""
    text += f"numbers={stress_numbers(2000000)}\n"
    text += f"arrays={stress_arrays(1000000)}\n"
    text += f"heap={stress_heap(300000)}"
    return text


class StoragePair:
    __slots__ = ("x", "y")

    def __init__(self):
        self.x = 0
        self.y = 0


class StorageBranch:
    __slots__ = ("left", "right")

    def __init__(self):
        self.left = StoragePair()
        self.right = StoragePair()


def structstorage():
    checksum = 0
    for pass_ in range(64):
        values = [StorageBranch() for i in range(4096)]
        values[pass_].left.x = pass_
        values[pass_].right.y = pass_ * 2
        checksum += len(values) + values[pass_].left.x + values[pass_].right.y
    return checksum


def wordcount():
    words = 1000000
    distinct = 20000
    counts = {}
    state = 0x2545F4914F6CDD1D
    for i in range(words):
        state = int64(state + -7046029254386353131)
        z = state
        z = int64((z ^ (z >> 30)) * -4658895280553007687)
        z = int64((z ^ (z >> 27)) * -7723592293110705685)
        z = z ^ (z >> 31)
        pick = (z & 0x3FFFFFFF) % distinct
        word = "w" + str(pick)
        if word in counts:
            counts[word] = counts[word] + 1
        else:
            counts[word] = 1
    total = 0
    present = 0
    for i in range(distinct):
        word = "w" + str(i)
        if word in counts:
            present += 1
            total += counts[word]
    report = []
    for i in range(200):
        report.append("w")
        report.append(str(i))
        report.append("=")
        report.append(str(counts["w" + str(i)]))
        report.append(";")
    joined = "".join(report)
    return (f"words={words}\ndistinct={len(counts)}\npresent={present}\ntotal={total}\n"
            f"report-length={len(joined)}\nreport-head={joined[0:40]}\n")


WORKLOADS = {
    "benchmark": benchmark,
    "binarytrees": binarytrees,
    "bulkcopy": bulkcopy,
    "bulkfill": bulkfill,
    "dispatch": dispatch,
    "dynamiclookup": dynamiclookup,
    "mandelbrot": mandelbrot,
    "nbody": nbody,
    "nqueens": nqueens,
    "properties": properties,
    "sort": sort,
    "stress": stress,
    "structstorage": structstorage,
    "wordcount": wordcount,
}
