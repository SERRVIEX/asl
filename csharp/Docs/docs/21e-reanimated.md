# Reanimated: animation run natively

`Reanimated` is React Native Reanimated 4's API (its 4.1 release): shared values, the animations that move them, styles
that follow them without a render, layout animations, CSS animations and transitions. As in Reanimated, a frame's work
does not go through React: the values and their animations live natively (Forge's `ForgeLibrary.Reanimated`) and step
there each frame; an animated style's function runs only when a value it read has moved; and what it gives reaches the
element as numbers — opacity and transforms set straight on its canvas item, with no restyle and no layout.

```asl ui
import { StyleSheet, Tag } from React;
import { Pressable } from React.Native;
import { Animated, useAnimatedStyle, useSharedValue, withSpring } from Reanimated;

const styles = StyleSheet.create({
    card: { width: 160, height: 100, borderRadius: 12, backgroundColor: "#335" }
});

function Card(): Tag
{
    const offset = useSharedValue(0);
    const lifted = useAnimatedStyle(() => ({
        opacity: 1.0 - offset.value / 400.0,
        transform: [{ translateY: -offset.value }, { rotate: $"{offset.value * 0.1}deg" }],
    }));
    return <Pressable onPress={() => offset.set(withSpring(offset.value > 0.0 ? 0.0 : 120.0))}>
        <Animated.View style={[styles.card, lifted]} />
    </Pressable>;
}

function App(): Tag
{
    return <Card />;
}
```

## Shared values

- `useSharedValue(initial)` keeps one for the component's life; `makeMutable(initial)` makes one anywhere (a store's),
  freed with `dispose()`.
- `sv.value` reads it and `sv.value = x` puts it there at once. `sv.get()` and `sv.set(...)` do the same, and `set`
  also takes an animation: `sv.set(withTiming(1))` (Reanimated 4's way).
- A number is a `SharedValue`. Anything else is a `SharedValue<T>`: a bool, a colour, a number with a unit (`"45deg"`,
  `"50%"`), an array or an object of them (`useSharedValue({ x: 0.0, y: 0.0 })`). Animated, each number in it is a native
  channel of its own (a colour four, in linear light, as Reanimated mixes them): `tint.set(withTiming("#f5c542"))`,
  `point.set(withSpring({ x: 120.0, y: 40.0 }))`. One with no numbers to move (a bool) is there at once.
- `sv.modify(v => v + 1)`, `sv.velocity()`, `sv.isAnimating()`, `sv.addListener(id, v => ...)`, `cancelAnimation(sv)`,
  `isSharedValue(x)`.

## Animations

| | |
|---|---|
| `withTiming(to, { duration, easing }, callback?)` | to `to` in `duration` ms (300) along `easing` (`Easing.inOut(Easing.quad)`) |
| `withSpring(to, config?, callback?)` | Reanimated 4's spring, moved in closed form and stopped by its energy: `stiffness`, `damping`, `mass` (900, 120, 4), or `duration` (ms; it settles in about 1.5 times that) and `dampingRatio`; `velocity` added to its own, `overshootClamping`, `energyThreshold` (6e-9), `clamp` (`{ min, max }`: damped enough that its bounces stay within) |
| `withDecay({ velocity, deceleration, clamp: [min, max], rubberBandEffect, rubberBandFactor, velocityFactor }, callback?)` | coasting to a stop (a flick), as Reanimated's |
| `withSequence(a, b, ...)` | one after another |
| `withDelay(ms, animation)` | later |
| `withRepeat(animation, times = 2, reverse = false, callback?)` | again, for ever when `times` is not above 0; there and back with `reverse` |
| `withClamp({ min, max }, animation)` | what it shows held between bounds (the animation runs on as it would) |
| `defineAnimation(start, () => ({ onStart, onFrame }))` | an animation of one's own, run in the script each frame |

- A spring or a decay moves frame for frame as Reanimated 4's does: the same numbers, the same last frame (the tests
  hold them to its formulas).
- The spring presets: `GentleSpringConfig` (the default), `SnappySpringConfig`, `WigglySpringConfig`,
  `Reanimated3DefaultSpringConfig`, and each `...WithDuration`.
- A callback hears `true` when the animation finished and `false` when something stopped it.
- `Easing` is Reanimated's: `linear`, `ease`, `quad`, `cubic`, `sin`, `circle`, `exp`, `bounce`, `poly(n)`,
  `elastic(b)`, `back(s)`, `bezier(x1, y1, x2, y2)`, `steps(n)`, and `in`, `out`, `inOut` around any of them.
- Each takes `reduceMotion`: `ReduceMotion.System` (the default) ends the animation at once when the system asks for
  less motion; `<ReducedMotionConfig mode={ReduceMotion.Never}>` overrides the system for everything under it.
  `useReducedMotion()` says what the system asks.

```asl ui
import { Tag } from React;
import { useEffect } from React.Hooks;
import { Text } from React.Native;
import { Animated, Easing, Extrapolation, cancelAnimation, interpolate, interpolateColor, useAnimatedStyle,
    useDerivedValue, useSharedValue, withDelay, withRepeat, withSequence, withTiming } from Reanimated;

function Beacon(): Tag
{
    const t = useSharedValue(0);
    useEffect(() => {
        t.set(withDelay(200, withRepeat(withSequence(
            withTiming(1, { duration: 600, easing: Easing.out(Easing.quad) }),
            withTiming(0, { duration: 600 })
        ), 0)));                                                  // 0: for ever
        return () => cancelAnimation(t);
    }, []);

    const size = useDerivedValue(() => 40.0 + t.value * 20.0);
    const look = useAnimatedStyle(() => ({
        width: size.value,
        height: size.value,
        opacity: interpolate(t.value, [0, 1], [0.4, 1], Extrapolation.CLAMP),
        backgroundColor: interpolateColor(t.value, [0, 1], ["#222", "#f5c542"]),
    }));
    return <Animated.View style={look}><Text>!</Text></Animated.View>;
}

function App(): Tag
{
    return <Beacon />;
}
```

## Styles and props that follow

- `useAnimatedStyle(() => ({ ... }))` gives a style to put in any element's `style` list. `opacity`, and the
  transforms `translateX`, `translateY`, `scale`, `scaleX`, `scaleY`, `rotate`, `skewX`, `skewY`, `rotateX` and
  `rotateY`, go straight to the canvas item (angles `"45deg"`, `"0.5rad"` or degrees; `rotateX` and `rotateY` drawn
  flat, the element narrowing with the cosine). Anything else (`width`, `backgroundColor`) is a style entry, which
  restyles the element.
- A shared value can go right in an Animated component's style: `<Animated.View style={{ opacity: fade,
  transform: [{ scale: grow }] }} />`. A number in opacity or a transform is bound to the element: the host reads the
  native value every frame and no script runs at all — the fastest way to animate. Another entry (`width: w`,
  `backgroundColor: tint`) is read by an animated style.
- `useAnimatedProps(() => ({ text: ... }))` makes props that follow, for an Animated component's `animatedProps`.
- `useDerivedValue(() => a.value * 2.0)` gives a value made from others (any kind). `useAnimatedReaction(prepare,
  react)` runs `react(now, before)` when what `prepare` gives changes. `useFrameCallback(frame => ...)` runs every frame.
  `startMapper(fn)` and `stopMapper(id)` do what they are made of by hand.
- `interpolate(value, [0, 100], [1, 0], Extrapolation.CLAMP)` maps one range to another (`EXTEND`, `CLAMP`,
  `IDENTITY`, or `{ extrapolateLeft, extrapolateRight }`). `interpolateColor(value, [0, 1], ["#222", "#f5c542"])`
  mixes colours as Reanimated does: `"RGB"` in linear light (`{ gamma: 2.2 }`), `"HSV"` the short way round the hue,
  `"LAB"` (OKLab); `"transparent"` keeps its neighbour's colour. `clamp(value, min, max)`, `isColor`, `processColor`,
  `convertToRGBA`.
- One thread: `runOnJS(fn)`, `runOnUI(fn)`, `runOnRuntime`, `executeOnUIRuntimeSync` give the function back.

## Components

`Animated.View`, `Animated.Text`, `Animated.Image`, `Animated.ScrollView` and `Animated.FlatList` take what React
Native's do, and `entering`, `exiting`, `layout`, `animatedProps` and `ref`. `createAnimatedComponent(C)` gives `C`
back: any element takes animated styles. `Animated.FlatList`'s `itemLayoutAnimation` moves its rows; its rows are drawn,
not mounted, so they have no entering or exiting animations.

## Entering, exiting and layout

Every preset of Reanimated's, with its own values: `FadeIn`/`Out` (`Up`, `Down`, `Left`, `Right`), `SlideIn`/`Out`
(`Left`, `Right`, `Up`, `Down`: from the window's edge), `ZoomIn`/`Out` (`Rotate`, `Left`, `Right`, `Up`, `Down`,
`EasyUp`, `EasyDown`), `BounceIn`/`Out` (and the four directions), `FlipIn`/`Out` (`XUp`, `XDown`, `YLeft`, `YRight`,
`EasyX`, `EasyY`), `LightSpeedIn`/`Out` (`Left`, `Right`), `StretchIn`/`Out` (`X`, `Y`), `PinwheelIn`/`Out`,
`RollIn`/`Out` (`Left`, `Right`), `RotateIn`/`Out` (`DownLeft`, `DownRight`, `UpLeft`, `UpRight`).

- Modifiers: `.duration(ms)`, `.delay(ms)`, `.randomDelay()`, `.springify(duration?)`, `.damping()`, `.dampingRatio()`,
  `.stiffness()`, `.mass()`, `.overshootClamping()`, `.energyThreshold()`, `.easing(e)`, `.rotate("0.3")`,
  `.withInitialValues({ opacity, transform })`, `.withCallback(finished => ...)`, `.reduceMotion(r)`.
- Each plays natively: per value a start and an animation of Reanimated's engine, stepped by the host; numbers from the
  window, the element's box or the move are worked out as it starts.
- `new Keyframe({ from: {...}, "45": { ..., easing }, to: {...} }).duration(ms)` — keyframes of opacity and transforms.
- A view going out leaves the layout at once and plays its exit where it was, while the views after it move into its
  place.
- `layout={LinearTransition}` (`Layout`; springified too), `FadingTransition`, `SequencedTransition` (`.reverse()`),
  `JumpingTransition`, `CurvedTransition` (`.easingX`, `.easingY`), `EntryExitTransition` (`.entering(a)`,
  `.exiting(b)`), `combineTransition(exiting, entering)`.
- `<LayoutAnimationConfig skipEntering skipExiting>`: the Animated components under it do not animate in as they come
  with it, nor out as they go with it; those that come or go on their own do. `enableLayoutAnimations(false)` turns
  them off for the app.

```asl ui
import { Tag } from React;
import { useState } from React.Hooks;
import { Button, Text, View } from React.Native;
import { Animated, FadeIn, FadeOutLeft, LinearTransition, ZoomIn } from Reanimated;

function App(): Tag
{
    const items = useState([1, 2, 3]);
    const next = useState(4);
    const add = () => {
        items.set(list => [...list, next.value]);
        next.set(n => n + 1);
    };
    return <View>
        <Button title="Add" onPress={add} />
        {items.value.map(i => <Animated.View key={i}
            entering={i % 2 == 0 ? ZoomIn.springify() : FadeIn.duration(400).delay(50)}
            exiting={FadeOutLeft}
            layout={LinearTransition}>
            <Text onPress={() => items.set(list => list.filter(x => x != i))}>Item {i}</Text>
        </Animated.View>)}
    </View>;
}
```

## CSS animations and transitions (Reanimated 4)

In an Animated component's style:

```asl ui
import { Tag } from React;
import { useState } from React.Hooks;
import { Pressable, Text } from React.Native;
import { Animated, css } from Reanimated;

const pulse = css.keyframes({
    from: { opacity: 1.0 },
    "50%": { opacity: 0.4, transform: [{ scale: 0.8 }] },
    to: { opacity: 1.0 }
});

function App(): Tag
{
    const open = useState(false);
    return <Pressable onPress={() => open.set(o => !o)}>
        <Animated.View style={{ animationName: pulse, animationDuration: "1.2s", animationIterationCount: "infinite" }}>
            <Text>Live</Text>
        </Animated.View>
        <Animated.View style={{ width: open.value ? 240 : 80, height: 20, backgroundColor: "#4a8",
            transitionProperty: "width", transitionDuration: 300 }} />
    </Pressable>;
}
```

- Animations: `animationName` (keyframes, or `css.keyframes`, or a list), `animationDuration`, `animationDelay`,
  `animationTimingFunction`, `animationIterationCount` (`"infinite"`), `animationDirection` (`normal`, `reverse`,
  `alternate`, `alternate-reverse`), `animationFillMode` (`none`, `forwards`, `backwards`, `both`),
  `animationPlayState` (`running`, `paused`). A keyframe's `animationTimingFunction` is its segment's.
- Transitions: `transitionProperty` (`"all"`, a name or a list), `transitionDuration`, `transitionDelay`,
  `transitionTimingFunction`, or the shorthand `transition: "width 300ms ease-in, opacity 1s"`.
- Timing functions: `"ease"`, `"linear"`, `"ease-in"`, `"ease-out"`, `"ease-in-out"`, `"step-start"`, `"step-end"`,
  `cubicBezier(...)`, `steps(n, "jump-start" | "jump-end" | "jump-none" | "jump-both")`, `linear(0, [0.25, 75], 1)`,
  or any `Easing`.
- Numbers, colours, numbers with units and transforms move; anything else changes half way, as CSS's discrete values.

## Sensors, events, refs

- `useAnimatedSensor(SensorType.GRAVITY)`: `ACCELEROMETER`, `GYROSCOPE`, `GRAVITY`, `MAGNETIC_FIELD`, `ROTATION`
  (Expo's sensors, in Reanimated's units) — `sensor.value` a `Value3D` or `ValueRotation`; `isAvailable`, `unregister()`.
- `useAnimatedScrollHandler(e => { y.value = e.contentOffset.y; })` (or `{ onScroll }`), `useEvent(handler)`,
  `useHandler(handlers, deps)`, `useComposedEventHandler([a, b])`.
- `ref={useAnimatedRef()}`: `measure(ref)` (`x`, `y`, `width`, `height`, `pageX`, `pageY`), `scrollTo(ref, x, y,
  animated)`, `dispatchCommand(ref, "scrollTo" | "scrollToEnd", args)`, `setNativeProps(ref, { style })`,
  `getRelativeCoords(ref, x, y)`, `useScrollViewOffset(ref)` (`useScrollOffset`).
- `useAnimatedKeyboard()`: the keyboard's `height` and `state` (`KeyboardState`).
- `<PerformanceMonitor />` shows frames a second. Tests: `advanceAnimationByTime(ms)`, `advanceAnimationByFrame(n)`,
  `getAnimatedStyle(style)`.

## Measuring animation performance

Use `PerformanceMonitor` to watch frame rate on your target hardware. To compare implementations,
keep the scene and animation duration fixed. Try a shared value bound directly in a style, then
`useAnimatedStyle`. Use component state for changes that need a new render.

## Differences from Reanimated

- One thread: a worklet is a function, and the runtime functions give it back.
- `measure` knows where a view is from its first layout on (null before), as its layout events tell.
- Layout transitions move the view; its size (width and height) is not animated.
- `rotateX`, `rotateY` and `perspective` are drawn flat (the element narrows with the cosine; no perspective).
- `getViewProp`, `setGestureState` (gestures are the components' here) and the screen transitions of
  react-native-screens are not there.
