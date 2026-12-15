namespace ASL.Tests.Library;

/// <summary>UI as UI.md writes it, on the headless ScreenStack: native components, every hook and its rules (deps, the
/// order effects and cleanups run in, a set that changes nothing renders nothing), context, stores and selectors, keyed
/// lists, conditionals, children, a child that does not render again when its props did not change, phrases in two
/// languages, and the screen stack keeping what is under the top. Each case returns its log; it has to be exactly
/// this.</summary>
public class UITests
{
    private const string Prelude = """
        import { Tag, ScreenStack, Store, Context, Hooks, Events } from React;
        import { useState, useRef, useMemo, useCallback, useEffect, useReducer, useContext, useStore } from React.Hooks;
        import { View, Text, Pressable } from React.Native;
        import { useLocale, addPhrases, setLocale, phrase, localeName } from React.Locale;
        import { List } from System.Collections;

        let log = "";
        function note(text: string) { log = log + text + "; "; }

        """;

    public static TheoryData<string> Names => new([.. Cases.Keys]);

    [Theory]
    [MemberData(nameof(Names))]
    public void EachCaseGivesItsAnswer(string name)
    {
        (string expected, string source) = Cases[name];
        using ASLScript script = ASLScript.Forge(Prelude + source, new ASLOptions { FileName = name + ".asl" });
        Assert.Equal(expected, script.RunUntilSettled(script.Run())?.ToString());
    }

    private static readonly Dictionary<string, (string Expected, string Source)> Cases = new()
    {
        ["v01_state_and_presses"] = ("view('coins: 0' pressable('+') pressable('++') pressable('same')) | view('coins: 1' pressable('+') pressable('++') pressable('same')) | view('coins: 3' pressable('+') pressable('++') pressable('same')) | renders 3 then 3", """
            function Counter({ label }: { label: string }): Tag
            {
                const count = useState(0);
                const add = useCallback(() => count.set(c => c + 1), []);
                const twice = useCallback(() => { count.set(c => c + 1); count.set(c => c + 1); }, []);
                const same = useCallback(() => count.set(count.value), [count.value]);
                return <View>
                    <Text>{label}: {count.value}</Text>
                    <Pressable onPress={add}><Text>+</Text></Pressable>
                    <Pressable onPress={twice}><Text>++</Text></Pressable>
                    <Pressable onPress={same}><Text>same</Text></Pressable>
                </View>;
            }
            const screen = new ScreenStack();
            screen.push("main", <Counter label="coins" />);
            screen.update();
            const a = screen.describe();
            screen.fire(screen.nth("pressable", 0), "press");
            screen.update();
            const b = screen.describe();
            screen.fire(screen.nth("pressable", 1), "press");
            screen.update();
            const c = screen.describe();
            const before = screen.renderCount();
            screen.fire(screen.nth("pressable", 2), "press");
            screen.update();
            return a + " | " + b + " | " + c + " | renders " + before + " then " + screen.renderCount();
            """),
        ["v02_effects_and_cleanups_in_order"] = ("render 0; every 0; once; deps 0; | render 1; every-cleanup 0; deps-cleanup 0; every 1; deps 1; | render 1; every-cleanup 1; every 1; | every-cleanup 1; once-cleanup; deps-cleanup 1; |", """
            // As React commits them: all of a pass's cleanups, then the bodies. Noted after the hooks: a root tag made outside any render is tried as a plain function first, and what
            // runs before its first hook runs then too (UI.md, "What markup is")
            function Watcher({ n, other }: { n: int, other: int }): Tag
            {
                useEffect(() => { note("every " + n); return () => { note("every-cleanup " + n); }; });
                useEffect(() => { note("once"); return () => { note("once-cleanup"); }; }, []);
                useEffect(() => { const seen = n; note("deps " + seen); return () => { note("deps-cleanup " + seen); }; }, [n]);
                note("render " + n);
                return <Text>{n}</Text>;
            }
            const screen = new ScreenStack();
            screen.push("main", <Watcher n={0} other={0} />);
            screen.update();
            let result = log + "| ";
            log = "";
            screen.set("main", <Watcher n={1} other={0} />);
            screen.update();
            result = result + log + "| ";
            log = "";
            screen.set("main", <Watcher n={1} other={5} />);
            screen.update();
            result = result + log + "| ";
            log = "";
            screen.pop();
            screen.update();
            return result + log + "|";
            """),
        ["v03_memo_and_callback_identity"] = ("compute 1; compute 2; | same handler: true false true | values 10 20 20", """
            function Price({ amount, rate }: { amount: int, rate: int }): Tag
            {
                const total = useMemo(() => { note("compute " + amount); return amount * 10; }, [amount]);
                const handler = useCallback(() => total, [total]);
                const kept = useRef<any>(null);
                const sameAsBefore = kept.value == null || kept.value == handler;
                kept.value = handler;
                note2(sameAsBefore, total);
                return <Text>{total}</Text>;
            }
            let sames = "";
            let values = "";
            function note2(same: bool, value: int) { sames = sames + " " + same; values = values + " " + value; }
            const screen = new ScreenStack();
            screen.push("main", <Price amount={1} rate={1} />);
            screen.update();
            screen.set("main", <Price amount={2} rate={1} />);
            screen.update();
            screen.set("main", <Price amount={2} rate={9} />);
            screen.update();
            return log + "| same handler:" + sames + " | values" + values;
            """),
        ["v04_refs_render_nothing"] = ("1 1 | ref 3 renders 1", """
            function Clicker(): Tag
            {
                const clicks = useRef(0);
                const press = useCallback(() => { clicks.value = clicks.value + 1; }, []);
                note("render");
                return <Pressable onPress={press}><Text>{clicks.value}</Text></Pressable>;
            }
            const screen = new ScreenStack();
            screen.push("main", <Clicker />);
            screen.update();
            const start = screen.renderCount();
            for (let i = 0; i < 3; i++) { screen.fire(screen.nth("pressable", 0), "press"); screen.update(); }
            return start + " " + screen.renderCount() + " | ref 3 renders " + (log.split("render").length - 1);
            """),
        ["v05_reducer"] = ("view('110' pressable pressable) | view('109' pressable pressable)", """
            function Score(): Tag
            {
                const score = useReducer<int, string>((s: int, a: string) => a == "add" ? s + 10 : s - 1, 100);
                const add = useCallback(() => score.dispatch("add"), []);
                const less = useCallback(() => score.dispatch("less"), []);
                return <View><Text>{score.value}</Text><Pressable onPress={add} /><Pressable onPress={less} /></View>;
            }
            const screen = new ScreenStack();
            screen.push("main", <Score />);
            screen.update();
            screen.fire(screen.nth("pressable", 0), "press");
            screen.update();
            const a = screen.describe();
            screen.fire(screen.nth("pressable", 1), "press");
            screen.update();
            return a + " | " + screen.describe();
            """),
        ["v06_context_nearest_provider_wins"] = ("view('12' view('20' view('30')) '12')", """
            const size = new Context<int>(12);
            function Show(): Tag { return <Text>{useContext(size)}</Text>; }
            function Give({ value, children = null }: { value: int, children?: any[] }): Tag
            {
                Hooks.provide<int>(size, value);
                return <View>{children}</View>;
            }
            function App(): Tag
            {
                return <View>
                    <Show />
                    <Give value={20}><Show /><Give value={30}><Show /></Give></Give>
                    <Show />
                </View>;
            }
            const screen = new ScreenStack();
            screen.push("main", <App />);
            screen.update();
            return screen.describe();
            """),
        ["v07_stores_render_only_what_changed"] = ("coins 1 gems 1 | coins 2 gems 1 | coins 3 gems 1 | coins 4 gems 2 whole 3 | watchers 3 then 0", """
            class Wallet { public coins: int; public gems: int; public Wallet(coins: int, gems: int) { self.coins = coins; self.gems = gems; } }
            const money = new Store<Wallet>(new Wallet(10, 1));
            let coinRenders = 0;
            let gemRenders = 0;
            let wholeRenders = 0;
            function Coins(): Tag { const c = useStore(money, m => m.coins); coinRenders++; return <Text>{c}</Text>; }
            function Gems(): Tag { const g = useStore(money, m => m.gems); gemRenders++; return <Text>{g}</Text>; }
            function Whole(): Tag { const w = useStore(money); wholeRenders++; return <Text>{w.coins + w.gems}</Text>; }
            function counts(): string { return "coins " + coinRenders + " gems " + gemRenders; }
            const screen = new ScreenStack();
            screen.push("main", <View><Coins /><Gems /><Whole /></View>);
            screen.update();
            const a = counts();
            money.set(new Wallet(11, 1));
            screen.update();
            const b = counts();
            const same = money.get();
            same.coins = 99;
            money.set(same);
            screen.update();
            const c = counts();
            money.set(new Wallet(11, 2));
            screen.update();
            const d = counts() + " whole " + wholeRenders;
            const watching = money.watcherCount();
            screen.pop();
            screen.update();
            return a + " | " + b + " | " + c + " | " + d + " | watchers " + watching + " then " + money.watcherCount();
            """),
        ["v08_keys_keep_each_rows_state"] = ("view(pressable('a:0') pressable('b:1') pressable('c:0')) | view(pressable('z:0') pressable('c:0') pressable('b:1')) | view(pressable('z:0') pressable('b:1'))", """
            function Row({ label }: { label: string }): Tag
            {
                const clicks = useState(0);
                const click = useCallback(() => clicks.set(c => c + 1), []);
                return <Pressable onPress={click}><Text>{label + ":" + clicks.value}</Text></Pressable>;
            }
            function Rows({ order }: { order: List<string> }): Tag { return <View>{order.select(l => <Row key={l} label={l} />)}</View>; }
            const screen = new ScreenStack();
            screen.push("main", <Rows order={new List<string> { "a", "b", "c" }} />);
            screen.update();
            screen.fire(screen.nth("pressable", 1), "press");
            screen.update();
            const a = screen.describe();
            screen.set("main", <Rows order={new List<string> { "z", "c", "b" }} />);
            screen.update();
            const b = screen.describe();
            screen.set("main", <Rows order={new List<string> { "z", "b" }} />);
            screen.update();
            return a + " | " + b + " | " + screen.describe();
            """),
        ["v09_conditionals_mount_and_unmount"] = ("view('closed') | view('open' view('dialog')) | dialog up;  | view('closed') | dialog up; dialog down; ", """
            function Dialog(): Tag
            {
                useEffect(() => { note("dialog up"); return () => { note("dialog down"); }; }, []);
                return <View><Text>dialog</Text></View>;
            }
            function App({ open }: { open: bool }): Tag
            {
                return <View><Text>{open ? "open" : "closed"}</Text>{open ? <Dialog /> : null}</View>;
            }
            const screen = new ScreenStack();
            screen.push("main", <App open={false} />);
            screen.update();
            const a = screen.describe();
            screen.set("main", <App open={true} />);
            screen.update();
            const b = screen.describe() + " | " + log;
            screen.set("main", <App open={false} />);
            screen.update();
            return a + " | " + b + " | " + screen.describe() + " | " + log;
            """),
        // A component renders again whenever the one above it does; a tag handed back the same (useMemo'd)
        // is skipped, everything under it too
        ["v10_children_and_a_kept_child"] = ("view('Shop' view('a' 'b')) | card 2 a 1 b 2", """
            let cardRenders = 0;
            let aRenders = 0;
            let bRenders = 0;
            function Card({ title, children = null }: { title: string, children?: any[] }): Tag
            {
                cardRenders++;
                return <View><Text>{title}</Text><View>{children}</View></View>;
            }
            function Label({ text }: { text: string }): Tag
            {
                if (text == "a") { aRenders++; } else { bRenders++; }
                return <Text>{text}</Text>;
            }
            function App({ tick }: { tick: int }): Tag
            {
                const kept = useMemo(() => <Label text="a" />, []);
                return <Card title="Shop">{kept}<Label text="b" /></Card>;
            }
            const screen = new ScreenStack();
            screen.push("main", <App tick={0} />);
            screen.update();
            const a = screen.describe();
            screen.set("main", <App tick={1} />);
            screen.update();
            return a + " | card " + cardRenders + " a " + aRenders + " b " + bRenders;
            """),
        ["v11_phrases_in_two_languages"] = ("Shop 3 items 1 item key.missing | Magazin 3 obiecte 1 obiect Shop | ro Magazin | renders 2", """
            addPhrases("en", JSON.parse("{\"shop\": {\"title\": \"Shop\", \"items_one\": \"{{count}} item\", \"items_other\": \"{{count}} items\", \"only\": \"Shop\"}}"));
            addPhrases("ro", JSON.parse("{\"shop\": {\"title\": \"Magazin\", \"items_one\": \"{{count}} obiect\", \"items_other\": \"{{count}} obiecte\"}}"));
            let renders = 0;
            function Shop(): Tag
            {
                const locale = useLocale();
                renders++;
                return <Text>{locale.t("shop.title") + " " + locale.t("shop.items", { count: 3 }) + " " + locale.t("shop.items", { count: 1 }) + " " + locale.t(renders == 1 ? "key.missing" : "shop.only")}</Text>;
            }
            setLocale("en");
            const screen = new ScreenStack();
            screen.push("main", <Shop />);
            screen.update();
            const a = screen.describe();
            setLocale("ro");
            screen.update();
            const b = screen.describe();
            return a.substring(1, a.length - 2) + " | " + b.substring(1, b.length - 2) + " | " + localeName() + " " + phrase("shop.title") + " | renders " + renders;
            """),
        ["v12_the_stack_keeps_what_is_under_it"] = ("2 menu true | menu: view('hud 1' pressable) | 1 hud | hud: view('hud 1' pressable)", """
            function Hud(): Tag
            {
                const n = useState(0);
                const bump = useCallback(() => n.set(v => v + 1), []);
                return <View><Text>{"hud " + n.value}</Text><Pressable onPress={bump} /></View>;
            }
            const screen = new ScreenStack();
            screen.push("hud", <Hud />);
            screen.update();
            screen.fire(screen.nth("pressable", 0), "press");
            screen.update();
            screen.push("menu", <View><Text>menu</Text></View>);
            screen.update();
            const over = screen.depth() + " " + screen.top() + " " + screen.has("hud");
            const both = screen.top() + ": " + screen.describe().replace(" view('menu')", "");
            screen.close("menu");
            screen.update();
            return over + " | " + both + " | " + screen.depth() + " " + screen.top() + " | " + screen.top() + ": " + screen.describe();
            """),
    };
}
