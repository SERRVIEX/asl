module Game
{
    import { List } from System.Collections;
    import { Random, Math } from System;
    import { Exception } from System;

    // A whole run of a roguelike, played by nobody: the same seed produces the same game, so the
    // output is something a second implementation can be held against.
    //
    // Between them these files use classes, structs, enums, interfaces, three levels of inheritance
    // with overrides, generics, delegates, closures, properties, exceptions, `foreach`, objects, elements
    // and a promise - which is the point. A program that only uses half a language proves half of it.
    public class Program
    {
        // Loading, as an async function: its caller gets a promise, settled here already since the
        // body never awaits, and reads it when the value is wanted.
        private static async function prepare(seed: long): Promise<int>
        {
            const random = new Random(seed);
            let budget = 0;
            for (let i = 0; i < 8; i = i + 1) { budget = budget + random.range(1, 6); }
            return budget;
        }

        // Where the monsters go: one per room past the first, harder further in.
        private static function populate(floor: Dungeon, random: Random): List<Creature>
        {
            const monsters = new List<Creature>();
            for (let i = 1; i < floor.rooms().count(); i = i + 1)
            {
                const room = floor.rooms()[i];
                const x = room.centreX();
                const y = room.centreY();
                if (i % 5 == 0) { monsters.add(new Berserker(x, y)); }
                else if (i % 2 == 0) { monsters.add(new Guard(x, y)); }
                else { monsters.add(new Rat(x, y)); }
            }
            return monsters;
        }

        public static function run(): string
        {
            const seed: long = 20260828;
            const floor = new Dungeon(seed);
            const random = new Random(seed + 1);

            const start = floor.rooms()[0];
            const you = new Player(start.centreX(), start.centreY());
            const monsters = Program.populate(floor, random);
            const bag = new Bag();
            const log = new Journal();

            // Started now, wanted later.
            const loading = Program.prepare(seed);

            let turns = 0;
            let killed = 0;
            let chestsOpened = 0;
            while (turns < 400 && you.alive() && killed < monsters.count())
            {
                turns = turns + 1;

                // The player walks towards the nearest living monster.
                let target: Creature = null;
                let nearest = 1000000;
                foreach (const monster in monsters)
                {
                    if (!monster.alive()) { continue; }
                    const distance = Math.abs(monster.x - you.x) + Math.abs(monster.y - you.y);
                    if (distance < nearest) { nearest = distance; target = monster; }
                }
                if (target == null) { break; }

                if (nearest <= 1)
                {
                    // Adjacent: fight. Virtual dispatch decides what each creature's attack is.
                    Combat.exchange(you, target, random, log);
                    if (!target.alive())
                    {
                        killed = killed + 1;
                        you.take(target.bounty());
                        bag.add(Loot.coins(target.bounty()));
                    }
                }
                else
                {
                    you.step(floor, target.x, target.y, random);
                    // Standing on a chest opens it. What comes out is a delegate the item carries.
                    if (floor.at(you.x, you.y) == Tile.Chest)
                    {
                        floor.set(you.x, you.y, Tile.Floor);
                        chestsOpened = chestsOpened + 1;
                        const found = chestsOpened % 2 == 0 ? Loot.plate() : Loot.potion();
                        bag.add(found);
                        log.write(found.use(you));
                    }
                }

                // Hurt and carrying a potion: drink one.
                if (you.health() < 12 && you.potions() > 0)
                {
                    const healed = you.drink();
                    log.write("drank a potion for " + healed);
                }

                // Everything living takes its turn.
                foreach (const monster in monsters)
                {
                    if (monster.alive()) { monster.step(floor, you.x, you.y, random); }
                }
            }

            // A rule the game refuses to break, caught rather than crashed on.
            let refused = "";
            try
            {
                const dead = monsters[0];
                while (dead.alive()) { dead.hurt(50); }
                Combat.exchange(dead, you, random, log);
                refused = "the dead attacked";
            }
            catch (RuleBroken e) { refused = e.message(); }

            // Saved, read back, and described from the document rather than from the objects.
            const save = Save.write(you, bag, 1, turns);
            const reloaded = Save.describe(save);

            // The screen, as one any document.
            const screen = Ui.screen(you, bag, 1, log);

            const reachable = floor.reachable(start.centreX(), start.centreY());

            return "rooms " + floor.rooms().count() + ", reachable " + reachable + "\n"
                 + "monsters " + monsters.count() + ", killed " + killed + ", turns " + turns + "\n"
                 + "player hp " + you.health() + "/" + you.maxHealth()
                 + " gold " + you.gold() + " potions " + you.potions() + " armour " + you.armour() + "\n"
                 + "bag " + bag.count() + " items worth " + bag.worth()
                 + ", coins " + bag.countOf("coins") + ", potions " + bag.countOf("potion")
                 + ", plate " + bag.countOf("plate") + "\n"
                 + "log " + log.count() + " lines, last: " + log.line(log.count() - 1) + "\n"
                 + "refused: " + refused + "\n"
                 + "loaded budget " + loading.outcome() + "\n"
                 + "save: " + reloaded + "\n"
                 + "screen: " + screen;
        }
    }
}
