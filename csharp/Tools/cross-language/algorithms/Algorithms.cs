using System;
using System.Collections.Generic;
using System.Globalization;
using Newtonsoft.Json;
using Newtonsoft.Json.Linq;

internal static class WorkloadFactory
{
    public static IWorkload Create(string[] args)
    {
        if (args.Length != 1) throw new ArgumentException("expected one workload name");
        switch (args[0])
        {
            case "mandelbrot": return new Algorithm(Mandelbrot, 320);
            case "loop": return new Algorithm(Loop, 1_000_000);
            case "loop50m": return new Algorithm(LongLoop, 50_000_000);
            case "fib": return new Algorithm(n => Fibonacci(n), 27);
            case "sieve": return new Algorithm(Sieve, 200_000);
            case "json": return new Algorithm(Json, 100_000);
            case "strings": return new Algorithm(Strings, 100_000);
            case "list": return new Algorithm(ListSort, 1_000_000);
            default: throw new ArgumentException("unknown workload: " + args[0]);
        }
    }

    private static long Mandelbrot(int size)
    {
        int total = 0;
        for (int py = 0; py < size; py++)
        {
            double y0 = py * 2.0 / size - 1.0;
            for (int px = 0; px < size; px++)
            {
                double x0 = px * 3.0 / size - 2.0;
                double x = 0.0, y = 0.0;
                int step = 0;
                while (step < 50)
                {
                    double xx = x * x;
                    double yy = y * y;
                    if (xx + yy > 4.0) break;
                    y = 2.0 * x * y + y0;
                    x = xx - yy + x0;
                    step++;
                }
                total += step;
            }
        }
        return total;
    }

    private static long Loop(int iterations)
    {
        int a = 1;
        double f = 0.0;
        for (int i = 0; i < iterations; i++)
        {
            a = unchecked(a * 1664525 + 1013904223) & 0x7fffffff;
            f = f + (a & 1023) * 0.5 - f * 0.001;
        }
        return a + (int)Math.Floor(f * 1000.0 + 0.5);
    }

    private static long LongLoop(int iterations)
    {
        long a = 1;
        double f = 0.0;
        for (int i = 0; i < iterations; i++)
        {
            a = (a * 1103515245 + 12345) & 0x7fffffff;
            f = f + (double)(a & 1023) * 0.5 - f * 0.001;
        }
        return a + (long)Math.Floor(f * 1000.0 + 0.5);
    }

    private static int Fibonacci(int n)
    {
        if (n <= 1) return n;
        return Fibonacci(n - 1) + Fibonacci(n - 2);
    }

    private static long Sieve(int limit)
    {
        var composite = new byte[limit + 1];
        for (int i = 2; i * i <= limit; i++)
        {
            if (composite[i] != 0) continue;
            for (int j = i * i; j <= limit; j += i)
                composite[j] = 1;
        }
        int count = 0;
        for (int i = 2; i <= limit; i++)
            if (composite[i] == 0) count++;
        return count;
    }

    private static long Json(int iterations)
    {
        var mob = new JObject
        {
            ["name"] = "zombie",
            ["hp"] = 100,
            ["speed"] = 3.5,
            ["damage"] = 7.5,
            ["hostile"] = true,
            ["drops"] = new JArray("bone", "flesh", "coin"),
            ["spawn"] = new JObject { ["minY"] = 0, ["maxY"] = 64, ["light"] = 7 }
        };
        int total = 0;
        for (int i = 0; i < iterations; i++)
        {
            string text = mob.ToString(Formatting.None);
            var back = JObject.Parse(text);
            total += text.Length + (int)back["hp"]! + (int)back["spawn"]!["maxY"]!;
        }
        return total;
    }

    private static long Strings(int iterations)
    {
        int total = 0;
        for (int i = 0; i < iterations; i++)
        {
            string a = "mob" + i + ":" + (i * 3) + "/" + "hp";
            string b = $"mob {i} hp {i % 100} at {i * 2},{i * 7}";
            total += a.Length + b.Length;
        }
        return total;
    }

    private static long ListSort(int count)
    {
        var list = new List<int>();
        long state = 12345;
        for (int i = 0; i < count; i++)
        {
            state = (state * 1103515245 + 12345) & 0x7fffffff;
            list.Add((int)(state % 1_000_000));
        }
        list.Sort();
        long sum = 0;
        int previous = -1;
        foreach (int value in list)
        {
            if (value < previous) throw new InvalidOperationException("list is not sorted");
            sum += value;
            previous = value;
        }
        return sum;
    }

    private sealed class Algorithm : IWorkload
    {
        private readonly Func<int, long> _compute;
        private readonly int _input;

        public Algorithm(Func<int, long> compute, int input)
        {
            _compute = compute;
            _input = input;
        }

        public string Run() => _compute(_input).ToString(CultureInfo.InvariantCulture);

        public void Dispose() { }
    }
}
