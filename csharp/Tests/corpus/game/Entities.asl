module Game
{
    import { List } from System.Collections;
    import { Random, Math } from System;

    // Anything that can be hurt. An interface, so the combat code never asks what kind of thing it has.
    public interface IDamageable
    {
        function name(): string;
        function health(): int;
        function alive(): bool;
        function hurt(amount: int): int;
    }

    // What every creature shares. `virtual` where a kind of creature may differ, and the base decides
    // what happens when nothing does.
    public abstract class Creature implements IDamageable
    {
        protected _name: string;
        protected _health: int;
        protected _maxHealth: int;
        protected _attack: int;
        public x: int;
        public y: int;

        public Creature(name: string, health: int, attack: int, x: int, y: int)
        {
            self._name = name;
            self._health = health;
            self._maxHealth = health;
            self._attack = attack;
            self.x = x;
            self.y = y;
        }

        public function name(): string { return self._name; }
        public function health(): int { return self._health; }
        public function maxHealth(): int { return self._maxHealth; }
        public function alive(): bool { return self._health > 0; }

        // Virtual: armour changes what a hit costs, and the caller should not have to know.
        public virtual function hurt(amount: int): int
        {
            const taken = Math.max(1, amount - self.armour());
            self._health = Math.max(0, self._health - taken);
            return taken;
        }

        public virtual function armour(): int { return 0; }
        public virtual function attack(): int { return self._attack; }
        // What this creature is worth to whoever kills it.
        public abstract function bounty(): int;
        // How it moves in one turn, given where the player is.
        public abstract function step(floor: Dungeon, towardsX: int, towardsY: int, random: Random);

        protected function moveTowards(floor: Dungeon, targetX: int, targetY: int)
        {
            const stepX = targetX > self.x ? 1 : (targetX < self.x ? -1 : 0);
            const stepY = targetY > self.y ? 1 : (targetY < self.y ? -1 : 0);
            // Horizontal first, then vertical, then nothing: a creature never moves diagonally.
            if (stepX != 0 && floor.walkable(self.x + stepX, self.y)) { self.x = self.x + stepX; return; }
            if (stepY != 0 && floor.walkable(self.x, self.y + stepY)) { self.y = self.y + stepY; }
        }
    }

    public class Player extends Creature
    {
        private _armour: int;
        private _gold: int;
        private _potions: int;

        public Player(x: int, y: int) { super("you", 30, 4, x, y); self._armour = 1; self._gold = 0; self._potions = 2; }

        public override function armour(): int { return self._armour; }
        public override function bounty(): int { return 0; }
        public function gold(): int { return self._gold; }
        public function potions(): int { return self._potions; }
        public function take(gold: int) { self._gold = self._gold + gold; }
        public function wear(armour: int) { self._armour = self._armour + armour; }
        public function carry(potions: int) { self._potions = self._potions + potions; }

        // Heals, and says how much it actually restored - which is not the same as what it offered.
        public function drink(): int
        {
            if (self._potions <= 0) { return 0; }
            self._potions = self._potions - 1;
            const before = self._health;
            self._health = Math.min(self._maxHealth, self._health + 12);
            return self._health - before;
        }

        public override function step(floor: Dungeon, towardsX: int, towardsY: int, random: Random)
        {
            self.moveTowards(floor, towardsX, towardsY);
        }
    }

    public class Rat extends Creature
    {
        public Rat(x: int, y: int) { super("rat", 6, 2, x, y); }
        public override function bounty(): int { return 3; }
        public override function step(floor: Dungeon, towardsX: int, towardsY: int, random: Random)
        {
            // A rat is erratic: one turn in three it goes somewhere of its own.
            if (random.range(0, 3) == 0)
            {
                self.moveTowards(floor, self.x + random.range(-1, 2), self.y + random.range(-1, 2));
                return;
            }
            self.moveTowards(floor, towardsX, towardsY);
        }
    }

    public class Guard extends Creature
    {
        public Guard(x: int, y: int) { super("guard", 14, 5, x, y); }
        public override function armour(): int { return 2; }
        public override function bounty(): int { return 11; }
        public override function step(floor: Dungeon, towardsX: int, towardsY: int, random: Random)
        {
            self.moveTowards(floor, towardsX, towardsY);
        }
    }

    // A guard that hits harder as it gets hurt. Three levels deep, and the override two levels down is
    // the one that must run.
    public class Berserker extends Guard
    {
        public Berserker(x: int, y: int) { super(x, y); self._name = "berserker"; self._health = 18; self._maxHealth = 18; }
        public override function bounty(): int { return 23; }
        public override function attack(): int
        {
            const missing = self._maxHealth - self._health;
            return self._attack + missing / 4;
        }
    }
}
