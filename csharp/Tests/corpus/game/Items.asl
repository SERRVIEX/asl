module Game
{
    import { List, Map } from System.Collections;

    // What a thing does when it is used. A delegate, so an item's effect is a value the item carries
    // rather than a kind of item the game has to know about.
    public type Effect = (who: Player) => string;

    public class Item
    {
        private _name: string;
        private _value: int;
        private _use: Effect;

        public Item(name: string, value: int, use: Effect)
        {
            self._name = name;
            self._value = value;
            self._use = use;
        }

        public function name(): string { return self._name; }
        public function value(): int { return self._value; }
        public function use(who: Player): string { return self._use(who); }
    }

    // What a chest holds, and what the world can make. Static factories rather than subclasses: an item
    // differs by what it DOES, and that is already a value.
    public class Loot
    {
        public static function coins(howMany: int): Item
        {
            return new Item("coins", howMany, (who: Player) => { who.take(howMany); return "picked up " + howMany + " gold"; });
        }

        public static function potion(): Item
        {
            return new Item("potion", 8, (who: Player) => { who.carry(1); return "picked up a potion"; });
        }

        public static function plate(): Item
        {
            return new Item("plate", 15, (who: Player) => { who.wear(1); return "put on plate armour"; });
        }
    }

    // Everything carried, and what it is worth. A List for the order it was found in, a Map for how
    // many of each - the two questions a bag gets asked.
    public class Bag
    {
        private _items: List<Item>;
        private counts: Map<string, int>;

        public Bag()
        {
            self._items = new List<Item>();
            self.counts = new Map<string, int>();
        }

        public function count(): int { return self._items.count(); }

        public function add(item: Item)
        {
            self._items.add(item);
            const already = self.counts.has(item.name()) ? self.counts.get(item.name()) : 0;
            self.counts.set(item.name(), already + 1);
        }

        public function countOf(name: string): int
        {
            return self.counts.has(name) ? self.counts.get(name) : 0;
        }

        public function worth(): int
        {
            let total = 0;
            foreach (const item in self._items) { total = total + item.value(); }
            return total;
        }

        public function items(): List<Item> { return self._items; }
    }
}
