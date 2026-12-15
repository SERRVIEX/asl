module Example
{
    // A* over a 300 x 300 grid - ninety thousand cells, four-connected, unit cost, from one corner
    // to the other.
    //
    // astar.asl is this same search on ten thousand squares. This one exists to be run on every
    // change: it finishes in milliseconds, so both implementations can be timed and measured against
    // each other as often as anyone wants to ask, and the big one is left for when the question is
    // how a hundred million cells behave. The heap starts at four thousand entries against the sixty
    // thousand it will hold, so the doubling path is on the route that gets measured rather than
    // being the one thing nobody runs.
    //
    // The point is the search, not the setup. Obstacles are a hash of the coordinate rather than a
    // stored map, so no language pays for a hundred megabytes of terrain it did not compute; and the
    // cost so far is held as g+1, so zero means unvisited and the cost array needs no fill pass. What
    // is left being measured is what A* actually does: pop, expand four neighbours, push.
    //
    // Same heuristic, same neighbour order, same heap, same tie-break every run - so every number it
    // prints is fixed, and a change to the interpreter that alters one is a bug.

    public static class Grid
    {
        public const width: int = 300;
        public const height: int = 300;

        // Out of 64. Enough that the path has to work for it, and well clear of the density at which
        // a grid this size stops being connected at all.
        private const density: int = 13;

        // Two multiplies and two xor-shifts, masked back to 54 bits after each step so no value is
        // ever negative and the shifts mean the same thing in three languages. The multiply overflows
        // and is meant to: the low bits of a wrapped product are the low bits of the true one, which
        // is true of any two's-complement 64-bit integer.
        public static function blocked(x: int, y: int): bool
        {
            // A corner the hash happened to wall in is not a benchmark, it is a coin toss. Both ends
            // get a clear pocket; the rest of the grid is whatever the hash says.
            if (x + y < 4) { return false; }
            if ((width - 1 - x) + (height - 1 - y) < 4) { return false; }

            let h: long = x * 73856093 + y * 19349663;
            h = (h ^ (h >> 13)) & 0x3FFFFFFFFFFFFF;
            h = (h * 1274126177) & 0x3FFFFFFFFFFFFF;
            h = (h ^ (h >> 7)) & 63;
            return h < density;
        }
    }

    public static class Search
    {
        // Cost so far, plus one: zero is a cell no one has reached, and a hundred million zeroes is
        // what the allocator already hands out.
        private static cost: int[];

        // The open set: a binary min-heap in two parallel arrays. Written out rather than taken from a
        // library, because the three languages' own queues are three different algorithms and the
        // comparison would end up being between those.
        //
        // One key holds both orderings. f decides, and among equal f the deeper node wins - without
        // that second rule a heuristic that is exactly right makes every shortest path tie, and A*
        // enumerates all of them: eleven million cells here instead of a hundred thousand. The path is
        // the same either way; the tie-break only stops it looking at the others.
        private static heapKey: long[];
        private static heapCell: int[];
        private static heapCount: int;
        // The key Pop last removed. A cell reached more cheaply after it was queued leaves its old
        // entry behind, and this is what makes the old one recognisable when it surfaces.
        private static poppedKey: long;

        public static function keyOf(g: int, heuristic: int): long
        {
            return (g + heuristic) * 1048576 + (1048575 - g);
        }

        private static function push(key: long, cell: int)
        {
            if (heapCount == heapCell.length)
            {
                const k2 = new long[heapCount * 2];
                const c2 = new int[heapCount * 2];
                for (let i = 0; i < heapCount; i++) { k2[i] = heapKey[i]; c2[i] = heapCell[i]; }
                heapKey = k2;
                heapCell = c2;
            }

            let at = heapCount;
            heapCount = at + 1;
            while (at > 0)
            {
                const parent = (at - 1) / 2;
                if (heapKey[parent] <= key) { break; }
                heapKey[at] = heapKey[parent];
                heapCell[at] = heapCell[parent];
                at = parent;
            }
            heapKey[at] = key;
            heapCell[at] = cell;
        }

        private static function pop(): int
        {
            const top = heapCell[0];
            poppedKey = heapKey[0];
            heapCount = heapCount - 1;
            const lastKey = heapKey[heapCount];
            const lastCell = heapCell[heapCount];

            if (heapCount > 0)
            {
                let at = 0;
                while (true)
                {
                    const left = at * 2 + 1;
                    if (left >= heapCount) { break; }
                    const right = left + 1;
                    let smaller = left;
                    if (right < heapCount && heapKey[right] < heapKey[left]) { smaller = right; }
                    if (heapKey[smaller] >= lastKey) { break; }
                    heapKey[at] = heapKey[smaller];
                    heapCell[at] = heapCell[smaller];
                    at = smaller;
                }
                heapKey[at] = lastKey;
                heapCell[at] = lastCell;
            }
            return top;
        }

        public static function run(): string
        {
            const width = Grid.width;
            const height = Grid.height;
            const goal = width * height - 1;

            cost = new int[width * height];
            heapKey = new long[1 << 12];
            heapCell = new int[1 << 12];
            heapCount = 0;

            cost[0] = 1;
            push(keyOf(0, (width - 1) + (height - 1)), 0);

            let expanded = 0;
            let pushed = 1;
            let stale = 0;
            let checksum = 0;
            let answer = -1;

            while (heapCount > 0)
            {
                const cell = pop();
                const x = cell % width;
                const y = cell / width;
                const g = cost[cell] - 1;
                const heuristic = (width - 1 - x) + (height - 1 - y);

                // Lazy deletion, rather than a second hundred-million-cell array for a closed set.
                if (poppedKey != keyOf(g, heuristic)) { stale++; continue; }
                if (cell == goal) { answer = g; break; }

                expanded++;
                checksum = (checksum * 31 + cell) & 0xFFFFFFF;

                for (let direction = 0; direction < 4; direction++)
                {
                    let nx = x;
                    let ny = y;
                    if (direction == 0) { nx = x + 1; }
                    else if (direction == 1) { ny = y + 1; }
                    else if (direction == 2) { nx = x - 1; }
                    else { ny = y - 1; }

                    if (nx < 0 || ny < 0 || nx >= width || ny >= height) { continue; }
                    if (Grid.blocked(nx, ny)) { continue; }

                    const next = ny * width + nx;
                    const nextCost = g + 2;
                    const known = cost[next];
                    if (known != 0 && known <= nextCost) { continue; }

                    cost[next] = nextCost;
                    push(keyOf(nextCost - 1, (width - 1 - nx) + (height - 1 - ny)), next);
                    pushed++;
                }
            }

            let text = "grid=" + width + "x" + height + "\n";
            text = text + "cost=" + answer + "\n";
            text = text + "expanded=" + expanded + "\n";
            text = text + "pushed=" + pushed + "\n";
            text = text + "stale=" + stale + "\n";
            text = text + "checksum=" + checksum + "\n";
            return text;
        }
    }

    public static class Program
    {
        public static function run(): string { return Search.run(); }
    }
}
