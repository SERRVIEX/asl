using System;
using System.Globalization;

internal static class WorkloadFactory
{
    public static IWorkload Create(string[] args)
    {
        if (args.Length != 1 || args[0] != "chunks")
            throw new ArgumentException("expected workload: chunks");
        return new Chunks();
    }
}

internal sealed class Chunks : IWorkload
{
    private static int Hash(int x, int z)
    {
        unchecked
        {
            int h = x * 374761393 + z * 668265263 + 1337;
            h = (h ^ (h >> 13)) * 1274126177;
            return (h ^ (h >> 16)) & 255;
        }
    }

    private static int Noise(int x, int z, int scale)
    {
        int gx = x / scale;
        int gz = z / scale;
        int tx = x % scale;
        int tz = z % scale;
        int a = Hash(gx, gz);
        int b = Hash(gx + 1, gz);
        int c = Hash(gx, gz + 1);
        int d = Hash(gx + 1, gz + 1);
        int top = a * (scale - tx) + b * tx;
        int bottom = c * (scale - tx) + d * tx;
        return (top * (scale - tz) + bottom * tz) / (scale * scale);
    }

    public string Run()
    {
        var chunks = new byte[16][];
        for (int cz = 0; cz < 4; cz++)
        {
            for (int cx = 0; cx < 4; cx++)
            {
                var chunk = new byte[65536];
                chunks[cz * 4 + cx] = chunk;
                var heights = new int[256];
                for (int z = 0; z < 16; z++)
                {
                    for (int x = 0; x < 16; x++)
                    {
                        int worldX = cx * 16 + x;
                        int worldZ = cz * 16 + z;
                        heights[z * 16 + x] = 48 + Noise(worldX, worldZ, 16) / 4
                            + Noise(worldX, worldZ, 8) / 8;
                    }
                }
                for (int y = 0; y < 256; y++)
                {
                    for (int z = 0; z < 16; z++)
                    {
                        for (int x = 0; x < 16; x++)
                        {
                            int height = heights[z * 16 + x];
                            byte block = 0;
                            if (y == 0) block = 4;
                            else if (y < height - 4) block = 1;
                            else if (y < height - 1) block = 2;
                            else if (y < height) block = 3;
                            else if (y < 64) block = 5;
                            chunk[(y * 16 + z) * 16 + x] = block;
                        }
                    }
                }
            }
        }

        long checksum = 0;
        for (int c = 0; c < 16; c++)
        {
            byte[] chunk = chunks[c];
            for (int i = 0; i < 65536; i++)
                checksum += (long)chunk[i] * (c * 65536 + i + 1);
        }
        return "blocks=1048576\nchecksum=" + checksum.ToString(CultureInfo.InvariantCulture);
    }

    public void Dispose() { }
}
