module Example
{
    // Properties, read and written in a loop. Two kinds, because they cost different things: one that is
    // only a field with a modifier on it, and one that actually computes.
    public class Player
    {
        private backing: int;
        private scale: int;

        public health: int {
            public get { return self.backing; }
            public set { self.backing = value; }
        }

        public scaled: int {
            public get { return self.scale * 2; }
            public set { self.scale = value; }
        }
    }

    public class Program
    {
        public static function run(): string
        {
            const p = new Player();

            let plain: long = 0;
            for (let i = 0; i < 2000000; i++)
            {
                p.health = i;
                plain = plain + p.health;
            }

            let computed: long = 0;
            for (let i = 0; i < 2000000; i++)
            {
                p.scaled = i;
                computed = computed + p.scaled;
            }

            return "plain=" + plain + "\n" + "computed=" + computed;
        }
    }
}
