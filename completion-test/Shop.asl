module Game.Shop
{
    public static class Shop
    {
        public static function price(item: string): int { return item.length * 3; }

        // internal: Main.asl is outside Game, so it must NOT see this one after "Shop."
        internal static function discount(): int { return 1; }
    }

    public class Item
    {
        public name: string;
        public cost: int;
        private secret = 42;   // never shown from outside

        public Item(name: string, cost: int)
        {
            self.name = name;
            self.cost = cost;
        }

        public function label(): string { return string.format("{0} ({1} gold)", self.name, self.cost); }
    }

    public function sell(item: Item): int { return item.cost; }
}
