# React and React Native

ASL's UI library follows React and React Native one to one: the same hooks with the same rules and the same order of
effects, the same element API, and React Native's components and APIs. Each was checked against React's and React
Native's own source.

Hooks come from `React.Hooks`. Components and React Native's APIs come from `React.Native`, as they come
from `react-native`.

> **Note:** Hooks that React gives as an array give an object: `useState` gives a `State<T>` (`count.value`,
> `count.set(5)`) where React gives `[count, setCount]`. Write `const count = useState(0);`, not
> `const [count, setCount] = useState(0);`.

## Hooks

<!-- keywords: useState, useEffect, useMemo, useCallback, useRef, useContext, useReducer, useLayoutEffect, useTransition, useId, useStore, hooks -->

| Hook | Gives |
|---|---|
| `useState(initial)` | `s.value`, `s.set(v)`, `s.set(prev => next)` |
| `useReducer(reduce, initial)` | `r.value`, `r.dispatch(action)` |
| `useRef(initial)` | `r.value`, kept across renders |
| `useMemo(() => ..., deps)` | the value, worked out again when a dependency changed |
| `useCallback(fn, deps)` | the same function across renders |
| `useEffect(fn, deps?)` | after the render is on screen; a returned function cleans up |
| `useLayoutEffect(fn, deps?)` | the same, before the passive effects: for measuring and fixing layout |
| `useInsertionEffect(fn, deps?)` | before the layout effects: for putting styles in place |
| `useContext(context)` / `use(context)` | the nearest provided value; `use` may be called inside an `if` |
| `useImperativeHandle(ref, create, deps?)` | what a parent's ref sees of this component |
| `useId()` | an id of this component, stable across renders |
| `useSyncExternalStore(subscribe, getSnapshot)` | a value kept outside React, rendered again when it changes |
| `useTransition()` | `t.isPending`, `t.start(work)`: the pending render first, the work in the next frame |
| `useDeferredValue(value, initial?)` | a value that may lag a frame behind |
| `useOptimistic(state, update?)` | `o.value`, `o.add(action)`: shown at once, replaced when the real state arrives |
| `useActionState(action, initial)` | `a.value`, `a.isPending`, `a.dispatch(payload)`; async actions run one after another |
| `useEffectEvent(fn)` | a function an effect calls that always sees this render's values |
| `useDebugValue(value)` | a label for developer tools |
| `useStore(store, pick?)` | a store's value, or the part a selector picks |

### When effects run

As React runs them:

1. **Phases.** After each commit, insertion effects run first, then layout effects, then passive effects
   (`useEffect`). Within a phase, every cleanup runs before any new body.
2. **Mounting and updating.** Children's effects run before their parent's.
3. **Unmounting.** The parent's cleanups run before its children's. Every insertion and layout cleanup in the removed
   subtree runs first, then every passive one.

```asl ui
import { Tag } from React;
import { useEffect, useLayoutEffect, useState } from React.Hooks;
import { Button, Text, View } from React.Native;
import { Debug } from System.Diagnostics;

function Row(n: int): Tag
{
    useEffect(() => {
        Debug.log("row " + n);
        return () => Debug.log("row cleanup " + n);
    }, [n]);
    return <Text>Row {n}</Text>;
}

function Panel(n: int): Tag
{
    useLayoutEffect(() => {
        Debug.log("panel layout " + n);          // before every passive effect
        return () => Debug.log("panel layout cleanup " + n);
    }, [n]);
    useEffect(() => {
        Debug.log("panel " + n);                 // after Row's: children first
        return () => Debug.log("panel cleanup " + n);
    }, [n]);
    return <View><Row n={n} /></View>;
}

function App(): Tag
{
    const n = useState(0);
    return <View>
        <Panel n={n.value} />
        <Button title="Next" onPress={() => n.set(v => v + 1)} />
    </View>;
}
```

Mounted, it logs `panel layout 0`, `row 0`, `panel 0`. After a press: `panel layout cleanup 0`, `panel layout 1`, then
`row cleanup 0`, `panel cleanup 0`, `row 1`, `panel 1`.

## The element API

```asl ui
import { Children, Fragment, StrictMode, Tag, cloneElement, createElement, isValidElement } from React;
import { Hooks, createContext, startTransition, useContext, useState } from React.Hooks;
import { Text, View } from React.Native;

const themeContext = createContext<string>("light");

function Item({ children }: { children?: any[] }): Tag
{
    const theme = useContext(themeContext);
    return <View cls={"item " + theme}>{children}</View>;
}

function List({ children }: { children?: any[] }): Tag
{
    return <View>
        <Text>{Children.count(children)} items</Text>
        {Children.map(children, (child, i) => <Item>{child}</Item>)}
    </View>;
}

function App(): Tag
{
    const page = useState(0);
    const title = <Text cls="title">Bag</Text>;
    const chosen = cloneElement(title, { cls: "title chosen" });
    const made = createElement("view", { cls: "row" }, <Text>made</Text>);
    Hooks.provide(themeContext, "dark");        // for everything under App
    return <StrictMode>
        <View>
            {isValidElement(chosen) ? chosen : null}
            <List>
                <Text>Sword</Text>
                <Text>Shield</Text>
            </List>
            {made}
            <Fragment key="tail"><Text>Page {page.value}</Text></Fragment>
            <Text onPress={() => startTransition(() => page.set(p => p + 1))}>Next</Text>
        </View>
    </StrictMode>;
}
```

- `Children.map(children, f)` keys each as React does (`.0`, `.$key`); `Children.count` counts empty nodes too;
  `Children.toArray` flattens and leaves empty ones out; `Children.only` gives the one element, or throws.
- `cloneElement(tag, props)` is the tag with props changed; `createElement(type, props, ...children)` is markup
  written as a call.
- `createContext<T>(fallback)` makes a context; `Hooks.provide(context, value)`, in a render, gives a value to
  everything under that component, and `useContext(context)` reads the nearest one, else the fallback.
- `startTransition(work)` runs `work` with its renders as a transition.

`<Fragment key="a">...</Fragment>` and `<StrictMode>` hold their children as they are.

### memo

```asl ui
import { Tag, memo } from React;
import { useState } from React.Hooks;
import { Button, Text, View } from React.Native;

type PriceRender = (amount: int, label: string) => Tag;

function Price(amount: int, label: string): Tag
{
    return <Text>{label}: {amount}</Text>;
}

const FastPrice: PriceRender = memo<PriceRender>(Price);
const Coarse: PriceRender = memo<PriceRender>(Price, (previous, next) => previous.get("amount") == next.get("amount"));

function App(): Tag
{
    const ticks = useState(0);
    return <View>
        <FastPrice amount={5} label="Sword" />
        <Coarse amount={ticks.value / 10} label="Tens" />
        <Button title="Tick" onPress={() => ticks.set(t => t + 1)} />
    </View>;
}
```

`FastPrice` is not rendered again while `amount` and `label` are the same: `memo` compares the props shallowly
(`Object.is` each) and skips the render when they are. A comparer of your own says when two sets of props are equal. Its own
state, a store part it reads, or a context whose value changed still render it. `cloneElement` gives a component new
props, and it renders with them. `Components.expand(tag)` renders a tree built as a document (components without hooks),
as React's `renderToStaticMarkup` does.

## Device APIs

```asl ui
import { Tag } from React;
import { useEffect, useState } from React.Hooks;
import { AppState, Appearance, Dimensions, PixelRatio, Platform, Text, View, useColorScheme } from React.Native;

function App(): Tag
{
    const scheme = useColorScheme();                       // "light" or "dark"
    const state = useState("active");
    useEffect(() => {
        const sub = AppState.addEventListener("change", s => state.set(s));   // "active", "inactive", "background"
        return () => sub.remove();
    }, []);

    const window = Dimensions.get("window");               // "screen": the whole display
    const pad = Platform.select<int>({ ios: 12, android: 16, default: 14 });
    return <View style={{ padding: pad }}>
        <Text>{Platform.OS} {Platform.constants.osVersion}, a {Platform.constants.interfaceIdiom}</Text>
        <Text>{window.width} x {window.height} at {PixelRatio.get()}x, text {PixelRatio.getFontScale()}x</Text>
        <Text>{scheme}, {state.value}</Text>
        <Text onPress={() => Appearance.setColorScheme("dark")}>Dark</Text>
    </View>;
}
```

- `Platform.OS` is `"ios"`, `"android"`, `"windows"`, `"macos"`, `"linux"` or `"web"`; `Platform.constants` has
  `model` (`"iPhone17,1"`), `systemName`, `osVersion` and `interfaceIdiom` (`"phone"`, `"pad"`, `"tv"`, `"desktop"`).
- `PixelRatio.roundToNearestPixel(10.3)` rounds a size to the display's pixels.
- `Appearance.setColorScheme("unspecified")` follows the system again.

The host supplies the platform, display scale, safe area, appearance, app state and locale.
Use `systemLocale()` from `React.Locale` for the system language.

## Components

The host draws the following components.

- **Native:** `View`, `Text`, `Image`, `ScrollView`, `FlatList`, `TextInput`, `Pressable`, `TouchableOpacity`, `Button`,
  `Switch`, `Modal` and `SafeAreaView`. See [UI in ASL](#ui-in-asl).
- **Built on those:**
  - `ActivityIndicator`: `size` is `"small"` (20), `"large"` (36) or a number, plus `color`, `animating` and
    `hidesWhenStopped`.
  - `ImageBackground`: a picture behind its children.
  - `TouchableHighlight`: an underlay colour while held, the content dimmed to `activeOpacity`.
  - `TouchableWithoutFeedback`
  - `SectionList`: sections, headers, footers, separators and keys, as React Native's.
  - `RefreshControl`
  - `KeyboardAvoidingView`: `behavior` is `"padding"`, `"height"` or `"position"`.
  - `StatusBar.Bar`: the `<StatusBar>` component, named so while a class and a function cannot share a name.

```asl ui
import { Tag } from React;
import { useState } from React.Hooks;
import { ActivityIndicator, RefreshControl, SectionList, Text, View } from React.Native;

const sections: any[] = [{ title: "Fruit", data: ["apple", "pear"] }, { title: "Veg", data: ["leek"] }];

function App(): Tag
{
    const refreshing = useState(false);
    return <View style={{ flex: 1 }}>
        <ActivityIndicator size="large" color="#ff5370" animating={refreshing.value} />
        <SectionList
            sections={sections}
            renderItem={info => <Text>{info.item}</Text>}
            renderSectionHeader={info => <Text cls="header">{info.section.title}</Text>}
            ItemSeparatorComponent={() => <View style={{ height: 1 }} />}
            refreshControl={<RefreshControl refreshing={refreshing.value} onRefresh={() => refreshing.set(true)} />} />
    </View>;
}
```

## APIs

```asl ui
import { StyleSheet, Tag } from React;
import { useEffect, useState } from React.Hooks;
import { AccessibilityInfo, Alert, BackHandler, Button, Clipboard, Keyboard, Linking, StatusBar, Text, Vibration, View } from React.Native;
import { Promise } from System;

async function paste(into: (text: string) => void): Promise<void>
{
    into(await Clipboard.getString());
}

function App(): Tag
{
    const note = useState("");
    useEffect(() => {
        const back = BackHandler.addEventListener("hardwareBackPress", () => { note.set("back"); return true; });
        const shown = Keyboard.addListener("keyboardDidShow", e => note.set("keyboard " + e.endCoordinates.height));
        return () => { back.remove(); shown.remove(); };
    }, []);

    const remove = () => {
        note.set("deleted");
        AccessibilityInfo.announceForAccessibility("Deleted");   // the system's voice, while a screen reader is on
    };
    return <View style={{ borderBottomWidth: StyleSheet.hairlineWidth }}>
        <Text>{note.value}</Text>
        <Button title="Delete" onPress={() => Alert.alert("Delete?", "It cannot be undone.", [
            { text: "Cancel", style: "cancel" },
            { text: "Delete", style: "destructive", onPress: remove }
        ])} />
        <Button title="Site" onPress={() => Linking.openURL("https://example.com")} />
        <Button title="Buzz" onPress={() => Vibration.vibrate([0, 200, 100, 200], false)} />
        <Button title="Copy" onPress={() => Clipboard.setString("copied")} />
        <Button title="Paste" onPress={() => paste(t => note.set(t))} />
        <Button title="Full screen" onPress={() => { Keyboard.dismiss(); StatusBar.setHidden(true); }} />
    </View>;
}
```

- `BackHandler`'s `hardwareBackPress` is Android's back, Escape, or a gamepad's B; returning `true` says it was
  handled.
- `Linking.openURL` takes `http`, `https`, `mailto` and `tel`. `Vibration.vibrate(400)` takes a length too.
- `AccessibilityInfo.isScreenReaderEnabled()` gives a promise; `addEventListener("reduceMotionChanged", on => ...)`
  hears a setting change.
- `StyleSheet.flatten([a, b])` merges styles into one; `StyleSheet.hairlineWidth` is the thinnest line.

- **`PanResponder.create({ ... })`** gives `panHandlers` for a View's drag events. Its handlers get
  `(event, gestureState)`, with `dx`, `dy`, `moveX`, `moveY`, `x0`, `y0`, `vx` and `vy` as React Native's.
- **Platform services** depend on the host. Check the host’s support for sharing, opening settings,
  accessibility announcements, the status bar and layout animations before relying on them.

## Animated

React Native's `Animated`, as its JavaScript driver runs it, with the same numbers:

```asl ui
import { Tag } from React;
import { useEffect } from React.Hooks;
import { Animated, Easing, Text, useAnimatedValue } from React.Native;

function FadeIn({ children }: { children?: any[] }): Tag
{
    const opacity = useAnimatedValue(0);
    useEffect(() => {
        Animated.timing(opacity, { toValue: 1, duration: 300, easing: Easing.out(Easing.cubic) }).start();
    }, []);
    const lift = opacity.interpolate({ inputRange: [0, 1], outputRange: [20, 0] });
    return <Animated.View style={{ opacity: opacity, transform: [{ translateY: lift }] }}>{children}</Animated.View>;
}

function Pulse(): Tag
{
    const scale = useAnimatedValue(1);
    useEffect(() => {
        const beat = Animated.loop(Animated.sequence([
            Animated.spring(scale, { toValue: 1.2, friction: 3 }),
            Animated.timing(scale, { toValue: 1, duration: 200 })
        ]));
        beat.start();
        return () => beat.stop();
    }, []);
    return <Animated.View style={{ transform: [{ scale: scale }] }}><Text>♥</Text></Animated.View>;
}

function App(): Tag
{
    return <FadeIn><Pulse /></FadeIn>;
}
```

- **Values:** `new Animated.Value(0)` and `new Animated.ValueXY({ x, y })`, with `setValue`, `setOffset`,
  `flattenOffset`, `addListener`, `stopAnimation` and `resetAnimation`.
- **`interpolate`:** numbers, text with numbers in it (`"0deg"` to `"360deg"`) and colours; extrapolation
  `"extend"`, `"clamp"` or `"identity"`, and an easing.
- **Animations:**
  - `timing`: `duration` 500 and `easing` `inOut(ease)` by default, plus `delay`.
  - `spring`: stiffness/damping/mass, tension/friction, or bounciness/speed.
  - `decay`
- **Composition:** `sequence`, `parallel`, `stagger`, `delay` and `loop` (`{ iterations, resetBeforeIteration }`).
  Each has `start(callback)`, `stop()` and `reset()`.
- **Nodes:** `Animated.add`, `subtract`, `multiply`, `divide`, `modulo`, `diffClamp`, and `Animated.event([{ y: scrollY }])`.
- **Components:** `Animated.View`, `Text`, `Image` and `ScrollView`, plus `useAnimatedValue` and `useAnimatedProps`.
  While a value moves, only the components that use it render again.
- **`Easing`:** `linear`, `ease`, `quad`, `cubic`, `poly`, `sin`, `circle`, `exp`, `elastic`, `back`, `bounce`,
  `bezier`, `in`, `out` and `inOut`. They run natively, as `Math` does.
