# UI in ASL

Build a UI from function components, hooks and markup. Components describe what should appear
on screen. A host creates the controls, draws them and sends input events back to ASL.

The examples here are UI folders: their `App.asl`, or each file after a `// file:` line. They need a host to be seen;
`asl-run <folder> --check` compiles one.

## A UI is a folder

```text
<name>/
    App.asl           the start: function App(): Tag, mounted by the host as root.render(<App />)
    navigation/       the navigator and its routes
    screens/          everything that fills the view, one a file: InventoryScreen.asl
    components/       one component a file, its styles in it: Hotbar.asl
    hooks/            one hook a file: useCompact.asl
    state/            stores, and what the UI does
    theme/            colours and shared styles
    utils/            plain functions
```

Everything that fills the view is a **screen**, named `XScreen`: a route, a menu's tab, a dialog. File names are
PascalCase, named for what they hold; a hook's file is named for the hook; folders are lowercase.

Each folder is one module: `module Shop.Screens { ... }`, `Shop.Components`... Its files hold plain functions, no class
around components, and see each other's own; across folders names are imported, and only those are `public`.

`App.asl` is the app: a script declaring `function App(): Tag`. Its top runs once, before the first render; what runs
while the app is on screen is an effect.

```asl ui
// file: App.asl
import { Screens, Tag } from React;
import { useEffect } from React.Hooks;
import { HomeScreen } from Shop.Screens;
import { tick } from Shop.State;

function App(): Tag
{
    useEffect(() => {
        Screens.every("clock", (seconds: double) => tick(seconds));   // every frame while the app is on screen
        return () => Screens.every("clock", null);
    }, []);
    return <HomeScreen />;
}

// file: screens/HomeScreen.asl
module Shop.Screens
{
    import { Tag } from React;
    import { View } from React.Native;
    import { CoinChip } from Shop.Components;

    public function HomeScreen(): Tag
    {
        return <View cls="screen"><CoinChip /></View>;
    }
}

// file: components/CoinChip.asl
module Shop.Components
{
    import { Tag } from React;
    import { Text } from React.Native;
    import { useStore } from React.Hooks;
    import { coins } from Shop.State;

    public function CoinChip(): Tag
    {
        const n = useStore(coins);
        return <Text cls="chip">{n}</Text>;
    }
}

// file: state/Wallet.asl
module Shop.State
{
    import { Store } from React;

    public const coins = new Store<int>(0);
    let carried = 0.0;

    // A coin a second
    public function tick(seconds: double): void
    {
        carried += seconds;
        if (carried >= 1.0)
        {
            carried -= 1.0;
            coins.set(coins.get() + 1);
        }
    }
}
```

## Components

<!-- keywords: component, Tag, props -->

A component is `function Name(props...): Tag`: its parameters are its props, it returns markup, and its name is
PascalCase. A tag of yours, `<Counter label="Coins" />`, is its own instance with its own hooks.

```asl ui
import { Tag } from React;
import { useCallback, useState } from React.Hooks;
import { Pressable, Text, View } from React.Native;

function Counter(label: string, step = 1): Tag
{
    const count = useState(0);
    const add = useCallback(() => count.set(c => c + step), [step]);
    return <View style={{ flexDirection: "row", gap: 8 }}>
        <Text>{label}: {count.value}</Text>
        <Pressable cls="btn" onPress={add}><Text>+</Text></Pressable>
    </View>;
}

function App(): Tag
{
    return <View>
        <Counter label="Coins" />
        <Counter label="Gems" step={5} />
    </View>;
}
```

A prop with a default (`step = 1`) may be left out. Props can come as one object, destructured by name, with a type
for them; a component that takes children gets them as `children` and places them with `{children}`:

```asl ui
import { Tag } from React;
import { Text, View } from React.Native;

type CardProps = { title: string, subtitle?: string, children?: any[] };

function Card({ title, subtitle = "", children }: CardProps): Tag
{
    return <View cls="card">
        <Text cls="title">{title}</Text>
        {subtitle != "" ? <Text cls="muted">{subtitle}</Text> : null}
        {children}
    </View>;
}

function App(): Tag
{
    return <Card title="Bag" subtitle="12 slots">
        <Text>Sword</Text>
        <Text>Shield</Text>
    </Card>;
}
```

`key` belongs to the reconciler, not to the component: it is never one of its props.

## Markup

<!-- keywords: markup, key, fragment, conditional rendering -->

```asl ui
import { Fragment, Tag } from React;
import { Text, View } from React.Native;

type Item = { id: int, name: string, price: int };

const items: Item[] = [{ id: 1, name: "Sword", price: 1200 }, { id: 2, name: "Bow", price: 800 }];

function Row(item: Item, index: int): Tag
{
    return <View cls={index % 2 == 0 ? "row" : "row odd"}>
        <Text>{item.name}</Text>
        <Text>{$"{item.price:N0}"}</Text>
    </View>;
}

function App(): Tag
{
    const open = items.length > 1;
    return <View cls="panel">
        <Text>{items.length} items</Text>
        {open ? <Text>Open</Text> : null}
        {items.map((item, i) => <Row key={item.id} item={item} index={i} />)}
        <>
            <Text>Two lines</Text>
            <Text>with no box around them</Text>
        </>
    </View>;
}
```

- A mapped child always has a `key`, the same for the same item across renders.
- A condition is an expression: `cond ? <A /> : null`. `null` renders nothing.
- An array or a list of tags is children.
- `<>...</>` is a fragment: children with no box around them. It is `React`'s `Fragment`, imported as any component.

## Native components

From `React.Native`:

| Component | Props |
|---|---|
| `View` | `style`, `cls`, `pointerEvents`, `focusScope`, `onHoverIn`/`onHoverOut`, `onDragStart`/`onDrag`/`onDragEnd`, `onMove`, `onWheel` |
| `SafeAreaView` | as `View`, padded out of a phone's notch, rounded corners and home bar |
| `Text` | its text between the tags; nested `<Text>` for runs styled apart |
| `Pressable` | `onPress`, `onLongPress` (after `delayLongPress` ms), `onPressIn`, `onPressOut`, `onHoverIn`, `onHoverOut`, `disabled`, `pressedStyle`, `hoverStyle`, `focusable` |
| `TouchableOpacity` | `onPress`, `onLongPress`, `onPressIn`, `onPressOut`, `activeOpacity` (0.2), `disabled` |
| `Button` | `title`, `onPress`, `color`, `disabled` |
| `ScrollView` | `horizontal`, `contentContainerStyle` |
| `FlatList` | `data` (a list or an array), `renderItem={info => ...}` (`info.item`, `info.index`), `keyExtractor`, `ItemSeparatorComponent`, `ListHeaderComponent`, `ListFooterComponent`, `ListEmptyComponent`, `onEndReached`, `onEndReachedThreshold`, `itemHeight`, `numColumns`, `gap`, `variableHeights`, `onPressItem` |
| `TextInput` | `value`, `onChangeText`, `onSubmitEditing`, `placeholder`, `secureTextEntry`, `maxLength`, `editable`, `keyboardType` |
| `Switch` | `value`, `onValueChange`, `label`, `disabled` |
| `Checkbox` | `value`, `label`, `onValueChange`, `disabled` |
| `RadioButton` | `group`, `selected`, `label`, `onSelect`, `disabled` |
| `Foldout` | `title`, `open`, `onToggle`; its children fold |
| `ProgressBar` | `value` (0 to 1) |
| `NumberField` | `value`, `min`, `max`, `wholeNumbers`, `precision`, `onValueChange` |
| `VectorField` | `values={[x, y, z]}`, `labels`, `onValueChange` (`(index, value)`) |
| `Slider` | `value`, `minimumValue`, `maximumValue`, `onValueChange` |
| `Picker` | `items` (a `List<string>`), `selectedIndex`, `onValueChange` |
| `Image` | `source` (a texture path or a sprite `ui/hud::panel`), `resizeMode`, `imageType`, `icon`, `tintColor` |
| `LinearGradient` | `colors={["#a", "#b"]}`, `end={{ x: 1, y: 0 }}` |
| `BlurView` | `blur` (px), `tint`; what is behind it blurred |
| `Svg` | `shapes={[{ d: "M4 12H20" }, { circle: [12, 12, 4] }, { rect: [2, 2, 20, 20, 4] }]}` |
| `Particles` | `preset` ("confetti", "sparkle", "snow", "fire"...), `burst` |

Every one takes `style`, `cls` and `key`. `View`, `Text` and `Pressable` also take `enter`, `exit` and `animate` (see
[Motion](#ui-in-asl--motion)).

A form, with the controls holding their values in state:

```asl ui
import { Tag } from React;
import { useState } from React.Hooks;
import { Button, Picker, ProgressBar, Slider, Switch, Text, TextInput, View } from React.Native;
import { List } from System.Collections;

const sizes = new List<string> { "Small", "Medium", "Large" };

function App(): Tag
{
    const name = useState("");
    const music = useState(true);
    const volume = useState(0.5f);
    const size = useState(1);
    return <View cls="form">
        <TextInput value={name.value} onChangeText={text => name.set(text)} placeholder="Your name" maxLength={20} />
        <Switch value={music.value} onValueChange={on => music.set(on)} label="Music" />
        <Slider value={volume.value} minimumValue={0} maximumValue={1} onValueChange={v => volume.set(v)} />
        <ProgressBar value={volume.value} />
        <Picker items={sizes} selectedIndex={size.value} onValueChange={i => size.set(i)} />
        <Text>{name.value == "" ? "No name yet" : "Hello " + name.value}</Text>
        <Button title="Reset" onPress={() => { name.set(""); volume.set(0.5f); }} />
    </View>;
}
```

A `FlatList` of 10,000 rows costs what its visible rows do: rows are drawn, not mounted, so a row has no hooks.

```asl ui
import { Tag } from React;
import { useState } from React.Hooks;
import { FlatList, Text, View } from React.Native;
import { List } from System.Collections;

const rows = numbers(10000);

function numbers(n: int): List<int>
{
    const made = new List<int>();
    for (let i = 0; i < n; i++) made.add(i);
    return made;
}

function App(): Tag
{
    const picked = useState(-1);
    return <View style={{ flex: 1 }}>
        <Text>Picked: {picked.value}</Text>
        <FlatList data={rows} itemHeight={32}
            renderItem={info => <Text cls="row">Row {info.item}</Text>}
            onPressItem={(i: int) => picked.set(i)} />
    </View>;
}
```

### Typed handlers

`Events` (`React`) names the handler types: `Events.Handler` (`() => void`), `Events.TextHandler` (`(text: string)`),
`Events.BoolHandler`, `Events.FloatHandler`, `Events.IntHandler` (`(index: int)`), `Events.NumberHandler`
(`(value: double)`), `Events.VectorHandler` (`(index: int, value: double)`), and `Events.HandlerOf` (`(e: any)`) for
pointer and drag events (`e.x`, `e.dy`). `useCallback` takes the type from the lambda.

## Styles

<!-- keywords: style, StyleSheet, cls -->

```asl ui
import { StyleSheet, Tag } from React;
import { useState } from React.Hooks;
import { Pressable, Text, View } from React.Native;

const styles = StyleSheet.create({
    card: { padding: 12, backgroundColor: "#223", borderRadius: 8 },
    chosen: { borderColor: "#ff5370", borderWidth: 2 },
    label: { color: "#fff", fontSize: 14 }
});

function App(): Tag
{
    const chosen = useState(false);
    return <View style={{ padding: 16, flexDirection: "row", gap: 8 }}>
        <Pressable style={[styles.card, chosen.value ? styles.chosen : null]} onPress={() => chosen.set(c => !c)}>
            <Text style={styles.label}>Pick me</Text>
        </Pressable>
        <View cls="panel shop"><Text>Styled by classes</Text></View>
    </View>;
}
```

- `StyleSheet.create` is a module `const`: made once, not in every render.
- `style` takes one style or an array; later entries win, and `null` ones are passed over.
- `cls` names classes from the UI's `styles.json`. Classes take `:hover`, `:pressed`, `:focused` and `:disabled`, so a
  hover colour needs no state.
- Property names are camelCase or dashed, and numbers are pixels. `StyleSheet.absoluteFill` fills the parent.
- `hoverStyle`, `pressedStyle` and `focusedStyle` win over the element's own `style`.

### Sizes: CSS pixels, phones first

Numbers in styles are CSS pixels, as on the web; the host finds the display's pixel ratio, so a size looks the same
everywhere.

- A bigger screen shows more room, not a bigger UI. An iPhone held sideways is about **874 × 402**. Design for the
  phone, and let flex, `%` and corners use the rest.
- Anything tapped is at least **44 px**, text at least **11 px**, a thumb control 90 to 130 px, and 16 px from the
  edges.
- Test both orientations and verify that the layout responds to changes in size and pixel density.

### Safe area

<!-- keywords: SafeAreaView, useSafeAreaInsets -->

A screen's background fills the whole screen, and its content goes inside a `<SafeAreaView>`, on a PC too:

```asl ui
import { StyleSheet, Tag } from React;
import { Image, SafeAreaView, Text, View } from React.Native;
import { SafeAreaProvider, useSafeAreaInsets, useWindowDimensions } from React.SafeArea;

function Inventory(): Tag
{
    const insets = useSafeAreaInsets();
    const size = useWindowDimensions();
    return <View style={{ flex: 1 }}>
        <Image source="ui/backdrop" resizeMode="cover" style={StyleSheet.absoluteFill} />
        <SafeAreaView style={{ flex: 1, padding: 16 }}>
            <Text>{size.landscape() ? "Sideways" : "Upright"}</Text>
        </SafeAreaView>
        <View style={{ position: "absolute", right: insets.right + 8, bottom: insets.bottom + 8 }}>
            <Text>Corner</Text>
        </View>
    </View>;
}

function App(): Tag
{
    return <SafeAreaProvider><Inventory /></SafeAreaProvider>;
}
```

Its edges follow how the screen is held: left and right sideways, top and bottom upright; `edges={["left", "right"]}`
chooses them. `useSafeAreaInsets()` gives `top`, `right`, `bottom` and `left` for parts placed by hand, and
`useWindowDimensions()` gives `width`, `height` and `landscape()`. `<SafeAreaProvider>` goes at the root.

## Hooks

<!-- keywords: useState, useEffect, useMemo, useCallback, useRef, useReducer -->

| Hook | Gives |
|---|---|
| `const s = useState(initial);` | `s.value`, `s.set(v)`, `s.set(prev => next)` |
| `const v = useMemo(() => ..., [deps]);` | the value, worked out again when a dependency changed |
| `const f = useCallback(() => ..., [deps]);` | the same function across renders |
| `useEffect(() => { ...; return () => { cleanup }; }, [deps]);` | runs after the render is on screen |
| `const r = useRef(initial);` | `r.value`, kept across renders; setting it renders nothing |
| `const r = useReducer(reduce, initial);` | `r.value`, `r.dispatch(action)` |
| `const v = useContext(context);` | the nearest value given for the context |
| `const part = useStore(store, s => s.part);` | a store's value, or the part a selector picks |

```asl ui
import { Tag } from React;
import { useEffect, useReducer, useRef, useState } from React.Hooks;
import { Button, Text, View } from React.Native;
import { clearInterval, setInterval } from System;

type Action = { kind: string, amount: int };

function reduce(total: int, action: Action): int
{
    return action.kind switch
    {
        "add" => total + action.amount,
        "reset" => 0,
        _ => total
    };
}

function Clock(): Tag
{
    const seconds = useState(0);
    useEffect(() => {
        let id = 0;
        id = setInterval(() => seconds.set(s => s + 1), 1000);
        return () => clearInterval(id);          // the cleanup: on unmount
    }, []);
    return <Text>{seconds.value} s</Text>;
}

function App(): Tag
{
    const total = useReducer<int, Action>(reduce, 0);
    const renders = useRef(0);
    renders.value++;                             // counted, without rendering again
    return <View>
        <Clock />
        <Text>Total {total.value}</Text>
        <Button title="+5" onPress={() => total.dispatch({ kind: "add", amount: 5 })} />
        <Button title="Reset" onPress={() => total.dispatch({ kind: "reset", amount: 0 })} />
    </View>;
}
```

- Call hooks at the top of a component, always in the same order: never in an `if`, a loop or a callback.
- Dependencies are an array: `[]` once, `[a, b]` when either changed, none for every render. Numbers and text compare
  by value; objects, lists and functions by identity, so replace an object to change it.
- `s.set(v)` with the value it already has does not render.
- An effect's cleanup runs before it runs again, and on unmount.

A hook of your own is a function named `useX` that calls hooks:

```asl ui
import { Tag } from React;
import { useEffect, useState } from React.Hooks;
import { Text } from React.Native;
import { clearTimeout, setTimeout } from System;

function useBlink(ms: int): bool
{
    const on = useState(true);
    useEffect(() => {
        const id: int = setTimeout(() => on.set(v => !v), ms);
        return () => clearTimeout(id);
    }, [on.value]);
    return on.value;
}

function App(): Tag
{
    const visible = useBlink(500);
    return <Text style={{ opacity: visible ? 1 : 0 }}>Press start</Text>;
}
```

## Render lean

A component can render every frame, so keep its body to what it shows:

- Fixed data (names, tables, styles) is a module `const`, never made in the body.
- Map lists of rows straight in the render. The keys let the reconciler keep what did not change; no `useMemo` is
  needed.
- One `useCallback` handler for a whole list: each row gets its index as a prop and calls the handler with it, never
  one closure per row.

```asl ui
import { Events, Tag } from React;
import { useCallback, useState } from React.Hooks;
import { Pressable, ScrollView, Text, View } from React.Native;
import { List } from System.Collections;

const days = numbers(150);

function numbers(n: int): List<int>
{
    const made = new List<int>();
    for (let i = 0; i < n; i++) made.add(i);
    return made;
}

function Entry(day: int, chosen: bool, onPick: Events.IntHandler): Tag
{
    const press = useCallback(() => onPick(day), [day, onPick]);
    return <Pressable cls={chosen ? "entry chosen" : "entry"} onPress={press}><Text>Day {day + 1}</Text></Pressable>;
}

function App(): Tag
{
    const picked = useState(-1);
    const onPick = useCallback((day: int) => picked.set(day), []);
    return <View>
        <Text>{picked.value < 0 ? "Pick a day" : $"Day {picked.value + 1}"}</Text>
        <ScrollView cls="journal">
            {days.map(d => <Entry key={d} day={d} chosen={d == picked.value} onPick={onPick} />)}
        </ScrollView>
    </View>;
}
```

### How rendering works

A tag makes a `Tag`: its type, key, props (the values themselves) and children; nothing is serialized. Each render
compares the new tags with what is on screen:

- The same `Tag` object again (a `useMemo`'d child) is skipped, with everything under it.
- A component renders again when the one above it renders, and when its own state, a store part it reads, or the
  locale changed.
- A native component's props are compared shallowly, and only what changed goes to the host.

Handlers are props: an event runs the handler the element has now.

## State outside the tree: stores

<!-- keywords: Store, useStore -->

Game state lives in a store: a `Store<T>` field of a module, one value outside every component. `useStore(store,
selector)` renders a component again only when the part it picks changed:

```asl ui
import { Store, Tag } from React;
import { useStore } from React.Hooks;
import { Button, Text, View } from React.Native;

class Wallet
{
    public final coins: int;
    public final gems: int;
    public Wallet(coins: int, gems: int)
    {
        self.coins = coins;
        self.gems = gems;
    }
}

const money = new Store<Wallet>(new Wallet(1250, 12));

function CoinChip(): Tag
{
    const coins = useStore(money, m => m.coins);     // renders when coins change, not gems
    return <Text>{coins} coins</Text>;
}

function GemChip(): Tag
{
    const gems = useStore(money, m => m.gems);
    return <Text>{gems} gems</Text>;
}

function App(): Tag
{
    return <View>
        <CoinChip />
        <GemChip />
        <Button title="Earn" onPress={() => money.change(m => new Wallet(m.coins + 50, m.gems))} />
    </View>;
}
```

On every `set` or `change`, each subscriber's selector runs again, and only those whose part changed render: a coin
change renders the coin chip alone. Replace objects, never change them in place: an object changed in place is the
same object, so nothing that holds it whole renders.

## Motion

<!-- keywords: animate, enter, exit, Particles -->

```asl ui
import { Tag } from React;
import { useState } from React.Hooks;
import { Particles, Pressable, Text, View } from React.Native;

function App(): Tag
{
    const chosen = useState(false);
    return <View>
        <Pressable onPress={() => chosen.set(c => !c)}
            animate={{ y: chosen.value ? -4 : 0, scale: chosen.value ? 1.1 : 1, duration: 0.2 }}>
            <Text>Lift</Text>
        </Pressable>
        {chosen.value ? <View key="note" enter={{ fade: true, y: 20, duration: 0.3 }} exit={{ fade: true }}><Text>Chosen</Text></View> : null}
        <View animate={{ rotate: 360, duration: 12, loop: true, easing: "linear" }}><Text>*</Text></View>
        <Particles preset="confetti" burst={60} style={{ width: 300, height: 300 }} />
    </View>;
}
```

`animate` is where a view rests: it moves there smoothly when the values change. `enter` and `exit` say how it comes in
and goes out, and changing a view's `key` plays its `enter` again. `animate` also takes `delay`, `loop`, `reverse`
(there and back) and `easing` ("linear", "ease", "easeIn", "easeOut", "easeInOut", "backOut"). For more, see
[Reanimated](#reanimated-animation-run-natively).

## Texts in every language

<!-- keywords: useLocale, phrase, setLocale -->

For localization, group the translations by screen in a file for each language. Here is an English example.

```json
{
  "hud": { "health": "Health", "day": "Day {{day}}" },
  "shop": { "items_one": "{{count}} item", "items_other": "{{count}} items" }
}
```

```asl ui
import { Tag } from React;
import { Button, Text, View } from React.Native;
import { phrase, setLocale, useLocale } from React.Locale;

function Shop(count: int): Tag
{
    const locale = useLocale();
    return <View>
        <Text>{locale.t("hud.health")}</Text>
        <Text>{locale.t("hud.day", { day: 3 })}</Text>
        <Text>{locale.t("shop.items", { count: count })}</Text>
        <Button title="Română" onPress={() => setLocale("ro")} />
    </View>;
}

function App(): Tag
{
    return <Shop count={2} />;
}

const greeting = phrase("hud.health");   // outside a component
```

`setLocale("ro")` changes the language, and every component that called `useLocale()` renders again. `{{name}}` is
filled from the arguments; with a `count`, the `_one` and `_other` keys are used. A missing key falls back to English,
then to the key itself.

## Screens

<!-- keywords: Screens.present, Screens.dismiss -->

`Screens` puts whole screens on the host's stack, by name and layer:

```asl ui
import { Screens, Tag } from React;
import { Button, Text, View } from React.Native;

function Shop(): Tag
{
    return <View cls="dialog">
        <Text>Shop</Text>
        <Button title="Close" onPress={() => Screens.dismiss("shop", { transition: "fade" })} />
    </View>;
}

function App(): Tag
{
    return <View>
        <Button title="Open the shop" onPress={() => Screens.present("shop", <Shop />, { layer: "dialog", transition: "zoom" })} />
        <Button title="Its data" onPress={() => Screens.show("shop", <Text>{Screens.data("prices")}</Text>)} />
    </View>;
}
```

| `Screens` | |
|---|---|
| `present(name, tag, { layer, transition })` | puts it on screen |
| `dismiss(name, { transition })` | takes it away |
| `show(name, tag)` | replaces what a screen shows |
| `data(name)` | the UI's data file of that name, as an `any` |
| `every(name, seconds => ...)` | a function run every frame; `null` stops it |

Layers are `screen`, `hud`, `dialog`, `sheet` and `alert`. Transitions are `fade`, `zoom`, `slide-up`, `slide-down`,
`slide-left`, `slide-right` and `none`.

## Keyboard, mouse, touch and gamepad

<!-- keywords: useKey, useInputDevice, focus, gamepad -->

The same UI is driven by all of them:

- A `Pressable` with an `onPress` is reached by the focus: Tab, the arrow keys, a gamepad's d-pad or stick.
- Enter, Space or A presses it. Escape or B goes back and closes a dialog.
- `autoFocus` puts the focus somewhere first. `FlatList` and `ScrollView` are one stop: A enters, B leaves.
- A text field opened with a gamepad brings up a keyboard: the phone's own, or an on-screen one.

```asl ui
import { Tag } from React;
import { useCallback, useState } from React.Hooks;
import { Key, useInputDevice, useKey } from React.Input;
import { Text, View } from React.Native;
import { Prompt } from React.Prompts;

function App(): Tag
{
    const open = useState(false);
    const toggle = useCallback(() => open.set(o => !o), []);
    useKey(Key.I, toggle);                     // while this is mounted
    useKey(Key.GamepadY, toggle);
    const device = useInputDevice();         // "mouse", "touch", "keyboard", "gamepad"
    return <View>
        <View style={{ flexDirection: "row", gap: 6 }}>
            {device != "touch" ? <Prompt keyboard="I" gamepad="GamepadY" /> : null}
            <Text>Inventory</Text>
        </View>
        <Text>{open.value ? "Open" : "Closed"}, by {device}</Text>
    </View>;
}
```

Use the numeric `Key` enum for shortcuts. Bind a gamepad player with a third argument, as in
`useKey(Key.GamepadY, toggle, 2)`. A player's shortcut takes priority over the shared shortcut.
`isKeyHeld(Key.GamepadY, 2)` checks P2. Omit the player to check whether anyone is holding Y.
Keyboard and mouse bindings use the shared form, including `Key.Mouse4` and `Key.MouseWheelDown`.

`React.Prompts` draws input prompts: `<KeyCap name="E" />`, `<PadButton name="A" />`, and `<Prompt keyboard="E"
gamepad="GamepadX" />`, which shows the gamepad's button while a gamepad is in use, else the key. On a touch screen
there is no key to press, so leave the prompt out there, as the example does.

## Pictures and fonts

- `Image` scales ordinary pictures smoothly. For pixel art, `import { PixelatedImage } from React.PixelArt;`
  and use `<PixelatedImage source="ui/atlas/check" />`. It takes the same props as `Image` and samples the nearest pixel.
- `Image` sources are paths under the textures. A sprite sheet is a texture plus a JSON of the same name naming its
  sprites, used as `ui/hud::panel`, with `imageType` `sliced`, `tiled` or `simple`.
- Set `fontFamily` to a font name registered by the host. The host chooses the default.
- Vector art: `<Svg shapes={[...]} />`, sharp at any size.

## Type-check a UI

Use either command from the repository root. Replace `shop` with the folder containing `App.asl`.

```sh
dotnet run -c Release --project csharp/Tools/asl-run -- shop --check
cargo run --release --manifest-path rust/Cargo.toml --bin asl-run -- shop --check
```

These commands check all files in the folder. A UI host mounts `App()` to display the interface.
