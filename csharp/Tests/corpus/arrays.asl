module Example
{
    // Everything an array is: a Length, indexing, an initialiser, arrays of arrays, and arrays of things
    // the collector has to trace.
    public class Program
    {
        public static function sum(values: int[]): int
        {
            let total = 0;
            foreach (const v in values) { total += v; }
            return total;
        }

        public static function run(): string
        {
            let text = "";

            const zeroed = new int[5];
            text = text + "zeroed=" + zeroed.length + "/" + zeroed[0] + "\n";

            const squares = new int[8];
            for (let i = 0; i < squares.length; i++) { squares[i] = i * i; }
            text = text + "squares=" + sum(squares) + "\n";

            const listed = new int[] { 3, 1, 4, 1, 5, 9, 2, 6 };
            text = text + "listed=" + listed.length + "/" + sum(listed) + "\n";

            // Selection sort, in place, so the array is read and written many times over.
            for (let i = 0; i < listed.length; i++)
            {
                let smallest = i;
                for (let j = i + 1; j < listed.length; j++)
                {
                    if (listed[j] < listed[smallest]) { smallest = j; }
                }
                const swap = listed[i];
                listed[i] = listed[smallest];
                listed[smallest] = swap;
            }
            let sorted = "";
            foreach (const v in listed) { sorted = sorted + v; }
            text = text + "sorted=" + sorted + "\n";

            const triangle = new int[5][];
            for (let row = 0; row < triangle.length; row++)
            {
                triangle[row] = new int[row + 1];
                for (let col = 0; col <= row; col++) { triangle[row][col] = row * 10 + col; }
            }
            let diagonal = 0;
            for (let row = 0; row < triangle.length; row++) { diagonal += triangle[row][row]; }
            text = text + "jagged=" + triangle[4].length + "/" + diagonal + "\n";

            const words = new string[] { "arc", "scripting", "language" };
            let joined = "";
            for (let i = 0; i < words.length; i++)
            {
                if (i > 0) { joined = joined + "-"; }
                joined = joined + words[i];
            }
            text = text + "strings=" + joined;
            return text;
        }
    }
}
