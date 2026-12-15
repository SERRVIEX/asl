using System.Text;

namespace CrossLanguage;

internal static class WordCount
{
    private const int Words = 1000000, Distinct = 20000;
    public static string Run()
    {
        var counts = new Dictionary<string, int>(StringComparer.Ordinal);
        long state = 0x2545F4914F6CDD1D;
        for (int i = 0; i < Words; i++)
        {
            state += -7046029254386353131;
            long z = state;
            z = (z ^ (z >> 30)) * -4658895280553007687;
            z = (z ^ (z >> 27)) * -7723592293110705685;
            z ^= z >> 31;
            int pick = (int)((z & 0x3FFFFFFF) % Distinct);
            string word = "w" + pick;
            if (counts.ContainsKey(word)) counts[word] = counts[word] + 1;
            else counts[word] = 1;
        }
        int total = 0, present = 0;
        for (int i = 0; i < Distinct; i++)
        {
            string word = "w" + i;
            if (counts.ContainsKey(word)) { present++; total += counts[word]; }
        }
        var report = new StringBuilder();
        for (int i = 0; i < 200; i++) report.Append("w").Append(i.ToString()).Append("=").Append(counts["w" + i].ToString()).Append(";");
        string joined = report.ToString();
        return "words=" + Words + "\ndistinct=" + counts.Count + "\npresent=" + present + "\ntotal=" + total
            + "\nreport-length=" + joined.Length + "\nreport-head=" + joined.Substring(0, 40) + "\n";
    }
}
