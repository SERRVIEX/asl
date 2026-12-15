module Game
{
    // What the game would draw, described rather than drawn. Every part is an ordinary method
    // returning a plain object, so a screen is one value a renderer can walk - and a test can read.
    //
    // Plain calls, not markup: markup makes UI components (functions returning a Tag, rendered by
    // React), and these are data. The props are still checked by name: a mistyped one, or one
    // the type needs and the call leaves out, is a compile error.
    public class Ui
    {
        public static function Label({ text = "", size = 14, colour = "#ddd", children = null }: { text?: string, size?: int, colour?: string, children?: any }): any
        {
            return { kind: "label", text: text, size: size, colour: colour, children: children };
        }

        public static function Bar(label: string, value: int, { max = 100, colour = "#c33" }: { max?: int, colour?: string }): any
        {
            return { kind: "bar", label: label, value: value, max: max, colour: colour,
                     fill: max > 0 ? (value * 100) / max : 0 };
        }

        public static function Panel(title: string, { children = null }: { children?: any }): any
        {
            return { kind: "panel", title: title, children: children };
        }

        public static function screen(who: Player, bag: Bag, floor: int, log: Journal): any
        {
            // The last three lines of the journal, newest last. An `any[]` because the count is only
            // known here - an array literal's elements are written, and these are computed.
            const from = log.count() > 3 ? log.count() - 3 : 0;
            const recent = new any[log.count() - from];
            for (let i = from; i < log.count(); i = i + 1)
            {
                recent[i - from] = Ui.Label({text: log.line(i), size: 12, colour: "#999"});
            }

            return Ui.Panel("Dungeon", { children: [
                Ui.Label({ text: "Floor " + floor, size: 18, colour: "#fff" }),
                Ui.Bar("health", who.health(), { max: who.maxHealth() }),
                Ui.Bar("gold", who.gold(), { colour: "#cc3" }),
                Ui.Panel("Bag", { children: [
                    Ui.Label({ text: bag.count() + " items worth " + bag.worth() }),
                    Ui.Label({ text: "potions: " + who.potions() }),
                ] }),
                Ui.Panel("Log", { children: recent }),
            ] });
        }
    }
}
