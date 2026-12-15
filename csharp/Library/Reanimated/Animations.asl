// Reanimated's animations: descriptions of how a shared value moves (`withTiming`, `withSpring`, `withDecay`) and how
// they combine (`withSequence`, `withDelay`, `withRepeat`, `withClamp`). Nothing moves until one is given to a value
// (`sv.set(withTiming(1))`); then it runs natively, frame by frame, its callback told when it ends.
//
//     scale.set(withSequence(withTiming(1.2, { duration: 120 }), withSpring(1)));
//     rotation.set(withRepeat(withTiming(360, { duration: 2000, easing: Easing.linear }), -1));
module Reanimated
{
    import { List } from System.Collections;

    /** Told when an animation ends: true when it finished, false when something stopped it. */
    public type AnimationCallback = (finished: bool) => void;

    /** Whether an animation follows the system's reduce motion setting (it then ends at once where it is going). */
    public static class ReduceMotion
    {
        /** As the system says (the default). */
        public const System: string = "system";

        /** Always reduced: at once where it is going. */
        public const Always: string = "always";

        /** Never reduced. */
        public const Never: string = "never";
    }

    /** A curve from nought to one, as data the native side runs (Reanimated's Easing). */
    public class EasingFunction
    {
        /** It as JSON: a name ("cubic"), or `{ f, a, e }` (the curve, its numbers, the curve it changes). */
        public spec: any;

        /**
         * @param spec It as JSON.
         */
        public EasingFunction(spec: any) { self.spec = spec; }
    }

    /** Reanimated's Easing: React Native's curves, run natively. */
    public static class Easing
    {
        /** Straight: the share of time is the share of the way. */
        public static linear: EasingFunction = new EasingFunction("linear");

        /** A gentle start (bezier 0.42, 0, 1, 1). */
        public static ease: EasingFunction = new EasingFunction("ease");

        /** t². */
        public static quad: EasingFunction = new EasingFunction("quad");

        /** t³. */
        public static cubic: EasingFunction = new EasingFunction("cubic");

        /** A quarter of a sine. */
        public static sin: EasingFunction = new EasingFunction("sin");

        /** A quarter of a circle. */
        public static circle: EasingFunction = new EasingFunction("circle");

        /** Exponential. */
        public static exp: EasingFunction = new EasingFunction("exp");

        /** Bouncing to rest at the end. */
        public static bounce: EasingFunction = new EasingFunction("bounce");

        /**
         * t to the power n.
         *
         * @param n The power.
         * @returns The curve.
         */
        public static function poly(n: double): EasingFunction { return new EasingFunction({ f: "poly", a: [n] }); }

        /**
         * A spring's wobble.
         *
         * @param bounciness How many times it overshoots (1).
         * @returns The curve.
         */
        public static function elastic(bounciness: double = 1.0): EasingFunction { return new EasingFunction({ f: "elastic", a: [bounciness] }); }

        /**
         * Backing up a little before going.
         *
         * @param s How far back (1.70158).
         * @returns The curve.
         */
        public static function back(s: double = 1.70158): EasingFunction { return new EasingFunction({ f: "back", a: [s] }); }

        /**
         * A cubic bezier, as CSS's cubic-bezier.
         *
         * @param x1 The first control point's x.
         * @param y1 Its y.
         * @param x2 The second's x.
         * @param y2 Its y.
         * @returns The curve.
         * @example
         * Easing.bezier(0.25, 0.1, 0.25, 1)
         */
        public static function bezier(x1: double, y1: double, x2: double, y2: double): EasingFunction
        {
            return new EasingFunction({ f: "bezier", a: [x1, y1, x2, y2] });
        }

        /**
         * A staircase of n steps.
         *
         * @param n How many.
         * @param roundToNextStep Up to the next step (true) or down.
         * @returns The curve.
         */
        public static function steps(n: int, roundToNextStep: bool = true): EasingFunction
        {
            return new EasingFunction({ f: "steps", a: [(double)n, roundToNextStep ? 1.0 : 0.0] });
        }

        /**
         * A curve as it is.
         *
         * @param easing The curve.
         * @returns It.
         */
        public static function in(easing: EasingFunction): EasingFunction { return new EasingFunction({ f: "in", e: easing.spec }); }

        /**
         * A curve backwards: fast first, slow at the end.
         *
         * @param easing The curve.
         * @returns It backwards.
         * @example
         * Easing.out(Easing.cubic)
         */
        public static function out(easing: EasingFunction): EasingFunction { return new EasingFunction({ f: "out", e: easing.spec }); }

        /**
         * A curve forwards for the first half, backwards for the second.
         *
         * @param easing The curve.
         * @returns It both ways.
         */
        public static function inOut(easing: EasingFunction): EasingFunction { return new EasingFunction({ f: "inOut", e: easing.spec }); }
    }

    /** How a timing goes: `duration` (ms, 300) along `easing` (inOut(quad)). */
    public type WithTimingConfig = { duration?: double, easing?: EasingFunction, reduceMotion?: string };

    /**
     * How a spring goes, as Reanimated 4's: its physics (`stiffness` 900, `damping` 120, `mass` 4), or a `duration`
     * (ms, 550; it settles in about 1.5 times that) and a `dampingRatio` (1); `velocity` added to its own,
     * `overshootClamping` to stop at the target, `energyThreshold` (6e-9: at rest once its energy is that part of what
     * it started with), `clamp` (`{ min, max }`: damped enough that its bounces stay within).
     */
    public type WithSpringConfig = {
        stiffness?: double, damping?: double, mass?: double, duration?: double, dampingRatio?: double, velocity?: double,
        overshootClamping?: bool, energyThreshold?: double, clamp?: WithClampConfig, reduceMotion?: string,
    };

    /** Reanimated 4's gentle spring (its default): stiffness 900, damping 120, mass 4. */
    public const GentleSpringConfig: WithSpringConfig = { stiffness: 900.0, damping: 120.0, mass: 4.0 };

    /** The gentle spring by its time: 550 ms, damping ratio 1. */
    public const GentleSpringConfigWithDuration: WithSpringConfig = { duration: 550.0, dampingRatio: 1.0 };

    /** A quick spring that does not overshoot: stiffness 900, damping 110, mass 4. */
    public const SnappySpringConfig: WithSpringConfig = { stiffness: 900.0, damping: 110.0, mass: 4.0, overshootClamping: true };

    /** The snappy spring by its time: 550 ms, damping ratio 0.92. */
    public const SnappySpringConfigWithDuration: WithSpringConfig = { duration: 550.0, dampingRatio: 0.92, overshootClamping: true };

    /** A spring that wobbles: stiffness 900, damping 90, mass 4. */
    public const WigglySpringConfig: WithSpringConfig = { stiffness: 900.0, damping: 90.0, mass: 4.0 };

    /** The wiggly spring by its time: 550 ms, damping ratio 0.75. */
    public const WigglySpringConfigWithDuration: WithSpringConfig = { duration: 550.0, dampingRatio: 0.75 };

    /** Reanimated 3's default spring: stiffness 100, damping 10, mass 1. */
    public const Reanimated3DefaultSpringConfig: WithSpringConfig = { stiffness: 100.0, damping: 10.0, mass: 1.0 };

    /** Reanimated 3's default by its time: 1333 ms, damping ratio 0.5. */
    public const Reanimated3DefaultSpringConfigWithDuration: WithSpringConfig = { duration: 1333.0, dampingRatio: 0.5 };

    /**
     * How a decay goes: from `velocity` (units a second; its own when not given), slowing by `deceleration` (0.998)
     * each millisecond, held in `clamp` ([min, max]) or springing back past it (`rubberBandEffect`, by
     * `rubberBandFactor`), the velocity times `velocityFactor`.
     */
    public type WithDecayConfig = {
        velocity?: double, deceleration?: double, clamp?: double[], rubberBandEffect?: bool, rubberBandFactor?: double,
        velocityFactor?: double, reduceMotion?: string,
    };

    /** The bounds of withClamp. */
    public type WithClampConfig = { min?: double, max?: double, reduceMotion?: string };

    /** An animation: what `withTiming` and the rest make, given to a shared value's `set`. */
    public class Animation
    {
        /** "timing", "spring", "decay", "sequence", "delay", "repeat", "clamp". */
        public kind: string;

        /** Its numbers, as JSON. */
        public fields: any;

        /** What it runs (a sequence's steps; the one a delay, a repeat or a clamp runs). */
        public children: List<Animation>;

        /** Told when it ends. */
        public callback: AnimationCallback;

        /**
         * @param kind What it is.
         * @param fields Its numbers.
         * @param children What it runs.
         * @param callback Told when it ends.
         */
        public Animation(kind: string, fields: any, children: List<Animation>, callback: AnimationCallback)
        {
            self.kind = kind;
            self.fields = fields;
            self.children = children;
            self.callback = callback;
        }

        /**
         * It as the native side reads it, its callbacks kept (each start keeps them again). Not for apps.
         *
         * @returns The JSON's object.
         */
        public function spec(): any { return self.specFor(null, true); }

        /**
         * It for one channel of a value made of several numbers: each target is that channel's number of it, and only
         * one channel keeps the callbacks. Not for apps.
         *
         * @param project A target's number for the channel (null: the target as it is).
         * @param callbacks Whether its callbacks are kept.
         * @returns The JSON's object.
         */
        public function specFor(project: (to: any) => double, callbacks: bool): any
        {
            const made: any = {};
            made.k = self.kind;
            if (self.fields != null)
            {
                foreach (const key in Object.keys(self.fields))
                {
                    const value = self.fields[key];
                    if (value == null) { continue; }
                    made[key] = key == "to" && project != null ? project(value) : value;
                }
            }
            if (callbacks && self.callback != null) { made.callback = Runtime.keep(self.callback); }
            if (self.children != null)
            {
                if (self.kind == "sequence")
                {
                    const steps = new List<any>();
                    foreach (const child in self.children) { steps.add(child.specFor(project, callbacks)); }
                    made.animations = steps;
                }
                else if (self.children.count() > 0) { made.animation = self.children.get(0).specFor(project, callbacks); }
            }
            return made;
        }

        /**
         * Where it first goes (a timing's or a spring's target, the first of a sequence's), or null. Not for apps.
         *
         * @returns The target.
         */
        public function target(): any
        {
            if (self.fields != null && self.fields.to != null) { return self.fields.to; }
            if (self.children == null) { return null; }
            foreach (const child in self.children)
            {
                const found = child.target();
                if (found != null) { return found; }
            }
            return null;
        }

        /**
         * Where it ends (the last target), or null. Not for apps.
         *
         * @returns The target.
         */
        public function lastTarget(): any
        {
            if (self.fields != null && self.fields.to != null) { return self.fields.to; }
            if (self.children == null) { return null; }
            for (let i = self.children.count() - 1; i >= 0; i--)
            {
                const found = self.children.get(i).lastTarget();
                if (found != null) { return found; }
            }
            return null;
        }

        /** It ended at once (nothing to move): its callbacks, and its parts', hear true. Not for apps. */
        public function finish()
        {
            if (self.children != null) { foreach (const child in self.children) { child.finish(); } }
            if (self.callback != null) { self.callback(true); }
        }
    }

    function one(animation: Animation): List<Animation>
    {
        const list = new List<Animation>();
        if (animation != null) { list.add(animation); }
        return list;
    }

    /**
     * To a number in a time, along a curve.
     *
     * @param toValue Where to.
     * @param config `duration` (ms, 300), `easing` (inOut(quad)), `reduceMotion`.
     * @param callback Told when it ends.
     * @returns The animation.
     * @example
     * opacity.set(withTiming(0, { duration: 200 }));
     */
    public function withTiming(toValue: double, config?: WithTimingConfig, callback?: AnimationCallback): Animation
    {
        return new Animation("timing", {
            to: toValue,
            duration: config?.duration,
            easing: config?.easing?.spec,
            reduceMotion: config?.reduceMotion,
        }, null, callback);
    }

    /**
     * To a value of any kind in a time (a colour, `"90deg"`, an array or object of numbers), each number in it on its
     * own channel: for a `SharedValue<T>`.
     *
     * @param toValue Where to.
     * @param config `duration`, `easing`, `reduceMotion`.
     * @param callback Told when it ends.
     * @returns The animation.
     * @example
     * tint.set(withTiming("#f5c542"));
     */
    public function withTiming(toValue: any, config?: WithTimingConfig, callback?: AnimationCallback): Animation
    {
        return new Animation("timing", {
            to: toValue,
            duration: config?.duration,
            easing: config?.easing?.spec,
            reduceMotion: config?.reduceMotion,
        }, null, callback);
    }

    /**
     * To a number on a spring, carrying the value's velocity in.
     *
     * @param toValue Where to.
     * @param config Its physics, or a duration and a damping ratio.
     * @param callback Told when it ends.
     * @returns The animation.
     * @example
     * offset.set(withSpring(0, { damping: 12, stiffness: 180, mass: 1 }));
     */
    public function withSpring(toValue: double, config?: WithSpringConfig, callback?: AnimationCallback): Animation
    {
        return new Animation("spring", springFields(toValue, config), null, callback);
    }

    /**
     * To a value of any kind on a spring (a colour, an array or object of numbers), each number on its own channel.
     *
     * @param toValue Where to.
     * @param config Its physics.
     * @param callback Told when it ends.
     * @returns The animation.
     * @example
     * point.set(withSpring({ x: 120.0, y: 40.0 }));
     */
    public function withSpring(toValue: any, config?: WithSpringConfig, callback?: AnimationCallback): Animation
    {
        return new Animation("spring", springFields(toValue, config), null, callback);
    }

    function springFields(toValue: any, config?: WithSpringConfig): any
    {
        return {
            to: toValue,
            stiffness: config?.stiffness,
            damping: config?.damping,
            mass: config?.mass,
            duration: config?.duration,
            dampingRatio: config?.dampingRatio,
            velocity: config?.velocity,
            overshootClamping: config?.overshootClamping,
            energyThreshold: config?.energyThreshold,
            clamp: config?.clamp,
            reduceMotion: config?.reduceMotion,
        };
    }

    /**
     * Coasting from a speed to a stop (a flick let go).
     *
     * @param config Its velocity, deceleration and bounds.
     * @param callback Told when it ends.
     * @returns The animation.
     * @example
     * offset.set(withDecay({ velocity: e.velocityX, clamp: [0, 300] }));
     */
    public function withDecay(config?: WithDecayConfig, callback?: AnimationCallback): Animation
    {
        return new Animation("decay", {
            velocity: config?.velocity,
            deceleration: config?.deceleration,
            clamp: config?.clamp,
            rubberBandEffect: config?.rubberBandEffect,
            rubberBandFactor: config?.rubberBandFactor,
            velocityFactor: config?.velocityFactor,
            reduceMotion: config?.reduceMotion,
        }, null, callback);
    }

    /**
     * Animations one after another, each from where the last ended.
     *
     * @param animations The animations.
     * @returns The animation.
     * @example
     * scale.set(withSequence(withTiming(1.3, { duration: 100 }), withSpring(1)));
     */
    public function withSequence(...animations: Animation[]): Animation
    {
        const list = new List<Animation>();
        foreach (const animation in animations) { if (animation != null) { list.add(animation); } }
        return new Animation("sequence", null, list, null);
    }

    // Animations one after another, from a list
    function sequenceOf(list: List<Animation>): Animation { return new Animation("sequence", null, list, null); }

    /**
     * An animation that starts later.
     *
     * @param delayMs How long it waits (ms).
     * @param animation The animation.
     * @param reduceMotion Whether reduced motion skips the wait.
     * @returns The animation.
     */
    public function withDelay(delayMs: double, animation: Animation, reduceMotion?: string): Animation
    {
        return new Animation("delay", { delay: delayMs, reduceMotion: reduceMotion }, one(animation), null);
    }

    /**
     * An animation again and again: `numberOfReps` times (2), for ever when not above 0; there and back when `reverse`.
     *
     * @param animation The animation.
     * @param numberOfReps How many times (-1: for ever).
     * @param reverse Whether every other time goes back.
     * @param callback Told when it ends.
     * @param reduceMotion Whether reduced motion runs it once.
     * @returns The animation.
     * @example
     * pulse.set(withRepeat(withTiming(1.1, { duration: 600 }), -1, true));
     */
    public function withRepeat(animation: Animation, numberOfReps: int = 2, reverse: bool = false, callback?: AnimationCallback,
        reduceMotion?: string): Animation
    {
        return new Animation("repeat", { numberOfReps: numberOfReps, reverse: reverse, reduceMotion: reduceMotion }, one(animation), callback);
    }

    /**
     * An animation held between bounds (a spring that may not overshoot the edge).
     *
     * @param config `min` and `max`.
     * @param animation The animation.
     * @returns The animation.
     */
    public function withClamp(config: WithClampConfig, animation: Animation): Animation
    {
        return new Animation("clamp", { min: config.min, max: config.max, reduceMotion: config.reduceMotion }, one(animation), null);
    }
}
