module Example
{
    public static class Program
    {
        // Pure integer arithmetic in a loop: no calls, no fields, no arrays. What is left when
        // everything but the dispatch itself has been taken away.
        private static function sum(times: long): long
        {
            let total: long = 0;
            for (let i: long = 0; i < times; i = i + 1)
            {
                total = total + (i * 3) - (i / 2);
            }
            return total;
        }

        public static function run(): string { return "" + sum(20000000); }
    }
}
