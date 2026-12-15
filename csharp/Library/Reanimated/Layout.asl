// Reanimated's layout animations: how an Animated component comes in (`entering`), goes out (`exiting`) and moves when
// the layout moves it (`layout`). Each is Reanimated's own: its initial values, and for each value the animation that
// takes it where it goes (a timing, or a spring after `.springify()`), sent to the host as tracks that Reanimated's
// engine steps natively on the element's canvas item. Numbers that come from the window, the element's box or the move
// are worked out by the host as the animation starts.
//
//     <Animated.View entering={FadeInUp.duration(250).delay(index * 40.0)} exiting={FadeOut} layout={LinearTransition} />
//     <Animated.View entering={BounceInDown.withCallback(finished => { if (finished) { landed(); } })} />
//     const pop = new Keyframe({ from: { transform: [{ scale: 0.5 }] }, to: { transform: [{ scale: 1.0 }], easing: Easing.out(Easing.back()) } });
module Reanimated
{
    import { AccessibilityInfo } from React.Native;
    import { List, Map } from System.Collections;
    import { Math, Random } from System;

    // ---- numbers worked out by the host ----------------------------------------------------------------------------

    // A symbol times a factor: "W", "H" the window; "x", "y" the element's place in its parent and "w", "h" its size;
    // "dx", "dy" how far a layout move left it from its new place
    function sym(name: string, k: double): any { return { s: name, k: k }; }

    function sum(a: any, b: any): any { return { op: "+", a: [a, b] }; }

    function most(a: any, b: any): any { return { op: "max", a: [a, b] }; }

    function least(a: any, b: any): any { return { op: "min", a: [a, b] }; }

    function size(a: any): any { return { op: "abs", a: [a] }; }

    const random = new Random();

    // An angle: a number of degrees, or text ("45deg", "0.5rad", "0.25turn", "0.3": radians)
    function degrees(value: any): double
    {
        if (value is string text)
        {
            if (text.endsWith("deg")) { return double.parse(text.substring(0, text.length - 3)); }
            if (text.endsWith("rad")) { return double.parse(text.substring(0, text.length - 3)) * 180.0 / Math.PI(); }
            if (text.endsWith("turn")) { return double.parse(text.substring(0, text.length - 4)) * 360.0; }
            return double.parse(text) * 180.0 / Math.PI();
        }
        const made: double = value;
        return made;
    }

    // The value a style gives a channel, in the channel's units (angles in degrees)
    function channelValue(channel: string, value: any): any
    {
        if (channel == "rotate" || channel == "skewX" || channel == "skewY" || channel == "rotateX" || channel == "rotateY")
        {
            return value is string ? degrees(value) : value;
        }
        return value;
    }

    /** One channel of a layout animation: where it starts (null: where it is) and what moves it (null: it stays). Not for apps. */
    public class LayoutTrack
    {
        public channel: string;
        public from: any;
        public move: Animation;

        public LayoutTrack(channel: string, from: any, move: Animation)
        {
            self.channel = channel;
            self.from = from;
            self.move = move;
        }
    }

    /** A layout animation's tracks, as its preset made them. Not for apps. */
    public class LayoutTracks
    {
        public list: List<LayoutTrack> = new List<LayoutTrack>();

        /**
         * A channel's track.
         *
         * @param channel "opacity", "translateX", "translateY", "scale", "scaleX", "scaleY", "rotate", "skewX", "skewY",
         *     "rotateX", "rotateY".
         * @param from Where it starts (null: where it is).
         * @param move What moves it (null: nothing).
         * @returns These tracks.
         */
        public function put(channel: string, from: any, move: Animation): LayoutTracks
        {
            for (let i = 0; i < self.list.count(); i++)
            {
                if (self.list.get(i).channel == channel) { self.list.removeAt(i); break; }
            }
            self.list.add(new LayoutTrack(channel, from, move));
            return self;
        }

        /**
         * The track of a channel, or null.
         *
         * @param channel The channel.
         * @returns Its track.
         */
        public function of(channel: string): LayoutTrack
        {
            foreach (const track in self.list) { if (track.channel == channel) { return track; } }
            return null;
        }

        /**
         * Them as the host reads them.
         *
         * @param callback The callback's id (0: none).
         * @returns The JSON's object.
         */
        public function spec(callback: int): any
        {
            const tracks = new List<any>();
            foreach (const track in self.list)
            {
                const made: any = { c: track.channel };
                if (track.from != null) { made.from = track.from; }
                if (track.move != null) { made.move = track.move.spec(); }
                tracks.add(made);
            }
            const made: any = { tracks: tracks };
            if (callback > 0) { made.callback = callback; }
            return made;
        }

        /**
         * Initial values a style gives (Reanimated's withInitialValues): opacity and the transforms, over the preset's.
         *
         * @param style `{ opacity, transform: [{ translateX }...] }`.
         */
        public function startAt(style: any)
        {
            if (style == null) { return; }
            foreach (const key in Object.keys(style))
            {
                const value = style[key];
                if (key == "transform" && value is any[] transforms)
                {
                    foreach (const transform in transforms)
                    {
                        if (transform == null) { continue; }
                        foreach (const name in Object.keys(transform)) { self.startOne(name, channelValue(name, transform[name])); }
                    }
                    continue;
                }
                if (key == "opacity") { self.startOne(key, value); }
            }
        }

        private function startOne(channel: string, value: any)
        {
            const track = self.of(channel);
            if (track != null) { track.from = value; }
            else { self.list.add(new LayoutTrack(channel, value, null)); }
        }
    }

    /**
     * An entering or exiting animation (Reanimated's animation builders): a preset, changed by its modifiers, each of
     * which gives a changed copy.
     */
    public class LayoutAnimation
    {
        /** Its preset's name. */
        public presetName: string;

        public durationV: double? = null;
        public delayV: double? = null;
        public randomizeDelay: bool = false;
        public callbackV: AnimationCallback = null;
        public reduceMotionV: string = "system";
        public easingV: EasingFunction = null;
        public rotateV: string = null;
        public springy: bool = false;
        public dampingV: double? = null;
        public dampingRatioV: double? = null;
        public massV: double? = null;
        public stiffnessV: double? = null;
        public overshootClampingV: double? = null;
        public energyThresholdV: double? = null;
        public initialValues: any = null;

        /** How long it takes when no duration is given (ms). */
        public defaultDuration: double = 300.0;

        /** The preset: its tracks for a builder. Not for apps. */
        public make: (b: LayoutAnimation) => LayoutTracks;

        // Its spec, made once (unless its delay is random), and whether motion was reduced when it was
        private cached: any = null;
        private cachedReduced: bool = false;
        private callbackId: int = 0;

        /**
         * @param presetName Its name.
         * @param make Its tracks.
         */
        public LayoutAnimation(presetName: string, make: (b: LayoutAnimation) => LayoutTracks)
        {
            self.presetName = presetName;
            self.make = make;
        }

        /**
         * A preset of the library's.
         *
         * @param presetName Its name.
         * @param make Its tracks.
         * @returns It.
         */
        public static function preset(presetName: string, make: (b: LayoutAnimation) => LayoutTracks): LayoutAnimation
        {
            return new LayoutAnimation(presetName, make);
        }

        /**
         * A copy, to change.
         *
         * @returns It.
         */
        public virtual function copy(): LayoutAnimation
        {
            const made = new LayoutAnimation(self.presetName, self.make);
            self.copyInto(made);
            return made;
        }

        /**
         * Its settings into another.
         *
         * @param made The other.
         */
        public function copyInto(made: LayoutAnimation)
        {
            made.durationV = self.durationV;
            made.delayV = self.delayV;
            made.randomizeDelay = self.randomizeDelay;
            made.callbackV = self.callbackV;
            made.reduceMotionV = self.reduceMotionV;
            made.easingV = self.easingV;
            made.rotateV = self.rotateV;
            made.springy = self.springy;
            made.dampingV = self.dampingV;
            made.dampingRatioV = self.dampingRatioV;
            made.massV = self.massV;
            made.stiffnessV = self.stiffnessV;
            made.overshootClampingV = self.overshootClampingV;
            made.energyThresholdV = self.energyThresholdV;
            made.initialValues = self.initialValues;
            made.defaultDuration = self.defaultDuration;
        }

        // ---- the modifiers ---------------------------------------------------------------------------------------

        /**
         * @param durationMs How long (ms).
         * @returns A copy taking that long.
         */
        public function duration(durationMs: double): LayoutAnimation { const made = self.copy(); made.durationV = durationMs; return made; }

        /**
         * @param delayMs How long it waits (ms).
         * @returns A copy starting that much later.
         */
        public function delay(delayMs: double): LayoutAnimation { const made = self.copy(); made.delayV = delayMs; return made; }

        /**
         * @param callback Told when it ends: true when it finished, false when it was stopped.
         * @returns A copy that tells it.
         */
        public function withCallback(callback: AnimationCallback): LayoutAnimation { const made = self.copy(); made.callbackV = callback; return made; }

        /**
         * @param reduceMotion `ReduceMotion.System`, `Always` or `Never`.
         * @returns A copy that follows it.
         */
        public function reduceMotion(reduceMotion: string): LayoutAnimation { const made = self.copy(); made.reduceMotionV = reduceMotion; return made; }

        /** @returns A copy whose delay is random, up to its delay (1000 ms when none). */
        public function randomDelay(): LayoutAnimation { const made = self.copy(); made.randomizeDelay = true; return made; }

        /**
         * @param easing The curve (a timing's).
         * @returns A copy along it.
         */
        public function easing(easing: EasingFunction): LayoutAnimation { const made = self.copy(); made.easingV = easing; return made; }

        /**
         * @param degree How far ZoomInRotate and ZoomOutRotate turn (radians, as text: "0.3").
         * @returns A copy that turns so far.
         */
        public function rotate(degree: string): LayoutAnimation { const made = self.copy(); made.rotateV = degree; return made; }

        /**
         * @param duration How long the spring takes (ms), or nothing for its physics.
         * @returns A copy on a spring.
         */
        public function springify(duration?: double): LayoutAnimation
        {
            const made = self.copy();
            made.springy = true;
            made.durationV = duration;
            return made;
        }

        /** @param value Damping ratio. @returns A copy. */
        public function dampingRatio(value: double): LayoutAnimation { const made = self.copy(); made.dampingRatioV = value; return made; }

        /** @param value Damping. @returns A copy. */
        public function damping(value: double): LayoutAnimation { const made = self.copy(); made.dampingV = value; return made; }

        /** @param value Mass. @returns A copy. */
        public function mass(value: double): LayoutAnimation { const made = self.copy(); made.massV = value; return made; }

        /** @param value Stiffness. @returns A copy. */
        public function stiffness(value: double): LayoutAnimation { const made = self.copy(); made.stiffnessV = value; return made; }

        /** @param value Overshoot clamping (non-zero: on). @returns A copy. */
        public function overshootClamping(value: double): LayoutAnimation { const made = self.copy(); made.overshootClampingV = value; return made; }

        /** @param value Energy threshold. @returns A copy. */
        public function energyThreshold(value: double): LayoutAnimation { const made = self.copy(); made.energyThresholdV = value; return made; }

        /** Reanimated 4 ignores it. @param value Ignored. @returns It. */
        public function restDisplacementThreshold(value: double): LayoutAnimation { return self; }

        /** Reanimated 4 ignores it. @param value Ignored. @returns It. */
        public function restSpeedThreshold(value: double): LayoutAnimation { return self; }

        /**
         * @param values A style (`{ opacity, transform: [...] }`): where it starts, over the preset's.
         * @returns A copy starting there.
         */
        public function withInitialValues(values: any): LayoutAnimation { const made = self.copy(); made.initialValues = values; return made; }

        /** @returns How long it takes (ms). */
        public function getDuration(): double { return self.durationV ?? self.defaultDuration; }

        /** @returns Its delay (ms): random up to it when randomDelay. */
        public function getDelay(): double
        {
            return self.randomizeDelay ? random.nextDouble() * (self.delayV ?? 1000.0) : (self.delayV ?? 0.0);
        }

        /** @returns It (Reanimated's build gives a worklet; here the builder is what an Animated component takes). */
        public function build(): LayoutAnimation { return self; }

        // ---- what presets are made of --------------------------------------------------------------------------------

        // The delay this spec waits (worked out once per spec)
        public delayNow: double = 0.0;

        /**
         * An animation after the builder's delay (Reanimated's delayFunction).
         *
         * @param animation The animation.
         * @returns It, delayed.
         */
        public function d(animation: Animation): Animation
        {
            if (self.randomizeDelay || (self.delayV ?? 0.0) != 0.0) { return withDelay(self.delayNow, animation, self.reduceMotionV); }
            if (animation.fields != null) { animation.fields.reduceMotion = self.reduceMotionV; }
            return animation;
        }

        /**
         * To a target as the builder says: a timing (its duration and easing) or, springified, a spring (its physics).
         *
         * @param to The target (a number, or one the host works out).
         * @returns The animation.
         */
        public function anim(to: any): Animation { return self.animFor(to, self.durationV); }

        /**
         * The same, taking another time.
         *
         * @param to The target.
         * @param durationMs How long (ms).
         * @returns The animation.
         */
        public function animFor(to: any, durationMs: double?): Animation
        {
            if (self.springy)
            {
                return withSpring(to, {
                    damping: nonZero(self.dampingV),
                    dampingRatio: nonZero(self.dampingRatioV),
                    mass: nonZero(self.massV),
                    stiffness: nonZero(self.stiffnessV),
                    overshootClamping: (self.overshootClampingV ?? 0.0) != 0.0 ? true : null,
                    energyThreshold: nonZero(self.energyThresholdV),
                    duration: nonZero(durationMs),
                });
            }
            return withTiming(to, { duration: nonZero(durationMs), easing: self.easingV });
        }

        /**
         * A timing of its own (a preset's fixed steps).
         *
         * @param to The target.
         * @param durationMs How long (ms).
         * @returns The animation.
         */
        public function timing(to: any, durationMs: double): Animation { return withTiming(to, { duration: durationMs }); }

        /** @returns New tracks to fill. */
        public function tracks(): LayoutTracks { return new LayoutTracks(); }

        /**
         * Its tracks: the preset's, then its initial values. Not for apps.
         *
         * @returns Them.
         */
        public virtual function tracksNow(): LayoutTracks
        {
            const made = self.make(self);
            made.startAt(self.initialValues);
            return made;
        }

        /**
         * It as the host plays it: tracks, or null when motion is reduced (it is just there). Not for apps.
         *
         * @returns The JSON's object.
         */
        public function spec(): any
        {
            const reduced = self.reduceMotionV == ReduceMotion.Always || (self.reduceMotionV == ReduceMotion.System && Runtime.reduced());
            if (reduced || !LayoutAnimations.enabled) { return null; }
            if (self.cached != null && !self.randomizeDelay) { return self.cached; }
            self.delayNow = self.getDelay();
            if (self.callbackV != null && self.callbackId == 0) { self.callbackId = Runtime.keepLasting(self.callbackV); }
            self.cached = self.tracksNow().spec(self.callbackId);
            return self.cached;
        }
    }

    function nonZero(value: double?): double? { return value == null || value == 0.0 ? null : value; }

    // ---- Keyframe ----------------------------------------------------------------------------------------------------

    /**
     * An animation of keyframes, as CSS's: `{ 0: {...}, 45: {...}, 100: {...} }` (or `from` and `to`), each a style of
     * opacity and transforms, with an `easing` for the way to it (linear when none). Every value moved must be in the
     * first.
     *
     * @example
     * const wobble = new Keyframe({
     *     from: { transform: [{ rotate: "0deg" }] },
     *     "50": { transform: [{ rotate: "10deg" }], easing: Easing.out(Easing.quad) },
     *     to: { transform: [{ rotate: "0deg" }] },
     * }).duration(400);
     */
    public class Keyframe extends LayoutAnimation
    {
        /** Its keyframes. */
        public definitions: any;

        /**
         * @param definitions The keyframes: percentages (or `from`, `to`) to styles.
         */
        public Keyframe(definitions: any)
        {
            super("Keyframe", null);
            self.definitions = definitions;
            self.defaultDuration = 500.0;
        }

        /** @returns A copy, to change. */
        public override function copy(): LayoutAnimation
        {
            const made = new Keyframe(self.definitions);
            self.copyInto(made);
            return made;
        }

        /** @returns Its tracks: for each value of the first keyframe, timings through the others. */
        public override function tracksNow(): LayoutTracks
        {
            const duration = self.durationV != null && self.durationV != 0.0 ? self.durationV : 500.0;
            const points = new List<KeyPoint>();
            foreach (const key in Object.keys(self.definitions))
            {
                const at = key == "from" ? 0.0 : key == "to" ? 100.0 : double.parse(key);
                if (at < 0.0 || at > 100.0) { continue; }
                points.add(new KeyPoint(at, self.definitions[key]));
            }
            points.sort((a, b) => a.at < b.at ? -1 : a.at > b.at ? 1 : 0);

            const made = new LayoutTracks();
            if (points.count() == 0 || points.get(0).at != 0.0) { return made; }
            const first = Keyframe.valuesOf(points.get(0).style);
            foreach (const channel in first.keys())
            {
                const steps = new List<Animation>();
                let spent = 0.0;
                foreach (const point in points)
                {
                    if (point.at == 0.0) { continue; }
                    const values = Keyframe.valuesOf(point.style);
                    if (!values.has(channel)) { continue; }
                    const length = point.at / 100.0 * duration - spent;
                    spent = spent + length;
                    const curve: EasingFunction = point.style.easing != null ? point.style.easing : Easing.linear;
                    steps.add(withTiming(values.get(channel), { duration: length, easing: curve }));
                }
                if (steps.count() == 0) { made.put(channel, first.get(channel), null); continue; }
                const run = steps.count() == 1 ? steps.get(0) : sequenceOf(steps);
                made.put(channel, first.get(channel), self.d(run));
            }
            return made;
        }

        // A keyframe's values by channel (opacity and the transforms)
        static function valuesOf(style: any): Map<string, any>
        {
            const values = new Map<string, any>();
            if (style == null) { return values; }
            foreach (const key in Object.keys(style))
            {
                const value = style[key];
                if (key == "transform" && value is any[] transforms)
                {
                    foreach (const transform in transforms)
                    {
                        if (transform == null) { continue; }
                        foreach (const name in Object.keys(transform)) { values.set(name, channelValue(name, transform[name])); }
                    }
                }
                else if (key == "opacity") { values.set(key, value); }
            }
            return values;
        }
    }

    // A keyframe: where it is (percent) and its style
    class KeyPoint
    {
        public at: double;
        public style: any;

        public KeyPoint(at: double, style: any) { self.at = at; self.style = style; }
    }

    // ---- the presets ---------------------------------------------------------------------------------------------------

    // Fade
    public const FadeIn: LayoutAnimation = LayoutAnimation.preset("FadeIn", b => b.tracks().put("opacity", 0.0, b.d(b.anim(1.0))));
    public const FadeInRight: LayoutAnimation = LayoutAnimation.preset("FadeInRight", b => b.tracks()
        .put("opacity", 0.0, b.d(b.anim(1.0))).put("translateX", 25.0, b.d(b.anim(0.0))));
    public const FadeInLeft: LayoutAnimation = LayoutAnimation.preset("FadeInLeft", b => b.tracks()
        .put("opacity", 0.0, b.d(b.anim(1.0))).put("translateX", -25.0, b.d(b.anim(0.0))));
    public const FadeInUp: LayoutAnimation = LayoutAnimation.preset("FadeInUp", b => b.tracks()
        .put("opacity", 0.0, b.d(b.anim(1.0))).put("translateY", -25.0, b.d(b.anim(0.0))));
    public const FadeInDown: LayoutAnimation = LayoutAnimation.preset("FadeInDown", b => b.tracks()
        .put("opacity", 0.0, b.d(b.anim(1.0))).put("translateY", 25.0, b.d(b.anim(0.0))));
    public const FadeOut: LayoutAnimation = LayoutAnimation.preset("FadeOut", b => b.tracks().put("opacity", 1.0, b.d(b.anim(0.0))));
    public const FadeOutRight: LayoutAnimation = LayoutAnimation.preset("FadeOutRight", b => b.tracks()
        .put("opacity", 1.0, b.d(b.anim(0.0))).put("translateX", 0.0, b.d(b.anim(25.0))));
    public const FadeOutLeft: LayoutAnimation = LayoutAnimation.preset("FadeOutLeft", b => b.tracks()
        .put("opacity", 1.0, b.d(b.anim(0.0))).put("translateX", 0.0, b.d(b.anim(-25.0))));
    public const FadeOutUp: LayoutAnimation = LayoutAnimation.preset("FadeOutUp", b => b.tracks()
        .put("opacity", 1.0, b.d(b.anim(0.0))).put("translateY", 0.0, b.d(b.anim(-25.0))));
    public const FadeOutDown: LayoutAnimation = LayoutAnimation.preset("FadeOutDown", b => b.tracks()
        .put("opacity", 1.0, b.d(b.anim(0.0))).put("translateY", 0.0, b.d(b.anim(25.0))));

    // Slide: from and to the window's edge
    public const SlideInRight: LayoutAnimation = LayoutAnimation.preset("SlideInRight", b => b.tracks()
        .put("translateX", sym("W", 1.0), b.d(b.anim(0.0))));
    public const SlideInLeft: LayoutAnimation = LayoutAnimation.preset("SlideInLeft", b => b.tracks()
        .put("translateX", sym("W", -1.0), b.d(b.anim(0.0))));
    public const SlideOutRight: LayoutAnimation = LayoutAnimation.preset("SlideOutRight", b => b.tracks()
        .put("translateX", 0.0, b.d(b.anim(most(sym("W", 1.0), sum(sym("W", 1.0), sym("x", -1.0)))))));
    public const SlideOutLeft: LayoutAnimation = LayoutAnimation.preset("SlideOutLeft", b => b.tracks()
        .put("translateX", 0.0, b.d(b.anim(least(sym("W", -1.0), sum(sym("W", -1.0), sym("x", -1.0)))))));
    public const SlideInUp: LayoutAnimation = LayoutAnimation.preset("SlideInUp", b => b.tracks()
        .put("translateY", sum(sym("H", -1.0), sym("y", -1.0)), b.d(b.anim(0.0))));
    public const SlideInDown: LayoutAnimation = LayoutAnimation.preset("SlideInDown", b => b.tracks()
        .put("translateY", sym("H", 1.0), b.d(b.anim(0.0))));
    public const SlideOutUp: LayoutAnimation = LayoutAnimation.preset("SlideOutUp", b => b.tracks()
        .put("translateY", 0.0, b.d(b.anim(least(sym("H", -1.0), sum(sym("H", -1.0), sym("y", -1.0)))))));
    public const SlideOutDown: LayoutAnimation = LayoutAnimation.preset("SlideOutDown", b => b.tracks()
        .put("translateY", 0.0, b.d(b.anim(most(sym("H", 1.0), sum(sym("H", 1.0), sym("y", -1.0)))))));

    // Zoom
    public const ZoomIn: LayoutAnimation = LayoutAnimation.preset("ZoomIn", b => b.tracks().put("scale", 0.0, b.d(b.anim(1.0))));
    public const ZoomInRotate: LayoutAnimation = LayoutAnimation.preset("ZoomInRotate", b => b.tracks()
        .put("scale", 0.0, b.d(b.anim(1.0))).put("rotate", degrees((b.rotateV ?? "0.3") + "rad"), b.d(b.anim(0.0))));
    public const ZoomInLeft: LayoutAnimation = LayoutAnimation.preset("ZoomInLeft", b => b.tracks()
        .put("translateX", sym("W", -1.0), b.d(b.anim(0.0))).put("scale", 0.0, b.d(b.anim(1.0))));
    public const ZoomInRight: LayoutAnimation = LayoutAnimation.preset("ZoomInRight", b => b.tracks()
        .put("translateX", sym("W", 1.0), b.d(b.anim(0.0))).put("scale", 0.0, b.d(b.anim(1.0))));
    public const ZoomInUp: LayoutAnimation = LayoutAnimation.preset("ZoomInUp", b => b.tracks()
        .put("translateY", sym("H", -1.0), b.d(b.anim(0.0))).put("scale", 0.0, b.d(b.anim(1.0))));
    public const ZoomInDown: LayoutAnimation = LayoutAnimation.preset("ZoomInDown", b => b.tracks()
        .put("translateY", sym("H", 1.0), b.d(b.anim(0.0))).put("scale", 0.0, b.d(b.anim(1.0))));
    public const ZoomInEasyUp: LayoutAnimation = LayoutAnimation.preset("ZoomInEasyUp", b => b.tracks()
        .put("translateY", sym("h", -1.0), b.d(b.anim(0.0))).put("scale", 0.0, b.d(b.anim(1.0))));
    public const ZoomInEasyDown: LayoutAnimation = LayoutAnimation.preset("ZoomInEasyDown", b => b.tracks()
        .put("translateY", sym("h", 1.0), b.d(b.anim(0.0))).put("scale", 0.0, b.d(b.anim(1.0))));
    public const ZoomOut: LayoutAnimation = LayoutAnimation.preset("ZoomOut", b => b.tracks().put("scale", 1.0, b.d(b.anim(0.0))));
    public const ZoomOutRotate: LayoutAnimation = LayoutAnimation.preset("ZoomOutRotate", b => b.tracks()
        .put("scale", 1.0, b.d(b.anim(0.0))).put("rotate", 0.0, b.d(b.anim(degrees((b.rotateV ?? "0.3") + "rad")))));
    public const ZoomOutLeft: LayoutAnimation = LayoutAnimation.preset("ZoomOutLeft", b => b.tracks()
        .put("translateX", 0.0, b.d(b.anim(sym("W", -1.0)))).put("scale", 1.0, b.d(b.anim(0.0))));
    public const ZoomOutRight: LayoutAnimation = LayoutAnimation.preset("ZoomOutRight", b => b.tracks()
        .put("translateX", 0.0, b.d(b.anim(sym("W", 1.0)))).put("scale", 1.0, b.d(b.anim(0.0))));
    public const ZoomOutUp: LayoutAnimation = LayoutAnimation.preset("ZoomOutUp", b => b.tracks()
        .put("translateY", 0.0, b.d(b.anim(sym("H", -1.0)))).put("scale", 1.0, b.d(b.anim(0.0))));
    public const ZoomOutDown: LayoutAnimation = LayoutAnimation.preset("ZoomOutDown", b => b.tracks()
        .put("translateY", 0.0, b.d(b.anim(sym("H", 1.0)))).put("scale", 1.0, b.d(b.anim(0.0))));
    public const ZoomOutEasyUp: LayoutAnimation = LayoutAnimation.preset("ZoomOutEasyUp", b => b.tracks()
        .put("translateY", 0.0, b.d(b.anim(sym("h", -1.0)))).put("scale", 1.0, b.d(b.anim(0.0))));
    public const ZoomOutEasyDown: LayoutAnimation = LayoutAnimation.preset("ZoomOutEasyDown", b => b.tracks()
        .put("translateY", 0.0, b.d(b.anim(sym("h", 1.0)))).put("scale", 1.0, b.d(b.anim(0.0))));

    // Bounce: fixed steps, 600 ms unless told
    function bounce(b: LayoutAnimation, a: any, c: double, e: double, last: any, out: bool): Animation
    {
        const t = b.getDuration();
        if (out) { return b.d(withSequence(b.timing(a, t * 0.15), b.timing(c, t * 0.15), b.timing(e, t * 0.15), b.timing(last, t * 0.55))); }
        return b.d(withSequence(b.timing(a, t * 0.55), b.timing(c, t * 0.15), b.timing(e, t * 0.15), b.timing(last, t * 0.15)));
    }

    function bouncing(name: string, make: (b: LayoutAnimation) => LayoutTracks): LayoutAnimation
    {
        const made = LayoutAnimation.preset(name, make);
        made.defaultDuration = 600.0;
        return made;
    }

    public const BounceIn: LayoutAnimation = bouncing("BounceIn", b => b.tracks().put("scale", 0.0, bounce(b, 1.2, 0.9, 1.1, 1.0, false)));
    public const BounceInDown: LayoutAnimation = bouncing("BounceInDown", b => b.tracks()
        .put("translateY", sym("H", 1.0), bounce(b, -20.0, 10.0, -10.0, 0.0, false)));
    public const BounceInUp: LayoutAnimation = bouncing("BounceInUp", b => b.tracks()
        .put("translateY", sym("H", -1.0), bounce(b, 20.0, -10.0, 10.0, 0.0, false)));
    public const BounceInLeft: LayoutAnimation = bouncing("BounceInLeft", b => b.tracks()
        .put("translateX", sym("W", -1.0), bounce(b, 20.0, -10.0, 10.0, 0.0, false)));
    public const BounceInRight: LayoutAnimation = bouncing("BounceInRight", b => b.tracks()
        .put("translateX", sym("W", 1.0), bounce(b, -20.0, 10.0, -10.0, 0.0, false)));
    public const BounceOut: LayoutAnimation = bouncing("BounceOut", b => b.tracks().put("scale", 1.0, bounce(b, 1.1, 0.9, 1.2, 0.0, true)));
    public const BounceOutDown: LayoutAnimation = bouncing("BounceOutDown", b => b.tracks()
        .put("translateY", 0.0, bounce(b, -10.0, 10.0, -20.0, sym("H", 1.0), true)));
    public const BounceOutUp: LayoutAnimation = bouncing("BounceOutUp", b => b.tracks()
        .put("translateY", 0.0, bounce(b, 10.0, -10.0, 20.0, sym("H", -1.0), true)));
    public const BounceOutLeft: LayoutAnimation = bouncing("BounceOutLeft", b => b.tracks()
        .put("translateX", 0.0, bounce(b, 10.0, -10.0, 20.0, sym("W", -1.0), true)));
    public const BounceOutRight: LayoutAnimation = bouncing("BounceOutRight", b => b.tracks()
        .put("translateX", 0.0, bounce(b, -10.0, 10.0, -20.0, sym("W", 1.0), true)));

    // Flip: a turn about an axis in the plane (drawn flat: the element narrows to its edge)
    public const FlipInXUp: LayoutAnimation = LayoutAnimation.preset("FlipInXUp", b => b.tracks()
        .put("rotateX", 90.0, b.d(b.anim(0.0))).put("translateY", sym("h", -1.0), b.d(b.anim(0.0))));
    public const FlipInYLeft: LayoutAnimation = LayoutAnimation.preset("FlipInYLeft", b => b.tracks()
        .put("rotateY", -90.0, b.d(b.anim(0.0))).put("translateX", sym("w", -1.0), b.d(b.anim(0.0))));
    public const FlipInXDown: LayoutAnimation = LayoutAnimation.preset("FlipInXDown", b => b.tracks()
        .put("rotateX", -90.0, b.d(b.anim(0.0))).put("translateY", sym("h", 1.0), b.d(b.anim(0.0))));
    public const FlipInYRight: LayoutAnimation = LayoutAnimation.preset("FlipInYRight", b => b.tracks()
        .put("rotateY", 90.0, b.d(b.anim(0.0))).put("translateX", sym("w", 1.0), b.d(b.anim(0.0))));
    public const FlipInEasyX: LayoutAnimation = LayoutAnimation.preset("FlipInEasyX", b => b.tracks().put("rotateX", 90.0, b.d(b.anim(0.0))));
    public const FlipInEasyY: LayoutAnimation = LayoutAnimation.preset("FlipInEasyY", b => b.tracks().put("rotateY", 90.0, b.d(b.anim(0.0))));
    public const FlipOutXUp: LayoutAnimation = LayoutAnimation.preset("FlipOutXUp", b => b.tracks()
        .put("rotateX", 0.0, b.d(b.anim(90.0))).put("translateY", 0.0, b.d(b.anim(sym("h", -1.0)))));
    public const FlipOutYLeft: LayoutAnimation = LayoutAnimation.preset("FlipOutYLeft", b => b.tracks()
        .put("rotateY", 0.0, b.d(b.anim(-90.0))).put("translateX", 0.0, b.d(b.anim(sym("w", -1.0)))));
    public const FlipOutXDown: LayoutAnimation = LayoutAnimation.preset("FlipOutXDown", b => b.tracks()
        .put("rotateX", 0.0, b.d(b.anim(-90.0))).put("translateY", 0.0, b.d(b.anim(sym("h", 1.0)))));
    public const FlipOutYRight: LayoutAnimation = LayoutAnimation.preset("FlipOutYRight", b => b.tracks()
        .put("rotateY", 0.0, b.d(b.anim(90.0))).put("translateX", 0.0, b.d(b.anim(sym("w", 1.0)))));
    public const FlipOutEasyX: LayoutAnimation = LayoutAnimation.preset("FlipOutEasyX", b => b.tracks().put("rotateX", 0.0, b.d(b.anim(90.0))));
    public const FlipOutEasyY: LayoutAnimation = LayoutAnimation.preset("FlipOutEasyY", b => b.tracks().put("rotateY", 0.0, b.d(b.anim(90.0))));

    // Light speed: in fast, slanted
    function lightIn(b: LayoutAnimation, from: any, skew: double, a: double, c: double): LayoutTracks
    {
        const t = b.getDuration();
        return b.tracks()
            .put("opacity", 0.0, b.d(withTiming(1.0, { duration: t })))
            .put("translateX", from, b.d(b.animFor(0.0, t * 0.7)))
            .put("skewX", skew, b.d(withSequence(withTiming(a, { duration: t * 0.7 }), withTiming(c, { duration: t * 0.15 }), withTiming(0.0, { duration: t * 0.15 }))));
    }

    public const LightSpeedInRight: LayoutAnimation = LayoutAnimation.preset("LightSpeedInRight", b => lightIn(b, sym("W", 1.0), -45.0, 10.0, -5.0));
    public const LightSpeedInLeft: LayoutAnimation = LayoutAnimation.preset("LightSpeedInLeft", b => lightIn(b, sym("W", -1.0), 45.0, -10.0, 5.0));
    public const LightSpeedOutRight: LayoutAnimation = LayoutAnimation.preset("LightSpeedOutRight", b => b.tracks()
        .put("opacity", 1.0, b.d(b.anim(0.0))).put("translateX", 0.0, b.d(b.anim(sym("W", 1.0)))).put("skewX", 0.0, b.d(b.anim(-45.0))));
    public const LightSpeedOutLeft: LayoutAnimation = LayoutAnimation.preset("LightSpeedOutLeft", b => b.tracks()
        .put("opacity", 1.0, b.d(b.anim(0.0))).put("translateX", 0.0, b.d(b.anim(sym("W", -1.0)))).put("skewX", 0.0, b.d(b.anim(45.0))));

    // Pinwheel
    public const PinwheelIn: LayoutAnimation = LayoutAnimation.preset("PinwheelIn", b => b.tracks()
        .put("opacity", 0.0, b.d(b.anim(1.0))).put("scale", 0.0, b.d(b.anim(1.0))).put("rotate", degrees("5rad"), b.d(b.anim(0.0))));
    public const PinwheelOut: LayoutAnimation = LayoutAnimation.preset("PinwheelOut", b => b.tracks()
        .put("opacity", 1.0, b.d(b.anim(0.0))).put("scale", 1.0, b.d(b.anim(0.0))).put("rotate", 0.0, b.d(b.anim(degrees("5rad")))));

    // Roll
    public const RollInLeft: LayoutAnimation = LayoutAnimation.preset("RollInLeft", b => b.tracks()
        .put("translateX", sym("W", -1.0), b.d(b.anim(0.0))).put("rotate", -180.0, b.d(b.anim(0.0))));
    public const RollInRight: LayoutAnimation = LayoutAnimation.preset("RollInRight", b => b.tracks()
        .put("translateX", sym("W", 1.0), b.d(b.anim(0.0))).put("rotate", 180.0, b.d(b.anim(0.0))));
    public const RollOutLeft: LayoutAnimation = LayoutAnimation.preset("RollOutLeft", b => b.tracks()
        .put("translateX", 0.0, b.d(b.anim(sym("W", -1.0)))).put("rotate", 0.0, b.d(b.anim(-180.0))));
    public const RollOutRight: LayoutAnimation = LayoutAnimation.preset("RollOutRight", b => b.tracks()
        .put("translateX", 0.0, b.d(b.anim(sym("W", 1.0)))).put("rotate", 0.0, b.d(b.anim(180.0))));

    // Rotate: about a corner, the box's own half-difference of sides away
    function corner(k: double): any { return sum(sym("w", 0.5 * k), sym("h", -0.5 * k)); }

    function rotateIn(b: LayoutAnimation, angle: double, x: double, y: double): LayoutTracks
    {
        return b.tracks().put("opacity", 0.0, b.d(b.anim(1.0))).put("rotate", angle, b.d(b.anim(0.0)))
            .put("translateX", corner(x), b.d(b.anim(0.0))).put("translateY", corner(y), b.d(b.anim(0.0)));
    }

    function rotateOut(b: LayoutAnimation, angle: double, x: double, y: double): LayoutTracks
    {
        return b.tracks().put("opacity", 1.0, b.d(b.anim(0.0))).put("rotate", 0.0, b.d(b.anim(angle)))
            .put("translateX", 0.0, b.d(b.anim(corner(x)))).put("translateY", 0.0, b.d(b.anim(corner(y))));
    }

    public const RotateInDownLeft: LayoutAnimation = LayoutAnimation.preset("RotateInDownLeft", b => rotateIn(b, -90.0, 1.0, -1.0));
    public const RotateInDownRight: LayoutAnimation = LayoutAnimation.preset("RotateInDownRight", b => rotateIn(b, 90.0, -1.0, -1.0));
    public const RotateInUpLeft: LayoutAnimation = LayoutAnimation.preset("RotateInUpLeft", b => rotateIn(b, 90.0, 1.0, 1.0));
    public const RotateInUpRight: LayoutAnimation = LayoutAnimation.preset("RotateInUpRight", b => rotateIn(b, -90.0, -1.0, 1.0));
    public const RotateOutDownLeft: LayoutAnimation = LayoutAnimation.preset("RotateOutDownLeft", b => rotateOut(b, 90.0, 1.0, 1.0));
    public const RotateOutDownRight: LayoutAnimation = LayoutAnimation.preset("RotateOutDownRight", b => rotateOut(b, -90.0, -1.0, 1.0));
    public const RotateOutUpLeft: LayoutAnimation = LayoutAnimation.preset("RotateOutUpLeft", b => rotateOut(b, -90.0, 1.0, -1.0));
    public const RotateOutUpRight: LayoutAnimation = LayoutAnimation.preset("RotateOutUpRight", b => rotateOut(b, 90.0, -1.0, -1.0));

    // Stretch
    public const StretchInX: LayoutAnimation = LayoutAnimation.preset("StretchInX", b => b.tracks().put("scaleX", 0.0, b.d(b.anim(1.0))));
    public const StretchInY: LayoutAnimation = LayoutAnimation.preset("StretchInY", b => b.tracks().put("scaleY", 0.0, b.d(b.anim(1.0))));
    public const StretchOutX: LayoutAnimation = LayoutAnimation.preset("StretchOutX", b => b.tracks().put("scaleX", 1.0, b.d(b.anim(0.0))));
    public const StretchOutY: LayoutAnimation = LayoutAnimation.preset("StretchOutY", b => b.tracks().put("scaleY", 1.0, b.d(b.anim(0.0))));

    // ---- layout transitions --------------------------------------------------------------------------------------------

    /**
     * How an element moves when the layout moves it (`layout={LinearTransition}`): Reanimated's layout transitions, from
     * where it was drawn to its new place. Each modifier gives a changed copy.
     */
    public class LayoutTransition extends LayoutAnimation
    {
        // The transition's own settings
        public reversed: bool = false;
        public easingXV: EasingFunction = null;
        public easingYV: EasingFunction = null;
        public enteringV: LayoutAnimation = null;
        public exitingV: LayoutAnimation = null;

        /**
         * @param presetName Its name.
         * @param make Its tracks: moved by dx, dy (the host's), where the element was drawn less where it is now.
         */
        public LayoutTransition(presetName: string, make: (b: LayoutAnimation) => LayoutTracks)
        {
            super(presetName, make);
        }

        /** @returns A copy, to change. */
        public override function copy(): LayoutAnimation
        {
            const made = new LayoutTransition(self.presetName, self.make);
            self.copyInto(made);
            made.reversed = self.reversed;
            made.easingXV = self.easingXV;
            made.easingYV = self.easingYV;
            made.enteringV = self.enteringV;
            made.exitingV = self.exitingV;
            return made;
        }

        /** @returns SequencedTransition the other way round: across first, then down. */
        public function reverse(): LayoutTransition { const made = (LayoutTransition)self.copy(); made.reversed = !made.reversed; return made; }

        /** @param easing CurvedTransition's curve across. @returns A copy. */
        public function easingX(easing: EasingFunction): LayoutTransition { const made = (LayoutTransition)self.copy(); made.easingXV = easing; return made; }

        /** @param easing CurvedTransition's curve down. @returns A copy. */
        public function easingY(easing: EasingFunction): LayoutTransition { const made = (LayoutTransition)self.copy(); made.easingYV = easing; return made; }

        /** CurvedTransition's width curve: sizes are not animated here. @param easing Ignored. @returns It. */
        public function easingWidth(easing: EasingFunction): LayoutTransition { return self; }

        /** CurvedTransition's height curve: sizes are not animated here. @param easing Ignored. @returns It. */
        public function easingHeight(easing: EasingFunction): LayoutTransition { return self; }

        /** @param animation EntryExitTransition's way in at the new place. @returns A copy. */
        public function entering(animation: LayoutAnimation): LayoutTransition { const made = (LayoutTransition)self.copy(); made.enteringV = animation; return made; }

        /** @param animation EntryExitTransition's way out at the old place. @returns A copy. */
        public function exiting(animation: LayoutAnimation): LayoutTransition { const made = (LayoutTransition)self.copy(); made.exitingV = animation; return made; }

        /** @returns Its tracks, its callback and no initial values (a move starts where the element was). */
        public override function tracksNow(): LayoutTracks { return self.make(self); }
    }

    function transition(name: string, make: (b: LayoutAnimation) => LayoutTracks): LayoutTransition { return new LayoutTransition(name, make); }

    /** Moved straight to its new place, on a timing (or a spring, springified). */
    public const LinearTransition: LayoutTransition = transition("LinearTransition", b => b.tracks()
        .put("translateX", null, b.d(b.anim(0.0))).put("translateY", null, b.d(b.anim(0.0))));

    /** Reanimated's old name for LinearTransition. */
    public const Layout: LayoutTransition = LinearTransition;

    /** Faded out where it was and in at its new place (500 ms). */
    public const FadingTransition: LayoutTransition = transition("FadingTransition", b => {
        const half = (b.durationV ?? 500.0) / 2.0;
        const delay = b.delayNow;
        return b.tracks()
            .put("opacity", 1.0, b.d(withSequence(withTiming(0.0, { duration: half }), withTiming(1.0, { duration: half }))))
            .put("translateX", null, withDelay(delay + half, withTiming(0.0, { duration: 0.0 })))
            .put("translateY", null, withDelay(delay + half, withTiming(0.0, { duration: 0.0 })));
    });

    /** Moved down, then across (`.reverse()`: across, then down), 500 ms. */
    public const SequencedTransition: LayoutTransition = transition("SequencedTransition", b => {
        const half = (b.durationV ?? 500.0) / 2.0;
        const reverse = ((LayoutTransition)b).reversed;
        return b.tracks()
            .put("translateX", null, b.d(withSequence(withTiming(reverse ? sym("dx", 1.0) : 0.0, { duration: half }), withTiming(0.0, { duration: half }))))
            .put("translateY", null, b.d(withSequence(withTiming(reverse ? 0.0 : sym("dy", 1.0), { duration: half }), withTiming(0.0, { duration: half }))));
    });

    /** Jumped there: up past both places and bouncing down onto the new one. */
    public const JumpingTransition: LayoutTransition = transition("JumpingTransition", b => {
        const duration = b.durationV ?? 300.0;
        const half = duration / 2.0;
        const jump = most(size(sym("dx", 1.0)), size(sym("dy", 1.0)));
        const top = sum(least(0.0, sym("dy", 1.0)), { op: "*", a: [jump, -1.0] });
        return b.tracks()
            .put("translateX", null, b.d(withTiming(0.0, { duration: duration })))
            .put("translateY", null, b.d(withSequence(withTiming(top, { duration: half, easing: Easing.out(Easing.exp) }),
                withTiming(0.0, { duration: half, easing: Easing.bounce }))));
    });

    /** Moved along a curve: across and down on curves of their own (`easingX`, `easingY`). */
    public const CurvedTransition: LayoutTransition = transition("CurvedTransition", b => {
        const t: LayoutTransition = (LayoutTransition)b;
        const duration = b.durationV ?? 300.0;
        return b.tracks()
            .put("translateX", null, b.d(withTiming(0.0, { duration: duration, easing: t.easingXV ?? Easing.in(Easing.ease) })))
            .put("translateY", null, b.d(withTiming(0.0, { duration: duration, easing: t.easingYV ?? Easing.out(Easing.ease) })));
    });

    /** Played out at its old place (`exiting`, FadeOut), then in at its new one (`entering`, FadeIn). */
    public const EntryExitTransition: LayoutTransition = transition("EntryExitTransition", b => {
        const t: LayoutTransition = (LayoutTransition)b;
        const exiting = t.exitingV ?? FadeOut;
        const entering = t.enteringV ?? FadeIn;
        const out = exiting.tracksNow();
        const into = entering.tracksNow();
        const wait = exiting.getDuration();
        const delay = b.delayNow;
        const made = b.tracks();
        // Out at the old place, then back as it was; in at the new place once out
        foreach (const track in out.list)
        {
            const rest = track.from ?? (track.channel == "opacity" || track.channel.startsWith("scale") ? 1.0 : 0.0);
            const coming = into.of(track.channel);
            const steps = new List<Animation>();
            if (track.move != null) { steps.add(track.move); }
            steps.add(withTiming(coming?.from ?? rest, { duration: 0.0 }));
            if (coming?.move != null) { steps.add(coming.move); }
            made.put(track.channel, track.from, withDelay(delay, sequenceOf(steps)));
        }
        foreach (const track in into.list)
        {
            if (made.of(track.channel) != null) { continue; }
            // As Reanimated: a transform waits out the exit, then goes to its start in the exit's time, then in; the
            // rest starts in at once
            const transform = track.channel != "opacity";
            const steps = new List<Animation>();
            steps.add(withTiming(track.from ?? 0.0, { duration: transform ? wait : 0.0 }));
            if (track.move != null) { steps.add(track.move); }
            made.put(track.channel, null, withDelay(transform ? delay + wait : delay, sequenceOf(steps)));
        }
        // Held at its old place while it goes out, then moved to the new one
        const moveX = withDelay(delay + wait, withTiming(0.0, { duration: wait }));
        const moveY = withDelay(delay + wait, withTiming(0.0, { duration: wait }));
        const x = made.of("translateX");
        const y = made.of("translateY");
        if (x == null) { made.put("translateX", null, moveX); }
        if (y == null) { made.put("translateY", null, moveY); }
        return made;
    });

    /**
     * A layout transition that plays `exiting` at the element's old place, then `entering` at its new one.
     *
     * @param exiting The way out.
     * @param entering The way in.
     * @returns The transition.
     */
    public function combineTransition(exiting: LayoutAnimation, entering: LayoutAnimation): LayoutTransition
    {
        return EntryExitTransition.entering(entering).exiting(exiting);
    }

    /** Moved on a spring (LinearTransition springified). */
    public const SpringTransition: LayoutTransition = (LayoutTransition)LinearTransition.springify();
}
