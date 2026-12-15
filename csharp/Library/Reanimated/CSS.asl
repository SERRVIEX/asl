// Reanimated 4's CSS animations and transitions, in an Animated component's style:
//
//     const pulse = css.keyframes({ from: { transform: [{ scale: 1.0 }] }, "50%": { transform: [{ scale: 1.15 }] }, to: { transform: [{ scale: 1.0 }] } });
//     <Animated.View style={{ animationName: pulse, animationDuration: "800ms", animationIterationCount: "infinite" }} />
//     <Animated.View style={{ width: open ? 240 : 80, transitionProperty: "width", transitionDuration: 300 }} />
//
// Each animation's clock is one native value (its time, moved by Reanimated's engine); a mapper makes the style from it,
// keyframe segment by keyframe segment along the timing function (evaluated natively). A transition is a native value
// from nought to one for each property that changed.
module Reanimated
{
    import { Commit, LiveStyle } from React;
    import { List, Map } from System.Collections;
    import { Math } from System;

    // ---- timing functions ------------------------------------------------------------------------------------------

    /**
     * CSS's cubic-bezier().
     *
     * @param x1 The first control point's x.
     * @param y1 Its y.
     * @param x2 The second's x.
     * @param y2 Its y.
     * @returns The curve.
     */
    public function cubicBezier(x1: double, y1: double, x2: double, y2: double): EasingFunction { return Easing.bezier(x1, y1, x2, y2); }

    /**
     * CSS's steps(): `n` steps, jumping as `modifier` says ("jump-end" / "end", "jump-start" / "start", "jump-none",
     * "jump-both").
     *
     * @param n How many.
     * @param modifier Where the jumps are.
     * @returns The curve.
     */
    public function steps(n: int, modifier: string = "jump-end"): EasingFunction
    {
        const mode = modifier == "jump-start" || modifier == "start" ? 0.0 : modifier == "jump-none" ? 2.0 : modifier == "jump-both" ? 3.0 : 1.0;
        return new EasingFunction({ f: "cssSteps", a: [(double)n, mode] });
    }

    /**
     * CSS's linear(): straight between points, each an output (spread evenly) or `[output, percent]`.
     *
     * @param points The points.
     * @returns The curve.
     * @example
     * linear(0, [0.25, 75], 1)
     */
    public function linear(...points: any[]): EasingFunction
    {
        const n = points.length;
        const pairs = new List<double>();
        for (let i = 0; i < n; i++)
        {
            const point = points[i];
            if (point is any[] both)
            {
                const y: double = both[0];
                const x: double = both.length > 1 ? (double)both[1] / 100.0 : (n <= 1 ? 0.0 : (double)i / (double)(n - 1));
                pairs.add(x);
                pairs.add(y);
            }
            else
            {
                pairs.add(n <= 1 ? 0.0 : (double)i / (double)(n - 1));
                pairs.add((double)point);
            }
        }
        return new EasingFunction({ f: "points", a: pairs.toArray() });
    }

    // A CSS timing function as a native curve's id
    function curveOf(timing: any): int
    {
        if (timing is EasingFunction curve) { return Engine.easing(JSON.stringify(curve.spec)); }
        const name: string = timing is string ? (string)timing : "ease";
        const spec = name switch
        {
            "linear" => "\"linear\"",
            "ease-in" => "{\"f\":\"bezier\",\"a\":[0.42,0,1,1]}",
            "ease-out" => "{\"f\":\"bezier\",\"a\":[0,0,0.58,1]}",
            "ease-in-out" => "{\"f\":\"bezier\",\"a\":[0.42,0,0.58,1]}",
            "step-start" => "{\"f\":\"cssSteps\",\"a\":[1,0]}",
            "step-end" => "{\"f\":\"cssSteps\",\"a\":[1,1]}",
            _ => "{\"f\":\"bezier\",\"a\":[0.25,0.1,0.25,1]}",
        };
        return Engine.easing(spec);
    }

    // A time ("300ms", "1.5s", or a number of milliseconds) in milliseconds
    function millis(value: any): double
    {
        if (value == null) { return 0.0; }
        if (value is string text)
        {
            const t = text.trim();
            if (t.endsWith("ms")) { return double.parse(t.substring(0, t.length - 2)); }
            if (t.endsWith("s")) { return double.parse(t.substring(0, t.length - 1)) * 1000.0; }
            return double.parse(t);
        }
        return (double)value;
    }

    // The n-th of a setting that may be a list (CSS's comma lists: the list again from its start)
    function nth(value: any, n: int): any
    {
        if (value is any[] list) { return list.length == 0 ? null : list[n % list.length]; }
        return value;
    }

    // ---- css -----------------------------------------------------------------------------------------------------------

    /** Keyframes made once (css.keyframes), to give to `animationName`. */
    public class CSSKeyframesRule
    {
        /** The keyframes. */
        public cssRules: any;

        /** A name of its own. */
        public name: string;

        /** How many keyframes. */
        public length: int;

        /** It as text. */
        public cssText: string;

        /**
         * @param rules The keyframes.
         * @param name Its name.
         */
        public CSSKeyframesRule(rules: any, name: string)
        {
            self.cssRules = rules;
            self.name = name;
            self.length = Object.keys(rules).length;
            self.cssText = JSON.stringify(rules);
        }
    }

    /** Reanimated's `css`: keyframes, and style sheets that may hold CSS animations and transitions. */
    public class CSSSheet
    {
        private made: int = 0;

        /**
         * Keyframes, made once: `{ from: {...}, "50%": {...}, to: {...} }` (or offsets 0 to 1), each with an
         * `animationTimingFunction` of its own if it likes.
         *
         * @param keyframes The keyframes.
         * @returns The rule.
         */
        public function keyframes(keyframes: any): CSSKeyframesRule
        {
            self.made = self.made + 1;
            return new CSSKeyframesRule(keyframes, $"keyframes-{self.made}");
        }

        /**
         * Styles made once, as StyleSheet.create.
         *
         * @param styles The styles by name.
         * @returns Them.
         */
        public function create(styles: any): any { return styles; }
    }

    /** Reanimated's css: `css.keyframes({...})`, `css.create({...})`. */
    public const css: CSSSheet = new CSSSheet();

    // ---- what moves -----------------------------------------------------------------------------------------------------

    // A map's value for a key, or null
    function opt(map: Map<string, any>, key: string): any { return map.has(key) ? map.get(key) : null; }

    // The keys of CSS animations and transitions, taken out of the style the element gets
    function isMotionKey(key: string): bool
    {
        return key.startsWith("animation") || key.startsWith("transition");
    }

    // A keyframe of a CSS animation: where it is (0 to 1), its values, and the curve to the next
    class CSSKeyframe
    {
        public offset: double;
        public values: Map<string, any> = new Map<string, any>();
        public curve: int = -1;
        public CSSKeyframe(offset: double) { self.offset = offset; }
    }

    // One CSS animation playing: its keyframes, its settings and its clock
    class CSSAnimationRun
    {
        public key: string;
        public frames: List<CSSKeyframe> = new List<CSSKeyframe>();
        public properties: List<string> = new List<string>();
        public duration: double = 0.0;
        public delay: double = 0.0;
        public curve: int;
        public iterations: double = 1.0;
        public direction: string = "normal";
        public fill: string = "none";
        public paused: bool = false;
        public clock: SharedValue;

        public CSSAnimationRun(key: string) { self.key = key; self.clock = new SharedValue(0.0); }

        // Its clock run from where it is: the whole time (delay, then every iteration), or for ever in a loop
        public function start()
        {
            const total = self.delay + self.duration * self.iterations;
            const from = self.clock.get();
            if (self.iterations < 0.0)
            {
                // For ever: time loops over two iterations (an alternate's there and back) after the delay
                const span = self.duration * 2.0;
                const toLoop = withTiming(self.delay + span, { duration: Math.max(0.0, self.delay + span - from), easing: Easing.linear });
                const loop = withRepeat(withSequence(withTiming(self.delay, { duration: 0.0 }),
                    withTiming(self.delay + span, { duration: span, easing: Easing.linear })), -1);
                self.clock.set(withSequence(toLoop, loop));
                return;
            }
            if (from >= total) { return; }
            self.clock.set(withTiming(total, { duration: total - from, easing: Easing.linear }));
        }

        public function stop() { cancelAnimation(self.clock); }

        public function dispose() { self.clock.dispose(); }

        // Its values now (null: it shows nothing, the element's own style does)
        public function valuesNow(base: Map<string, any>, into: Map<string, any>)
        {
            const time = self.clock.get();
            if (self.duration <= 0.0 && self.iterations >= 0.0)
            {
                if (self.fill == "forwards" || self.fill == "both") { self.at(self.iterationEnd(), base, into); }
                return;
            }
            const local = time - self.delay;
            if (local < 0.0)
            {
                if (self.fill == "backwards" || self.fill == "both") { self.at(self.directed(0.0, 0), base, into); }
                return;
            }
            const finite = self.iterations >= 0.0;
            const total = self.duration * self.iterations;
            if (finite && local >= total)
            {
                if (self.fill == "forwards" || self.fill == "both") { self.at(self.iterationEnd(), base, into); }
                return;
            }
            const iteration = (int)Math.floor(local / self.duration);
            const progress = local / self.duration - iteration;
            self.at(self.directed(progress, iteration), base, into);
        }

        // Where the last iteration ends, as its direction says
        private function iterationEnd(): double
        {
            const count = self.iterations <= 0.0 ? 1.0 : self.iterations;
            const last = (int)Math.ceil(count) - 1;
            const part = count - Math.floor(count);
            return self.directed(part == 0.0 ? 1.0 : part, last);
        }

        private function directed(progress: double, iteration: int): double
        {
            if (self.direction == "reverse") { return 1.0 - progress; }
            if (self.direction == "alternate") { return iteration % 2 == 0 ? progress : 1.0 - progress; }
            if (self.direction == "alternate-reverse") { return iteration % 2 == 0 ? 1.0 - progress : progress; }
            return progress;
        }

        // Each property at a point of an iteration: between the keyframes around it that hold it, along the earlier's curve
        private function at(progress: double, base: Map<string, any>, into: Map<string, any>)
        {
            foreach (const property in self.properties)
            {
                let before: CSSKeyframe = null;
                let after: CSSKeyframe = null;
                foreach (const frame in self.frames)
                {
                    if (!frame.values.has(property)) { continue; }
                    if (frame.offset <= progress) { before = frame; }
                    else if (after == null) { after = frame; }
                }
                const from = before != null ? before.values.get(property) : opt(base, property);
                const to = after != null ? after.values.get(property) : opt(base, property);
                const start = before != null ? before.offset : 0.0;
                const end = after != null ? after.offset : 1.0;
                if (from == null && to == null) { continue; }
                if (from == null || to == null || end <= start) { into.set(property, from ?? to); continue; }
                const curve = before != null && before.curve >= 0 ? before.curve : self.curve;
                const t = Engine.easeAt(curve, (progress - start) / (end - start));
                into.set(property, mix(property, from, to, t));
            }
        }
    }

    // A property moving from one value to another (a CSS transition)
    class CSSTransitionRun
    {
        public from: any;
        public to: any;
        public curve: int;
        public progress: SharedValue = new SharedValue(1.0);

        public function valueNow(property: string): any
        {
            const p = self.progress.get();
            if (p >= 1.0) { return self.to; }
            return mix(property, self.from, self.to, Engine.easeAt(self.curve, p));
        }
    }

    // Between two values of a property: numbers, colours, numbers with units, transforms; otherwise the first until
    // half way (CSS's discrete)
    function mix(property: string, a: any, b: any, t: double): any
    {
        if ((a is double || a is int) && (b is double || b is int)) { return (double)a + ((double)b - (double)a) * t; }
        if (a is string sa && b is string sb)
        {
            if (isColor(sa) && isColor(sb)) { return interpolateColor(t, [0.0, 1.0], [sa, sb]); }
            const ua = ValueShape.unitOf(sa);
            const ub = ValueShape.unitOf(sb);
            if (ua != null && ub != null && ua.suffix == ub.suffix && ua.prefix == ub.prefix)
            {
                return ua.prefix + (ua.number + (ub.number - ua.number) * t) + ua.suffix;
            }
        }
        return t < 0.5 ? a : b;
    }

    // ---- an Animated component's CSS ---------------------------------------------------------------------------------------

    /**
     * The CSS animations and transitions of an Animated component's style: the style without them, and a live style that
     * plays them. Not for apps (Animated components use it).
     */
    public class CSSMotion
    {
        private animations: List<CSSAnimationRun> = new List<CSSAnimationRun>();
        private transitions: Map<string, CSSTransitionRun> = new Map<string, CSSTransitionRun>();
        private shown: Map<string, any> = new Map<string, any>();
        private base: Map<string, any> = new Map<string, any>();
        private live: AnimatedStyle = null;

        /**
         * This render's style.
         *
         * @param style The style (CSS animation and transition keys in it).
         * @returns The style the element gets, with what plays them after it.
         */
        public function update(style: any): any
        {
            const flat = new Map<string, any>();
            CSSMotion.flatten(style, flat);
            const hasAnimation = opt(flat, "animationName") != null && opt(flat, "animationName") != "none";
            const hasTransition = flat.has("transitionDuration") || flat.has("transition");
            if (!hasAnimation && !hasTransition && self.animations.count() == 0 && self.transitions.count() == 0) { return style; }

            // The element's own values: what an animation starts from and ends at where a keyframe does not say
            self.base.clear();
            foreach (const key in flat.keys())
            {
                if (isMotionKey(key)) { continue; }
                CSSMotion.put(self.base, key, flat.get(key));
            }

            self.animate(flat, hasAnimation);
            self.transition(flat);

            const worklet = () => { return self.styleNow(); };
            if (self.live == null) { self.live = new AnimatedStyle(worklet, false); }
            else { self.live.replace(worklet, null); }
            const both: any[] = [CSSMotion.without(style), self.live];
            return both;
        }

        /** Its component is gone. */
        public function dispose()
        {
            foreach (const run in self.animations) { run.dispose(); }
            foreach (const key in self.transitions.keys()) { self.transitions.get(key).progress.dispose(); }
            if (self.live != null) { self.live.dispose(); }
        }

        // The style its animations and transitions give now
        private function styleNow(): any
        {
            const values = new Map<string, any>();
            foreach (const key in self.transitions.keys()) { values.set(key, self.transitions.get(key).valueNow(key)); }
            // Animations over transitions, later ones over earlier
            foreach (const run in self.animations) { run.valuesNow(self.base, values); }
            self.shown = values;
            const made: any = {};
            const transforms = new List<any>();
            foreach (const key in values.keys())
            {
                const value = values.get(key);
                if (value == null) { continue; }
                if (key.startsWith("transform:"))
                {
                    const one: any = {};
                    one[key.substring(10)] = value;
                    transforms.add(one);
                }
                else { made[key] = value; }
            }
            if (transforms.count() > 0) { made.transform = transforms.toArray(); }
            return made;
        }

        // The animations named now: started when they change, paused and run as their play state says
        private function animate(flat: Map<string, any>, on: bool)
        {
            const names = new List<any>();
            if (on)
            {
                const named = opt(flat, "animationName");
                if (named is any[] list) { foreach (const one in list) { names.add(one); } } else { names.add(named); }
            }
            const keep = new List<CSSAnimationRun>();
            for (let i = 0; i < names.count(); i++)
            {
                const rules: any = names.get(i) is CSSKeyframesRule rule ? rule.cssRules : names.get(i);
                const settings = [millis(nth(opt(flat, "animationDuration"), i)), millis(nth(opt(flat, "animationDelay"), i))];
                const timing = nth(opt(flat, "animationTimingFunction"), i);
                const count = nth(opt(flat, "animationIterationCount"), i);
                const direction: string = nth(opt(flat, "animationDirection"), i) ?? "normal";
                const fill: string = nth(opt(flat, "animationFillMode"), i) ?? "none";
                const paused = nth(opt(flat, "animationPlayState"), i) == "paused";
                const key = JSON.stringify(rules) + "|" + JSON.stringify(settings) + "|" + JSON.stringify(timing is EasingFunction t ? t.spec : timing)
                    + "|" + count + "|" + direction + "|" + fill;
                let run: CSSAnimationRun = null;
                foreach (const one in self.animations) { if (one.key == key && !keep.contains(one)) { run = one; break; } }
                if (run == null)
                {
                    run = new CSSAnimationRun(key);
                    run.duration = settings[0];
                    run.delay = settings[1];
                    run.curve = curveOf(timing);
                    run.iterations = count == "infinite" ? -1.0 : count == null ? 1.0 : (double)count;
                    run.direction = direction;
                    run.fill = fill;
                    CSSMotion.readFrames(rules, run);
                    run.paused = paused;
                    if (!paused) { run.start(); }
                }
                else if (run.paused != paused)
                {
                    run.paused = paused;
                    if (paused) { run.stop(); } else { run.start(); }
                }
                keep.add(run);
            }
            foreach (const run in self.animations) { if (!keep.contains(run)) { run.dispose(); } }
            self.animations = keep;
        }

        private static function readFrames(rules: any, run: CSSAnimationRun)
        {
            foreach (const selector in Object.keys(rules))
            {
                const block = rules[selector];
                foreach (const part in selector.split(","))
                {
                    const s = part.trim();
                    const offset = s == "from" ? 0.0 : s == "to" ? 1.0 : s.endsWith("%") ? double.parse(s.substring(0, s.length - 1)) / 100.0
                        : double.parse(s);
                    let frame: CSSKeyframe = null;
                    foreach (const one in run.frames) { if (one.offset == offset) { frame = one; } }
                    if (frame == null) { frame = new CSSKeyframe(offset); run.frames.add(frame); }
                    foreach (const key in Object.keys(block))
                    {
                        if (key == "animationTimingFunction") { frame.curve = curveOf(block[key]); continue; }
                        CSSMotion.put(frame.values, key, block[key]);
                    }
                }
            }
            run.frames.sort((a, b) => a.offset < b.offset ? -1 : a.offset > b.offset ? 1 : 0);
            foreach (const frame in run.frames)
            {
                foreach (const key in frame.values.keys()) { if (!run.properties.contains(key)) { run.properties.add(key); } }
            }
        }

        // The transitioned properties whose value changed: from what is shown to the new value
        private function transition(flat: Map<string, any>)
        {
            const settings = CSSMotion.transitionSettings(flat);
            if (settings == null) { return; }
            foreach (const key in self.base.keys())
            {
                const index = CSSMotion.transitioned(settings, key);
                if (index < 0) { continue; }
                const now = self.base.get(key);
                const run = self.transitions.has(key) ? self.transitions.get(key) : null;
                if (run == null)
                {
                    // Seen the first time: there, with nothing to move from
                    const made = new CSSTransitionRun();
                    made.from = now;
                    made.to = now;
                    made.curve = curveOf(null);
                    self.transitions.set(key, made);
                    continue;
                }
                if (Commit.same(run.to, now)) { continue; }
                const duration = millis(nth(settings.durations, index));
                const delay = millis(nth(settings.delays, index));
                run.from = self.shown.has(key) ? self.shown.get(key) : run.to;
                run.to = now;
                run.curve = curveOf(nth(settings.timings, index));
                if (duration <= 0.0 && delay <= 0.0) { run.progress.set(1.0); continue; }
                run.progress.set(0.0);
                run.progress.set(withDelay(delay, withTiming(1.0, { duration: duration, easing: Easing.linear })));
            }
        }

        // The transition settings: from the shorthand ("opacity 300ms ease-in 50ms, transform 1s"), or each key
        private static function transitionSettings(flat: Map<string, any>): TransitionSettings
        {
            const made = new TransitionSettings();
            if (flat.has("transition") && opt(flat, "transition") is string shorthand)
            {
                const properties = new List<any>();
                const durations = new List<any>();
                const timings = new List<any>();
                const delays = new List<any>();
                foreach (const one in shorthand.split(","))
                {
                    let property = "all";
                    const times = new List<double>();
                    let timing: any = "ease";
                    foreach (const word in one.trim().split(" "))
                    {
                        const w = word.trim();
                        if (w.length == 0) { continue; }
                        if (w.endsWith("ms") || (w.endsWith("s") && w.length > 1 && w.charAt(0) >= '0' && w.charAt(0) <= '9')) { times.add(millis(w)); }
                        else if (w == "linear" || w.startsWith("ease") || w.startsWith("step")) { timing = w; }
                        else { property = w; }
                    }
                    properties.add(property);
                    durations.add(times.count() > 0 ? times.get(0) : 0.0);
                    delays.add(times.count() > 1 ? times.get(1) : 0.0);
                    timings.add(timing);
                }
                made.properties = properties.toArray();
                made.durations = durations.toArray();
                made.timings = timings.toArray();
                made.delays = delays.toArray();
                return made;
            }
            if (!flat.has("transitionDuration")) { return null; }
            const property = flat.has("transitionProperty") ? opt(flat, "transitionProperty") : "all";
            made.properties = property is any[] list ? list : [property];
            made.durations = opt(flat, "transitionDuration");
            made.timings = flat.has("transitionTimingFunction") ? opt(flat, "transitionTimingFunction") : "ease";
            made.delays = flat.has("transitionDelay") ? opt(flat, "transitionDelay") : 0.0;
            return made;
        }

        // Which of the listed properties a key is (its index for the settings' lists), or -1
        private static function transitioned(settings: TransitionSettings, key: string): int
        {
            const name = key.startsWith("transform:") ? "transform" : key;
            for (let i = 0; i < settings.properties.length; i++)
            {
                const listed = settings.properties[i];
                if (listed == "none") { return -1; }
                if (listed == "all" || listed == name) { return i; }
            }
            return -1;
        }

        // A style's keys and values, later ones over earlier; each transform function a key of its own ("transform:scale")
        private static function flatten(style: any, into: Map<string, any>)
        {
            if (style == null || style is LiveStyle || style is Mutable) { return; }
            if (style is any[] list)
            {
                foreach (const one in list) { CSSMotion.flatten(one, into); }
                return;
            }
            foreach (const key in Object.keys(style)) { CSSMotion.put(into, key, style[key]); }
        }

        private static function put(into: Map<string, any>, key: string, value: any)
        {
            if (value is Mutable) { return; }
            if (key == "transform" && value is any[] transforms)
            {
                foreach (const transform in transforms)
                {
                    if (transform == null) { continue; }
                    foreach (const name in Object.keys(transform))
                    {
                        const v = transform[name];
                        into.set("transform:" + name, v is string ? channelValue(name, v) : v);
                    }
                }
                return;
            }
            into.set(key, value);
        }

        // The style without its CSS animation and transition keys
        private static function without(style: any): any
        {
            if (style == null || style is LiveStyle || style is Mutable) { return style; }
            if (style is any[] list)
            {
                const parts = new List<any>();
                foreach (const one in list) { parts.add(CSSMotion.without(one)); }
                return parts.toArray();
            }
            let found = false;
            foreach (const key in Object.keys(style)) { if (isMotionKey(key)) { found = true; } }
            if (!found) { return style; }
            const made: any = {};
            foreach (const key in Object.keys(style)) { if (!isMotionKey(key)) { made[key] = style[key]; } }
            return made;
        }
    }

    // A transition's settings, as lists (CSS's comma lists)
    class TransitionSettings
    {
        public properties: any[];
        public durations: any;
        public timings: any;
        public delays: any;
    }
}
