module Bench
{
    import { Platform } from System;

    // String building: 100k concatenations and 100k interpolations
    public static class Program
    {
        public static function run(): string
        {
            const start = Platform.unixMilliseconds();
            let total = 0;
            for (let i = 0; i < 100000; i++)
            {
                const a = "mob" + i + ":" + (i * 3) + "/" + "hp";
                const b = $"mob {i} hp {i % 100} at {i * 2},{i * 7}";
                total = total + a.length + b.length;
            }
            const ms = Platform.unixMilliseconds() - start;
            return "total=" + total + " ms=" + ms;
        }
    }
}
