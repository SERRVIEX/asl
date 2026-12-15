namespace CrossLanguage;

internal static class Bulk
{
    public static string Fill()
    {
        var values = new int[65536];
        long checksum = 0;
        for (int pass = 0; pass < 256; pass++)
        {
            Array.Fill(values, pass);
            checksum += values[0] + values[values.Length - 1];
        }
        return checksum.ToString();
    }

    public static string Copy()
    {
        var values = new int[32768];
        for (int i = 0; i < values.Length; i++) values[i] = i * 3 - 7;
        long checksum = 0;
        for (int pass = 0; pass < 64; pass++)
        {
            var part = new int[values.Length - pass * 2];
            Array.Copy(values, pass, part, 0, part.Length);
            var copied = new int[part.Length + values.Length];
            Array.Copy(part, 0, copied, 0, part.Length);
            Array.Copy(values, 0, copied, part.Length, values.Length);
            checksum += copied.Length + copied[0] + copied[part.Length - 1]
                + copied[part.Length] + copied[copied.Length - 1];
        }
        return checksum.ToString();
    }
}
