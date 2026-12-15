module Game
{
    import { List } from System.Collections;

    // The whole run as one object: written, read back, and compared. A save that cannot be
    // reloaded into the same numbers is not a save.
    public class Save
    {
        public static function write(who: Player, bag: Bag, floor: int, turns: int): any
        {
            // An `any[]` of what is carried, each its name and value
            const carried = new any[bag.count()];
            for (let i = 0; i < bag.count(); i = i + 1)
            {
                const item = bag.items()[i];
                carried[i] = { name: item.name(), value: item.value() };
            }
            return {
                version: 1,
                floor: floor,
                turns: turns,
                player: { x: who.x, y: who.y, health: who.health(), gold: who.gold(), potions: who.potions() },
                carried: carried
            };
        }

        // What a loader gets back out. A save that has been somewhere else is asked whether it has a
        // player before anything else.
        public static function describe(save): string
        {
            if (save.player == null) { return "not a save"; }
            const who = save.player;
            const items: int = save.carried.length;
            return "floor " + (int)save.floor + " turn " + (int)save.turns
                 + " at " + (int)who.x + "," + (int)who.y
                 + " hp " + (int)who.health + " gold " + (int)who.gold
                 + " carrying " + items;
        }
    }
}
