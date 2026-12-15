module Example
{
    // Inheritance, virtual dispatch, interfaces, structs by value, and a type that overrides ToString.
    public interface IDamageable
    {
        function takeDamage(amount: int): int;
    }

    public struct Vector2
    {
        public x: int;
        public y: int;

        public static operator +(a: Vector2, b: Vector2): Vector2
        {
            let r: Vector2;
            r.x = a.x + b.x;
            r.y = a.y + b.y;
            return r;
        }

        public override function toString(): string { return "(" + self.x + "," + self.y + ")"; }
    }

    public class Actor
    {
        public health: int;
        public virtual function kind(): string { return "actor"; }
    }

    public class Player extends Actor implements IDamageable
    {
        public override function kind(): string { return "player"; }
        public function takeDamage(amount: int): int { self.health -= amount; return self.health; }
    }

    public class Enemy extends Actor
    {
        public override function kind(): string { return "enemy"; }
    }

    public class Program
    {
        public static function describe(a: Actor): string { return a.kind(); }

        public static function run(): string
        {
            let text = "";

            const player: Actor = new Player();
            const enemy: Actor = new Enemy();
            text = text + "virtual=" + describe(player) + "," + describe(enemy) + "\n";

            const p = new Player();
            p.health = 100;
            text = text + "damage=" + p.takeDamage(30) + "\n";

            text = text + "isDamageable=" + (player is IDamageable) + "," + (enemy is IDamageable) + "\n";

            // Value semantics: b is a copy, so writing through it must not be visible through a.
            let a: Vector2;
            a.x = 1;
            a.y = 2;
            const b = a;
            b.x = 99;
            text = text + "struct=" + a + " " + b + "\n";

            const sum = a + b;
            text = text + "operator=" + sum;
            return text;
        }
    }
}
