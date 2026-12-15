// The rest of Reanimated's API: the device's sensors as shared values (useAnimatedSensor), event handlers (useEvent,
// useHandler, useComposedEventHandler), commands and native props on an animated ref, mappers started by hand, custom
// animations (defineAnimation), the configuration components (ReducedMotionConfig, PerformanceMonitor), Animated.FlatList,
// the worklet functions (one thread here: each gives the function back) and the testing helpers.
module Reanimated
{
    import { Tag, Components, Element, Surface, Commit, Events } from React;
    import { useRef, useEffect, useLayoutEffect } from React.Hooks;
    import { View, Text, FlatList, AccessibilityInfo } from React.Native;
    import { Accelerometer, Gyroscope, Magnetometer, DeviceMotion, GRAVITY } from Expo.Sensors;
    import { Subscription } from Expo;
    import { List, Map } from System.Collections;
    import { Math, Promise } from System;

    // ---- sensors -----------------------------------------------------------------------------------------------------

    /** Reanimated's sensors. */
    public static class SensorType
    {
        /** Acceleration, gravity included (m/s²). */
        public const ACCELEROMETER: int = 1;

        /** Rotation rate (rad/s). */
        public const GYROSCOPE: int = 2;

        /** Gravity alone (m/s²). */
        public const GRAVITY: int = 3;

        /** The magnetic field (µT). */
        public const MAGNETIC_FIELD: int = 4;

        /** How the device is held: a quaternion and yaw, pitch and roll (radians). */
        public const ROTATION: int = 5;
    }

    /** How the interface is turned: a sensor's values are turned with it when `adjustToInterfaceOrientation`. */
    public static class InterfaceOrientation
    {
        public const ROTATION_0: int = 0;
        public const ROTATION_90: int = 90;
        public const ROTATION_180: int = 180;
        public const ROTATION_270: int = 270;
    }

    /** iOS's reference frames for the rotation sensor (the device decides here). */
    public static class IOSReferenceFrame
    {
        public const XArbitraryZVertical: int = 0;
        public const XArbitraryCorrectedZVertical: int = 1;
        public const XMagneticNorthZVertical: int = 2;
        public const XTrueNorthZVertical: int = 3;
        public const Auto: int = 4;
    }

    /** A three-axis reading. */
    public type Value3D = { x: double, y: double, z: double, interfaceOrientation: int };

    /** A rotation reading: a quaternion, and yaw, pitch and roll (radians). */
    public type ValueRotation = {
        qw: double, qx: double, qy: double, qz: double, yaw: double, pitch: double, roll: double, interfaceOrientation: int,
    };

    /** How a sensor is read: `interval` (ms, or "auto": every frame), turned with the interface or not. */
    public type SensorConfig = { interval?: any, adjustToInterfaceOrientation?: bool, iosReferenceFrame?: int };

    /** A sensor as a shared value: its last reading in `sensor.value`. */
    public class AnimatedSensor
    {
        /** The reading (a Value3D, or a ValueRotation for ROTATION). */
        public sensor: SharedValue<any>;

        /** Whether the device has it (false until it answers, and where there is none). */
        public isAvailable: bool = false;

        /** How it is read. */
        public config: SensorConfig;

        private subscription: Subscription = null;
        private stopped: bool = false;

        /**
         * @param sensor The reading.
         * @param config How it is read.
         */
        public AnimatedSensor(sensor: SharedValue<any>, config: SensorConfig)
        {
            self.sensor = sensor;
            self.config = config;
        }

        /** Stops reading it. */
        public function unregister()
        {
            self.stopped = true;
            if (self.subscription != null) { self.subscription.remove(); self.subscription = null; }
        }

        /**
         * Starts reading it. Not for apps.
         *
         * @param type Which sensor.
         */
        public function start(type: int)
        {
            const interval = self.config?.interval;
            const ms: double = interval is double || interval is int ? (double)interval : 16.0;
            const listener = (data: any) => { if (!self.stopped) { self.sensor.value = reading(type, data); } };
            if (type == SensorType.ACCELEROMETER) { Accelerometer.setUpdateInterval(ms); self.subscription = Accelerometer.addListener(listener); }
            else if (type == SensorType.GYROSCOPE) { Gyroscope.setUpdateInterval(ms); self.subscription = Gyroscope.addListener(listener); }
            else if (type == SensorType.MAGNETIC_FIELD) { Magnetometer.setUpdateInterval(ms); self.subscription = Magnetometer.addListener(listener); }
            else { DeviceMotion.setUpdateInterval(ms); self.subscription = DeviceMotion.addListener(listener); }
            const module = type == SensorType.ACCELEROMETER ? Accelerometer : type == SensorType.GYROSCOPE ? Gyroscope
                : type == SensorType.MAGNETIC_FIELD ? Magnetometer : DeviceMotion;
            module.isAvailableAsync().then(available => { self.isAvailable = available; return available; });
        }
    }

    function emptyReading(type: int): any
    {
        if (type == SensorType.ROTATION)
        {
            return { qw: 1.0, qx: 0.0, qy: 0.0, qz: 0.0, yaw: 0.0, pitch: 0.0, roll: 0.0, interfaceOrientation: 0 };
        }
        return { x: 0.0, y: 0.0, z: 0.0, interfaceOrientation: 0 };
    }

    // A reading of Expo's in Reanimated's units
    function reading(type: int, data: any): any
    {
        if (type == SensorType.ACCELEROMETER)
        {
            // Expo's is in g
            return { x: (double)data.x * GRAVITY, y: (double)data.y * GRAVITY, z: (double)data.z * GRAVITY, interfaceOrientation: 0 };
        }
        if (type == SensorType.GYROSCOPE || type == SensorType.MAGNETIC_FIELD)
        {
            return { x: (double)data.x, y: (double)data.y, z: (double)data.z, interfaceOrientation: 0 };
        }
        if (type == SensorType.GRAVITY)
        {
            // Gravity: acceleration with it, less acceleration without it
            const all = data.accelerationIncludingGravity;
            const own = data.acceleration;
            if (all == null) { return emptyReading(type); }
            const ox: double = own == null ? 0.0 : (double)own.x;
            const oy: double = own == null ? 0.0 : (double)own.y;
            const oz: double = own == null ? 0.0 : (double)own.z;
            return { x: (double)all.x - ox, y: (double)all.y - oy, z: (double)all.z - oz, interfaceOrientation: 0 };
        }
        // Rotation: yaw (alpha), pitch (beta) and roll (gamma), and their quaternion
        const r = data.rotation;
        if (r == null) { return emptyReading(type); }
        const yaw: double = (double)r.alpha;
        const pitch: double = (double)r.beta;
        const roll: double = (double)r.gamma;
        const cy = Math.cos(yaw * 0.5);
        const sy = Math.sin(yaw * 0.5);
        const cp = Math.cos(pitch * 0.5);
        const sp = Math.sin(pitch * 0.5);
        const cr = Math.cos(roll * 0.5);
        const sr = Math.sin(roll * 0.5);
        return {
            qw: cr * cp * cy + sr * sp * sy, qx: sr * cp * cy - cr * sp * sy, qy: cr * sp * cy + sr * cp * sy, qz: cr * cp * sy - sr * sp * cy,
            yaw: yaw, pitch: pitch, roll: roll, interfaceOrientation: 0,
        };
    }

    /**
     * A sensor of the device as a shared value, read while the component is there.
     *
     * @param sensorType `SensorType.ACCELEROMETER`, `GYROSCOPE`, `GRAVITY`, `MAGNETIC_FIELD` or `ROTATION`.
     * @param config How it is read.
     * @returns The sensor.
     * @example
     * const gravity = useAnimatedSensor(SensorType.GRAVITY);
     * const tilt = useAnimatedStyle(() => ({ transform: [{ translateX: gravity.sensor.value.x * 10.0 }] }));
     */
    public function useAnimatedSensor(sensorType: int, config?: SensorConfig): AnimatedSensor
    {
        const kept = useRef<AnimatedSensor>(null);
        if (kept.value == null) { kept.value = new AnimatedSensor(new SharedValue<any>(emptyReading(sensorType)), config); }
        useEffect(() => {
            const made = kept.value;
            made.start(sensorType);
            return () => { made.unregister(); };
        }, [sensorType]);
        return kept.value;
    }

    // ---- event handlers ----------------------------------------------------------------------------------------------

    /** What useHandler gives: a context that lasts, and whether the dependencies changed. */
    public class HandlerState
    {
        /** An object kept for the handlers' life. */
        public context: any = {};

        /** Whether the dependencies changed since the last render. */
        public doDependenciesDiffer: bool = true;

        /** Whether this is the web (never here). */
        public useWeb: bool = false;
    }

    /**
     * An event handler for an Animated component's event prop (a worklet run on the UI thread in Reanimated; here
     * the function itself, kept the same while it is).
     *
     * @param handler What hears the event.
     * @param eventNames The events it is for (unused here).
     * @param rebuild Whether to make it again.
     * @returns The handler.
     */
    public function useEvent(handler: (event: any) => void, eventNames?: string[], rebuild?: bool): (event: any) => void
    {
        const latest = useRef<(event: any) => void>(null);
        latest.value = handler;
        const held = useRef<(event: any) => void>(null);
        if (held.value == null || rebuild == true) { held.value = (event: any) => { latest.value(event); }; }
        return held.value;
    }

    /**
     * The state custom event hooks are built with: a context kept across renders, and whether `deps` changed.
     *
     * @param handlers The handlers (unused here but kept for the shape).
     * @param deps What they depend on.
     * @returns The state.
     */
    public function useHandler(handlers: any, deps?: any[]): HandlerState
    {
        const kept = useRef<HandlerState>(null);
        const before = useRef<any[]>(null);
        if (kept.value == null) { kept.value = new HandlerState(); }
        kept.value.doDependenciesDiffer = deps == null || before.value == null || !Commit.same(deps, before.value);
        before.value = deps;
        return kept.value;
    }

    /**
     * One event handler from several: each hears every event, in order (null ones skipped).
     *
     * @param handlers The handlers.
     * @returns The handler.
     * @example
     * const onScroll = useComposedEventHandler([trackHeader, trackFab]);
     */
    public function useComposedEventHandler(handlers: any[]): (event: any) => void
    {
        const latest = useRef<any[]>(null);
        latest.value = handlers;
        const held = useRef<(event: any) => void>(null);
        if (held.value == null)
        {
            held.value = (event: any) => {
                foreach (const one in latest.value)
                {
                    if (one == null) { continue; }
                    const call: (event: any) => void = one;
                    call(event);
                }
            };
        }
        return held.value;
    }

    // ---- refs: commands, native props, coordinates -------------------------------------------------------------------

    /**
     * A command to an Animated component's native view: a ScrollView's "scrollTo" `[x, y, animated]` or
     * "scrollToEnd" `[animated]`.
     *
     * @param ref Its handle.
     * @param commandName The command.
     * @param args Its arguments.
     */
    public function dispatchCommand(ref: AnimatedRef, commandName: string, args?: any[])
    {
        if (ref == null || ref.surface == null) { return; }
        if (commandName == "scrollTo")
        {
            const x: double = args != null && args.length > 0 ? (double)args[0] : 0.0;
            const y: double = args != null && args.length > 1 ? (double)args[1] : 0.0;
            const animated: bool = args != null && args.length > 2 ? (bool)args[2] : true;
            scrollTo(ref, x, y, animated);
        }
        else if (commandName == "scrollToEnd")
        {
            const animated: bool = args != null && args.length > 0 ? (bool)args[0] : true;
            ref.surface.commits().propEntry(ref.id, "scrollTo", { x: ref.horizontal ? 1.0e9 : 0.0, y: ref.horizontal ? 0.0 : 1.0e9, animated: animated });
        }
    }

    /**
     * Props set straight on an Animated component's element, with no render (Reanimated's setNativeProps): its
     * `style` entries, and other props as they are.
     *
     * @param ref Its handle.
     * @param props The props: `{ style: { backgroundColor: "red" } }`, or style entries themselves.
     */
    public function setNativeProps(ref: AnimatedRef, props: any)
    {
        if (ref == null || ref.surface == null || props == null) { return; }
        const commit = ref.surface.commits();
        foreach (const key in Object.keys(props))
        {
            const value = props[key];
            if (key == "style" && value != null)
            {
                foreach (const name in Object.keys(value)) { commit.styleEntry(ref.id, name, value[name]); }
            }
            else { commit.propEntry(ref.id, key, value); }
        }
    }

    /** A point in a component's own space. */
    public type ComponentCoords = { x: double, y: double };

    /**
     * A point on the screen in an Animated component's own space (its top left corner nought).
     *
     * @param ref Its handle.
     * @param absoluteX The point across the screen.
     * @param absoluteY Down the screen.
     * @returns The point, or null before it has been laid out.
     */
    public function getRelativeCoords(ref: AnimatedRef, absoluteX: double, absoluteY: double): ComponentCoords?
    {
        const where = measure(ref);
        if (where == null) { return null; }
        const made: ComponentCoords = { x: absoluteX - where.pageX, y: absoluteY - where.pageY };
        return made;
    }

    /** Gesture handler's state set from a worklet: gestures here are handled by the components. */
    public function setGestureState(handlerTag: int, newState: int) { }

    // ---- mappers -----------------------------------------------------------------------------------------------------

    // The mappers started by hand, by id
    class StartedMappers
    {
        public static all: Map<int, Mapper> = new Map<int, Mapper>();
        public static next: int = 1;
    }

    /**
     * Runs a function now and again whenever a shared value it reads moves (what animated styles are made of).
     *
     * @param worklet The function.
     * @param inputs Its inputs (read as it runs; this list is not needed here).
     * @returns The mapper's id, for stopMapper.
     */
    public function startMapper(worklet: () => void, inputs?: any[]): int
    {
        Runtime.start();
        const mapper = new Mapper(worklet);
        const id = StartedMappers.next;
        StartedMappers.next = id + 1;
        StartedMappers.all.set(id, mapper);
        mapper.run();
        return id;
    }

    /**
     * Stops a mapper startMapper started.
     *
     * @param mapperId Its id.
     */
    public function stopMapper(mapperId: int)
    {
        if (!StartedMappers.all.has(mapperId)) { return; }
        StartedMappers.all.get(mapperId).dispose();
        StartedMappers.all.removeKey(mapperId);
    }

    // ---- custom animations ---------------------------------------------------------------------------------------------

    /**
     * An animation of one's own (Reanimated's defineAnimation): `factory` makes an object with `onStart(animation, value,
     * now, previous)` and `onFrame(animation, now): bool` (true when it ends), its value in `current`. Run in the script
     * each frame (the library's animations run natively); given to a shared value's `set` on its own.
     *
     * @param starting Where it starts (unused here: onStart is told).
     * @param factory Makes the animation's object.
     * @returns The animation.
     * @example
     * const wobble = defineAnimation(0, () => ({
     *     onStart: (a: any, value: double, now: double, previous: any) => { a.start = now; a.from = value; },
     *     onFrame: (a: any, now: double) => { a.current = a.from + Math.sin((now - a.start) / 50.0) * 10.0; return now - a.start > 500.0; },
     * }));
     */
    public function defineAnimation(starting: any, factory: () => any): Animation
    {
        return new Animation("custom", { factory: factory }, null, null);
    }

    // ---- worklets, runtimes, configuration -------------------------------------------------------------------------------

    /** A runtime of worklets: here there is one thread, so it is a name. */
    public class WorkletRuntime
    {
        public name: string;

        public WorkletRuntime(name: string) { self.name = name; }
    }

    /**
     * @param name Its name.
     * @param initializer Run at once.
     * @returns A runtime (one thread here).
     */
    public function createWorkletRuntime(name: string, initializer?: () => void): WorkletRuntime
    {
        if (initializer != null) { initializer(); }
        return new WorkletRuntime(name);
    }

    /**
     * @param runtime The runtime.
     * @param fn The function.
     * @returns The function itself (one thread here).
     */
    public function runOnRuntime<T>(runtime: WorkletRuntime, fn: T): T { return fn; }

    /**
     * @param fn The function.
     * @returns The function itself (one thread here).
     */
    public function executeOnUIRuntimeSync<T>(fn: T): T { return fn; }

    /**
     * @param value Anything.
     * @returns Whether it is a function (every function is a worklet here).
     */
    public function isWorkletFunction(value: any): bool { return value != null && !(value is string) && !(value is double) && !(value is bool); }

    /**
     * @param value Anything.
     * @returns It (nothing is copied between threads here).
     */
    public function makeShareableCloneRecursive<T>(value: T): T { return value; }

    /**
     * A prop adapter for animatedProps: props reach the element as they are here.
     *
     * @param adapter The adapter.
     * @param nativeProps Its native props.
     * @returns The adapter.
     */
    public function createAnimatedPropAdapter(adapter: any, nativeProps?: string[]): any { return adapter; }

    /** @returns Whether Reanimated is set up (always). */
    public function isConfigured(): bool { return true; }

    /** @returns Whether this is Reanimated 3 (it is Reanimated 4's API). */
    public function isReanimated3(): bool { return false; }

    /** The version of Reanimated this follows. */
    public const reanimatedVersion: string = "4.1.6";

    /** Whether layout animations play (enableLayoutAnimations). Not for apps. */
    public static class LayoutAnimations
    {
        public static enabled: bool = true;
        public static flags: Map<string, bool> = new Map<string, bool>();
    }

    /**
     * Turns layout animations (entering, exiting, layout) on or off for the app.
     *
     * @param flag Whether they play.
     */
    public function enableLayoutAnimations(flag: bool) { LayoutAnimations.enabled = flag; }

    /**
     * @param name A feature flag.
     * @returns Whether it is on (none are, here).
     */
    public function getStaticFeatureFlag(name: string): bool { return false; }

    /**
     * @param name A feature flag.
     * @param value On or off.
     */
    public function setDynamicFeatureFlag(name: string, value: bool) { LayoutAnimations.flags.set(name, value); }

    /** Reanimated's log levels. */
    public static class ReanimatedLogLevel
    {
        public const warn: int = 1;
        public const error: int = 2;
    }

    /** How Reanimated logs: its `level`, and whether misuse is reported (`strict`). */
    public type LoggerConfig = { level?: int, strict?: bool };

    /**
     * How Reanimated logs (its warnings are the compiler's here).
     *
     * @param config The level and strictness.
     */
    public function configureReanimatedLogger(config: LoggerConfig) { }

    /** Reanimated's old name for Extrapolation. */
    public const Extrapolate = Extrapolation;

    /** An interpolateColor configuration kept as a shared value (useInterpolateConfig). */
    public type InterpolateConfig = { inputRange: double[], outputRange: string[], colorSpace: string, options: InterpolationOptions };

    /**
     * An interpolateColor configuration kept for the component's life.
     *
     * @param inputRange The points.
     * @param outputRange The colours.
     * @param colorSpace "RGB", "HSV" or "LAB".
     * @param options Gamma and hue correction.
     * @returns It, as a shared value.
     */
    public function useInterpolateConfig(inputRange: double[], outputRange: string[], colorSpace: string = "RGB",
        options?: InterpolationOptions): SharedValue<InterpolateConfig>
    {
        const config: InterpolateConfig = { inputRange: inputRange, outputRange: outputRange, colorSpace: colorSpace, options: options };
        return useSharedValue<InterpolateConfig>(config);
    }

    // ---- components ----------------------------------------------------------------------------------------------------

    /** What ReducedMotionConfig takes: `mode`, a ReduceMotion. */
    public type ReducedMotionConfigProps = { mode?: string, children?: any[] };

    /**
     * Every animation that follows the system's reduce motion (ReduceMotion.System) follows `mode` instead while this
     * is there: `ReduceMotion.Always` or `ReduceMotion.Never`.
     *
     * @example
     * <ReducedMotionConfig mode={ReduceMotion.Never}><App /></ReducedMotionConfig>
     */
    public function ReducedMotionConfig({ mode = "system", children = null }: ReducedMotionConfigProps): Tag
    {
        return Components.use("ReducedMotionConfig", "", () => {
            useLayoutEffect(() => {
                const before = Runtime.motionMode;
                Runtime.motionMode = mode;
                return () => { Runtime.motionMode = before; };
            }, [mode]);
            return Element.group(Element.kids(children));
        });
    }

    /** What PerformanceMonitor takes: how many frames its numbers average (`smoothingFrames`). */
    public type PerformanceMonitorProps = { smoothingFrames?: int };

    /**
     * Frames a second, shown in a corner: the script's frames (what Reanimated calls JS) and the UI's (here the same
     * frames; both are shown as Reanimated shows them).
     */
    public function PerformanceMonitor({ smoothingFrames = 20 }: PerformanceMonitorProps): Tag
    {
        return Components.use("PerformanceMonitor", "", () => {
            const fps = useSharedValue(0.0);
            const times = useRef<List<double>>(null);
            if (times.value == null) { times.value = new List<double>(); }
            useFrameCallback(frame => {
                const list = times.value;
                if (frame.timeSincePreviousFrame == null) { return; }
                list.add(frame.timeSincePreviousFrame ?? 16.0);
                if (list.count() > Math.max(1, smoothingFrames)) { list.removeAt(0); }
                let total = 0.0;
                foreach (const t in list) { total = total + t; }
                fps.value = total <= 0.0 ? 0.0 : 1000.0 * list.count() / total;
            });
            const shown = useAnimatedProps(() => ({ text: $"JS {Math.round(fps.value)} · UI {Math.round(fps.value)}" }));
            return View({ style: monitorBox, pointerEvents: "none", children: [Animated.Text({ style: monitorText, animatedProps: shown })] });
        });
    }

    const monitorBox: any = { position: "absolute", top: 8, right: 8, paddingHorizontal: 8, paddingVertical: 4, borderRadius: 6,
        backgroundColor: "rgba(0, 0, 0, 0.6)" };
    const monitorText: any = { fontSize: 12, color: "#ffffff" };

    // ---- testing ---------------------------------------------------------------------------------------------------------

    /** Sets Reanimated up for tests (nothing to set here). */
    public function setUpTests() { }

    /**
     * Runs a test with Reanimated's clock in its hands (here frames are stepped with advanceAnimationByTime).
     *
     * @param test The test.
     */
    public function withReanimatedTimer(test: () => void) { test(); }

    /**
     * Moves every animation on by a time, in frames of 16 ms.
     *
     * @param time Milliseconds.
     */
    public function advanceAnimationByTime(time: double = 16.0)
    {
        let left = time;
        while (left > 0.0)
        {
            const step = Math.min(left, 16.0);
            Runtime.frame(step / 1000.0);
            left = left - step;
        }
    }

    /**
     * Moves every animation on by frames of 16 ms.
     *
     * @param count How many.
     */
    public function advanceAnimationByFrame(count: int) { for (let i = 0; i < count; i++) { Runtime.frame(0.016); } }

    /**
     * What an animated style gives now: its opacity and transforms (as numbers, angles in degrees) and its other
     * entries.
     *
     * @param style The animated style.
     * @returns The style.
     */
    public function getAnimatedStyle(style: AnimatedStyle): any { return style.current(); }

    // ---- Animated.FlatList --------------------------------------------------------------------------------------------

    /** What an Animated.FlatList takes: a FlatList's props, and how its rows move (`itemLayoutAnimation`). */
    public type AnimatedFlatListProps = {
        key?: string, data: any, renderItem: (info: any) => Tag, keyExtractor?: (item: any, index: int) => string,
        ItemSeparatorComponent?: () => Tag, ListHeaderComponent?: Tag, ListFooterComponent?: Tag, ListEmptyComponent?: Tag,
        onEndReached?: Events.Handler, onEndReachedThreshold?: double, extraData?: any, horizontal?: bool, style?,
        className?: string, cls?: string, itemHeight?: float, numColumns?: int, gap?: float, variableHeights?: bool,
        focusGroup?: bool, onPressItem?: Events.IntHandler, onHoverItem?: Events.IntHandler,
        itemLayoutAnimation?: LayoutTransition, skipEnteringExitingAnimations?: bool,
    };

    /**
     * A FlatList whose rows move as `itemLayoutAnimation` says when the layout moves them (rows added or taken away
     * above them). Its rows are drawn, not mounted, as a FlatList's are: they have no entering or exiting animations
     * (`skipEnteringExitingAnimations` is how they are).
     */
    public function AnimatedFlatList({
        key = "", data, renderItem, keyExtractor = null, ItemSeparatorComponent = null, ListHeaderComponent = null,
        ListFooterComponent = null, ListEmptyComponent = null, onEndReached = null, onEndReachedThreshold = 0.5, extraData = null,
        horizontal = false, style = null, className = "", cls = "", itemHeight = 0.0f, numColumns = 1, gap = 0.0f,
        variableHeights = false, focusGroup = true, onPressItem = null, onHoverItem = null, itemLayoutAnimation = null,
        skipEnteringExitingAnimations = false,
    }: AnimatedFlatListProps): Tag
    {
        const spec = itemLayoutAnimation?.spec();
        const rows = spec == null ? renderItem : (info: any) => {
            const row = Components.expand(renderItem(info));
            if (row != null) { row.prop("layout", spec); }
            return row;
        };
        return FlatList({ key, data, renderItem: rows, keyExtractor, ItemSeparatorComponent, ListHeaderComponent, ListFooterComponent,
            ListEmptyComponent, onEndReached, onEndReachedThreshold, extraData, horizontal, style, className, cls, itemHeight,
            numColumns, gap, variableHeights, focusGroup, onPressItem, onHoverItem });
    }
}
