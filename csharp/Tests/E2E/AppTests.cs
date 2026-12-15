namespace ASL.Tests.E2E;

/// <summary>
/// Whole apps, end to end, as a person uses them: an app of several files (its App.asl and the modules beside it, as a
/// host loads a UI folder), compiled, mounted on the headless ScreenStackStack and driven by events (typing, pressing, toggling),
/// what is on screen read back after each step. Each case returns the screens it went through; it has to be exactly this.
/// </summary>
public class AppTests
{
    public static TheoryData<string> Names => new([.. Apps.Keys]);

    [Theory]
    [MemberData(nameof(Names))]
    public void EachAppGoesThroughItsScreens(string name)
    {
        (string expected, string app, (string File, string Text)[] modules, string drive) = Apps[name];
        // The app as a host compiles it (App.asl among its modules), then driven as a person would: what follows its own
        // text is the test's hand on the screen
        var sources = modules.Select(m => new SourceFile(m.File, m.Text)).ToList();
        using ASLScript script = ASLScript.Forge(app + "\n" + Driver + drive, new ASLOptions { FileName = ReactApp.FileName, Sources = sources });
        Assert.Equal(expected, script.RunUntilSettled(script.Run())?.ToString());
    }

    // What every drive starts with: the app on a screen of its own, and a way to look at it
    private const string Driver = """
        const screen = new React.ScreenStack();
        screen.push("app", <App />);
        screen.update();
        let seen = screen.describe();
        function look() { screen.update(); seen = seen + " | " + screen.describe(); }

        """;

    private static readonly Dictionary<string, (string Expected, string App, (string, string)[] Modules, string Drive)> Apps = new()
    {
        // A list typed into, added to, ticked off and cleared of what is done
        ["todo"] = (
            "view('0 left' textinput pressable('Add')) | view('0 left' textinput pressable('Add')) | view('1 left' textinput pressable('Add') pressable('○ Milk')) | view('2 left' textinput pressable('Add') pressable('○ Milk') pressable('○ Eggs')) | view('1 left' textinput pressable('Add') pressable('● Milk') pressable('○ Eggs') pressable('Clear done')) | view('1 left' textinput pressable('Add') pressable('○ Eggs'))",
            """
            import { Tag } from React;
            import { useState, useCallback } from React.Hooks;
            import { View, Text, TextInput, Pressable } from React.Native;
            import { Todo, TodoRow } from Todos;

            function App(): Tag
            {
                const items = useState<Todo[]>([]);
                const draft = useState("");
                const add = useCallback(() => {
                    if (draft.value.length == 0) { return; }
                    items.set(list => list.concat([{ id: list.length, title: draft.value, done: false }]));
                    draft.set("");
                }, [draft.value]);
                const toggle = useCallback((id: int) => items.set(list => list.map(t => t.id == id ? { ...t, done: !t.done } : t)), []);
                const clear = useCallback(() => items.set(list => list.filter(t => !t.done)), []);
                const left = items.value.filter(t => !t.done).length;
                return <View>
                    <Text>{left} left</Text>
                    <TextInput value={draft.value} onChangeText={t => draft.set(t)} />
                    <Pressable onPress={add}><Text>Add</Text></Pressable>
                    {items.value.map(t => <TodoRow key={"" + t.id} todo={t} onToggle={toggle} />)}
                    {items.value.some(t => t.done) ? <Pressable onPress={clear}><Text>Clear done</Text></Pressable> : null}
                </View>;
            }
            """,
            new[]
            {
                ("Todos.asl", """
                    module Todos
                    {
                        import { Tag, Events } from React;
                        import { useCallback } from React.Hooks;
                        import { Pressable, Text } from React.Native;

                        public type Todo = { id: int, title: string, done: bool };

                        public function TodoRow({ todo, onToggle }: { todo: Todo, onToggle: Events.IntHandler }): Tag
                        {
                            const press = useCallback(() => onToggle(todo.id), [todo.id]);
                            return <Pressable onPress={press}><Text>{todo.done ? "●" : "○"} {todo.title}</Text></Pressable>;
                        }
                    }
                    """),
            },
            """
            screen.fire(screen.find("textinput").id, "changeText", { text: "Milk" });
            look();
            screen.fire(screen.nth("pressable", 0), "press");
            look();
            screen.fire(screen.find("textinput").id, "changeText", { text: "Eggs" });
            screen.fire(screen.nth("pressable", 0), "press");
            look();
            screen.fire(screen.nth("pressable", 1), "press");
            look();
            screen.fire(screen.nth("pressable", 3), "press");
            look();
            return seen;
            """),

        // A shop over a store the whole app shares: buying takes coins, what cannot be afforded is disabled, and the coin
        // chip renders again only when the coins change
        ["shop"] = (
            "view('Coins: 10' pressable('Seeds 3') pressable('Hoe 8') pressable('Barn 50')) | view('Coins: 7' pressable('Seeds 3') pressable('Hoe 8') pressable('Barn 50')) | view('Coins: 4' pressable('Seeds 3') pressable('Hoe 8') pressable('Barn 50')) | chip renders 3, disabled: Seeds no, Hoe yes, Barn yes",
            """
            import { Tag } from React;
            import { View } from React.Native;
            import { CoinChip, Offer, offers } from Shop;

            function App(): Tag
            {
                return <View>
                    <CoinChip />
                    {offers.map(o => <Offer key={o.name} name={o.name} price={o.price} />)}
                </View>;
            }
            """,
            new[]
            {
                ("Shop.asl", """
                    module Shop
                    {
                        import { Tag, Store } from React;
                        import { useStore, useCallback } from React.Hooks;
                        import { Text, Pressable } from React.Native;

                        public const wallet = new Store<int>(10);
                        public const offers = [{ name: "Seeds", price: 3 }, { name: "Hoe", price: 8 }, { name: "Barn", price: 50 }];
                        public chipRenders = 0;

                        public function CoinChip(): Tag
                        {
                            const coins = useStore(wallet);
                            chipRenders++;
                            return <Text>Coins: {coins}</Text>;
                        }

                        public function Offer({ name, price }: { name: string, price: int }): Tag
                        {
                            const coins = useStore(wallet);
                            const buy = useCallback(() => wallet.change(c => c - price), [price]);
                            return <Pressable disabled={coins < price} onPress={buy}><Text>{name} {price}</Text></Pressable>;
                        }
                    }
                    """),
            },
            """
            screen.fire(screen.nth("pressable", 0), "press");
            look();
            screen.fire(screen.nth("pressable", 0), "press");
            look();
            const nothing = screen.renderCount();
            screen.update();
            const disabled = ["Seeds", "Hoe", "Barn"].map((name, i) => name + " " + (screen.nth("pressable", i).element.get("disabled") == true ? "yes" : "no"));
            return seen + " | chip renders " + Shop.chipRenders + ", disabled: " + disabled.join(", ");
            """),

        // A menu opened over the game's HUD and closed again: the HUD's own state is still there, as it never left
        ["menuOverHud"] = (
            "view('Day 1' pressable('Next day')) | view('Day 2' pressable('Next day')) | depth 2, top menu | view('Day 2' pressable('Next day')) | depth 1",
            """
            import { Tag } from React;
            import { useState } from React.Hooks;
            import { View, Text, Pressable } from React.Native;

            function App(): Tag
            {
                const day = useState(1);
                return <View>
                    <Text>Day {day.value}</Text>
                    <Pressable onPress={() => day.set(d => d + 1)}><Text>Next day</Text></Pressable>
                </View>;
            }

            function Menu(): Tag { return <View><Text>Paused</Text></View>; }
            """,
            Array.Empty<(string, string)>(),
            """
            screen.fire(screen.find("pressable"), "press");
            look();
            screen.push("menu", <Menu />);
            screen.update();
            seen = seen + " | depth " + screen.depth() + ", top " + screen.top();
            screen.pop();
            screen.update();
            const hud = screen.describe();
            return seen + " | " + hud.substring(0, hud.indexOf(")") + 2) + " | depth " + screen.depth();
            """),

        // A long list drawn by FlatList: its rows are components, rendered when a row is asked for
        ["market"] = (
            "rows 40 | row 0: {\"type\":\"view\",\"key\":\"\",\"props\":{},\"children\":[{\"type\":\"text\",\"key\":\"\",\"props\":{\"value\":\"Wheat\"},\"children\":[]},{\"type\":\"text\",\"key\":\"\",\"props\":{\"value\":\"3 g\"},\"children\":[]}]} | row 39: {\"type\":\"view\",\"key\":\"\",\"props\":{},\"children\":[{\"type\":\"text\",\"key\":\"\",\"props\":{\"value\":\"Item 39\"},\"children\":[]},{\"type\":\"text\",\"key\":\"\",\"props\":{\"value\":\"120 g\"},\"children\":[]}]}",
            """
            import { Tag } from React;
            import { View, Text, FlatList } from React.Native;
            import { Row, goods } from Market;

            function App(): Tag
            {
                return <FlatList data={goods} renderItem={info => <Row name={info.item.name} price={info.item.price} />} />;
            }
            """,
            new[]
            {
                ("Market.asl", """
                    module Market
                    {
                        import { Tag } from React;
                        import { View, Text } from React.Native;

                        public const goods = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24,
                            25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39].map(i => ({ name: i == 0 ? "Wheat" : "Item " + i, price: (i + 1) * 3 }));

                        public function Row({ name, price }: { name: string, price: int }): Tag
                        {
                            return <View><Text>{name}</Text><Text>{price} g</Text></View>;
                        }
                    }
                    """),
            },
            """
            const list = screen.find("listview");
            return "rows " + list.element.get("count") + " | row 0: " + screen.row(list.id, 0).toText() + " | row 39: " + screen.row(list.id, 39).toText();
            """),
    };
}
