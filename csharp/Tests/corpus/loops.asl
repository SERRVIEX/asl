module Example
{
    // Every loop the language has, and the one thing each is for.
    public class Program
    {
        public static function run(): string
        {
            let text = "";

            let total = 0;
            for (let i = 1; i <= 100; i++) { total += i; }
            text = text + "for=" + total + "\n";

            let n = 1024;
            let halvings = 0;
            while (n > 1) { n = n / 2; halvings++; }
            text = text + "while=" + halvings + "\n";

            let tries = 0;
            do { tries++; } while (tries < 5);
            text = text + "do=" + tries + "\n";

            const values = new int[8];
            let fill = 0;
            while (fill < 8) { values[fill] = fill * fill; fill++; }
            let sumOfSquares = 0;
            foreach (const v in values) { sumOfSquares += v; }
            text = text + "foreach=" + sumOfSquares + "\n";

            let skipped = 0;
            for (let i = 0; i < 20; i++)
            {
                if (i % 3 != 0) { continue; }
                if (i > 15) { break; }
                skipped += i;
            }
            text = text + "continue+break=" + skipped + "\n";

            let nested = 0;
            for (let i = 0; i < 30; i++)
            {
                for (let j = 0; j < 30; j++) { nested += i * j; }
            }
            text = text + "nested=" + nested;
            return text;
        }
    }
}
