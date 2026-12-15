module Example
{
    import { Map } from System.Collections;
    import { StringBuilder } from System.Text;

    // Two hundred thousand words counted into a hash map, then read back.
    //
    // Strings and a `Map`, which nothing else here touches: building a key, hashing it, comparing it
    // against a colliding one, and growing a table. This is what a save file, a config or a network
    // message costs, and it exercises the parts of the standard library that are written in the
    // language itself rather than in the runtime.

    public static class Program
    {
        private const words: int = 1000000;
        private const distinct: int = 20000;

        public static function run(): string
        {
            const counts = new Map<string, int>();

            let state: long = 0x2545F4914F6CDD1D;
            for (let i = 0; i < words; i++)
            {
                state = state + -7046029254386353131;
                let z = state;
                z = (z ^ (z >> 30)) * -4658895280553007687;
                z = (z ^ (z >> 27)) * -7723592293110705685;
                z = z ^ (z >> 31);
                const pick: int = (int)((z & 0x3FFFFFFF) % distinct);

                // Built rather than looked up, so the cost of making a string is part of the measurement.
                const word = "w" + pick;
                if (counts.has(word)) { counts[word] = counts[word] + 1; }
                else { counts[word] = 1; }
            }

            // Read back through the same keys. Iterating the map would put three languages' orderings
            // into the output, and the ordering is not what is being compared.
            let total = 0;
            let present = 0;
            for (let i = 0; i < distinct; i++)
            {
                const word = "w" + i;
                if (counts.has(word)) { present++; total = total + counts[word]; }
            }

            // A long string, built the way a report is.
            const report = new StringBuilder();
            for (let i = 0; i < 200; i++) { report.append("w").append(i.toString()).append("=").append(counts["w" + i].toString()).append(";"); }
            const joined = report.toString();

            let text = "words=" + words + "\n";
            text = text + "distinct=" + counts.count() + "\n";
            text = text + "present=" + present + "\n";
            text = text + "total=" + total + "\n";
            text = text + "report-length=" + joined.length + "\n";
            text = text + "report-head=" + joined.substring(0, 40) + "\n";
            return text;
        }
    }
}
