module Farm
{
    import { Element, Tag, Fiber, State, Events, ScreenStack, Store } from React;
    import { useState, useStore, useMemo, useCallback } from React.Hooks;
    import { div, span, text, button, row, col, h2, h3 } from React.Html;
    import { List } from System.Collections;

    // ---- the game's state, outside the screens ---------------------------------------------------

    public class Wallet
    {
        public coins: int;
        public agrobucks: int;
        public Wallet(coins: int, agrobucks: int) { self.coins = coins; self.agrobucks = agrobucks; }
    }

    public class Slot
    {
        public name: string;
        public icon: string;
        public count: int;
        public Slot(name: string, icon: string, count: int) { self.name = name; self.icon = icon; self.count = count; }
    }

    public class Game
    {
        public static money: Store<Wallet> = new Store<Wallet>(new Wallet(1250, 12));
        public static bag: List<Slot> = new List<Slot>
        {
            new Slot("Wheat seeds", "🌾", 24),
            new Slot("Carrot seeds", "🥕", 8),
            new Slot("Watering can", "🪣", 1),
            new Slot("Hoe", "⛏️", 1),
            new Slot("Apples", "🍎", 13),
        };
        public static day: int = 14;
        public static hour: double = 9.5;
        public static energy: double = 0.72;

        public static function buy(name: string, icon: string, price: int)
        {
            const w = Game.money.get();
            if (w.coins < price) { return; }
            const found = Game.bag.firstOrDefault(s => s.name == name);
            if (found == null) { Game.bag.add(new Slot(name, icon, 1)); } else { found.count += 1; }
            Game.money.set(new Wallet(w.coins - price, w.agrobucks));
        }
    }

    // ---- the interface -----------------------------------------------------------------------------

    public class Hud
    {
        public static function Top(): Tag
        {
            const w = useStore(Game.money);
            const hours: int = (int)Game.hour;
            const minutes: int = (int)((Game.hour - hours) * 60.0);
            return <row cls="topbar">
                <span cls="chip coins">{$"🪙 {w.coins:N0}"}</span>
                <span cls="chip bucks">{$"💵 {w.agrobucks}"}</span>
                <span cls="spacer" />
                <span cls="chip">{$"Day {Game.day} · Spring"}</span>
                <span cls="chip">{$"🕘 {hours:D2}:{minutes:D2}"}</span>
            </row>;
        }

        public static function Energy(): Tag
        {
            // How full the bar is, and its colour: a curve, as an expression would give it
            const e = Game.energy;
            const colour = e switch { < 0.25 => "#c0392b", < 0.5 => "#e67e22", _ => "#4caf50" };
            return <col cls="energy">
                <span cls="label">{$"Energy {e:P0}"}</span>
                <div cls="bar"><div cls="fill" style={{ width: $"{e * 100:0}%", background: colour }} /></div>
            </col>;
        }

        public static function Hotbar(): Tag
        {
            const chosen = useState(0);
            const coins = useStore(Game.money, m => m.coins);

            // The slots, made again only when the choice or the bag (through the wallet) changes
            const slots = useMemo(() => Hud.eight.select(at =>
            {
                const s = at < Game.bag.count() ? Game.bag[at] : null;
                return <div key={"slot" + at} cls={at == chosen.value ? "slot chosen" : "slot"}
                            onClick={(e: any) => { chosen.set(at); }}>
                    <span cls="key">{"" + (at + 1)}</span>
                    <span cls="icon">{s?.icon ?? ""}</span>
                    <span cls="count">{s == null || s.count < 2 ? "" : "" + s.count}</span>
                </div>;
            }), [chosen.value, coins]);

            const held = chosen.value < Game.bag.count() ? Game.bag[chosen.value] : null;
            return <col cls="hotbar-wrap">
                <span cls="held">{held?.name ?? "Empty hand"}</span>
                <row cls="hotbar">{slots}</row>
            </col>;
        }

        private static eight: List<int> = new List<int> { 0, 1, 2, 3, 4, 5, 6, 7 };

        public static function Shop(): Tag
        {
            const coins = useStore(Game.money, m => m.coins);
            return <col cls="panel shop">
                <h3>Seed shop</h3>
                <Hud.Offer coins={coins} name="Wheat seeds" icon="🌾" price={15} />
                <Hud.Offer coins={coins} name="Pumpkin seeds" icon="🎃" price={60} />
                <Hud.Offer coins={coins} name="Sunflower seeds" icon="🌻" price={40} />
                <Hud.Offer coins={coins} name="Tractor" icon="🚜" price={25000} />
            </col>;
        }

        public static function Offer(coins: int, name: string, icon: string, price: int): Tag
        {
            const buy = useCallback((e: any) => Game.buy(name, icon, price), [name, icon, price]);
            const affordable = coins >= price;
            return <row cls={affordable ? "offer" : "offer poor"}>
                <span cls="icon">{icon}</span>
                <col cls="what"><span cls="name">{name}</span><span cls="price">{$"🪙 {price}"}</span></col>
                <button label="Buy" enabled={affordable} onClick={buy} />
            </row>;
        }

        public static function Tasks(): Tag
        {
            return <col cls="panel tasks">
                <h3>Today's tasks</h3>
                {Hud.task("Harvest wheat", 18, 30, 120)}
                {Hud.task("Feed the chickens", 6, 6, 40)}
                {Hud.task("Sell apples at market", 2, 10, 75)}
            </col>;
        }

        private static function task(title: string, done: int, goal: int, reward: int): Tag
        {
            const part = (double)done / goal;
            return <col cls={done >= goal ? "task done" : "task"}>
                <row cls="task-head"><span cls="name">{title}</span><span cls="reward">{$"+{reward} 🪙"}</span></row>
                <div cls="bar small"><div cls="fill" style={{ width: $"{part * 100:0}%" }} /></div>
                <span cls="progress">{$"{done}/{goal}"}</span>
            </col>;
        }

        public static function Screen(): Tag
        {
            return <div cls="screen">
                <Hud.Top />
                <row cls="middle">
                    <Hud.Tasks />
                    <span cls="spacer" />
                    <Hud.Shop />
                </row>
                <row cls="bottom">
                    <Hud.Energy />
                    <Hud.Hotbar />
                </row>
            </div>;
        }
    }

    // ---- the screen: what is drawn, as HTML, so it can be looked at in a browser --------------------

    public class Screen
    {
        private static function escape(text: string): string
        {
            return text.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;");
        }

        private static function styleOf(style): string
        {
            if (style == null) { return ""; }
            let css = "";
            foreach (const k in Object.keys(style)) { css += k + ":" + style[k] + ";"; }
            return css.length == 0 ? "" : " style=\"" + css + "\"";
        }

        // A fiber that draws is an element; components and groups draw only what is under them
        public static function html(fiber: Fiber): string
        {
            let inner = "";
            foreach (const child in fiber.children) { inner += Screen.html(child); }
            if (!fiber.draws) { return inner; }

            const tag = fiber.element;
            const cls = tag.text("cls");
            const attrs = " class=\"" + fiber.type + (cls.length > 0 ? " " + cls : "") + "\"" + Screen.styleOf(tag.get("style"));
            if (fiber.type == Element.text) { return "<span" + attrs + ">" + Screen.escape(tag.text("value")) + "</span>"; }
            if (fiber.type == "button")
            {
                const on = !(tag.get("enabled") is bool enabled) || enabled;
                return "<button" + attrs + (on ? "" : " disabled") + ">" + Screen.escape(tag.text("label")) + "</button>";
            }

            const name = fiber.type switch { "h2" => "h2", "h3" => "h3", "ul" => "ul", "li" => "li", "span" => "span", _ => "div" };
            return "<" + name + attrs + ">" + inner + "</" + name + ">";
        }

        public static function frame(caption: string, screen: ScreenStack): string
        {
            return "<figure><figcaption>" + Screen.escape(caption) + "</figcaption>" + Screen.html(screen.rootFiber()) + "</figure>";
        }
    }

    public static class Program
    {
        public static function run(): string
        {
            const game = new ScreenStack();
            game.push("farm", <Hud.Screen />);
            game.update();
            let frames = Screen.frame("1 · The farm at 9:30", game);

            // A click on "Buy" for wheat seeds: the wallet store changes, the top bar, the shop and the
            // hotbar re-render; nothing tells them
            game.fire(game.nth("button", 0), "click");
            game.update();
            frames += Screen.frame("2 · Bought wheat seeds (−15 coins, 25 in the bag)", game);

            // A click on hotbar slot 5: local state in the hotbar only
            let fifth: Fiber = null;
            let slots = 0;
            for (let i = 0; i < game.countOf("div"); i++)
            {
                const d = game.nth("div", i);
                if (d.element.text("cls").startsWith("slot")) { slots++; if (slots == 5) { fifth = d; } }
            }
            game.fire(fifth, "click");
            game.update();
            frames += Screen.frame("3 · Picked hotbar slot 5 (apples)", game);

            return frames;
        }
    }
}
