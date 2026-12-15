module Bench
{
    import { Platform } from System;

    // fib(27): about 630k calls of a small recursive static function
    public static class Program
    {
        private static function fib(n: int): int
        {
            if (n < 2) { return n; }
            return fib(n - 1) + fib(n - 2);
        }

        public static function run(): string
        {
            const start = Platform.unixMilliseconds();
            const r = fib(27);
            const ms = Platform.unixMilliseconds() - start;
            return "fib27=" + r + " ms=" + ms;
        }
    }
}
