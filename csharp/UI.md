# Writing UI in ASL

ASL components are functions that return markup. Hooks keep state between renders, and the host
draws the controls and routes input. This guide uses Frame as an example renderer. The exact
appearance and device features depend on the host.

Follow [ASL naming conventions](ASL.md#names). Use camelCase for functions, fields and variables,
PascalCase for types and components, and the `use` prefix for hooks.

## Organize a UI

Start with an `App.asl` file. The host loads it once and mounts `App()`. Group related files into
modules as the interface grows. A small shop might use this layout.

```text
shop/
    App.asl
    screens/          Shop.Screens, one screen per file
    components/       Shop.Components, reusable controls and their styles
    hooks/            Shop.Hooks, one hook per file
    state/            Shop.State, stores and actions
    theme/            Shop.Theme, shared colors and styles
```

Files in the same module can share private functions. Mark the names used by another module
`public` and import them by name. Keep component styles beside the component and put shared
styles in the theme.

Here is a complete `App.asl` that runs with only the standard library and a UI host.

```asl
import { Tag } from React;
import { useCallback, useState } from React.Hooks;
import { Button, Text, View } from React.Native;

function App(): Tag
{
    const items = useState(0);
    const add = useCallback(() => items.set(n => n + 1), []);
    return <View>
        <Text>In your basket: {items.value}</Text>
        <Button title="Add item" onPress={add} />
    </View>;
}
```

## Components are functions

A component is a `function Name(props...): Tag`: **its parameters are its props** (typed), it returns markup, and its
name is PascalCase. A capitalized tag of yours is a component: `<Slot index={i} item={item} onPick={onPick} />` renders
`Slot(index: i, item: item, onPick: onPick)` as its own instance with its own hooks. `key` is the reconciler's (not a
parameter). The native ones (`View`, `Text`, `Pressable`...) are not components: they make the tag straight away, and
cost nothing more. A component that takes children takes them in its props (`{ title, children }: CardProps`,
`children?: any[]`) and puts them with `{children}`.

```asl
function Counter(label: string): Tag
{
    const count = useState(0);
    const add = useCallback(() => count.set(c => c + 1), []);
    return <View style={{ flexDirection: "row", gap: 8 }}>
        <Text>{label}: {count.value}</Text>
        <Pressable cls="btn" onPress={add}><Text>+</Text></Pressable>
    </View>;
}
```

## Native components (`React.Native`)

| component | props | Frame |
|---|---|---|
| `View` | `style`, `cls`, `pointerEvents`, `focusScope` (keeps keyboard and gamepad focus inside the view while it is visible), `onHoverIn`/`onHoverOut`, `onDragStart`/`onDrag`/`onDragEnd`, `onMove`, `onWheel` (these hear `{ x, y, localX, localY, dx, dy, wheel, wheelX, button }`; on the wheel `panned: true` when it is two fingers sliding — a trackpad, or two fingers on a phone or iPad — rather than a wheel or a pinch, whose spread comes as `wheel`), `onLayout` (`{ layout: { x, y, width, height }, pageX, pageY }`, again whenever layout moves it) | a flex box, a column by default |
| `SafeAreaView` | as `View` | a `View` padded out of what a phone's notch, rounded corners and home bar cover (follows the phone turning; nothing on a PC) |
| `Text` | what is between its tags: `<Text>Day {day}</Text>`; `<Text>` inside for runs styled apart | text |
| `Pressable` | `onPress`, `onLongPress` (after `delayLongPress` ms; then no `onPress`), `onPressIn`, `onPressOut`, `onHoverIn`, `onHoverOut`, `disabled`, `pressedStyle`, `hoverStyle`, `focusable` (`false`: never focused — a HUD button pressed by touch or its own key) | a box whose pressed/hover looks switch natively, no render |
| `TouchableOpacity` | `onPress`, `onLongPress`, `onPressIn`, `onPressOut`, `activeOpacity` (0.2), `disabled` | a Pressable that dims while held |
| `Button` | `title`, `onPress`, `color`, `disabled` | Frame's Button |
| `ScrollView` | `horizontal`, `contentContainerStyle` (give it a size), `onScroll` (`{ contentOffset: { x, y }, contentSize, layoutMeasurement }`, each frame it moved) | scrolled by Frame |
| `FlatList` | `data` (a `List<T>`), `renderItem={info => <Row item={info.item} />}` (React Native's `{ item, index }`), `keyExtractor`, `ItemSeparatorComponent`, `itemHeight` (every row that tall, React Native's getItemLayout; without it rows are measured, as React Native's are), `numColumns`, `gap`, `onPressItem` (`(index: int)`) | Frame's ListView (measured rows) or FastList (`itemHeight`): 10 000 rows cost what the visible ones do; rows are drawn, not mounted (their components rendered, no hooks in a row) |
| `TextInput` | `value`, `onChangeText` (`(text: string)`), `onSubmitEditing`, `placeholder`, `secureTextEntry`, `maxLength`, `editable` | Frame's TextField |
| `Switch` | `value`, `onValueChange` (`(value: bool)`), `label`, `disabled` | Frame's Toggle |
| `Checkbox` | `value`, `label`, `onValueChange` (`(value: bool)`), `disabled` | Frame's Checkbox |
| `RadioButton` | `group` (radios of one group exclude each other), `selected`, `label`, `onSelect`, `disabled` | Frame's RadioButton |
| `Foldout` | `title`, `open`, `onToggle` (`(open: bool)`); its children are what folds | Frame's Foldout |
| `ProgressBar` | `value` (0 to 1) | Frame's ProgressBar |
| `NumberField` | `value`, `min`, `max`, `wholeNumbers`, `precision`, `onValueChange` (`(value: double)`) | Frame's NumberField (typed or dragged) |
| `VectorField` | `values={[x, y, z]}`, `labels={["X", "Y", "Z"]}`, `onValueChange` (`(index: int, value: double)`) | Frame's VectorField |
| `Slider` | `value`, `minimumValue`, `maximumValue`, `onValueChange` (`(value: float)`) | Frame's Slider |
| `Picker` | `items` (a `List<string>`), `selectedIndex`, `onValueChange` (`(index: int)`) | Frame's Dropdown |
| `Image` | `source` (a texture's path, or a sheet's sprite `ui/hud::panel`) with `resizeMode` (`stretch`, `cover`, `contain`, `center`) and `imageType` (`sliced`, `tiled`, `simple`), or `icon` (an atlas icon); `tintColor` | sprite / icon |
| `LinearGradient` | `colors={["#a", "#b"]}`, `end={{ x: 1, y: 0 }}` for left to right; children over it | Frame's GradientView |
| `BlurView` | `blur` sets the radius in pixels (default 16). `tint` sets the translucent color over the blurred background. Children stay sharp. Any View can also use `backdropFilter: "blur(12px)"`. | a View with Frame’s `backdrop-filter` |

Every one takes `style`, `className` (Tailwind's classes), `cls` and `key`; `View`, `Text` and `Pressable` also `enter`, `exit`, `animate`
(see Motion). A 3D model in a box: `model` from `React.Html` (`mesh`, `color`, `spin`, `tilt`).

The components' props are React Native's (0.81), every one by its name and type: a View takes `testID`,
`accessibilityLabel`, `aria-label`, `hitSlop`, `onPointerDown`, `onTouchStart`...; what the host has nothing for (the
responder system, TV, Android's and iOS's own) is taken and does nothing. Their handlers are told React Native's events
(`import { GestureResponderEvent, LayoutChangeEvent } from React;`, a `NativeSyntheticEvent<T>` with `nativeEvent`,
`type`, `target`, `timeStamp`, `preventDefault()`): `onPress={e => at(e.nativeEvent.locationX)}`,
`onLayout={e => width.set(e.nativeEvent.layout.width)}`, `onHoverIn` a `MouseEvent`, `onPointerMove` a `PointerEvent`.
A handler may take nothing (`onPress={() => go()}`). Pressable's `style` may be a function of its state,
`({ pressed }) => ...`. The old handlers still work: `onLayout` and `onScroll` also take an `Events.HandlerOf`, told the
host's object as it is (`e.layout`, `e.contentOffset`), and `onSubmitEditing` an `Events.TextHandler`.

The `Events` module defines these handler types. Use `Events.Handler` (`() => ...`), `Events.TextHandler` (`(text: string)`),
`Events.BoolHandler`, `Events.FloatHandler`, `Events.IntHandler` (`(index: int)`), `Events.NumberHandler`
(`(value: double)`), `Events.VectorHandler` (`(index: int, value: double)`), and `Events.HandlerOf` (`(e: any)`: drags,
the wheel and keys, `e.x`, `e.dy`, `e["key"]`); and React Native's by their events (`Events.GestureHandler`,
`Events.LayoutHandler`, `Events.PointerHandler`...). `useCallback` gives the type of the function written in it.

## Styles

- Inline: `style={{ padding: 8, backgroundColor: "#223", flexDirection: "row" }}` (camelCase or dashed; numbers are
  pixels), or a list, later ones winning: `style={[styles.card, chosen ? styles.chosen : null]}`.
- `StyleSheet.create({ card: {...}, chosen: {...} })` in a module `const`: made once, never in a render.
- Classes from `styles.json` via `cls="panel shop"`, with `:hover`, `:pressed`, `:focused`, `:disabled`
  switched by Frame — no state needed for a hover colour. `StyleSheet.absoluteFill` fills the parent.
- Tailwind (`Library/Tailwind`, as NativeWind): `className="flex-1 items-center bg-slate-900 p-4"` on every native
  component, with `hover:`, `active:`, `focus:`, `disabled:` on a Pressable (its hover, pressed and focused looks),
  `dark:`, the screens `sm:` `md:` `lg:` `xl:` `2xl:`, `landscape:`/`portrait:`, `ios:`/`android:`/`native:`. `style`
  wins over `className`; a component whose classes have screen, orientation or `dark:` variants calls `useTailwind()`
  (`Tailwind.Hooks`) to render again when those change. `tw("...")` is the same as a style object;
  `Tailwind.check(classes)` lists the classes it does not know; `Tailwind.configure({ theme: { extend: {...} } })` is
  tailwind.config.js. Use one way per UI: Tailwind classes, or `styles.json` classes with `cls`.

## Sizing and pixel density

ASL styles use CSS pixels. The host maps these units to physical pixels using the display’s scale.
For example, a 1920 × 1080 display at 125% scaling offers 1536 × 864 logical pixels.

Use flexible widths, percentages and relative positioning so the same screen works on a narrow
phone and a desktop. Try both orientations, leave room for the safe area and check that controls
are large enough to tap.

## Safe area (`React.SafeArea`)

Let the background fill the whole screen. Place controls inside `<SafeAreaView>` so a display cutout
or system gesture area stays clear of buttons and text.

```asl
import { SafeAreaView, View, Image } from React.Native;
import { SafeAreaProvider, SafeInsets, useSafeAreaInsets, useWindowDimensions } from React.SafeArea;

// The app's root
<SafeAreaProvider><NavigationContainer initial="hud">...</NavigationContainer></SafeAreaProvider>

function Inventory(): Tag
{
    return <View style={styles.screen}>                     // fills the screen: the background
        <Image source="ui/backdrop" resizeMode="cover" style={StyleSheet.absoluteFill} />
        <SafeAreaView style={styles.content}>                // everything else, out of the notch
            ...
        </SafeAreaView>
    </View>;
}
```

- **Its edges by default follow how the screen is held**: sideways (a game's usual) **left and right** — the bottom's
  home bar fades by itself in a game, so it is left out; upright **top and bottom**. `edges={["left", "right",
  "bottom"]}` asks for exactly those (`"top"`, `"right"`, `"bottom"`, `"left"`). It pads its content; turning the phone
  pads it again.
- `const insets = useSafeAreaInsets();` — `insets.top`, `right`, `bottom`, `left` (CSS px), for a part placed by
  hand (`style={{ position: "absolute", right: 16 + insets.right }}`). `const window = useWindowDimensions();` —
  `window.width`, `height`, `landscape()`: the screen in CSS pixels, to lay out by size.
- On a PC the insets are 0: nothing changes there.

## Looks while hovered, held and focused

`hoverStyle`, `pressedStyle` and `focusedStyle` (or a class's `:hover`, `:pressed`, `:focused`) **win over the
element's own `style`** — a button styled inline still lights when hovered or reached. The focused look shows only
while keys or a gamepad steer (`:focus-visible`): moving the mouse hands the UI back to the pointer (the focus hidden,
the hovered one lit). When testing a screen with a gamepad, check that focus starts on the first control,
the d-pad reaches each control, A activates it, B goes back, and a modal keeps focus inside.

## Hooks

| hook | what it gives |
|---|---|
| `const s = useState(initial);` | a `State<T>`: `s.value`, `s.set(v)`, `s.set(prev => next)` |
| `const v = useMemo(() => ..., [deps]);` | the value, worked out again when a dep changed |
| `const f = useCallback(() => ..., [deps]);` | the same function across renders (an `Events.Handler` and the like) |
| `useEffect(() => { ... });` / `useEffect(() => { ...; return () => { cleanup }; }, [deps]);` | runs after the render is on screen |
| `const r = useRef(initial);` | a `Ref<T>`: `r.value`, kept across renders, setting it renders nothing |
| `const r = useReducer(reduce, initial);` | a `Reduced<S, A>`: `r.value`, `r.dispatch(action)` |
| `const v = useContext(context);` / `Hooks.provide(context, value)` | a value given to everything under a component |
| `const part = useStore(store, s => s.part);` / `const all = useStore(store);` | a store's value, or the part a selector picks |

- **Call hooks at the top of a component, always in the same order** — never in `if`, loops or callbacks.
- **Dependencies are an array of any values**: `[]` once, `[a, b]` when any changed, none = every render.
  Numbers and text compare by value; objects, lists and functions by identity (the same object is
  unchanged — so replace an object to change it).
- `s.set(v)` with the value it already has does not render.
- An effect runs after the render is on screen. Its cleanup runs before it runs again and on unmount; a component's
  effects (and on unmount their cleanups) run in the order they are written.
- A cleanup reads state live (`s.value` is the current value): copy what it needs into a local first.

## Render lean

A component can render every frame. Keep its body to what it shows:

- **Fixed data** (a list of names, a table, styles): a module `const`, made once — never in the body.
- **Lists of rows**: map them straight in the render (`items.map(i => <Row key={...} ... />)`): the keys let the
  reconciler keep what did not change. No `useMemo` around them: it is not an optimization worth its noise.
- **Handlers**: `useCallback`. ONE handler for a whole list; each row gets its `index` (or id) as a prop and calls
  the handler with it — never one closure per row.

```asl
// WRONG: a closure per row, every render
return <View>{days.map(d => <Entry key={"day" + d} day={d} onPick={() => picked.set(d)} />)}</View>;

// RIGHT: data made once, one stable handler, the rows mapped in the render
const days = numbers(150);

function JournalPanel(): Tag
{
    const picked = useState(-1);
    const onPick = useCallback((day: int) => picked.set(day), []);
    return <ScrollView cls="journal">{days.map(d => <Entry key={"day" + d} day={d} onPick={onPick} />)}</ScrollView>;
}

function Entry(day: int, onPick: Events.IntHandler): Tag
{
    const press = useCallback(() => onPick(day), [day]);
    return <Pressable cls="entry" onPress={press}><Text>Day {day + 1}</Text></Pressable>;
}
```

## Markup

- Children lists: `{items.map(item => <Row key={item.id} item={item} />)}` — an array or a `List` is children.
  With the index: `map((item, i) => ...)`. **Always a `key` on mapped children.**
- Conditionals are expressions: `{open ? <Dialog /> : null}` — `null` renders nothing. Never build a
  `Tag` variable and patch it in an `if`.
- Text between tags: `<Text>{count} coins</Text>`; formats inside `$"..."`: `{$"{price:N0}"}`,
  `{$"{volume:P0}"}`.

## What markup is

A component tag records its supplied props in `names: string[]`, `values: any[]`, and `size: int`, accessible through
`count()`, `nameAt(i)`, `valueAt(i)`, and `get(name)`. The compiler evaluates props once in source order and captures
those values for `make()`. `children` is a prop; `key` stays in `tag.key`. As with native props, `prop` omits null values.
These values let memo compare props shallowly. `make()` renders the captured values: replacing the arrays on a copied
tag does not replace that closure's inputs. Component prop overrides in `cloneElement` need a render entry accepting
the replacement props.

A tag makes a `Tag`: its type, key, props (the values themselves — numbers, text, objects, functions) and
children. Nothing is serialized. A component's tag holds its props and renders from them, as React renders a function
component from its element's props. Each render the reconciler compares the new tags with the fibers that persist: the
same `Tag` object again (a `useMemo`'d child) is skipped outright, with everything under it; a component renders again
whenever the one above it renders, and when its own state, a store part it reads, a context whose value changed or the
locale changed; a `memo` component (`const FastRow = memo<RowRender>(Row);`) is skipped while its props are shallowly
the same. A native's props are compared shallowly (values by value, plain objects and arrays (styles) entry by entry,
functions and class objects by identity) and only what changed goes to Frame, as numbers and texts (`Commit`: create,
remove, place, set, style entry, motion, listen) — no JSON, no parsing. Handlers are props: an event names the element
and its prop (`onPress`), and the handler it has *now* runs. A tag is not its output: a component renders only when the
reconciler reaches it (`Components.expand(tag)` renders a tree built as a document).

## Motion

- `animate={{ x, y, scale, rotate, opacity, duration, spring }}` — where the view rests; it moves there
  smoothly whenever the values change (hover lift, selection, a beat).
- `enter={{ fade: true, x, y, scale, duration, delay, spring }}` / `exit={{ ... }}` — how it comes in and
  goes out (an exit plays before it is removed). Change a view's `key` to play its `enter` again.
- `animate` also takes `delay` (seconds: it starts later), `loop: true` (again and again from where it started — a
  ray turning: `{ rotate: 360, duration: 12, loop: true, easing: "linear" }` — or there and back with `reverse: true`:
  a pulse) and `easing` ("linear", "ease", "easeIn", "easeOut", "easeInOut", "backOut").
- `<Particles preset="confetti" burst={60} style={{ width: 300, height: 300 }} />` — Frame's particles in its box:
  "confetti", "burst", "sparkle", "dust", "snow", "embers", "magic", "bubbles", "sparks", "fire"; a steady stream, or
  `burst` so many at once as it appears (again when `burst` changes).

## Reanimated — animation run natively (`Reanimated`)

For what follows values frame by frame (springs, a drag, a scroll, a counter), React Native Reanimated's API: shared
values live natively and their animations step there; an animated style's function runs only when a value it read
moved, and its opacity and transforms go straight to the element's canvas item — no render, no restyle, no layout.

```asl
import { Animated, useSharedValue, useAnimatedStyle, withSpring, FadeInUp, FadeOut, LinearTransition } from Reanimated;

const x = useSharedValue(0);
const moving = useAnimatedStyle(() => ({ transform: [{ translateX: x.value }], opacity: 0.5 + x.value / 400.0 }));
<Pressable onPress={() => x.set(withSpring(x.value > 0.0 ? 0.0 : 200.0))}><View style={[styles.box, moving]} /></Pressable>
<Animated.View key={row.id} entering={FadeInUp.delay(i * 40.0)} exiting={FadeOut} layout={LinearTransition} />
```

- `sv.value` (or `get()`), `sv.value = x`, `sv.set(withTiming(...))` — Reanimated 4's get and set. A number is a
  `SharedValue`; a bool, a colour, `"45deg"`, an array or object of them a `SharedValue<T>`, each number animated
  natively (`tint.set(withTiming("#f5c542"))`, `point.set(withSpring({ x: 10.0, y: 0.0 }))`).
- `withTiming`, `withSpring` and `withDecay` (moving frame for frame as Reanimated 4's), `withSequence`, `withDelay`,
  `withRepeat`, `withClamp`, `defineAnimation`, the spring presets, callbacks (`finished`), `Easing`, `ReduceMotion`,
  `ReducedMotionConfig`, `cancelAnimation`.
- `useAnimatedStyle` (opacity and the transforms, skew and rotateX/Y too, straight to the canvas item),
  `useAnimatedProps`, `useDerivedValue`, `useAnimatedReaction`, `useFrameCallback`, `interpolate`, `interpolateColor`
  (RGB, HSV, LAB), `useAnimatedRef` with `measure`, `scrollTo`, `dispatchCommand`, `setNativeProps`,
  `useScrollViewOffset`, `useAnimatedScrollHandler`, `useEvent`, `useComposedEventHandler`, `useAnimatedKeyboard`,
  `useAnimatedSensor`, `useReducedMotion`.
- Any element takes an animated style in its `style` list; `Animated.View`, `Text`, `Image`, `ScrollView` and
  `FlatList` also take shared values right in their style (bound natively: no script a frame), `animatedProps`,
  `entering` and `exiting` (every preset of Reanimated's, `Keyframe`, `.withCallback`...), `layout` (`LinearTransition`,
  `FadingTransition`, `SequencedTransition`, `JumpingTransition`, `CurvedTransition`, `EntryExitTransition`) and
  Reanimated 4's CSS animations and transitions (`animationName: css.keyframes({...})`, `transitionProperty`...).
  `LayoutAnimationConfig` skips them for what comes or goes with it.
- ASL runs on one thread. `runOnJS` and `runOnUI` return the function they receive.
  See [Reanimated](Docs/docs/21e-reanimated.md) for the animation API.

## Drag and drop

Lift on `onDragStart`, follow with `onDrag` (a ghost `View` with `style={{ left: x, top: y }}` and
`pointerEvents: none` in its class), track the target with `onHoverIn`/`onHoverOut` on the drop targets,
drop on `onDragEnd`.

## Phrases — every text in every language (`React.Locale`)

Group translations in a JSON file for each language, such as `en.json` and `ro.json`. Use nested
objects per screen or component and read each message by its dotted path.

```json
{
  "hud": { "health": "Health", "day": "Day {{day}}" },
  "loading": { "title": "Loading", "tip": { "title": "Survivor's tip" } }
}
```

`locale.t("hud.health")`, `locale.t("hud.day", { day: 3 })`, `locale.t("loading.tip.title")`. The host supplies
the translations for each language.

```asl
import { Locale, useLocale, phrase, setLocale } from React.Locale;

function Shop(count: int): Tag
{
    const locale = useLocale();
    return <View>
        <Text>{locale.t("shop.title")}</Text>
        <Text>{locale.t("shop.items", { count: count })}</Text>   // "{{count}} items"; shop.items_one / _other
    </View>;
}
```

- `setLocale("ro")` changes the language: **every component that called `useLocale()` renders again,
  wherever it is** — a memoized parent does not stop it, each is subscribed for itself. Nothing else to do.
- `{{name}}` is filled from the arguments; with a `count`, `key_one` / `key_other` are read when present.
- A key the language lacks falls back to `fallback` ("en"), then to the key itself.
- Outside components (a store, a toast): `phrase("app.hello")`. `localeName()` is the language now.
- A text made inside a `useMemo` lists `locale` in its deps: it is a new object for each language.

## Screens (Frame's screen stack) — screens and modals

`Screens.present(name, <Component />, { layer: "screen" | "hud" | "dialog" | "sheet" | "alert", transition:
"fade" | "zoom" | "slide-up" | "slide-down" | "slide-left" | "slide-right" | "none" })`,
`Screens.dismiss(name, { transition })`, `Screens.show(name, element)` (replace what it shows),
`Screens.data(name)` (data JSON), `Screens.every(name, seconds => ...)` (every frame; null stops it).

## State outside the tree

Game state lives in a store: a `Store<T>` field of the module, one value outside every component. Anything changes it
with `store.set(next)` (or `store.change(s => next)`).

```asl
public const money = new Store<Wallet>(new Wallet(1250, 12));

function CoinChip(): Tag
{
    const coins = useStore(money, m => m.coins);   // the part it picks
    return <Text>{coins}</Text>;
}
```

- `useStore(store, s => s.part)` returns the part the selector picks, and subscribes the component: on
  every `set` the store runs each subscriber's selector again and renders only those whose part changed —
  numbers and text compared by value, objects by being the same object (as deps are). A store of the
  whole game can feed thirty panels; a coin change renders the coin chip only.
- `useStore(store)` is the whole value: renders whenever the store is set to something else.
- **Replace, don't mutate**: an object or list put back changed in place is the same object — what holds it whole
  (`useStore(store)`, or a selector picking that object or list) does not render; only a selector picking a number or
  a text out of it notices. Make a new one (`money.set(new Wallet(...))`, a new list with the item added).
- Leaving the screen unsubscribes. Never render every frame from a frame callback — set the store only
  when what is shown changed (the clock's second, not every frame).

## The older tags

`React.Html` keeps lowercase tags (`div`, `text`, `row`, `col`, `button`, `scroll`, `list`,
`model`, `slider`, `gradient`, with `onClick`, `onEnter`...). New UI uses the native components above.

## Input

- **Keyboard, mouse, touch and gamepad** drive the same UI. A `Pressable` (or `TouchableOpacity`) with an `onPress` is
  reached by the focus — Tab, the arrow keys, a gamepad's d-pad or left stick (held, it repeats) move it to the control
  that way on the screen — and confirming it (Enter, Space, a gamepad's A) presses it; Escape or B is Cancel, and closes a
  `Modal` (its `onRequestClose`). The right stick scrolls; the triggers and every button are keys too. While the person
  steers by the focus (keys, a gamepad) **whatever has the focus is ringed** — every control (a Slider, a Switch, a
  Picker, a TextInput, a Button...) and every component made of them — or looks as its `focusedStyle` says; a mouse
  press takes the ring away. The theme gives the ring its colour: `FocusRing.color(theme.brand)`
  (`React.Input`). A Slider changes with left and right (a twentieth of its range a press) and leaves up and down
  to the focus; a Picker passes the focus by until A opens it, then up and down choose, A picks and B closes.
  **Escape or B** requests a back action. Use `onCancel` on a `View` to handle it.
  `autoFocus` gives a control the focus when it is made (where a gamepad starts on a menu); `onFocus` / `onBlur`, and
  `onKeyDown` / `onKeyUp` (`e["key"]`) while it has the focus. For the whole app, `React.Input`:
  ```asl
  import { Key, useKey, isKeyHeld, useInputDevice, useGamepadConnected, Devices } from React.Input;
  useKey(Key.GamepadA, confirmPlayerOne, 1);
  useKey(Key.GamepadA, confirmPlayerTwo, 2);
  useKey(Key.GamepadY, openInventory);
  useKey(Key.I, openInventory);
  useKey(Key.Mouse4, goBack);
  useKey(Key.MouseWheelUp, zoomIn);
  const held = isKeyHeld(Key.GamepadA, 2);
  const device = useInputDevice();     // "mouse", "touch", "keyboard", "gamepad": show A/B prompts for "gamepad"
  const pad = useGamepadConnected();   // a gamepad is plugged in
  Devices.force("keyboard");           // a settings choice: held to keyboard whatever is plugged in; "auto" again to follow
  ```
  **Automatic by default**, as console games are: a gamepad connected at start, or plugged in while playing (on a PC or a
  phone), makes the UI the gamepad's at once (its prompts, the focus drawn); the last one taken out gives it back to the
  pointer (the mouse, or touch on a phone); using a device switches to it. With a device forced (`Devices.force`, read
  with `useInputMode()`) nothing plugged in or used changes it.
  Bind the numeric `Key` values in [React/InputKey.asl](Library/React/InputKey.asl). Use `Key.KpEnter` for
  the numeric keypad. Mouse buttons include `MouseLeft`, `MouseRight`, `MouseMiddle`, `Mouse4` and `Mouse5`.
  The four wheel directions are single impulses. Gamepads include both triggers and both sticks, with separate
  buttons for pressing a stick and tilting it in each direction.
  A focused control may consume a key first. The newest mounted shortcut with a callback wins for that player.
  Omitting the player binds a shared shortcut that runs when no player shortcut took it. Shared holds stay active
  until the last player releases or disconnects. Read `isKeyHeld` in a frame callback for continuous input.
  Focused `onKeyDown` and `onKeyUp` handlers receive `e["keyId"]`, a numeric ID, and `e["key"]`, a display label.
  **The screen in front has the controls**: a screen, dialog or modal put in front takes the focus — its first control,
  once laid out, unless one in it has `autoFocus` — and the arrows, a d-pad and Tab move only inside it, as Escape and its
  hotkeys are its; when it goes, the focus is back on what had it before. **A `FlatList` and a `ScrollView` are one stop**
  (`focusGroup`, the default), as a console's panels are: passing over them the d-pad goes on by; **A enters** — a list on
  the row it was on last or the first in sight, then row by row (scrolled to and built as it goes), a scroll view on its
  first control, or with nothing to select in it the d-pad scrolls it — and **B leaves** it, back on the panel (before a
  dialog behind it closes). `focusGroup={false}` puts what is in it straight in reach (a settings list). **Fast through
  a long one**: a held d-pad or stick repeats, quicker the longer it is held; the triggers (PageUp / PageDown, Home /
  End) jump a screen; right from a list's rows goes onto its scrollbar (lit in the accent), where up and down go a fiftieth
  of the list a press, the triggers to its ends, and left, A or B drop the focus on the rows there; the right stick
  scrolls, faster the longer it is held. Anything focused
  is scrolled into sight; being focused is being hovered (its `onHoverIn` / `onHoverOut`). A Foldout's header has the
  focus (A opens it, down goes into it); a Checkbox, a Switch, a RadioButton answer A; a NumberField steps with left and
  right; **A on a TextInput (any text field) with a gamepad** opens a keyboard: on a phone the phone's own (every language
  and input method it has); on Windows, macOS and Linux the engine's on-screen keyboard — Windows Phone's design, docked
  at the bottom, flat keys, the focused key in the theme's accent, drawn in the system's default font only. The d-pad over
  the keys, A types on release (held: the key's variants pop up over it, é è ê, $ € £ — left and right choose, A types,
  up, down or B close them), X deletes, Y a space, LB / RB the caret, LT shift (twice: caps lock), &123 two screens of
  symbols ({ } [ ] < > \ | ~ …, and each language's own: « » № for Russian, „ “ for German), the View button or the
  language key the next of **the system's keyboard languages** (it starts on the one in use: Latin, Cyrillic, Greek,
  Arabic, Hebrew, Hindi, Thai, Korean built into syllables, Japanese kana), Start done, B closes; the field is typed into
  as it goes. What it offers is the field's `keyboardType` (`"numeric"` a whole-number pad, `"decimal-pad"` with a point,
  `"phone-pad"`, `"email-address"`, `"url"`), a phone's own keyboard too; a NumberField asks for a number pad by itself.
  Nothing for a game to do.
  A key the focused control takes (or a `useKey` handler) has no other meaning.
- **Vector art**: `<Svg shapes={[{ d: "M4 12H20" }, { circle: [12, 12, 4] }, { rect: [2, 2, 20, 20, 4] }]} />` — paths, circles
  and rounded rectangles with `fill`, `stroke`, `strokeWidth` (`"currentColor"` the text colour), in `viewBox` units,
  drawn by Frame sharp at any size.
- **Input prompts** (`React.Prompts`):
  `<KeyCap name="E" />` a keyboard key or a mouse button (letters, digits, Space, Tab, Shift, Enter, Backspace, Esc,
  Ctrl, Alt, CapsLock, the arrows, F1..., `Mouse`, `MouseLeft` / `MouseRight` / `MouseMiddle`, `MouseWheelUp` /
  `MouseWheelDown`, `Mouse4` / `Mouse5`), `<PadButton name="A" />` a gamepad's (A B X Y, LB RB LT RT, `Dpad` and its
  arms `DpadUp`..., `LeftStick` / `RightStick` and their ways `LeftStickUp`..., L3 R3, View, Menu, Home, Share, Touchpad, the back paddles P1..P4), `<InputPrompt
  name="GamepadA" />` a key as the UI names it, `<Prompt keyboard="E" gamepad="GamepadX" />` the one for what the person
  uses now. `variant`: "dark" (the default), "light", "outline", "color" (a pad's face buttons in their colours); or
  `face`, `edge`, `labelColor`, `accent`; `size` (its height). `layout` "xbox", "playstation" (✕ ○ □ △), "nintendo" —
  by default the connected pad's, known by its maker (`useGamepadLayout()`). Each shows the input by itself: pressed
  while held, wherever the focus is. A tutorial's step: `<KeyCap name="W" latch={true} resetKey={round} />` stays done
  (ticked, in the accent) once W is pressed, until `resetKey` changes; `active={done}` sets it outright; `onPressed`
  hears each press.

## Images and fonts

- **Pixel art**. Ordinary `Image` components scale smoothly. For sharp pixel edges, import
  `PixelatedImage` from `React.PixelArt`. Both components take the same props and can share a texture.
  ```asl
  import { Image } from React.Native;
  import { PixelatedImage } from React.PixelArt;

  <Image source="ui/orbit/aurora" resizeMode="cover" style={{ width: 320, height: 180 }} />
  <PixelatedImage source="ui/atlas/check" style={{ width: 32, height: 32 }} />
  ```
  Set `"pixelated": true` inside `asset:sprite_sheet` to use nearest-neighbour sampling for every sprite on a sheet.
- **Sprite sheets**: many pictures in one texture, and beside it a JSON of the same name naming them —
  `ui/hud.png` and `ui/hud.json`:
  ```json
  { "format_version": 1, "asset:sprite_sheet": { "border_scale": 2, "sprites": [
      { "name": "panel", "rect": [0, 0, 24, 24], "border": [6, 6, 6, 6] },
      { "name": "health", "rect": [24, 0, 16, 16] } ] } }
  ```
  `rect` is x, y, width, height in the texture's pixels (y down); `border` the insets left, top, right, bottom kept as they
  are; `border_scale` how many times over borders are drawn (pixel art). A sprite is a sub-asset of its texture, after
  `::`: `<Image source="ui/hud::panel" />`. Names are one a sprite (a name given twice keeps the first, and says so).
  How a sprite with borders is drawn is the Image's: `imageType="sliced"` (the default: corners kept, edges and middle
  stretched), `"tiled"` (edges and middle repeated) or `"simple"` (whole, borders ignored). A panel behind its content:
  an absolute `Image` filling a `position: "relative"` View, the content after it.
  The host resolves image sources and decides which asset paths are available.
- **Fonts** are selected by `fontFamily`. The host registers font families and provides a fallback.

## Check a UI

From the repository root, compile every file in the `shop` directory with either toolchain.

```sh
dotnet run -c Release --project csharp/Tools/asl-run -- shop --check
cargo run --release --manifest-path rust/Cargo.toml --bin asl-run -- shop --check
```

To see the result, mount `App()` in a UI host. Check the screen at several widths with the
input devices you intend to support.
