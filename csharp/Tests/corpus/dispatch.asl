module Example
{
    // An entity update loop: two hundred thousand objects of five kinds, ticked fifty times.
    //
    // This is what a host actually runs, and it is the one shape none of the other benchmarks has:
    // every call in the inner loop is dispatched on the receiver's type, through an interface, with the
    // types interleaved so no call site ever settles on one answer. A monomorphic inline cache helps
    // nothing here - which is the point, because a real scene is not sorted by type either.

    public interface IEntity
    {
        function update(tick: int);
        function score(): int;
    }

    public abstract class Entity implements IEntity
    {
        protected state: int;
        public Entity(seed: int) { self.state = seed; }
        public abstract function update(tick: int);
        // Not abstract: a virtual call that most kinds do not override, so the lookup walks a chain.
        public virtual function score(): int { return self.state; }
    }

    public class Drifter extends Entity
    {
        public Drifter(seed: int) { super(seed); }
        public override function update(tick: int) { self.state = self.state + tick; }
    }

    public class Spinner extends Entity
    {
        private turn: int;
        public Spinner(seed: int) { super(seed); self.turn = 1; }
        public override function update(tick: int)
        {
            self.turn = 0 - self.turn;
            self.state = self.state + self.turn * tick;
        }
        public override function score(): int { return self.state + self.turn; }
    }

    public class Decayer extends Entity
    {
        public Decayer(seed: int) { super(seed); }
        public override function update(tick: int) { self.state = self.state - (self.state >> 6) + tick; }
    }

    public class Counter extends Entity
    {
        private seen: int;
        public Counter(seed: int) { super(seed); self.seen = 0; }
        public override function update(tick: int) { self.seen++; self.state = self.state ^ tick; }
        public override function score(): int { return self.state + self.seen; }
    }

    public class Sleeper extends Entity
    {
        public Sleeper(seed: int) { super(seed); }
        public override function update(tick: int) { }
    }

    public static class Program
    {
        private const count: int = 200000;
        private const ticks: int = 200;

        public static function run(): string
        {
            const world = new IEntity[count];
            for (let i = 0; i < count; i++)
            {
                const kind = i % 5;
                if (kind == 0) { world[i] = new Drifter(i); }
                else if (kind == 1) { world[i] = new Spinner(i); }
                else if (kind == 2) { world[i] = new Decayer(i); }
                else if (kind == 3) { world[i] = new Counter(i); }
                else { world[i] = new Sleeper(i); }
            }

            for (let tick = 1; tick <= ticks; tick++)
            {
                for (let i = 0; i < count; i++) { world[i].update(tick); }
            }

            let checksum: long = 0;
            for (let i = 0; i < count; i++) { checksum = (checksum * 31 + world[i].score()) & 0xFFFFFFFFL; }

            let text = "entities=" + count + " ticks=" + ticks + "\n";
            text = text + "checksum=" + checksum + "\n";
            return text;
        }
    }
}
