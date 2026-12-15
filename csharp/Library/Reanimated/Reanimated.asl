// React Native Reanimated, run natively: shared values live in Forge (ForgeLibrary.Reanimated), their animations
// (withTiming, withSpring, withDecay, withSequence, withDelay, withRepeat, withClamp) step there each frame, and an
// animated style's function runs only when a value it read moved, its numbers going straight to the element's canvas
// item (transform and opacity: no render, no restyle, no layout).
//
//     const offset = useSharedValue(0);
//     const style = useAnimatedStyle(() => ({ transform: [{ translateX: offset.value }] }));
//     <Animated.View style={[styles.box, style]} />
//     <Button title="Move" onPress={() => offset.set(withSpring(Math.random() * 255))} />
//
// Differences from Reanimated: one thread (a worklet is a function, `runOnJS` and `runOnUI` give it back as it is);
// `sv.value = x` puts a value there, `sv.set(withTiming(...))` animates it (Reanimated 4's set and get). A number's
// shared value is a `SharedValue`; any other (a colour, `"45deg"`, an array or object of them, a bool) a
// `SharedValue<T>`, its numbers animated natively one channel each.
module Reanimated
{
    import { Screens, Surface, Commit, LiveStyle } from React;
    import { AccessibilityInfo, Interpolate } from React.Native;
    import { List, Map } from System.Collections;
    import { Math } from System;

    /** The native side: the values and their animations (Forge's ForgeLibrary.Reanimated). Not for apps. */
    public static class Engine
    {
        public extern static function make(value: double): int;
        public extern static function free(id: int): void;
        public extern static function get(id: int): double;
        public extern static function velocity(id: int): double;
        public extern static function set(id: int, value: double): void;
        public extern static function animate(id: int, spec: string): bool;
        public extern static function stop(id: int): void;
        public extern static function isAnimating(id: int): bool;
        public extern static function step(seconds: double): int[];
        public extern static function busy(): bool;
        public extern static function setReduceMotion(on: bool): void;
        public extern static function number(bits: long): double;
        public extern static function easing(spec: string): int;
        public extern static function easeAt(id: int, t: double): double;
    }

    /** What hears a shared value's changes (`addListener`). */
    public type ValueListener = (value: double) => void;

    /** A shared value of any kind, as what reads it sees it. Not for apps. */
    public abstract class Mutable
    {
        /** What reads it (animated styles, derived values, reactions). Not for apps. */
        public readers: List<Mapper> = new List<Mapper>();

        /** Tells its listeners it changed. Not for apps. */
        public abstract function tell(): void;

        /**
         * What it holds now, of whatever kind (read in an animated style, the style follows it). Not for apps.
         *
         * @returns It.
         */
        public abstract function current(): any;
    }

    /**
     * A number the UI animates, its truth kept natively: read it with `get()` (or `.value`), give it a number or an
     * animation with `set(...)` (`.value = n` for a number). Functions that read it (animated styles, derived values,
     * reactions) run again when it moves, and only then.
     */
    public class SharedValue extends Mutable
    {
        /** Its native id. Not for apps. */
        public id: int;

        private listeners: Map<int, ValueListener> = null;
        private gone: bool = false;

        /**
         * @param value Where it starts.
         */
        public SharedValue(value: double)
        {
            self.id = Engine.make(value);
            Runtime.start();
            Runtime.known(self);
        }

        /** Where it is now; a number written puts it there (an animation moving it stops). */
        public value: double
        {
            get { return self.get(); }
            set { self.set(value); }
        }

        /**
         * Where it is now (read in an animated style, the style follows it).
         *
         * @returns The number.
         */
        public function get(): double
        {
            Runtime.read(self);
            return Engine.get(self.id);
        }

        /**
         * There at once: an animation moving it stops (its callback hears false).
         *
         * @param value The number.
         */
        public function set(value: double)
        {
            if (self.gone) { return; }
            Runtime.stopCustom(self, false);
            Engine.set(self.id, value);
            Runtime.moved(self);
        }

        /**
         * Moves it: from where it is, as fast as it is going (`withTiming`, `withSpring`, `withDecay`...).
         *
         * @param animation The animation.
         * @example
         * offset.set(withSpring(100));
         * fade.set(withTiming(0, { duration: 200 }, finished => { if (finished) { close(); } }));
         */
        public function set(animation: Animation)
        {
            if (self.gone || animation == null) { return; }
            Runtime.stopCustom(self, false);
            if (animation.kind == "custom") { Runtime.custom(self, animation); return; }
            Runtime.animate(self, animation);
        }

        /**
         * Its next value from the one it has.
         *
         * @param change From the value now to the next.
         * @example
         * count.modify(v => v + 1);
         */
        public function modify(change: (value: double) => double) { self.set(change(Engine.get(self.id))); }

        /**
         * How fast it is moving (units a second).
         *
         * @returns The velocity.
         */
        public function velocity(): double { return Engine.velocity(self.id); }

        /**
         * Whether an animation is moving it.
         *
         * @returns Whether it moves.
         */
        public function isAnimating(): bool { return Engine.isAnimating(self.id) || Runtime.customOn(self); }

        /**
         * Hears each change, by an id of the caller's (a later one of the same id replaces it).
         *
         * @param listenerId The id.
         * @param listener Hears the value.
         */
        public function addListener(listenerId: int, listener: ValueListener)
        {
            if (self.listeners == null) { self.listeners = new Map<int, ValueListener>(); }
            self.listeners.set(listenerId, listener);
        }

        /**
         * @param listenerId The id given to addListener.
         */
        public function removeListener(listenerId: int) { if (self.listeners != null) { self.listeners.removeKey(listenerId); } }

        /** Tells its listeners. Not for apps. */
        public override function current(): any { return self.get(); }

        public override function tell(): void
        {
            if (self.listeners == null || self.listeners.count() == 0) { return; }
            const now = Engine.get(self.id);
            foreach (const key in self.listeners.keys()) { self.listeners.get(key)(now); }
        }

        /** It is no longer used: its native value is freed (a hook's goes when its component unmounts). */
        public function dispose()
        {
            if (self.gone) { return; }
            self.gone = true;
            Engine.free(self.id);
            Runtime.forget(self);
        }

        /**
         * @returns Its number, as text.
         */
        public override function toString(): string { return "" + Engine.get(self.id); }
    }

    /**
     * A function run again whenever a shared value it read moved (an animated style, a derived value, a reaction):
     * what it reads is noted as it runs. Not for apps.
     */
    public class Mapper
    {
        public work: () => void;
        public inputs: List<Mutable> = new List<Mutable>();
        public dirty: bool = false;
        public alive: bool = true;

        /**
         * @param work What runs.
         */
        public Mapper(work: () => void) { self.work = work; }

        // How many of its inputs this run has read, in the order the last run did; once it reads otherwise, what it
        // reads is noted afresh (a function reads the same values in the same order nearly always: no list is touched)
        private seen: int = 0;
        private fresh: List<Mutable> = null;

        /** Runs it, noting what it reads. */
        public function run()
        {
            self.dirty = false;
            if (!self.alive) { return; }
            self.seen = 0;
            self.fresh = null;
            const outer = Runtime.reading;
            Runtime.reading = self;
            try
            {
                self.work();
            }
            finally
            {
                Runtime.reading = outer;
                self.settle();
            }
        }

        /**
         * A value it read.
         *
         * @param value The value.
         */
        public function track(value: Mutable)
        {
            if (self.fresh == null)
            {
                if (self.seen < self.inputs.count() && self.inputs.get(self.seen) == value) { self.seen = self.seen + 1; return; }
                if (self.inputs.indexOf(value) >= 0 && self.inputs.indexOf(value) < self.seen) { return; }
                // Read otherwise than last time: from here on noted afresh
                self.fresh = new List<Mutable>();
                for (let i = 0; i < self.seen; i++) { self.fresh.add(self.inputs.get(i)); }
            }
            if (!self.fresh.contains(value)) { self.fresh.add(value); }
        }

        // What it read this run becomes what it follows
        private function settle()
        {
            if (self.fresh == null)
            {
                // Read fewer than last time: the rest are let go
                for (let i = self.inputs.count() - 1; i >= self.seen; i--)
                {
                    self.inputs.get(i).readers.remove(self);
                    self.inputs.removeAt(i);
                }
                return;
            }
            foreach (const input in self.inputs) { if (!self.fresh.contains(input)) { input.readers.remove(self); } }
            foreach (const input in self.fresh) { if (!self.inputs.contains(input)) { input.readers.add(self); } }
            self.inputs = self.fresh;
            self.fresh = null;
        }

        /** It is over: it reads nothing and runs no more. */
        public function dispose()
        {
            self.alive = false;
            foreach (const input in self.inputs) { input.readers.remove(self); }
            self.inputs.clear();
        }
    }

    /** The frame Reanimated's frame callbacks hear: times in milliseconds. */
    public type FrameInfo = { timestamp: double, timeSincePreviousFrame: double?, timeSinceFirstFrame: double };

    /** What a frame callback is. */
    public type FrameHandler = (info: FrameInfo) => void;

    /** A frame callback (useFrameCallback): on or off. */
    public class FrameCallback
    {
        /** Its id. */
        public callbackId: int;

        /** Whether it runs each frame. */
        public isActive: bool = false;

        /** What runs. Not for apps. */
        public handler: FrameHandler;

        /** When it was started, and its last frame (ms). Not for apps. */
        public first: double = -1.0;
        public last: double = -1.0;

        /**
         * @param id Its id.
         * @param handler What runs.
         */
        public FrameCallback(id: int, handler: FrameHandler) { self.callbackId = id; self.handler = handler; }

        /**
         * Starts or stops it.
         *
         * @param active Whether it runs.
         */
        public function setActive(active: bool)
        {
            if (active == self.isActive) { return; }
            self.isActive = active;
            self.first = -1.0;
            self.last = -1.0;
            if (active) { Runtime.frames.add(self); } else { Runtime.frames.remove(self); }
        }
    }

    /**
     * Reanimated's UI thread, once a frame (the host's frame, `Screens.every`): the native values stepped, the callbacks
     * due run, the frame callbacks, then the functions that read what moved. Not for apps.
     */
    public static class Runtime
    {
        /** The mapper running now (what a read notes it for). */
        public static reading: Mapper = null;

        /** The clock: milliseconds of frames so far. */
        public static now: double = 0.0;

        /** The frame callbacks on. */
        public static frames: List<FrameCallback> = new List<FrameCallback>();

        /** What animations that follow the system do (ReducedMotionConfig): "system", "always" or "never". */
        public static motionMode: string = "system";

        /**
         * Whether animations that follow the system's reduce motion are reduced now (the system's setting, or a
         * ReducedMotionConfig's).
         *
         * @returns Whether they are.
         */
        public static function reduced(): bool
        {
            if (Runtime.motionMode == ReduceMotion.Always) { return true; }
            if (Runtime.motionMode == ReduceMotion.Never) { return false; }
            return AccessibilityInfo.facts.get().reduceMotion;
        }

        private static values: Map<int, SharedValue> = new Map<int, SharedValue>();
        private static dirty: List<Mapper> = new List<Mapper>();
        private static callbacks: Map<int, AnimationCallback> = new Map<int, AnimationCallback>();
        private static nextCallback: int = 1;
        private static nextFrameCallback: int = 1;
        private static hooked: bool = false;
        private static flushing: bool = false;

        /** Hooked to the host's frames, the first time anything is made. */
        public static function start()
        {
            if (Runtime.hooked) { return; }
            Runtime.hooked = true;
            Screens.every("reanimated", (seconds: double) => { Runtime.frame(seconds); });
        }

        /**
         * A shared value made: known by its id.
         *
         * @param value The value.
         */
        public static function known(value: SharedValue) { Runtime.values.set(value.id, value); }

        /**
         * @param value A value gone.
         */
        public static function forget(value: SharedValue) { Runtime.values.removeKey(value.id); }

        /**
         * A read, noted for the mapper running.
         *
         * @param value The value read.
         */
        public static function read(value: Mutable)
        {
            if (Runtime.reading != null) { Runtime.reading.track(value); }
        }

        /**
         * A value moved (set by the script): what read it runs again this frame.
         *
         * @param value The value.
         */
        public static function moved(value: Mutable)
        {
            if (value is SharedValue number) { Runtime.values.set(number.id, number); }
            foreach (const reader in value.readers) { Runtime.mark(reader); }
            value.tell();
            // Set outside a frame (a press): what read it runs now, its changes in this render's commit
            if (!Runtime.flushing) { Runtime.flush(); }
        }

        /**
         * A mapper to run.
         *
         * @param mapper The mapper.
         */
        public static function mark(mapper: Mapper)
        {
            if (mapper.dirty || !mapper.alive) { return; }
            mapper.dirty = true;
            Runtime.dirty.add(mapper);
        }

        /**
         * An animation started on a value.
         *
         * @param value The value.
         * @param animation The animation.
         */
        public static function animate(value: SharedValue, animation: Animation) { Runtime.animateSpec(value, animation.spec()); }

        /**
         * An animation started on a value, as its JSON (`Animation.spec`).
         *
         * @param value The value.
         * @param spec The animation's JSON object.
         */
        public static function animateSpec(value: SharedValue, spec: any)
        {
            Runtime.values.set(value.id, value);
            // Whether motion is reduced is read as it starts
            Engine.setReduceMotion(Runtime.reduced());
            Engine.animate(value.id, JSON.stringify(spec));
        }

        // Animations of the app's own (defineAnimation), run in the script each frame: the value, and its object
        private static customValues: List<SharedValue> = new List<SharedValue>();
        private static customObjects: List<any> = new List<any>();

        /**
         * An animation of the app's own started on a value: its factory's object started where the value is.
         *
         * @param value The value.
         * @param animation The animation (defineAnimation's).
         */
        public static function custom(value: SharedValue, animation: Animation)
        {
            Runtime.start();
            Engine.stop(value.id);
            const factory: () => any = animation.fields.factory;
            const made = factory();
            const start: (a: any, v: double, now: double, previous: any) => void = made.onStart;
            if (start != null) { start(made, Engine.get(value.id), Runtime.now, null); }
            Runtime.customValues.add(value);
            Runtime.customObjects.add(made);
        }

        /**
         * Stops a value's animation of the app's own, if it has one; its callback hears whether it finished.
         *
         * @param value The value.
         * @param finished Whether it finished.
         */
        public static function stopCustom(value: SharedValue, finished: bool)
        {
            const at = Runtime.customValues.indexOf(value);
            if (at < 0) { return; }
            const made = Runtime.customObjects.get(at);
            Runtime.customValues.removeAt(at);
            Runtime.customObjects.removeAt(at);
            const callback: AnimationCallback = made.callback;
            if (callback != null) { callback(finished); }
        }

        /**
         * @param value A value.
         * @returns Whether an animation of the app's own moves it.
         */
        public static function customOn(value: SharedValue): bool { return Runtime.customValues.indexOf(value) >= 0; }

        // The app's own animations, a frame on
        private static function stepCustoms()
        {
            for (let i = Runtime.customValues.count() - 1; i >= 0; i--)
            {
                if (i >= Runtime.customValues.count()) { continue; }
                const value = Runtime.customValues.get(i);
                const made = Runtime.customObjects.get(i);
                const step: (a: any, now: double) => bool = made.onFrame;
                const finished = step(made, Runtime.now);
                const now: double = made.current;
                Engine.set(value.id, now);
                foreach (const reader in value.readers) { Runtime.mark(reader); }
                value.tell();
                if (finished) { Runtime.stopCustom(value, true); }
            }
        }

        /**
         * A callback kept for an animation's end: its id in the animation's JSON.
         *
         * @param callback The callback.
         * @returns Its id.
         */
        public static function keep(callback: AnimationCallback): int
        {
            const id = Runtime.nextCallback;
            Runtime.nextCallback = id + 1;
            Runtime.callbacks.set(id, callback);
            return id;
        }

        /**
         * A callback kept for every end of an animation that can play many times (a layout animation's withCallback,
         * on each element it plays on): its id, the same each time.
         *
         * @param callback The callback.
         * @returns Its id.
         */
        public static function keepLasting(callback: AnimationCallback): int
        {
            Runtime.start();
            const id = Runtime.keep(callback);
            Runtime.lasting.set(id, true);
            return id;
        }

        private static lasting: Map<int, bool> = new Map<int, bool>();

        /**
         * A frame callback made.
         *
         * @param handler What runs.
         * @returns It.
         */
        public static function frameCallback(handler: FrameHandler): FrameCallback
        {
            const id = Runtime.nextFrameCallback;
            Runtime.nextFrameCallback = id + 1;
            return new FrameCallback(id, handler);
        }

        /**
         * A frame: what moved natively, the callbacks due, the frame callbacks, then the mappers.
         *
         * @param seconds Since the last.
         */
        public static function frame(seconds: double)
        {
            Runtime.now = Runtime.now + seconds * 1000.0;
            Engine.setReduceMotion(Runtime.reduced());
            Runtime.flushing = true;
            try
            {
                const report = Engine.step(seconds);
                if (report != null)
                {
                    const moved = report[0];
                    for (let i = 1; i <= moved; i++)
                    {
                        const id = report[i];
                        if (!Runtime.values.has(id)) { continue; }
                        const value = Runtime.values.get(id);
                        foreach (const reader in value.readers) { Runtime.mark(reader); }
                        value.tell();
                    }

                    const due = report[moved + 1];
                    for (let i = 0; i < due; i++)
                    {
                        const at = moved + 2 + i * 3;
                        const callbackId = report[at];
                        if (!Runtime.callbacks.has(callbackId)) { continue; }
                        const callback = Runtime.callbacks.get(callbackId);
                        if (!Runtime.lasting.has(callbackId)) { Runtime.callbacks.removeKey(callbackId); }
                        callback(report[at + 1] == 1);
                    }
                }

                if (Runtime.customValues.count() > 0) { Runtime.stepCustoms(); }

                if (Runtime.frames.count() > 0)
                {
                    const running = new List<FrameCallback>();
                    foreach (const one in Runtime.frames) { running.add(one); }
                    foreach (const one in running)
                    {
                        if (!one.isActive) { continue; }
                        if (one.first < 0.0) { one.first = Runtime.now; }
                        const info: FrameInfo = {
                            timestamp: Runtime.now,
                            timeSincePreviousFrame: one.last < 0.0 ? null : Runtime.now - one.last,
                            timeSinceFirstFrame: Runtime.now - one.first,
                        };
                        one.last = Runtime.now;
                        one.handler(info);
                    }
                }

                Runtime.flush();
            }
            finally
            {
                Runtime.flushing = false;
            }
        }

        /** Runs the mappers to run: a mapper that sets a value can make more to run (a few rounds at most). */
        public static function flush()
        {
            const was = Runtime.flushing;
            Runtime.flushing = true;
            try
            {
                for (let round = 0; round < 8 && Runtime.dirty.count() > 0; round++)
                {
                    const running = Runtime.dirty;
                    Runtime.dirty = new List<Mapper>();
                    foreach (const mapper in running) { if (mapper.dirty) { mapper.run(); } }
                }
            }
            finally
            {
                Runtime.flushing = was;
            }
        }

        /**
         * A number from the bits a commit carries it as (`Commit.animated`). Not for apps.
         *
         * @param bits The double's bits.
         * @returns The number.
         */
        public static function number(bits: long): double { return Engine.number(bits); }

        /**
         * Whether anything moves or waits.
         *
         * @returns Whether it is busy.
         */
        public static function busy(): bool
        {
            return Engine.busy() || Runtime.dirty.count() > 0 || Runtime.frames.count() > 0 || Runtime.customValues.count() > 0;
        }
    }

    /**
     * A shared value made outside a component (a module's, a store's): it lives until `dispose()`.
     *
     * @param value Where it starts.
     * @returns The value.
     */
    public function makeMutable(value: double): SharedValue
    {
        return new SharedValue(value);
    }

    /**
     * A shared value of any kind made outside a component: it lives until `dispose()`.
     *
     * @param value Where it starts (a bool, a colour, an array or object...).
     * @returns The value.
     */
    public function makeMutable<T>(value: T): SharedValue<T>
    {
        return new SharedValue<T>(value);
    }

    /**
     * Whether something is a shared value.
     *
     * @param value Anything.
     * @returns Whether it is one.
     */
    public function isSharedValue(value: any): bool { return value is Mutable; }

    /**
     * Stops what moves a value, where it is (its callback hears false).
     *
     * @param value The value.
     */
    public function cancelAnimation(value: SharedValue) { Engine.stop(value.id); }

    /**
     * Stops what moves a shared value of any kind, where it is.
     *
     * @param value The value.
     */
    public function cancelAnimation<T>(value: SharedValue<T>) { value.cancel(); }

    /**
     * A function to run on the JavaScript thread from a worklet: here there is one thread, so it is the function itself.
     *
     * @param fn The function.
     * @returns It.
     */
    public function runOnJS<T>(fn: T): T { return fn; }

    /**
     * A function to run on the UI thread: here there is one thread, so it is the function itself.
     *
     * @param fn The function.
     * @returns It.
     */
    public function runOnUI<T>(fn: T): T { return fn; }

    // ---- interpolation ----------------------------------------------------------------------------------------

    /** What happens past the ends of an input range. */
    public static class Extrapolation
    {
        /** The output goes on as the nearest segment does. */
        public const EXTEND: string = "extend";

        /** The output stops at the range's end. */
        public const CLAMP: string = "clamp";

        /** The input itself. */
        public const IDENTITY: string = "identity";
    }

    /** Each side's extrapolation of its own. */
    public type ExtrapolationConfig = { extrapolateLeft?: string, extrapolateRight?: string };

    /**
     * A number mapped from one range to another, piece by piece (past the ends it goes on as the nearest piece does).
     *
     * @param value The input.
     * @param inputRange Increasing points.
     * @param outputRange What each maps to.
     * @returns The output.
     * @example
     * const opacity = interpolate(scroll.value, [0, 100], [1, 0], Extrapolation.CLAMP);
     */
    public function interpolate(value: double, inputRange: double[], outputRange: double[]): double
    {
        return interpolate(value, inputRange, outputRange, Extrapolation.EXTEND);
    }

    /**
     * A number mapped from one range to another, past the ends as `extrapolation` says.
     *
     * @param value The input.
     * @param inputRange Increasing points.
     * @param outputRange What each maps to.
     * @param extrapolation `Extrapolation.CLAMP`, `EXTEND` or `IDENTITY`, both sides.
     * @returns The output.
     */
    public function interpolate(value: double, inputRange: double[], outputRange: double[], extrapolation: string): double
    {
        return interpolated(value, inputRange, outputRange, extrapolation, extrapolation);
    }

    /**
     * A number mapped from one range to another, each side past its end as it says.
     *
     * @param value The input.
     * @param inputRange Increasing points.
     * @param outputRange What each maps to.
     * @param extrapolation `{ extrapolateLeft, extrapolateRight }`.
     * @returns The output.
     */
    public function interpolate(value: double, inputRange: double[], outputRange: double[], extrapolation: ExtrapolationConfig): double
    {
        return interpolated(value, inputRange, outputRange, extrapolation.extrapolateLeft ?? Extrapolation.EXTEND,
            extrapolation.extrapolateRight ?? Extrapolation.EXTEND);
    }

    function interpolated(value: double, input: double[], output: double[], left: string, right: string): double
    {
        const n = Math.min(input.length, output.length);
        if (n == 0) { return value; }
        if (n == 1) { return output[0]; }
        let i = 0;
        while (i < n - 2 && value > input[i + 1]) { i++; }
        const inMin = input[i];
        const inMax = input[i + 1];
        const outMin = output[i];
        const outMax = output[i + 1];
        if (value < inMin && i == 0)
        {
            if (left == Extrapolation.CLAMP) { return outMin; }
            if (left == Extrapolation.IDENTITY) { return value; }
        }
        if (value > inMax && i == n - 2)
        {
            if (right == Extrapolation.CLAMP) { return outMax; }
            if (right == Extrapolation.IDENTITY) { return value; }
        }
        if (inMax == inMin) { return value <= inMin ? outMin : outMax; }
        return outMin + (value - inMin) / (inMax - inMin) * (outMax - outMin);
    }

    /**
     * A number held between two others.
     *
     * @param value The number.
     * @param min The least.
     * @param max The most.
     * @returns It, held.
     */
    public function clamp(value: double, min: double, max: double): double { return Math.min(Math.max(value, min), max); }

    // Colours read once each: [r, g, b] 0 to 255 and alpha 0 to 1, or null for what is not a colour
    const colours = new Map<string, double[]>();

    function colourOf(text: string): double[]
    {
        if (colours.has(text)) { return colours.get(text); }
        const parsed = text == "transparent" ? null : Interpolate.color(text);
        colours.set(text, parsed);
        return parsed;
    }

    /** The colour spaces interpolateColor mixes in (Reanimated's enum; the names work too). */
    public static class ColorSpace
    {
        public const RGB: string = "RGB";
        public const HSV: string = "HSV";
        public const LAB: string = "LAB";
    }

    /**
     * How interpolateColor mixes: `gamma` (2.2) for RGB, and for HSV whether a hue goes the short way round
     * (`useCorrectedHSVInterpolation`, true).
     */
    public type InterpolationOptions = { gamma?: double, useCorrectedHSVInterpolation?: bool };

    /**
     * A colour mapped from a number: between the colours of the two points it falls between (clamped at the ends), mixed
     * as Reanimated mixes them (RGB in linear light, gamma 2.2).
     *
     * @param value The input.
     * @param inputRange Increasing points.
     * @param outputRange A CSS colour for each (`"transparent"` keeps its neighbours' colour).
     * @returns The colour, `rgba(r, g, b, a)`.
     * @example
     * const backgroundColor = interpolateColor(progress.value, [0, 1], ["#222222", "#f5c542"]);
     */
    public function interpolateColor(value: double, inputRange: double[], outputRange: string[]): string
    {
        return interpolateColor(value, inputRange, outputRange, ColorSpace.RGB, null);
    }

    /**
     * A colour mapped from a number, mixed in a colour space.
     *
     * @param value The input.
     * @param inputRange Increasing points.
     * @param outputRange A CSS colour for each.
     * @param colorSpace "RGB" (the default), "HSV" or "LAB" (OKLab).
     * @returns The colour, `rgba(r, g, b, a)`.
     */
    public function interpolateColor(value: double, inputRange: double[], outputRange: string[], colorSpace: string): string
    {
        return interpolateColor(value, inputRange, outputRange, colorSpace, null);
    }

    /**
     * A colour mapped from a number, mixed in a colour space as the options say.
     *
     * @param value The input.
     * @param inputRange Increasing points.
     * @param outputRange A CSS colour for each.
     * @param colorSpace "RGB", "HSV" or "LAB".
     * @param options `gamma`, `useCorrectedHSVInterpolation`.
     * @returns The colour, `rgba(r, g, b, a)`.
     */
    public function interpolateColor(value: double, inputRange: double[], outputRange: string[], colorSpace: string,
        options: InterpolationOptions): string
    {
        const c = mixed(value, inputRange, outputRange, colorSpace, options);
        return $"rgba({whole(c[0])}, {whole(c[1])}, {whole(c[2])}, {c[3]})";
    }

    /**
     * A colour as a number (`0xAARRGGBB`, React Native's processColor) mapped from a number.
     *
     * @param value The input.
     * @param inputRange Increasing points.
     * @param outputRange A colour number for each.
     * @param colorSpace "RGB", "HSV" or "LAB".
     * @returns The colour's number.
     */
    public function interpolateColor(value: double, inputRange: double[], outputRange: int[], colorSpace: string = "RGB"): int
    {
        const texts = new List<string>();
        foreach (const one in outputRange) { texts.add(textOfColour(one)); }
        const c = mixed(value, inputRange, texts.toArray(), colorSpace, null);
        return colourNumber(c[0], c[1], c[2], c[3]);
    }

    function textOfColour(argb: int): string
    {
        const n = (long)argb & 0xFFFFFFFFL;
        return $"rgba({(n >> 16) & 255}, {(n >> 8) & 255}, {n & 255}, {(double)((n >> 24) & 255) / 255.0})";
    }

    function colourNumber(r: double, g: double, b: double, a: double): int
    {
        const n = ((long)whole(a * 255.0) << 24) | ((long)whole(r) << 16) | ((long)whole(g) << 8) | (long)whole(b);
        return (int)n;
    }

    // The mix as [r, g, b, alpha]: r, g, b whole numbers 0 to 255
    function mixed(value: double, inputRange: double[], outputRange: string[], colorSpace: string, options: InterpolationOptions): double[]
    {
        // As Reanimated: "transparent" is its neighbours' colour with no alpha
        const input = new List<double>();
        const output = new List<double[]>();
        let wasTransparent = false;
        const n = Math.min(inputRange.length, outputRange.length);
        for (let i = 0; i < n; i++)
        {
            const colour = colourOf(outputRange[i]);
            const transparent = outputRange[i] == "transparent";
            if (colour != null)
            {
                if (wasTransparent)
                {
                    input.add(inputRange[i - 1]);
                    output.add([colour[0], colour[1], colour[2], 0.0]);
                }
                input.add(inputRange[i]);
                output.add(colour);
            }
            else if (!wasTransparent)
            {
                if (transparent && i > 0 && output.count() > 0)
                {
                    const last = output.get(output.count() - 1);
                    input.add(inputRange[i]);
                    output.add([last[0], last[1], last[2], 0.0]);
                }
            }
            else if (i == n - 1 && output.count() == 0)
            {
                input.add(inputRange[0]);
                input.add(inputRange[n - 1]);
                output.add([0.0, 0.0, 0.0, 0.0]);
                output.add([0.0, 0.0, 0.0, 0.0]);
            }
            wasTransparent = transparent;
        }
        if (output.count() == 0) { return [0.0, 0.0, 0.0, 0.0]; }

        const xs = input.toArray();
        const alphas = channel(output, 3, 1.0);
        const alpha = Math.round(interpolate(value, xs, alphas, Extrapolation.CLAMP) * 1000.0) / 1000.0;
        if (colorSpace == ColorSpace.HSV)
        {
            const hs = new List<double>();
            const ss = new List<double>();
            const vs = new List<double>();
            foreach (const c in output)
            {
                const hsv = hsvOf(c[0], c[1], c[2]);
                hs.add(hsv[0]);
                ss.add(hsv[1]);
                vs.add(hsv[2]);
            }
            let h = 0.0;
            if (options?.useCorrectedHSVInterpolation ?? true)
            {
                // A hue more than half way round goes the other way: its end moved a turn, the next range kept
                const xsc = new List<double>();
                const hsc = new List<double>();
                xsc.add(xs[0]);
                hsc.add(hs.get(0));
                for (let i = 1; i < hs.count(); i++)
                {
                    const d = hs.get(i) - hs.get(i - 1);
                    if (hs.get(i) > hs.get(i - 1) && d > 0.5)
                    {
                        xsc.add(xs[i]);
                        xsc.add(xs[i] + 0.00001);
                        hsc.add(hs.get(i) - 1.0);
                        hsc.add(hs.get(i));
                    }
                    else if (hs.get(i) < hs.get(i - 1) && d < -0.5)
                    {
                        xsc.add(xs[i]);
                        xsc.add(xs[i] + 0.00001);
                        hsc.add(hs.get(i) + 1.0);
                        hsc.add(hs.get(i));
                    }
                    else
                    {
                        xsc.add(xs[i]);
                        hsc.add(hs.get(i));
                    }
                }
                h = (interpolate(value, xsc.toArray(), hsc.toArray(), Extrapolation.CLAMP) + 1.0) % 1.0;
            }
            else { h = interpolate(value, xs, hs.toArray(), Extrapolation.CLAMP); }
            const s = interpolate(value, xs, ss.toArray(), Extrapolation.CLAMP);
            const v = interpolate(value, xs, vs.toArray(), Extrapolation.CLAMP);
            const rgb = rgbOfHsv(h, s, v);
            return [rgb[0], rgb[1], rgb[2], alpha];
        }
        if (colorSpace == ColorSpace.LAB)
        {
            const ls = new List<double>();
            const labA = new List<double>();
            const labB = new List<double>();
            foreach (const c in output)
            {
                const lab = oklabOf(c[0], c[1], c[2]);
                ls.add(lab[0]);
                labA.add(lab[1]);
                labB.add(lab[2]);
            }
            const rgb = rgbOfOklab(interpolate(value, xs, ls.toArray(), Extrapolation.CLAMP),
                interpolate(value, xs, labA.toArray(), Extrapolation.CLAMP), interpolate(value, xs, labB.toArray(), Extrapolation.CLAMP));
            return [(double)whole(rgb[0]), (double)whole(rgb[1]), (double)whole(rgb[2]), alpha];
        }
        // RGB: mixed in linear light (each channel to the power gamma), then back
        const gamma = options?.gamma ?? 2.2;
        const rgb = new List<double>();
        for (let k = 0; k < 3; k++)
        {
            const points = channel(output, k, 1.0 / 255.0);
            if (gamma != 1.0) { for (let i = 0; i < points.length; i++) { points[i] = Math.pow(points[i], gamma); } }
            const mix = interpolate(value, xs, points, Extrapolation.CLAMP);
            rgb.add(gamma == 1.0 ? mix * 255.0 : (double)whole(Math.pow(mix, 1.0 / gamma) * 255.0));
        }
        return [rgb.get(0), rgb.get(1), rgb.get(2), alpha];
    }

    function channel(colours: List<double[]>, k: int, scale: double): double[]
    {
        const made = new List<double>();
        foreach (const c in colours) { made.add(c[k] * scale); }
        return made.toArray();
    }

    function whole(value: double): int { return (int)Math.floor(value + 0.5); }

    // Hue, saturation and value, each 0 to 1 (Reanimated's RGBtoHSV)
    function hsvOf(r: double, g: double, b: double): double[]
    {
        const max = Math.max(r, Math.max(g, b));
        const min = Math.min(r, Math.min(g, b));
        const d = max - min;
        let h = 0.0;
        if (max != min)
        {
            if (max == r) { h = (g - b + d * (g < b ? 6.0 : 0.0)) / (6.0 * d); }
            else if (max == g) { h = (b - r + d * 2.0) / (6.0 * d); }
            else { h = (r - g + d * 4.0) / (6.0 * d); }
        }
        return [h, max == 0.0 ? 0.0 : d / max, max / 255.0];
    }

    function rgbOfHsv(h: double, s: double, v: double): double[]
    {
        const i = (int)Math.floor(h * 6.0);
        const f = h * 6.0 - i;
        const p = v * (1.0 - s);
        const q = v * (1.0 - f * s);
        const t = v * (1.0 - (1.0 - f) * s);
        let r = v;
        let g = t;
        let b = p;
        const sector = ((i % 6) + 6) % 6;
        if (sector == 1) { r = q; g = v; b = p; }
        else if (sector == 2) { r = p; g = v; b = t; }
        else if (sector == 3) { r = p; g = q; b = v; }
        else if (sector == 4) { r = t; g = p; b = v; }
        else if (sector == 5) { r = v; g = p; b = q; }
        return [(double)whole(r * 255.0), (double)whole(g * 255.0), (double)whole(b * 255.0)];
    }

    function cbrt(x: double): double { return x < 0.0 ? -Math.pow(-x, 1.0 / 3.0) : Math.pow(x, 1.0 / 3.0); }

    function toLinear(c: double): double
    {
        const a = Math.abs(c);
        if (a <= 0.04045) { return c / 12.92; }
        return (c < 0.0 ? -1.0 : 1.0) * Math.pow((a + 0.055) / 1.055, 2.4);
    }

    function fromLinear(c: double): double
    {
        const a = Math.abs(c);
        if (a > 0.0031308) { return (c < 0.0 ? -1.0 : 1.0) * (1.055 * Math.pow(a, 1.0 / 2.4) - 0.055); }
        return c * 12.92;
    }

    // OKLab, from the channels as Reanimated gives them (0 to 255)
    function oklabOf(r8: double, g8: double, b8: double): double[]
    {
        const r = toLinear(r8);
        const g = toLinear(g8);
        const b = toLinear(b8);
        const l1 = cbrt(0.41222147079999993 * r + 0.5363325363 * g + 0.0514459929 * b);
        const m1 = cbrt(0.2119034981999999 * r + 0.6806995450999999 * g + 0.1073969566 * b);
        const s1 = cbrt(0.08830246189999998 * r + 0.2817188376 * g + 0.6299787005000002 * b);
        const grey = r8 == g8 && g8 == b8;
        return [0.2104542553 * l1 + 0.793617785 * m1 - 0.0040720468 * s1,
            grey ? 0.0 : 1.9779984951 * l1 - 2.428592205 * m1 + 0.4505937099 * s1,
            grey ? 0.0 : 0.0259040371 * l1 + 0.7827717662 * m1 - 0.808675766 * s1];
    }

    function rgbOfOklab(l: double, a: double, b: double): double[]
    {
        const l3 = Math.pow(l * 0.99999999845051981432 + 0.39633779217376785678 * a + 0.21580375806075880339 * b, 3.0);
        const m3 = Math.pow(l * 1.0000000088817607767 - 0.1055613423236563494 * a - 0.063854174771705903402 * b, 3.0);
        const s3 = Math.pow(l * 1.0000000546724109177 - 0.089484182094965759684 * a - 1.2914855378640917399 * b, 3.0);
        return [fromLinear(4.076741661347994 * l3 - 3.307711590408193 * m3 + 0.230969928729428 * s3),
            fromLinear(-1.2684380040921763 * l3 + 2.6097574006633715 * m3 - 0.3413193963102197 * s3),
            fromLinear(-0.004196086541837188 * l3 - 0.7034186144594493 * m3 + 1.7076147009309444 * s3)];
    }

    /**
     * Whether text is a colour React Native knows.
     *
     * @param value Anything.
     * @returns Whether it is a colour.
     */
    public function isColor(value: any): bool { return value is string text && colourOf(text) != null; }

    /**
     * A colour as React Native's number for it, `0xAARRGGBB` (null when it is not one).
     *
     * @param color A CSS colour.
     * @returns Its number.
     */
    public function processColor(color: string): int?
    {
        if (color == "transparent") { return 0; }
        const c = colourOf(color);
        if (c == null) { return null; }
        return colourNumber(c[0], c[1], c[2], c[3]);
    }

    /**
     * A colour as `[r, g, b, a]`, each 0 to 1.
     *
     * @param color A CSS colour.
     * @returns Its channels.
     */
    public function convertToRGBA(color: string): double[]
    {
        const c = colourOf(color) ?? [0.0, 0.0, 0.0, 0.0];
        return [c[0] / 255.0, c[1] / 255.0, c[2] / 255.0, c[3]];
    }
}
