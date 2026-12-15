// Reanimated's hooks: shared values that live as long as the component (useSharedValue), styles and props that follow
// them with no render (useAnimatedStyle, useAnimatedProps), values made from others (useDerivedValue), reactions,
// frame callbacks, reduced motion, and scroll handlers.
module Reanimated
{
    import { Surface, Commit, LiveStyle, Events } from React;
    import { useRef, useEffect, useStore } from React.Hooks;
    import { AccessibilityInfo, Keyboard } from React.Native;
    import { List, Map } from System.Collections;
    import { Math } from System;

    // An element an animated style or props is on
    class Target
    {
        public surface: Surface;
        public id: int;

        public Target(surface: Surface, id: int) { self.surface = surface; self.id = id; }
    }

    /**
     * What useAnimatedStyle gives (and useAnimatedProps): put it in a `style` list (`style={[styles.box, animated]}`);
     * its function runs again when a shared value it read moves, and only what changed goes to the element —
     * opacity and transforms straight to its canvas item, anything else as a style entry.
     */
    public class AnimatedStyle extends LiveStyle
    {
        private worklet: () => any;
        private props: bool;
        private mapper: Mapper;
        private targets: List<Target> = new List<Target>();
        private channels: double[] = AnimatedStyle.unset();
        private spare: double[] = AnimatedStyle.unset();
        private entries: Map<string, any> = new Map<string, any>();
        private spareEntries: Map<string, any> = new Map<string, any>();
        private deps: any[] = null;

        /**
         * @param worklet Gives the style (or the props).
         * @param props Whether it gives props rather than a style.
         */
        public AnimatedStyle(worklet: () => any, props: bool)
        {
            self.worklet = worklet;
            self.props = props;
            self.mapper = new Mapper(() => { self.update(); });
            self.mapper.run();
        }

        private static function unset(): double[]
        {
            const made = new double[Commit.channels];
            for (let i = 0; i < Commit.channels; i++) { made[i] = double.NaN; }
            return made;
        }

        /**
         * The function of a later render: run again when its deps changed (every render when it has none). Not for apps.
         *
         * @param worklet The function now.
         * @param deps What it depends on, or null.
         */
        public function replace(worklet: () => any, deps: any[])
        {
            self.worklet = worklet;
            if (deps != null && self.deps != null && Commit.same(deps, self.deps)) { return; }
            self.deps = deps;
            self.mapper.run();
        }

        /** Its component is gone: it runs no more. Not for apps. */
        public function dispose()
        {
            self.mapper.dispose();
            self.targets.clear();
        }

        // Runs the function, and tells each element what changed
        private function update()
        {
            const style = self.worklet();
            const next = self.spare;
            for (let i = 0; i < Commit.channels; i++) { next[i] = double.NaN; }
            const nextEntries = self.spareEntries;
            nextEntries.clear();
            if (style != null) { AnimatedStyle.flatten(style, self.props, next, nextEntries); }

            if (self.targets.count() > 0)
            {
                for (let c = 0; c < Commit.channels; c++)
                {
                    if (AnimatedStyle.same(self.channels[c], next[c])) { continue; }
                    foreach (const target in self.targets) { target.surface.commits().animated(target.id, c, next[c]); }
                }
                foreach (const key in self.entries.keys())
                {
                    if (!nextEntries.has(key)) { self.send(key, null); }
                }
                foreach (const key in nextEntries.keys())
                {
                    const value = nextEntries.get(key);
                    if (self.entries.has(key) && Commit.same(self.entries.get(key), value)) { continue; }
                    self.send(key, value);
                }
            }

            self.spare = self.channels;
            self.channels = next;
            self.spareEntries = self.entries;
            self.entries = nextEntries;
        }

        private function send(key: string, value)
        {
            foreach (const target in self.targets) { self.sendTo(target, key, value); }
        }

        private function sendTo(target: Target, key: string, value)
        {
            const commit = target.surface.commits();
            if (self.props) { commit.propEntry(target.id, key == "text" ? "value" : key, value); }
            else { commit.styleEntry(target.id, key, value); }
        }

        private static function same(a: double, b: double): bool { return a == b || (double.isNaN(a) && double.isNaN(b)); }

        /**
         * What it gives now, as a style: its other entries, its opacity and its transforms (numbers; angles in degrees).
         *
         * @returns The style.
         */
        public function current(): any
        {
            const made: any = {};
            foreach (const key in self.entries.keys()) { made[key] = self.entries.get(key); }
            const names = ["opacity", "translateX", "translateY", "scale", "scaleX", "scaleY", "rotate", "skewX", "skewY", "rotateX", "rotateY"];
            const transforms = new List<any>();
            for (let c = 0; c < Commit.channels; c++)
            {
                if (double.isNaN(self.channels[c])) { continue; }
                if (c == Commit.opacity) { made.opacity = self.channels[c]; continue; }
                const one: any = {};
                one[names[c]] = self.channels[c];
                transforms.add(one);
            }
            if (transforms.count() > 0) { made.transform = transforms.toArray(); }
            return made;
        }

        /**
         * An element took it: all it says now goes there.
         *
         * @param surface The element's surface.
         * @param id The element.
         */
        public override function attach(surface: Surface, id: int)
        {
            const target = new Target(surface, id);
            self.targets.add(target);
            const commit = surface.commits();
            for (let c = 0; c < Commit.channels; c++) { if (!double.isNaN(self.channels[c])) { commit.animated(id, c, self.channels[c]); } }
            foreach (const key in self.entries.keys()) { self.sendTo(target, key, self.entries.get(key)); }
        }

        /**
         * The element let it go: what it set is taken back (unless the element is gone).
         *
         * @param surface The element's surface.
         * @param id The element.
         * @param gone Whether the element is gone.
         */
        public override function detach(surface: Surface, id: int, gone: bool)
        {
            for (let i = self.targets.count() - 1; i >= 0; i--)
            {
                const target = self.targets.get(i);
                if (target.id != id || target.surface != surface) { continue; }
                self.targets.removeAt(i);
                if (gone) { continue; }
                const commit = surface.commits();
                for (let c = 0; c < Commit.channels; c++) { if (!double.isNaN(self.channels[c])) { commit.animated(id, c, double.NaN); } }
                foreach (const key in self.entries.keys()) { self.sendTo(target, key, null); }
            }
        }

        // A style's entries: opacity and the transforms Reanimated moves as numbers, the rest as entries
        private static function flatten(style: any, props: bool, channels: double[], entries: Map<string, any>)
        {
            if (style is any[] list)
            {
                foreach (const one in list) { if (one != null) { AnimatedStyle.flatten(one, props, channels, entries); } }
                return;
            }
            foreach (const key in Object.keys(style))
            {
                const value = style[key];
                if (!props && key == "opacity" && value != null)
                {
                    channels[Commit.opacity] = AnimatedStyle.number(value);
                    continue;
                }
                if (!props && key == "transform" && value is any[] transforms)
                {
                    foreach (const transform in transforms)
                    {
                        if (transform == null) { continue; }
                        foreach (const name in Object.keys(transform))
                        {
                            const channel = AnimatedStyle.channelOf(name);
                            if (channel >= 0) { channels[channel] = AnimatedStyle.number(transform[name]); }
                        }
                    }
                    continue;
                }
                entries.set(key, value);
            }
        }

        private static function channelOf(name: string): int
        {
            const channel = Commit.channelOf(name);
            return channel == Commit.opacity ? -1 : channel;
        }

        // A number, or an angle as text ("45deg", "0.5rad", "0.25turn") in degrees
        private static function number(value: any): double
        {
            if (value is string text)
            {
                if (text.endsWith("deg")) { return double.parse(text.substring(0, text.length - 3)); }
                if (text.endsWith("rad")) { return double.parse(text.substring(0, text.length - 3)) * 180.0 / Math.PI(); }
                if (text.endsWith("turn")) { return double.parse(text.substring(0, text.length - 4)) * 360.0; }
                return double.parse(text);
            }
            const made: double = value;
            return made;
        }
    }

    /** What useAnimatedProps gives: put it in an Animated component's `animatedProps`. */
    public type AnimatedProps = AnimatedStyle;

    /**
     * A shared value for the life of the component (freed when it unmounts).
     *
     * @param initial Where it starts.
     * @returns The value, the same one every render.
     * @example
     * const offset = useSharedValue(0);
     */
    public function useSharedValue(initial: double): SharedValue
    {
        const kept = useRef<SharedValue>(null);
        if (kept.value == null) { kept.value = new SharedValue(initial); }
        useEffect(() => {
            const made = kept.value;
            return () => { made.dispose(); };
        }, []);
        return kept.value;
    }

    /**
     * A shared value of any kind for the life of the component: a bool, a colour, an array or object of numbers.
     *
     * @param initial Where it starts.
     * @returns The value, the same one every render.
     * @example
     * const pressed = useSharedValue(false);
     * const point = useSharedValue({ x: 0.0, y: 0.0 });
     */
    public function useSharedValue<T>(initial: T): SharedValue<T>
    {
        const kept = useRef<SharedValue<T>>(null);
        if (kept.value == null) { kept.value = new SharedValue<T>(initial); }
        useEffect(() => {
            const made = kept.value;
            return () => { made.dispose(); };
        }, []);
        return kept.value;
    }

    /**
     * A style that follows shared values with no render: its function runs again when one it read moves, and the
     * element's transform and opacity are set straight on its canvas item.
     *
     * @param worklet Gives the style (reading shared values with `.value` or `get()`).
     * @returns The style, for a `style` list.
     * @example
     * const animated = useAnimatedStyle(() => ({
     *     opacity: fade.value,
     *     transform: [{ translateY: (1.0 - fade.value) * 20.0 }, { scale: scale.value }],
     * }));
     * <View style={[styles.card, animated]} />
     */
    public function useAnimatedStyle(worklet: () => any): AnimatedStyle { return useLive(worklet, null, false); }

    /**
     * A style that follows shared values, its function made again only when `deps` change.
     *
     * @param worklet Gives the style.
     * @param deps What it reads besides shared values.
     * @returns The style, for a `style` list.
     */
    public function useAnimatedStyle(worklet: () => any, deps: any[]): AnimatedStyle { return useLive(worklet, deps, false); }

    /**
     * Props that follow shared values with no render (a Text's `text`, any of a component's props), for an Animated
     * component's `animatedProps`.
     *
     * @param worklet Gives the props.
     * @returns The props.
     * @example
     * const props = useAnimatedProps(() => ({ text: $"{Math.roundToInt(score.value)}" }));
     * <Animated.Text animatedProps={props} />
     */
    public function useAnimatedProps(worklet: () => any): AnimatedStyle { return useLive(worklet, null, true); }

    /**
     * Props that follow shared values, made again only when `deps` change.
     *
     * @param worklet Gives the props.
     * @param deps What it reads besides shared values.
     * @returns The props.
     */
    public function useAnimatedProps(worklet: () => any, deps: any[]): AnimatedStyle { return useLive(worklet, deps, true); }

    function useLive(worklet: () => any, deps: any[], props: bool): AnimatedStyle
    {
        const kept = useRef<AnimatedStyle>(null);
        if (kept.value == null) { kept.value = new AnimatedStyle(worklet, props); }
        else { kept.value.replace(worklet, deps); }
        useEffect(() => {
            const made = kept.value;
            return () => { made.dispose(); };
        }, []);
        return kept.value;
    }

    // A derived value's mapper and value
    class Derived
    {
        public value: SharedValue;
        public worklet: () => double;
        public mapper: Mapper;
        public deps: any[] = null;

        public Derived(worklet: () => double)
        {
            self.worklet = worklet;
            self.value = new SharedValue(0.0);
            self.mapper = new Mapper(() => { self.value.set(self.worklet()); });
            self.mapper.run();
        }
    }

    /**
     * A shared value made from others: its function runs again when one it read moves.
     *
     * @param worklet Gives the number.
     * @returns The value (read it; it is set for you).
     * @example
     * const progress = useDerivedValue(() => offset.value / 300.0);
     */
    public function useDerivedValue(worklet: () => double): SharedValue { return useDerived(worklet, null); }

    /**
     * A shared value made from others, its function made again only when `deps` change.
     *
     * @param worklet Gives the number.
     * @param deps What it reads besides shared values.
     * @returns The value.
     */
    public function useDerivedValue(worklet: () => double, deps: any[]): SharedValue { return useDerived(worklet, deps); }

    function useDerived(worklet: () => double, deps: any[]): SharedValue
    {
        const kept = useRef<Derived>(null);
        if (kept.value == null) { kept.value = new Derived(worklet); }
        else
        {
            const derived = kept.value;
            derived.worklet = worklet;
            if (deps == null || derived.deps == null || !Commit.same(deps, derived.deps))
            {
                derived.deps = deps;
                derived.mapper.run();
            }
        }
        useEffect(() => {
            const made = kept.value;
            return () => { made.mapper.dispose(); made.value.dispose(); };
        }, []);
        return kept.value.value;
    }

    // A derived value of any kind: its mapper and value
    class DerivedOf<T>
    {
        public value: SharedValue<T>;
        public worklet: () => T;
        public mapper: Mapper;
        public deps: any[] = null;

        public DerivedOf(worklet: () => T)
        {
            self.worklet = worklet;
            self.value = new SharedValue<T>(worklet());
            self.mapper = new Mapper(() => { self.value.set(self.worklet()); });
            self.mapper.run();
        }
    }

    /**
     * A shared value of any kind made from others (a colour, a bool, an object).
     *
     * @param worklet Gives the value.
     * @returns The value.
     * @example
     * const tint = useDerivedValue(() => interpolateColor(progress.value, [0, 1], ["#222", "#f5c542"]));
     */
    public function useDerivedValue<T>(worklet: () => T): SharedValue<T> { return useDerivedOf(worklet, null); }

    /**
     * A shared value of any kind made from others, its function made again only when `deps` change.
     *
     * @param worklet Gives the value.
     * @param deps What it reads besides shared values.
     * @returns The value.
     */
    public function useDerivedValue<T>(worklet: () => T, deps: any[]): SharedValue<T> { return useDerivedOf(worklet, deps); }

    function useDerivedOf<T>(worklet: () => T, deps: any[]): SharedValue<T>
    {
        const kept = useRef<DerivedOf<T>>(null);
        if (kept.value == null) { kept.value = new DerivedOf<T>(worklet); }
        else
        {
            const derived = kept.value;
            derived.worklet = worklet;
            if (deps == null || derived.deps == null || !Commit.same(deps, derived.deps))
            {
                derived.deps = deps;
                derived.mapper.run();
            }
        }
        useEffect(() => {
            const made = kept.value;
            return () => { made.mapper.dispose(); made.value.dispose(); };
        }, []);
        return kept.value.value;
    }

    // A reaction's mapper and what it last saw
    class Reaction
    {
        public prepare: () => any;
        public react: (current: any, previous: any) => void;
        public previous: any = null;
        public first: bool = true;
        public mapper: Mapper;

        public Reaction(prepare: () => any, react: (current: any, previous: any) => void)
        {
            self.prepare = prepare;
            self.react = react;
            self.mapper = new Mapper(() => { self.run(); });
            self.mapper.run();
        }

        private function run()
        {
            const current = self.prepare();
            if (!self.first && Commit.same(current, self.previous)) { return; }
            const previous = self.first ? null : self.previous;
            self.first = false;
            self.previous = current;
            // What the reaction reads is not what it follows
            const outer = Runtime.reading;
            Runtime.reading = null;
            try
            {
                self.react(current, previous);
            }
            finally
            {
                Runtime.reading = outer;
            }
        }
    }

    /**
     * Runs `react` whenever what `prepare` gives changes (prepare reads shared values; react may set others).
     *
     * @param prepare Gives what is watched.
     * @param react Told the new and the last.
     * @example
     * useAnimatedReaction(() => offset.value > 100.0, (past, was) => { if (past != was) { runOnJS(setPast)(past); } });
     */
    public function useAnimatedReaction(prepare: () => any, react: (current: any, previous: any) => void)
    {
        useReaction(prepare, react, null);
    }

    /**
     * Runs `react` whenever what `prepare` gives changes, both made again only when `deps` change.
     *
     * @param prepare Gives what is watched.
     * @param react Told the new and the last.
     * @param deps What they read besides shared values.
     */
    public function useAnimatedReaction(prepare: () => any, react: (current: any, previous: any) => void, deps: any[])
    {
        useReaction(prepare, react, deps);
    }

    function useReaction(prepare: () => any, react: (current: any, previous: any) => void, deps: any[])
    {
        const kept = useRef<Reaction>(null);
        if (kept.value == null) { kept.value = new Reaction(prepare, react); }
        else
        {
            kept.value.prepare = prepare;
            kept.value.react = react;
        }
        useEffect(() => {
            const made = kept.value;
            return () => { made.mapper.dispose(); };
        }, []);
    }

    /**
     * A function run every frame (a game loop in a component), with the frame's times.
     *
     * @param callback Told each frame.
     * @param autostart Whether it runs from the start (true).
     * @returns It: `setActive(false)` stops it.
     * @example
     * useFrameCallback(frame => { angle.value = angle.value + (frame.timeSincePreviousFrame ?? 0.0) * 0.1; });
     */
    public function useFrameCallback(callback: FrameHandler, autostart: bool = true): FrameCallback
    {
        const kept = useRef<FrameCallback>(null);
        if (kept.value == null) { kept.value = Runtime.frameCallback(callback); }
        else { kept.value.handler = callback; }
        useEffect(() => {
            const made = kept.value;
            if (autostart) { made.setActive(true); }
            return () => { made.setActive(false); };
        }, []);
        return kept.value;
    }

    /**
     * Whether the system asks for less motion (the component renders again when it changes).
     *
     * @returns Whether motion is reduced.
     */
    public function useReducedMotion(): bool { return useStore(AccessibilityInfo.facts, f => f.reduceMotion); }

    /** A scroll as a ScrollView tells it. */
    public type ScrollEvent = {
        contentOffset: { x: double, y: double },
        contentSize: { width: double, height: double },
        layoutMeasurement: { width: double, height: double },
    };

    /** What a scroll handler is told. */
    public type ScrollHandler = (event: ScrollEvent) => void;

    /** The handlers of useAnimatedScrollHandler. */
    public type ScrollHandlers = { onScroll?: ScrollHandler };

    /**
     * A ScrollView's `onScroll` that sets shared values as it scrolls.
     *
     * @param onScroll Told each scroll.
     * @returns The handler, for `onScroll`.
     * @example
     * const scrollY = useSharedValue(0);
     * const onScroll = useAnimatedScrollHandler(e => { scrollY.value = e.contentOffset.y; });
     * <Animated.ScrollView onScroll={onScroll}>...</Animated.ScrollView>
     */
    public function useAnimatedScrollHandler(onScroll: ScrollHandler): Events.HandlerOf
    {
        const kept = useRef<ScrollHandler>(null);
        kept.value = onScroll;
        const made = useRef<Events.HandlerOf>(null);
        if (made.value == null)
        {
            made.value = (data: any) => {
                const event: ScrollEvent = data;
                kept.value(event);
            };
        }
        return made.value;
    }

    /**
     * A ScrollView's `onScroll` from handlers (`onScroll`).
     *
     * @param handlers The handlers.
     * @returns The handler, for `onScroll`.
     */
    public function useAnimatedScrollHandler(handlers: ScrollHandlers): Events.HandlerOf
    {
        const kept = useRef<ScrollHandlers>(null);
        kept.value = handlers;
        const made = useRef<Events.HandlerOf>(null);
        if (made.value == null)
        {
            made.value = (data: any) => {
                const event: ScrollEvent = data;
                const now = kept.value;
                if (now.onScroll != null) { now.onScroll(event); }
            };
        }
        return made.value;
    }

    /**
     * A handle on an Animated component's element (`ref={animatedRef}`): to measure it, scroll it, follow its scrolling.
     */
    public class AnimatedRef extends LiveStyle
    {
        /** The element's surface and id, while it is there. Not for apps. */
        public surface: Surface = null;
        public id: int = 0;

        /** Where layout last put it (its onLayout). Not for apps. */
        public layout: any = null;

        /** The value its scrolling sets (useScrollViewOffset), and which way it scrolls. Not for apps. */
        public offset: SharedValue = null;
        public horizontal: bool = false;

        /**
         * @param surface The element's surface.
         * @param id The element.
         */
        public override function attach(surface: Surface, id: int)
        {
            self.surface = surface;
            self.id = id;
        }

        /**
         * @param surface The element's surface.
         * @param id The element.
         * @param gone Whether it is gone.
         */
        public override function detach(surface: Surface, id: int, gone: bool)
        {
            if (self.id != id || self.surface != surface) { return; }
            self.surface = null;
            self.id = 0;
            self.layout = null;
        }

        /**
         * Its element scrolled. Not for apps.
         *
         * @param e The scroll.
         */
        public function scrolled(e: any)
        {
            if (self.offset == null) { return; }
            const at: double = self.horizontal ? e.contentOffset.x : e.contentOffset.y;
            self.offset.value = at;
        }

        /**
         * Its element was laid out. Not for apps.
         *
         * @param e Where.
         */
        public function laidOut(e: any) { self.layout = e; }
    }

    /**
     * A handle on an Animated component, for `ref={...}`: `measure`, `scrollTo`, `useScrollViewOffset`.
     *
     * @returns The handle, the same one every render.
     */
    public function useAnimatedRef(): AnimatedRef
    {
        const kept = useRef<AnimatedRef>(null);
        if (kept.value == null) { kept.value = new AnimatedRef(); }
        return kept.value;
    }

    /** Where an element is: in its parent (x, y), its size, and on the screen (pageX, pageY). */
    public type MeasuredDimensions = { x: double, y: double, width: double, height: double, pageX: double, pageY: double };

    /**
     * Where an Animated component's element is, as layout last put it; null until it has been laid out.
     *
     * @param ref Its handle.
     * @returns Where it is, or null.
     */
    public function measure(ref: AnimatedRef): MeasuredDimensions?
    {
        if (ref == null || ref.layout == null) { return null; }
        const e = ref.layout;
        const made: MeasuredDimensions = {
            x: e.layout.x, y: e.layout.y, width: e.layout.width, height: e.layout.height, pageX: e.pageX, pageY: e.pageY,
        };
        return made;
    }

    /**
     * Scrolls an Animated.ScrollView to an offset.
     *
     * @param ref Its handle.
     * @param x Across.
     * @param y Down.
     * @param animated Gliding there, or at once.
     */
    public function scrollTo(ref: AnimatedRef, x: double, y: double, animated: bool)
    {
        if (ref == null || ref.surface == null) { return; }
        ref.surface.commits().propEntry(ref.id, "scrollTo", { x: x, y: y, animated: animated });
    }

    /**
     * A shared value that follows an Animated.ScrollView's scrolling (its offset down, or across when horizontal).
     *
     * @param ref The scroll view's handle.
     * @returns The value.
     * @example
     * const list = useAnimatedRef();
     * const scrolled = useScrollViewOffset(list);
     * const header = useAnimatedStyle(() => ({ opacity: interpolate(scrolled.value, [0, 80], [1, 0], Extrapolation.CLAMP) }));
     * <Animated.ScrollView ref={list}>...</Animated.ScrollView>
     */
    public function useScrollViewOffset(ref: AnimatedRef): SharedValue
    {
        const offset = useSharedValue(0.0);
        ref.offset = offset;
        return offset;
    }

    /**
     * Reanimated 4's name for useScrollViewOffset.
     *
     * @param ref The scroll view's handle.
     * @returns The value.
     */
    public function useScrollOffset(ref: AnimatedRef): SharedValue { return useScrollViewOffset(ref); }

    /** Where the keyboard is (Reanimated's KeyboardState), as useAnimatedKeyboard's `state` holds it. */
    public static class KeyboardState
    {
        public const UNKNOWN: int = 0;
        public const OPENING: int = 1;
        public const OPEN: int = 2;
        public const CLOSING: int = 3;
        public const CLOSED: int = 4;
    }

    /** The keyboard as shared values: its height, and its state (KeyboardState: UNKNOWN until it first moves). */
    public class AnimatedKeyboard
    {
        public height: SharedValue;
        public state: SharedValue;

        public AnimatedKeyboard(height: SharedValue, state: SharedValue) { self.height = height; self.state = state; }
    }

    /**
     * The on-screen keyboard as shared values, for styles that make room for it.
     *
     * @returns Its height and state.
     * @example
     * const keyboard = useAnimatedKeyboard();
     * const lifted = useAnimatedStyle(() => ({ transform: [{ translateY: -keyboard.height.value }] }));
     */
    public function useAnimatedKeyboard(): AnimatedKeyboard
    {
        const height = useSharedValue(0.0);
        const state = useSharedValue(0.0);
        const shown = useStore(Keyboard.height, (h: double) => h);
        const first = useRef<bool>(true);
        useEffect(() => {
            // Opening or closing while it moves, then open or closed (Reanimated's KeyboardState)
            if (first.value && shown <= 0.0) { first.value = false; return; }
            first.value = false;
            const opening = shown > 0.0;
            state.value = opening ? (double)KeyboardState.OPENING : (double)KeyboardState.CLOSING;
            height.set(withTiming(shown, { duration: 250.0, easing: Easing.out(Easing.cubic) }, finished => {
                if (finished) { state.value = opening ? (double)KeyboardState.OPEN : (double)KeyboardState.CLOSED; }
            }));
        }, [shown]);
        const kept = useRef<AnimatedKeyboard>(null);
        if (kept.value == null) { kept.value = new AnimatedKeyboard(height, state); }
        return kept.value;
    }
}
