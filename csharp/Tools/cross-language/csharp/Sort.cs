namespace CrossLanguage;

internal static class Sort
{
    private const int Count = 3000000;
    private static int[] values = [];
    private static void Swap(int a, int b)
    {
        int held = values[a];
        values[a] = values[b];
        values[b] = held;
    }
    private static int Middle(int low, int high)
    {
        int mid = low + (high - low) / 2;
        if (values[mid] < values[low]) Swap(mid, low);
        if (values[high] < values[low]) Swap(high, low);
        if (values[high] < values[mid]) Swap(high, mid);
        return values[mid];
    }
    private static void SortRange(int low, int high)
    {
        while (low < high)
        {
            if (high - low < 16)
            {
                for (int i = low + 1; i <= high; i++)
                {
                    int held = values[i];
                    int j = i - 1;
                    while (j >= low && values[j] > held) { values[j + 1] = values[j]; j--; }
                    values[j + 1] = held;
                }
                return;
            }
            int pivot = Middle(low, high);
            int left = low, right = high;
            while (left <= right)
            {
                while (values[left] < pivot) left++;
                while (values[right] > pivot) right--;
                if (left <= right) { Swap(left, right); left++; right--; }
            }
            if (right - low < high - left) { SortRange(low, right); low = left; }
            else { SortRange(left, high); high = right; }
        }
    }
    public static string Run()
    {
        values = new int[Count];
        long state = 0x2545F4914F6CDD1D;
        for (int i = 0; i < Count; i++)
        {
            state += -7046029254386353131;
            long z = state;
            z = (z ^ (z >> 30)) * -4658895280553007687;
            z = (z ^ (z >> 27)) * -7723592293110705685;
            z ^= z >> 31;
            values[i] = (int)(z & 0x3FFFFFFF);
        }
        long before = 0;
        for (int i = 0; i < Count; i += 4096) before += values[i];
        SortRange(0, Count - 1);
        int misordered = 0;
        long after = 0;
        for (int i = 0; i < Count; i++)
        {
            if (i > 0 && values[i - 1] > values[i]) misordered++;
            if ((i & 4095) == 0) after += values[i];
        }
        return "count=" + Count + "\nmisordered=" + misordered + "\nbefore=" + before + "\nafter=" + after
            + "\nfirst=" + values[0] + " last=" + values[Count - 1] + "\n";
    }
}
