module Bench
{
    import { Platform } from System;
    import { List } from System.Collections;

    // A list of 1M numbers: fill, sort, sum
    public static class Program
    {
        public static function run(): string
        {
            const start = Platform.unixMilliseconds();
            const list = new List<int>();
            let s: long = 12345;
            for (let i = 0; i < 1000000; i++)
            {
                s = (s * 1103515245 + 12345) & 0x7FFFFFFF;
                list.add((int)(s % 1000000));
            }
            list.sort();
            let sum: long = 0;
            const n = list.count();
            for (let i = 0; i < n; i++) { sum = sum + list[i]; }
            const ms = Platform.unixMilliseconds() - start;
            return "sum=" + sum + " first=" + list[0] + " last=" + list[n - 1] + " ms=" + ms;
        }
    }
}
