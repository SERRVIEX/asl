namespace CrossLanguage;

internal static class Mandelbrot
{
    private const int Size = 1600, Limit = 50;
    public static string Run()
    {
        int inside = 0;
        long checksum = 0;
        for (int py = 0; py < Size; py++)
        {
            double y0 = (double)py * 2.0 / Size - 1.0;
            for (int px = 0; px < Size; px++)
            {
                double x0 = (double)px * 3.0 / Size - 2.0;
                double x = 0.0, y = 0.0;
                int step = 0;
                while (step < Limit)
                {
                    double xx = x * x, yy = y * y;
                    if (xx + yy > 4.0) break;
                    y = 2.0 * x * y + y0;
                    x = xx - yy + x0;
                    step++;
                }
                if (step == Limit) inside++;
                checksum = (checksum * 31 + step) & 0xFFFFFFFFL;
            }
        }
        return "size=" + Size + "x" + Size + "\ninside=" + inside + "\nchecksum=" + checksum + "\n";
    }
}
