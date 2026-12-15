namespace CrossLanguage;

internal static class NQueens
{
    private const int Size = 14;
    private static int Place(int columns, int leftward, int rightward, int full)
    {
        if (columns == full) return 1;
        int found = 0;
        int free = full & ~(columns | leftward | rightward);
        while (free != 0)
        {
            int square = free & -free;
            free -= square;
            found += Place(columns | square, ((leftward | square) << 1) & full,
                (rightward | square) >> 1, full);
        }
        return found;
    }
    public static string Run()
    {
        string text = "";
        int total = 0;
        for (int n = 8; n <= Size; n++)
        {
            int full = (1 << n) - 1;
            int found = Place(0, 0, 0, full);
            text += n + " queens: " + found + "\n";
            total += found;
        }
        return text + "total=" + total + "\n";
    }
}
