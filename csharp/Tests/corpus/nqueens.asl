module Example
{
    // Counting the ways to place N queens on an N x N board, by bitmask.
    //
    // Three integers describe the whole board: which columns are taken, and which diagonals. The search
    // is `taken & -taken` to pick the lowest free square and a shift to move the diagonals on, so this
    // is bit operations and recursion and nothing else - no array, no allocation, no memory to miss.
    // The recursion goes exactly N deep and returns tens of millions of times.

    public static class Program
    {
        private const size: int = 14;

        private static function place(columns: int, leftward: int, rightward: int, full: int): int
        {
            if (columns == full) { return 1; }

            let found = 0;
            let free = full & ~(columns | leftward | rightward);
            while (free != 0)
            {
                // The lowest set bit: the first square still open on this row.
                const square = free & -free;
                free = free - square;
                found = found + place(columns | square,
                                      ((leftward | square) << 1) & full,
                                      (rightward | square) >> 1,
                                      full);
            }
            return found;
        }

        public static function run(): string
        {
            let text = "";
            let total = 0;
            for (let n = 8; n <= size; n++)
            {
                const full = (1 << n) - 1;
                const found = place(0, 0, 0, full);
                text = text + n + " queens: " + found + "\n";
                total = total + found;
            }
            text = text + "total=" + total + "\n";
            return text;
        }
    }
}
