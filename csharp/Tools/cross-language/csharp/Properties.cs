namespace CrossLanguage;

internal static class Properties
{
    private class Player
    {
        private int backing;
        private int scale;
        public int Health { get => backing; set => backing = value; }
        public int Scaled { get => scale * 2; set => scale = value; }
    }
    public static string Run()
    {
        var p = new Player();
        long plain = 0;
        for (int i = 0; i < 2000000; i++) { p.Health = i; plain += p.Health; }
        long computed = 0;
        for (int i = 0; i < 2000000; i++) { p.Scaled = i; computed += p.Scaled; }
        return "plain=" + plain + "\ncomputed=" + computed;
    }
}
