module Example
{
    // Work, at a size where the numbers mean something. Every accumulator is a `long`, so nothing overflows
    // and the numbers it prints are the same on every machine.
    public struct Point
    {
        public x: int;
        public y: int;
    }

    public class Node
    {
        public value: int;
        public next: Node;
    }

    public class Program
    {
        // Tight arithmetic: the loop itself is most of the cost.
        public static function numbers(rounds: int): long
        {
            let total: long = 0;
            for (let i = 1; i <= rounds; i++)
            {
                total += i;
                total = total ^ (i * 3);
                total = total + (i % 7);
            }
            return total;
        }

        // A large array, written once and read twice.
        public static function arrays(size: int): long
        {
            const values = new int[size];
            for (let i = 0; i < values.length; i++) { values[i] = (i * 31) % 1000; }

            let total: long = 0;
            foreach (const v in values) { total += v; }

            // Reversed in place, so every element is written again.
            let low = 0;
            let high = values.length - 1;
            while (low < high)
            {
                const swap = values[low];
                values[low] = values[high];
                values[high] = swap;
                low++;
                high--;
            }
            return total + values[0];
        }

        // Allocation, most of it dying immediately and some of it kept.
        public static function heap(rounds: int): long
        {
            let kept = new Node();
            kept.value = 1;
            let total: long = 0;
            for (let i = 0; i < rounds; i++)
            {
                const temporary = new Node();
                temporary.value = i;
                temporary.next = kept;
                total += temporary.value;
                if (i % 1000 == 0) { kept = temporary; }
            }
            return total + kept.value;
        }

        // Value semantics at scale: every assignment and every argument is a copy.
        public static function structs(rounds: int): long
        {
            let origin: Point;
            origin.x = 3;
            origin.y = 4;

            let total: long = 0;
            for (let i = 0; i < rounds; i++)
            {
                const moved = origin;
                moved.x = moved.x + i;
                moved.y = moved.y - i;
                total += moved.x + moved.y;
            }
            return total + origin.x + origin.y;
        }

        public static function run(): string
        {
            let text = "";
            text = text + "numbers=" + numbers(2000000) + "\n";
            text = text + "arrays=" + arrays(1000000) + "\n";
            text = text + "heap=" + heap(300000);
            return text;
        }
    }
}
