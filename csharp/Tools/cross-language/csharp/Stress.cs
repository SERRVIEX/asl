namespace CrossLanguage;

internal static class Stress
{
    private struct Point { public int x; public int y; }
    private class Node { public int value; public Node? next; }
    private static long Numbers(int rounds)
    {
        long total = 0;
        for (int i = 1; i <= rounds; i++) { total += i; total ^= i * 3; total += i % 7; }
        return total;
    }
    private static long Arrays(int size)
    {
        var values = new int[size];
        for (int i = 0; i < values.Length; i++) values[i] = (i * 31) % 1000;
        long total = 0;
        foreach (int v in values) total += v;
        int low = 0, high = values.Length - 1;
        while (low < high)
        {
            int swap = values[low];
            values[low] = values[high];
            values[high] = swap;
            low++;
            high--;
        }
        return total + values[0];
    }
    private static long Heap(int rounds)
    {
        var kept = new Node { value = 1 };
        long total = 0;
        for (int i = 0; i < rounds; i++)
        {
            var temporary = new Node { value = i, next = kept };
            total += temporary.value;
            if (i % 1000 == 0) kept = temporary;
        }
        return total + kept.value;
    }
    // Present in the source corpus but deliberately not called by its run() entry point.
    private static long Structs(int rounds)
    {
        var origin = new Point { x = 3, y = 4 };
        long total = 0;
        for (int i = 0; i < rounds; i++)
        {
            var moved = origin;
            moved.x += i;
            moved.y -= i;
            total += moved.x + moved.y;
        }
        return total + origin.x + origin.y;
    }
    public static string Run() => "numbers=" + Numbers(2000000) + "\narrays=" + Arrays(1000000) + "\nheap=" + Heap(300000);
}
