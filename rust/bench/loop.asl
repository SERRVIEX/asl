module Bench
{
    import { Platform, Math } from System;

    // A big for: 50M iterations of integer and float math
    public static class Program
    {
        public static function run(): string
        {
            const start = Platform.unixMilliseconds();
            let a: long = 1;
            let f = 0.0;
            for (let i = 0; i < 50000000; i++)
            {
                a = (a * 1103515245 + 12345) & 0x7FFFFFFF;
                f = f + (double)(a & 1023) * 0.5 - f * 0.001;
            }
            const ms = Platform.unixMilliseconds() - start;
            return "a=" + a + " f=" + (long)Math.round(f * 1000.0) + " ms=" + ms;
        }
    }
}
