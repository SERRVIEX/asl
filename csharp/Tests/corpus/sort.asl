module Example
{
    // Quicksort over three million integers, in place.
    //
    // Recursion that goes deep and returns often, a comparison the branch predictor cannot learn, and a
    // swap - which is three array writes. Nothing allocates after the array exists, so what is left is
    // call overhead and array access, and the two can be told apart by the depth the recursion reaches.

    public static class Program
    {
        private const count: int = 3000000;

        private static values: int[];

        private static function swap(a: int, b: int)
        {
            const held = values[a];
            values[a] = values[b];
            values[b] = held;
        }

        // Median of three, so an already-sorted input does not become the quadratic case.
        private static function middle(low: int, high: int): int
        {
            const mid = low + (high - low) / 2;
            if (values[mid] < values[low]) { swap(mid, low); }
            if (values[high] < values[low]) { swap(high, low); }
            if (values[high] < values[mid]) { swap(high, mid); }
            return values[mid];
        }

        private static function sort(low: int, high: int)
        {
            while (low < high)
            {
                // Small ranges go to insertion sort: the partition's bookkeeping costs more than the
                // comparisons it saves once the range is short enough.
                if (high - low < 16)
                {
                    for (let i = low + 1; i <= high; i++)
                    {
                        const held = values[i];
                        let j = i - 1;
                        while (j >= low && values[j] > held) { values[j + 1] = values[j]; j--; }
                        values[j + 1] = held;
                    }
                    return;
                }

                const pivot = middle(low, high);
                let left = low;
                let right = high;
                while (left <= right)
                {
                    while (values[left] < pivot) { left++; }
                    while (values[right] > pivot) { right--; }
                    if (left <= right)
                    {
                        swap(left, right);
                        left++;
                        right--;
                    }
                }

                // The smaller side recurses and the larger one loops, so the stack stays logarithmic
                // whatever the input does.
                if (right - low < high - left)
                {
                    sort(low, right);
                    low = left;
                }
                else
                {
                    sort(left, high);
                    high = right;
                }
            }
        }

        public static function run(): string
        {
            values = new int[count];

            // splitmix64, so all three languages fill the array with the same numbers.
            let state: long = 0x2545F4914F6CDD1D;
            for (let i = 0; i < count; i++)
            {
                state = state + -7046029254386353131;
                let z = state;
                z = (z ^ (z >> 30)) * -4658895280553007687;
                z = (z ^ (z >> 27)) * -7723592293110705685;
                z = z ^ (z >> 31);
                values[i] = (int)(z & 0x3FFFFFFF);
            }

            let before: long = 0;
            for (let i = 0; i < count; i = i + 4096) { before = before + values[i]; }

            sort(0, count - 1);

            // Counted rather than a bool: three languages spell `true` three ways, and a count says
            // how badly it went wrong rather than only that it did.
            let misordered = 0;
            let after: long = 0;
            for (let i = 0; i < count; i++)
            {
                if (i > 0 && values[i - 1] > values[i]) { misordered++; }
                if ((i & 4095) == 0) { after = after + values[i]; }
            }

            let text = "count=" + count + "\n";
            text = text + "misordered=" + misordered + "\n";
            text = text + "before=" + before + "\n";
            text = text + "after=" + after + "\n";
            text = text + "first=" + values[0] + " last=" + values[count - 1] + "\n";
            return text;
        }
    }
}
