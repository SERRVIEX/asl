namespace CrossLanguage;

internal static class Dispatch
{
    private interface IEntity { void Update(int tick); int Score(); }
    private abstract class Entity(int seed) : IEntity
    {
        protected int state = seed;
        public abstract void Update(int tick);
        public virtual int Score() => state;
    }
    private class Drifter(int seed) : Entity(seed)
    {
        public override void Update(int tick) { state += tick; }
    }
    private class Spinner(int seed) : Entity(seed)
    {
        private int turn = 1;
        public override void Update(int tick) { turn = -turn; state += turn * tick; }
        public override int Score() => state + turn;
    }
    private class Decayer(int seed) : Entity(seed)
    {
        public override void Update(int tick) { state = state - (state >> 6) + tick; }
    }
    private class Counter(int seed) : Entity(seed)
    {
        private int seen;
        public override void Update(int tick) { seen++; state ^= tick; }
        public override int Score() => state + seen;
    }
    private class Sleeper(int seed) : Entity(seed)
    {
        public override void Update(int tick) { }
    }
    private const int Count = 200000, Ticks = 200;
    public static string Run()
    {
        var world = new IEntity[Count];
        for (int i = 0; i < Count; i++)
        {
            int kind = i % 5;
            if (kind == 0) world[i] = new Drifter(i);
            else if (kind == 1) world[i] = new Spinner(i);
            else if (kind == 2) world[i] = new Decayer(i);
            else if (kind == 3) world[i] = new Counter(i);
            else world[i] = new Sleeper(i);
        }
        for (int tick = 1; tick <= Ticks; tick++)
            for (int i = 0; i < Count; i++) world[i].Update(tick);
        long checksum = 0;
        for (int i = 0; i < Count; i++) checksum = (checksum * 31 + world[i].Score()) & 0xFFFFFFFFL;
        return "entities=" + Count + " ticks=" + Ticks + "\nchecksum=" + checksum + "\n";
    }
}
