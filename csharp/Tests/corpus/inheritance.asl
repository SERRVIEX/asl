module Example
{
    // Abstract bases, virtual dispatch, interfaces, `super`, and the shape of a real class hierarchy.
    public interface IDamageable
    {
        function takeDamage(amount: int): int;
    }

    public interface INamed
    {
        function describe(): string;
    }

    public abstract class Actor implements INamed
    {
        protected health: int;
        protected name: string;

        public Actor(name: string, health: int) { self.name = name; self.health = health; }

        // Abstract: every derived type must answer, and the base cannot.
        public abstract function armour(): int;

        public virtual function describe(): string { return self.name + "(" + self.health + ")"; }

        public function effective(): int { return self.health + self.armour(); }
    }

    public class Player extends Actor implements IDamageable
    {
        private shield: int;

        public Player(name: string, health: int, shield: int) { super(name, health); self.shield = shield; }

        public override function armour(): int { return self.shield; }

        // `super` reaches the base's body, not the override - which is the whole reason it exists.
        public override function describe(): string { return "Player " + super.describe() + " shield=" + self.shield; }

        public function takeDamage(amount: int): int
        {
            let absorbed = amount - self.shield;
            if (absorbed < 0) { absorbed = 0; }
            self.health = self.health - absorbed;
            return self.health;
        }
    }

    public class Enemy extends Actor
    {
        public Enemy(name: string, health: int) { super(name, health); }
        public override function armour(): int { return 2; }
    }

    // Three levels, so an override of an override still finds the right body.
    public class Boss extends Enemy
    {
        public Boss(name: string) { super(name, 500); }
        public override function armour(): int { return 50; }
        public override function describe(): string { return "BOSS " + super.describe(); }
    }

    public class Program
    {
        // A base-typed parameter, called with derived instances: this is virtual dispatch or it is nothing.
        public static function report(a: Actor): string { return a.describe() + " eff=" + a.effective(); }

        public static function run(): string
        {
            const p = new Player("Ana", 100, 10);
            const e = new Enemy("Rat", 20);
            const b = new Boss("Ogre");

            let text = "";
            text = text + report(p) + "\n";
            text = text + report(e) + "\n";
            text = text + report(b) + "\n";

            // Through the interface, not the class.
            const d: IDamageable = p;
            text = text + "damage=" + d.takeDamage(30) + "\n";

            // An interface the base declares, reached through a derived value.
            const n: INamed = b;
            text = text + "named=" + n.describe() + "\n";

            text = text + "is=" + (p is IDamageable) + "," + (e is IDamageable) + "," + (b is Actor) + "\n";

            // An array of the base type, holding all three.
            const all = new Actor[3];
            all[0] = p; all[1] = e; all[2] = b;
            let total = 0;
            foreach (const each in all) { total = total + each.effective(); }
            text = text + "total=" + total;
            return text;
        }
    }
}
