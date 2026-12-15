namespace CrossLanguage;

internal static class StructStorage
{
    private struct Pair { public int x; public int y; }
    private struct Branch { public Pair left; public Pair right; }
    public static string Run()
    {
        long checksum = 0;
        for (int pass = 0; pass < 64; pass++)
        {
            var values = new Branch[4096];
            values[pass].left.x = pass;
            values[pass].right.y = pass * 2;
            checksum += values.Length + values[pass].left.x + values[pass].right.y;
        }
        return checksum.ToString();
    }
}
