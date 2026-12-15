module Example
{
    // A method that calls itself, at three depths: shallow and exponential, deep and linear, and mutual.
    public class Program
    {
        public static function fib(n: int): int
        {
            if (n < 2) { return n; }
            return fib(n - 1) + fib(n - 2);
        }

        public static function depth(n: int): int
        {
            if (n == 0) { return 0; }
            return 1 + depth(n - 1);
        }

        public static function isEven(n: int): bool
        {
            if (n == 0) { return true; }
            return isOdd(n - 1);
        }

        public static function isOdd(n: int): bool
        {
            if (n == 0) { return false; }
            return isEven(n - 1);
        }

        public static function ackermann(m: int, n: int): int
        {
            if (m == 0) { return n + 1; }
            if (n == 0) { return ackermann(m - 1, 1); }
            return ackermann(m - 1, ackermann(m, n - 1));
        }

        public static function run(): string
        {
            let text = "";
            text = text + "fib(25)=" + fib(25) + "\n";
            text = text + "depth(900)=" + depth(900) + "\n";
            text = text + "isEven(1000)=" + isEven(1000) + "\n";
            text = text + "ackermann(2,3)=" + ackermann(2, 3);
            return text;
        }
    }
}
