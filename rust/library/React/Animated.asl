// React Native's Animated, as React Native's JavaScript driver runs it (Libraries/Animated): values, interpolation,
// timing, spring and decay, sequence, parallel, stagger, delay and loop, the arithmetic nodes, events, and the
// animated components. A spring's frame is native (Forge's ForgeLibrary.Animated); the rest calls the native Easing
// and Math.
//
//     const fade = useAnimatedValue(0);
//     useEffect(() => { Animated.timing(fade, { toValue: 1, duration: 300 }).start(); }, []);
//     const spin = fade.interpolate({ inputRange: [0, 1], outputRange: ["0deg", "360deg"] });
//     <Animated.View style={{ opacity: fade, transform: [{ rotate: spin }] }} />
//
// An animated component renders again (only itself) each frame one of its values moves; nothing else does.
// Frames come from the screen's frame callback (Screens.every); `AnimationFrames.step(ms)` drives them by hand.
module React.Native
{
    import { Tag, Screens, Events, Components } from React;
    import { useState, useRef, useLayoutEffect, useEffect } from React.Hooks;
    import { List } from System.Collections;
    import { Math } from System;
    import { Regex } from System.Text;

    // ---- frames -----------------------------------------------------------------------------------------

    /** requestAnimationFrame and the animation clock, in milliseconds, advanced by the host's frames. */
    public static class AnimationFrames
    {
        /** The clock: milliseconds of frames so far. */
        public static now: double = 0.0;
        private static nextId: int = 1;
        private static jobs: List<FrameJob> = new List<FrameJob>();
        private static hooked: bool = false;

        /**
         * Runs on the next frame.
         *
         * @param job What runs.
         * @returns Its id, for cancel.
         */
        public static function request(job: () => void): int { return AnimationFrames.add(job, -1.0); }

        /**
         * Runs on the first frame at least `milliseconds` from now.
         *
         * @param milliseconds How long.
         * @param job What runs.
         * @returns Its id, for cancel.
         */
        public static function after(milliseconds: double, job: () => void): int { return AnimationFrames.add(job, AnimationFrames.now + milliseconds); }

        /**
         * Cancels a job not yet run.
         *
         * @param id What request or after gave.
         */
        public static function cancel(id: int)
        {
            for (let i = 0; i < AnimationFrames.jobs.count(); i++)
            {
                if (AnimationFrames.jobs.get(i).id == id) { AnimationFrames.jobs.removeAt(i); return; }
            }
        }

        /**
         * A frame `milliseconds` after the last: what was waiting for it runs (what it asks for waits for the next).
         *
         * @param milliseconds Since the last frame.
         */
        public static function step(milliseconds: double)
        {
            AnimationFrames.now = AnimationFrames.now + milliseconds;
            const due = new List<FrameJob>();
            const waiting = new List<FrameJob>();
            foreach (const job in AnimationFrames.jobs)
            {
                if (job.due < 0.0 || job.due <= AnimationFrames.now) { due.add(job); } else { waiting.add(job); }
            }
            AnimationFrames.jobs = waiting;
            foreach (const job in due) { job.run(); }
        }

        private static function add(job: () => void, due: double): int
        {
            const made = new FrameJob(AnimationFrames.nextId, job, due);
            AnimationFrames.nextId = AnimationFrames.nextId + 1;
            AnimationFrames.jobs.add(made);
            if (!AnimationFrames.hooked)
            {
                AnimationFrames.hooked = true;
                Screens.every("React.Native.Animated", (seconds: double) => { AnimationFrames.step(seconds * 1000.0); });
            }
            return made.id;
        }
    }

    /** A job waiting for a frame. Not for apps. */
    public class FrameJob
    {
        /** Its number. */
        public id: int;

        /** What it runs. */
        public run: () => void;

        /** The clock it waits for (-1: the next frame). */
        public due: double;

        /**
         * @param id Its number.
         * @param run What it runs.
         * @param due When.
         */
        public FrameJob(id: int, run: () => void, due: double) { self.id = id; self.run = run; self.due = due; }
    }

    // ---- nodes ------------------------------------------------------------------------------------------

    /** What an animation's callback hears. */
    public type EndResult = {
        /** Whether it ran to its end (false: stopped). */
        finished: bool,
    };

    /** Hears an animation end. */
    public type EndCallback = (result: EndResult) => void;

    /** Hears a value move: `{ value }`. */
    public type ValueListener = (state: { value: double }) => void;

    /**
     * What an animated style holds: a value, or one worked out from values. `watch` tells a component when it moved.
     */
    public abstract class AnimatedNode
    {
        /**
         * @returns The value now.
         */
        public abstract function getValue(): any;

        /**
         * Told whenever the value may have moved; what it gives back stops it.
         *
         * @param changed Told when it moves.
         * @returns What stops it.
         */
        public abstract function watch(changed: () => void): () => void;

        /**
         * This value mapped through ranges.
         *
         * @param config The ranges.
         * @returns The mapped value.
         * @example
         * const spin = fade.interpolate({ inputRange: [0, 1], outputRange: ["0deg", "360deg"] });
         */
        public function interpolate(config: InterpolationConfig): AnimatedInterpolation { return new AnimatedInterpolation(self, config); }

        /**
         * A node's value as a number.
         *
         * @returns The number.
         */
        public function number(): double { const value: double = self.getValue(); return value; }
    }

    /** A node from one or two others: told when they move. */
    public abstract class AnimatedDerived extends AnimatedNode
    {
        protected inputs: AnimatedNode[];

        /**
         * @param changed Told when an input moves.
         * @returns What stops it.
         */
        public override function watch(changed: () => void): () => void
        {
            const stops = new List<() => void>();
            foreach (const input in self.inputs) { stops.add(input.watch(changed)); }
            return () => { foreach (const stop in stops) { stop(); } };
        }
    }

    /**
     * React Native's Animated: values that move, the animations that move them, and components that follow.
     *
     * @example
     * const fade = useAnimatedValue(0);
     * useEffect(() => { Animated.timing(fade, { toValue: 1, duration: 300 }).start(); }, []);
     * <Animated.View style={{ opacity: fade }} />
     */
    public static class AnimatedNodes
    {
        /**
         * A number or a node, as a node.
         *
         * @param value A number or a node.
         * @returns A node.
         */
        public static function of(value: any): AnimatedNode
        {
            if (value is AnimatedNode node) { return node; }
            const number: double = value;
            return new AnimatedValue(number);
        }

        /**
         * A number as JavaScript writes it into text: 180, 0.5.
         *
         * @param value The number.
         * @returns Its text.
         */
        public static function text(value: double): string
        {
            if (value == Math.floor(value) && Math.abs(value) < 1e15) { return "" + (long)value; }
            return "" + value;
        }
    }

    // ---- Animated.Value ---------------------------------------------------------------------------------

    /**
     * A number that moves: what Animated's animations move and an animated component's style follows. `new
     * Animated.Value(0)`, or in a component useAnimatedValue.
     */
    public class AnimatedValue extends AnimatedNode
    {
        private _value: double;
        private _offset: double;
        private _startingValue: double;
        private _animation: Animation;
        private listeners: List<ValueListener> = new List<ValueListener>();
        private listenerIds: List<string> = new List<string>();
        private watchers: List<() => void> = new List<() => void>();
        private static nextListener: int = 0;

        /**
         * @param value Its first value (0).
         */
        public AnimatedValue(value: double = 0.0)
        {
            self._value = value;
            self._startingValue = value;
        }

        /**
         * @returns The value with its offset.
         */
        public override function getValue(): any { return self._value + self._offset; }

        /**
         * @param changed Told when it moves.
         * @returns What stops it.
         */
        public override function watch(changed: () => void): () => void
        {
            self.watchers.add(changed);
            return () => { self.watchers.remove(changed); };
        }

        /**
         * Directly, stopping any animation running on it.
         *
         * @param value The value.
         */
        public function setValue(value: double)
        {
            if (self._animation != null)
            {
                self._animation.stop();
                self._animation = null;
            }
            self.updateValue(value);
        }

        /**
         * Added to whatever value is set or animated (the start of a gesture).
         *
         * @param offset The offset.
         */
        public function setOffset(offset: double) { self._offset = offset; }

        /** The offset folded into the value, and cleared. */
        public function flattenOffset()
        {
            self._value = self._value + self._offset;
            self._offset = 0.0;
        }

        /** The value moved into the offset, and the value 0. */
        public function extractOffset()
        {
            self._offset = self._offset + self._value;
            self._value = 0.0;
        }

        /**
         * Hears it move.
         *
         * @param callback Hears `{ value }`.
         * @returns Its id, for removeListener.
         */
        public function addListener(callback: ValueListener): string
        {
            const id = "" + AnimatedValue.nextListener;
            AnimatedValue.nextListener = AnimatedValue.nextListener + 1;
            self.listeners.add(callback);
            self.listenerIds.add(id);
            return id;
        }

        /**
         * @param id What addListener gave.
         */
        public function removeListener(id: string)
        {
            const at = self.listenerIds.indexOf(id);
            if (at < 0) { return; }
            self.listeners.removeAt(at);
            self.listenerIds.removeAt(at);
        }

        /** Removes every listener. */
        public function removeAllListeners()
        {
            self.listeners.clear();
            self.listenerIds.clear();
        }

        /** Stops what is animating it. */
        public function stopAnimation() { self.stopAnimation(null); }

        /**
         * Stops what is animating it, and says where it stopped.
         *
         * @param callback Hears the value.
         */
        public function stopAnimation(callback: (value: double) => void)
        {
            if (self._animation != null) { self._animation.stop(); }
            self._animation = null;
            if (callback != null) { callback(self.number()); }
        }

        /** Stops it and puts it back where it started. */
        public function resetAnimation() { self.resetAnimation(null); }

        /**
         * Stops it and puts it back where it started.
         *
         * @param callback Hears the value.
         */
        public function resetAnimation(callback: (value: double) => void)
        {
            self.stopAnimation(callback);
            self._value = self._startingValue;
        }

        /**
         * An animation on this value: the one running before is stopped (and told so).
         *
         * Not for apps: Animated's functions start it.
         *
         * @param animation The animation.
         * @param callback Hears it end.
         */
        public function animate(animation: Animation, callback: EndCallback)
        {
            const previous = self._animation;
            if (self._animation != null) { self._animation.stop(); }
            self._animation = animation;
            animation.start(self._value, (value: double) => { self.updateValue(value); }, (result: EndResult) => {
                self._animation = null;
                if (callback != null) { callback(result); }
            }, previous, self);
        }

        private function updateValue(value: double)
        {
            self._value = value;
            if (self.watchers.count() > 0) { foreach (const watcher in self.watchers.toList()) { watcher(); } }
            if (self.listeners.count() > 0)
            {
                const now = self.number();
                foreach (const listener in self.listeners.toList()) { listener({ value: now }); }
            }
        }
    }

    // ---- Animated.ValueXY -------------------------------------------------------------------------------

    /** A point. */
    public type XY = {
        /** Across. */
        x: double,
        /** Down. */
        y: double,
    };

    /**
     * Two values moved together: a drag's position.
     *
     * @example
     * const pan = useAnimatedValueXY({ x: 0, y: 0 });
     * <Animated.View style={{ transform: pan.getTranslateTransform() }} />
     */
    public class AnimatedValueXY extends AnimatedNode
    {
        /** Across. */
        public x: AnimatedValue;

        /** Down. */
        public y: AnimatedValue;

        /** At 0, 0. */
        public AnimatedValueXY() { self.x = new AnimatedValue(0.0); self.y = new AnimatedValue(0.0); }

        /**
         * @param value Where it starts.
         */
        public AnimatedValueXY(value: XY) { self.x = new AnimatedValue(value.x); self.y = new AnimatedValue(value.y); }

        /**
         * @returns `{ x, y }`.
         */
        public override function getValue(): any { return { x: self.x.number(), y: self.y.number() }; }

        /**
         * @param changed Told when either moves.
         * @returns What stops it.
         */
        public override function watch(changed: () => void): () => void
        {
            const stopX = self.x.watch(changed);
            const stopY = self.y.watch(changed);
            return () => { stopX(); stopY(); };
        }

        /**
         * @param value Where it is.
         */
        public function setValue(value: XY) { self.x.setValue(value.x); self.y.setValue(value.y); }

        /**
         * @param offset Added to both.
         */
        public function setOffset(offset: XY) { self.x.setOffset(offset.x); self.y.setOffset(offset.y); }

        /** The offsets folded into the values. */
        public function flattenOffset() { self.x.flattenOffset(); self.y.flattenOffset(); }

        /** The values moved into the offsets. */
        public function extractOffset() { self.x.extractOffset(); self.y.extractOffset(); }

        /** Stops both. */
        public function stopAnimation() { self.x.stopAnimation(); self.y.stopAnimation(); }

        /** Puts both back. */
        public function resetAnimation() { self.x.resetAnimation(); self.y.resetAnimation(); }

        /**
         * { left: x, top: y }, for a style.
         *
         * @returns The style.
         */
        public function getLayout(): any { return { left: self.x, top: self.y }; }

        /**
         * [{ translateX: x }, { translateY: y }], for a style's transform.
         *
         * @returns The transform.
         */
        public function getTranslateTransform(): any[] { return [{ translateX: self.x }, { translateY: self.y }]; }
    }

    // ---- Animated.Color ---------------------------------------------------------------------------------

    /** A color as four values (r, g, b from 0 to 255, a from 0 to 1), animated together: "rgba(r, g, b, a)". */
    public class AnimatedColor extends AnimatedNode
    {
        /** Red, 0 to 255. */
        public r: AnimatedValue;

        /** Green, 0 to 255. */
        public g: AnimatedValue;

        /** Blue, 0 to 255. */
        public b: AnimatedValue;

        /** See-through, 0 to 1. */
        public a: AnimatedValue;

        /** Black. */
        public AnimatedColor() { self.r = new AnimatedValue(0.0); self.g = new AnimatedValue(0.0); self.b = new AnimatedValue(0.0); self.a = new AnimatedValue(1.0); }

        /**
         * A CSS color ("#ff0000", "rgba(...)", "red"...).
         *
         * @param color The colour.
         */
        public AnimatedColor(color: string)
        {
            const rgba = Interpolate.color(color) ?? [0.0, 0.0, 0.0, 1.0];
            self.r = new AnimatedValue(rgba[0]);
            self.g = new AnimatedValue(rgba[1]);
            self.b = new AnimatedValue(rgba[2]);
            self.a = new AnimatedValue(rgba[3]);
        }

        /**
         * @returns "rgba(r, g, b, a)".
         */
        public override function getValue(): any
        {
            return "rgba(" + AnimatedNodes.text(self.r.number()) + ", " + AnimatedNodes.text(self.g.number()) + ", "
                + AnimatedNodes.text(self.b.number()) + ", " + AnimatedNodes.text(self.a.number()) + ")";
        }

        /**
         * @param changed Told when a channel moves.
         * @returns What stops it.
         */
        public override function watch(changed: () => void): () => void
        {
            const stops = [self.r.watch(changed), self.g.watch(changed), self.b.watch(changed), self.a.watch(changed)];
            return () => { foreach (const stop in stops) { stop(); } };
        }

        /**
         * @param color A CSS colour.
         */
        public function setValue(color: string)
        {
            const rgba = Interpolate.color(color) ?? [0.0, 0.0, 0.0, 1.0];
            self.r.setValue(rgba[0]);
            self.g.setValue(rgba[1]);
            self.b.setValue(rgba[2]);
            self.a.setValue(rgba[3]);
        }

        /** Stops every channel. */
        public function stopAnimation() { self.r.stopAnimation(); self.g.stopAnimation(); self.b.stopAnimation(); self.a.stopAnimation(); }

        /** Puts every channel back. */
        public function resetAnimation() { self.r.resetAnimation(); self.g.resetAnimation(); self.b.resetAnimation(); self.a.resetAnimation(); }

        /** The offsets folded in. */
        public function flattenOffset() { self.r.flattenOffset(); self.g.flattenOffset(); self.b.flattenOffset(); self.a.flattenOffset(); }

        /** The values moved into the offsets. */
        public function extractOffset() { self.r.extractOffset(); self.g.extractOffset(); self.b.extractOffset(); self.a.extractOffset(); }

        /**
         * The four channels' targets for a timing or a spring to `color`
         *
         * Not for apps.
         *
         * @param color A CSS colour.
         * @returns Its r, g, b, a.
         */
        public function targets(color: any): double[]
        {
            if (color is AnimatedColor other) { return [other.r.number(), other.g.number(), other.b.number(), other.a.number()]; }
            return Interpolate.color("" + color) ?? [0.0, 0.0, 0.0, 1.0];
        }
    }

    // ---- interpolation ----------------------------------------------------------------------------------

    /** How a value is mapped. */
    public type InterpolationConfig = {
        /** The input's points, rising: `[0, 1]`. */
        inputRange: any[],
        /** What each point maps to: numbers, text with numbers (`["0deg", "360deg"]`) or colours. */
        outputRange: any[],
        /** The easing between points (linear). */
        easing?: EasingFunction,
        /**
         * Past the ends, both sides: "extend" (the default: the line goes on), "clamp" (held at the end) or "identity"
         * (the input itself).
         */
        extrapolate?: string,
        /** Below the first point: "extend", "clamp" or "identity". */
        extrapolateLeft?: string,
        /** Above the last point: "extend", "clamp" or "identity". */
        extrapolateRight?: string,
    };

    /**
     * A value mapped through ranges, as AnimatedInterpolation does: numbers, text with numbers in it ("45deg"),
     * or colors (which come out as "rgba(r, g, b, a)").
     */
    public class AnimatedInterpolation extends AnimatedDerived
    {
        private inputRange: double[];
        private columns: List<double[]> = new List<double[]>();
        private template: List<string> = null;
        private isColor: bool;
        private isText: bool;
        private easing: EasingFunction;
        private left: string;
        private right: string;

        /**
         * @param parent The value mapped.
         * @param config The ranges.
         */
        public AnimatedInterpolation(parent: AnimatedNode, config: InterpolationConfig)
        {
            self.inputs = [parent];
            self.easing = config.easing;   // null: linear
            self.left = config.extrapolateLeft ?? config.extrapolate ?? "extend";
            self.right = config.extrapolateRight ?? config.extrapolate ?? "extend";
            if (config.inputRange.length < 2) { throw new ArgumentException("inputRange must have at least 2 elements"); }
            if (config.inputRange.length != config.outputRange.length)
            {
                throw new ArgumentException("inputRange (" + config.inputRange.length + ") and outputRange (" + config.outputRange.length + ") must have the same length");
            }
            self.inputRange = new double[config.inputRange.length];
            for (let i = 0; i < config.inputRange.length; i++)
            {
                const value: double = config.inputRange[i];
                if (i > 0 && value < self.inputRange[i - 1]) { throw new ArgumentException("inputRange must be monotonically non-decreasing"); }
                self.inputRange[i] = value;
            }

            const first = config.outputRange[0];
            if (!(first is string))
            {
                const column = new double[config.outputRange.length];
                for (let i = 0; i < column.length; i++) { const value: double = config.outputRange[i]; column[i] = value; }
                self.columns.add(column);
                return;
            }

            self.isText = true;
            const parsed = new List<List<any>>();
            foreach (const output in config.outputRange) { parsed.add(Interpolate.components("" + output)); }
            self.isColor = Interpolate.color("" + first) != null;
            const count = parsed.get(0).count();
            for (let c = 0; c < count; c++)
            {
                if (!self.isColor && parsed.get(0).get(c) is string) { continue; }
                const column = new double[parsed.count()];
                for (let i = 0; i < parsed.count(); i++) { const value: double = parsed.get(i).get(c); column[i] = value; }
                self.columns.add(column);
            }
            if (!self.isColor)
            {
                self.template = new List<string>();
                foreach (const part in parsed.get(0)) { self.template.add(part is string ? (string)part : null); }
            }
        }

        /**
         * @returns The mapped value.
         */
        public override function getValue(): any
        {
            const input = self.inputs[0].number();
            const range = Interpolate.findRange(input, self.inputRange);
            const low = self.inputRange[range];
            const high = self.inputRange[range + 1];
            if (!self.isText)
            {
                const column = self.columns.get(0);
                return Interpolate.at(input, low, high, column[range], column[range + 1], self.easing, self.left, self.right);
            }
            if (self.isColor)
            {
                const r = Math.floor(Interpolate.at(input, low, high, self.columns.get(0)[range], self.columns.get(0)[range + 1], self.easing, self.left, self.right) + 0.5);
                const g = Math.floor(Interpolate.at(input, low, high, self.columns.get(1)[range], self.columns.get(1)[range + 1], self.easing, self.left, self.right) + 0.5);
                const b = Math.floor(Interpolate.at(input, low, high, self.columns.get(2)[range], self.columns.get(2)[range + 1], self.easing, self.left, self.right) + 0.5);
                const a = Math.floor(Interpolate.at(input, low, high, self.columns.get(3)[range], self.columns.get(3)[range + 1], self.easing, self.left, self.right) * 1000.0 + 0.5) / 1000.0;
                return "rgba(" + AnimatedNodes.text(r) + ", " + AnimatedNodes.text(g) + ", " + AnimatedNodes.text(b) + ", " + AnimatedNodes.text(a) + ")";
            }
            let text = "";
            let n = 0;
            foreach (const part in self.template)
            {
                if (part != null) { text = text + part; continue; }
                const column = self.columns.get(n);
                n++;
                text = text + AnimatedNodes.text(Interpolate.at(input, low, high, column[range], column[range + 1], self.easing, self.left, self.right));
            }
            return text;
        }
    }

    /** Interpolation's arithmetic. Not for apps. */
    public static class Interpolate
    {
        private static numbers: Regex = Regex.compile("[+-]?(?:\\d+\\.?\\d*|\\.\\d+)(?:[eE][+-]?\\d+)?");

        /**
         * @param input The input.
         * @param range The points.
         * @returns The segment it is in.
         */
        public static function findRange(input: double, range: double[]): int
        {
            let i = 1;
            while (i < range.length - 1)
            {
                if (range[i] >= input) { break; }
                i++;
            }
            return i - 1;
        }

        /**
         * AnimatedInterpolation's interpolate(), as written there.
         *
         * @param input The input.
         * @param inputMin The segment's start.
         * @param inputMax Its end.
         * @param outputMin What its start maps to.
         * @param outputMax What its end maps to.
         * @param easing The easing.
         * @param extrapolateLeft Below it.
         * @param extrapolateRight Above it.
         * @returns The output.
         */
        public static function at(input: double, inputMin: double, inputMax: double, outputMin: double, outputMax: double,
            easing: EasingFunction, extrapolateLeft: string, extrapolateRight: string): double
        {
            let result = input;
            if (result < inputMin)
            {
                if (extrapolateLeft == "identity") { return result; }
                if (extrapolateLeft == "clamp") { result = inputMin; }
            }
            if (result > inputMax)
            {
                if (extrapolateRight == "identity") { return result; }
                if (extrapolateRight == "clamp") { result = inputMax; }
            }
            if (outputMin == outputMax) { return outputMin; }
            if (inputMin == inputMax) { return input <= inputMin ? outputMin : outputMax; }
            if (inputMin == double.negativeInfinity) { result = -result; }
            else if (inputMax == double.positiveInfinity) { result = result - inputMin; }
            else { result = (result - inputMin) / (inputMax - inputMin); }
            if (easing != null) { result = easing(result); }
            if (outputMin == double.negativeInfinity) { result = -result; }
            else if (outputMax == double.positiveInfinity) { result = result + outputMin; }
            else { result = result * (outputMax - outputMin) + outputMin; }
            return result;
        }

        /**
         * A text's parts: a color's r, g, b, a; else its numbers and the text between them.
         *
         * @param text The text.
         * @returns Its parts.
         */
        public static function components(text: string): List<any>
        {
            const made = new List<any>();
            const rgba = Interpolate.color(text);
            if (rgba != null)
            {
                foreach (const channel in rgba) { made.add(channel); }
                return made;
            }
            let last = 0;
            foreach (const match in Interpolate.numbers.findAll(text))
            {
                if (match.start > last) { made.add(text.substring(last, match.start - last)); }
                made.add(double.parse(match.value(text)));
                last = match.start + match.length;
            }
            if (made.count() == 0) { throw new ArgumentException("outputRange must contain color or value with numeric component"); }
            if (last < text.length) { made.add(text.substring(last, text.length - last)); }
            return made;
        }

        /**
         * A CSS color as [r, g, b, a] (a from 0 to 1), as React Native's normalizeColor reads it; null when not one.
         *
         * @param text The text.
         * @returns [r, g, b, a], or null.
         */
        public static function color(text: string): double[]
        {
            const t = text.trim().toLower();
            if (t == "transparent") { return [0.0, 0.0, 0.0, 0.0]; }
            const named = Interpolate.named(t);
            if (named != null) { return named; }
            if (t.startsWith("#"))
            {
                const hex = t.substring(1, t.length - 1);
                if (hex.length == 3 || hex.length == 4)
                {
                    const r = Interpolate.hex(hex.substring(0, 1) + hex.substring(0, 1));
                    const g = Interpolate.hex(hex.substring(1, 1) + hex.substring(1, 1));
                    const b = Interpolate.hex(hex.substring(2, 1) + hex.substring(2, 1));
                    const a = hex.length == 4 ? Interpolate.hex(hex.substring(3, 1) + hex.substring(3, 1)) : 255;
                    if (r < 0 || g < 0 || b < 0 || a < 0) { return null; }
                    return [r, g, b, a / 255.0];
                }
                if (hex.length == 6 || hex.length == 8)
                {
                    const r = Interpolate.hex(hex.substring(0, 2));
                    const g = Interpolate.hex(hex.substring(2, 2));
                    const b = Interpolate.hex(hex.substring(4, 2));
                    const a = hex.length == 8 ? Interpolate.hex(hex.substring(6, 2)) : 255;
                    if (r < 0 || g < 0 || b < 0 || a < 0) { return null; }
                    return [r, g, b, a / 255.0];
                }
                return null;
            }
            if (t.startsWith("rgb") || t.startsWith("hsl"))
            {
                const open = t.indexOf("(");
                const close = t.indexOf(")");
                if (open < 0 || close < open) { return null; }
                const inner = t.substring(open + 1, close - open - 1).replace("/", " ").replace(",", " ");
                const parts = new List<string>();
                foreach (const part in inner.split(" ")) { if (part.length > 0) { parts.add(part); } }
                if (parts.count() < 3) { return null; }
                const alpha = parts.count() > 3 ? Interpolate.alpha(parts.get(3)) : 1.0;
                if (t.startsWith("rgb"))
                {
                    return [Interpolate.channel(parts.get(0)), Interpolate.channel(parts.get(1)), Interpolate.channel(parts.get(2)), alpha];
                }
                const h = double.parse(parts.get(0).replace("deg", "")) / 360.0;
                const s = Math.clamp(double.parse(parts.get(1).replace("%", "")) / 100.0, 0.0, 1.0);
                const l = Math.clamp(double.parse(parts.get(2).replace("%", "")) / 100.0, 0.0, 1.0);
                const q = l < 0.5 ? l * (1.0 + s) : l + s - l * s;
                const p = 2.0 * l - q;
                return [Math.floor(Interpolate.hue(p, q, h + 1.0 / 3.0) * 255.0 + 0.5), Math.floor(Interpolate.hue(p, q, h) * 255.0 + 0.5),
                    Math.floor(Interpolate.hue(p, q, h - 1.0 / 3.0) * 255.0 + 0.5), alpha];
            }
            return null;
        }

        private static function hue(p: double, q: double, t0: double): double
        {
            let t = t0;
            if (t < 0.0) { t = t + 1.0; }
            if (t > 1.0) { t = t - 1.0; }
            if (t < 1.0 / 6.0) { return p + (q - p) * 6.0 * t; }
            if (t < 1.0 / 2.0) { return q; }
            if (t < 2.0 / 3.0) { return p + (q - p) * (2.0 / 3.0 - t) * 6.0; }
            return p;
        }

        private static function channel(text: string): double
        {
            const value = double.parse(text.replace("%", ""));
            const scaled = text.endsWith("%") ? value * 255.0 / 100.0 : value;
            return Math.clamp(Math.floor(scaled + 0.5), 0.0, 255.0);
        }

        private static function alpha(text: string): double
        {
            const value = double.parse(text.replace("%", ""));
            return Math.clamp(text.endsWith("%") ? value / 100.0 : value, 0.0, 1.0);
        }

        private static function hex(text: string): int
        {
            let value = 0;
            foreach (const c in text)
            {
                const digit = "0123456789abcdef".indexOf("" + c);
                if (digit < 0) { return -1; }
                value = value * 16 + digit;
            }
            return value;
        }

        // CSS's basic named colors
        private static function named(name: string): double[]
        {
            return name switch
            {
                "black" => [0.0, 0.0, 0.0, 1.0],
                "white" => [255.0, 255.0, 255.0, 1.0],
                "red" => [255.0, 0.0, 0.0, 1.0],
                "green" => [0.0, 128.0, 0.0, 1.0],
                "lime" => [0.0, 255.0, 0.0, 1.0],
                "blue" => [0.0, 0.0, 255.0, 1.0],
                "yellow" => [255.0, 255.0, 0.0, 1.0],
                "cyan" => [0.0, 255.0, 255.0, 1.0],
                "aqua" => [0.0, 255.0, 255.0, 1.0],
                "magenta" => [255.0, 0.0, 255.0, 1.0],
                "fuchsia" => [255.0, 0.0, 255.0, 1.0],
                "gray" => [128.0, 128.0, 128.0, 1.0],
                "grey" => [128.0, 128.0, 128.0, 1.0],
                "silver" => [192.0, 192.0, 192.0, 1.0],
                "maroon" => [128.0, 0.0, 0.0, 1.0],
                "olive" => [128.0, 128.0, 0.0, 1.0],
                "navy" => [0.0, 0.0, 128.0, 1.0],
                "purple" => [128.0, 0.0, 128.0, 1.0],
                "teal" => [0.0, 128.0, 128.0, 1.0],
                "orange" => [255.0, 165.0, 0.0, 1.0],
                _ => null
            };
        }
    }

    // ---- arithmetic nodes -------------------------------------------------------------------------------

    /** a + b. */
    public class AnimatedAddition extends AnimatedDerived
    {
        /**
         * @param a One.
         * @param b The other.
         */
        public AnimatedAddition(a: AnimatedNode, b: AnimatedNode) { self.inputs = [a, b]; }

        /**
         * @returns The sum.
         */
        public override function getValue(): any { return self.inputs[0].number() + self.inputs[1].number(); }
    }

    /** a - b. */
    public class AnimatedSubtraction extends AnimatedDerived
    {
        /**
         * @param a One.
         * @param b Taken from it.
         */
        public AnimatedSubtraction(a: AnimatedNode, b: AnimatedNode) { self.inputs = [a, b]; }

        /**
         * @returns The difference.
         */
        public override function getValue(): any { return self.inputs[0].number() - self.inputs[1].number(); }
    }

    /** a × b. */
    public class AnimatedMultiplication extends AnimatedDerived
    {
        /**
         * @param a One.
         * @param b The other.
         */
        public AnimatedMultiplication(a: AnimatedNode, b: AnimatedNode) { self.inputs = [a, b]; }

        /**
         * @returns The product.
         */
        public override function getValue(): any { return self.inputs[0].number() * self.inputs[1].number(); }
    }

    /** a ÷ b (0 when b is). */
    public class AnimatedDivision extends AnimatedDerived
    {
        /**
         * @param a One.
         * @param b Divided by.
         */
        public AnimatedDivision(a: AnimatedNode, b: AnimatedNode) { self.inputs = [a, b]; }

        /**
         * @returns The quotient.
         */
        public override function getValue(): any
        {
            const b = self.inputs[1].number();
            if (b == 0.0) { return 0.0; }
            return self.inputs[0].number() / b;
        }
    }

    /** a mod m, always from 0 to m (JavaScript's ((a % m) + m) % m). */
    public class AnimatedModulo extends AnimatedDerived
    {
        private modulus: double;

        /**
         * @param a The value.
         * @param modulus m.
         */
        public AnimatedModulo(a: AnimatedNode, modulus: double) { self.inputs = [a]; self.modulus = modulus; }

        /**
         * @returns a mod m.
         */
        public override function getValue(): any
        {
            const a = self.inputs[0].number();
            return ((a % self.modulus) + self.modulus) % self.modulus;
        }
    }

    /**
     * The input's changes summed and kept between min and max: a header that hides as a list scrolls down and shows as
     * it scrolls up. Its value moves each time it is read, as React Native's does.
     */
    public class AnimatedDiffClamp extends AnimatedDerived
    {
        private min: double;
        private max: double;
        private value: double;
        private lastValue: double;

        /**
         * @param a The input.
         * @param min The least.
         * @param max The most.
         */
        public AnimatedDiffClamp(a: AnimatedNode, min: double, max: double)
        {
            self.inputs = [a];
            self.min = min;
            self.max = max;
            self.lastValue = a.number();
            self.value = self.lastValue;
        }

        /**
         * @returns The sum kept between min and max.
         */
        public override function getValue(): any
        {
            const value = self.inputs[0].number();
            const diff = value - self.lastValue;
            self.lastValue = value;
            self.value = Math.min(Math.max(self.value + diff, self.min), self.max);
            return self.value;
        }
    }

    // ---- animations -------------------------------------------------------------------------------------

    /** One animation of one number: timing, spring, decay. Not for apps: Animated's functions make them. */
    public abstract class Animation
    {
        /** Whether it runs. */
        public active: bool;
        private onEnd: EndCallback;

        /**
         * @param onEnd Hears it end.
         */
        public function begin(onEnd: EndCallback) { self.active = true; self.onEnd = onEnd; }

        /**
         * @param fromValue Where it starts.
         * @param onUpdate Hears each frame's value.
         * @param onEnd Hears it end.
         * @param previous What ran before on the value.
         * @param value The value.
         */
        public abstract function start(fromValue: double, onUpdate: (value: double) => void, onEnd: EndCallback, previous: Animation, value: AnimatedValue);

        /** Stops it. */
        public virtual function stop() { self.active = false; }

        protected function notifyEnd(result: EndResult)
        {
            const callback = self.onEnd;
            if (callback != null)
            {
                self.onEnd = null;
                callback(result);
            }
        }
    }

    /** How Animated.timing moves a value. */
    public type TimingConfig = {
        /** Where it goes: a number (a colour for an Animated.Color, `{ x, y }` for a ValueXY). */
        toValue: any,
        /** How long, in milliseconds (500). */
        duration?: double,
        /** Its easing (`Easing.inOut(Easing.ease)`). */
        easing?: EasingFunction,
        /** Milliseconds before it starts. */
        delay?: double,
        /** React Native's; taken, not needed here. */
        useNativeDriver?: bool,
        /** React Native's; taken, not used. */
        isInteraction?: bool,
    };

    /** From one number to another over a time, eased. */
    public class TimingAnimation extends Animation
    {
        private static easeInOut: EasingFunction = null;
        private startTime: double;
        private fromValue: double;
        private toValue: double;
        private duration: double;
        private delay: double;
        private easing: EasingFunction;
        private onUpdate: (value: double) => void;
        private frame: int = -1;
        private timeout: int = -1;

        /**
         * @param toValue Where it goes.
         * @param duration Milliseconds.
         * @param easing The easing.
         * @param delay Milliseconds first.
         */
        public TimingAnimation(toValue: double, duration: double, easing: EasingFunction, delay: double)
        {
            if (TimingAnimation.easeInOut == null) { TimingAnimation.easeInOut = Easing.inOut(Easing.ease); }
            self.toValue = toValue;
            self.duration = duration;
            self.easing = easing;
            if (self.easing == null) { self.easing = TimingAnimation.easeInOut; }
            self.delay = delay;
        }

        /**
         * @param fromValue Where it starts.
         * @param onUpdate Hears each frame's value.
         * @param onEnd Hears it end.
         * @param previous What ran before.
         * @param value The value.
         */
        public override function start(fromValue: double, onUpdate: (value: double) => void, onEnd: EndCallback, previous: Animation, value: AnimatedValue)
        {
            self.begin(onEnd);
            self.fromValue = fromValue;
            self.onUpdate = onUpdate;
            const go = () => {
                self.timeout = -1;
                self.startTime = AnimationFrames.now;
                if (self.duration == 0.0)
                {
                    self.onUpdate(self.toValue);
                    self.notifyEnd({ finished: true });
                }
                else
                {
                    self.frame = AnimationFrames.request(() => { self.update(); });
                }
            };
            if (self.delay > 0.0) { self.timeout = AnimationFrames.after(self.delay, go); } else { go(); }
        }

        private function update()
        {
            self.frame = -1;
            const now = AnimationFrames.now;
            if (now >= self.startTime + self.duration)
            {
                if (self.duration == 0.0) { self.onUpdate(self.toValue); }
                else { self.onUpdate(self.fromValue + self.easing(1.0) * (self.toValue - self.fromValue)); }
                self.notifyEnd({ finished: true });
                return;
            }
            self.onUpdate(self.fromValue + self.easing((now - self.startTime) / self.duration) * (self.toValue - self.fromValue));
            if (self.active) { self.frame = AnimationFrames.request(() => { self.update(); }); }
        }

        /** Stops it. */
        public override function stop()
        {
            super.stop();
            if (self.timeout >= 0) { AnimationFrames.cancel(self.timeout); self.timeout = -1; }
            if (self.frame >= 0) { AnimationFrames.cancel(self.frame); self.frame = -1; }
            self.notifyEnd({ finished: false });
        }
    }

    /** How Animated.spring moves a value: stiffness/damping/mass, tension/friction, or bounciness/speed. */
    public type SpringConfig = {
        /** Where it goes: a number (a colour, `{ x, y }`). */
        toValue: any,
        /** Stops at `toValue` instead of swinging past it. */
        overshootClamping?: bool,
        /** Close enough to rest (0.001). */
        restDisplacementThreshold?: double,
        /** Slow enough to rest, per second (0.001). */
        restSpeedThreshold?: double,
        /** Its starting speed, per millisecond (a flick's). */
        velocity?: any,
        /** How bouncy (8), with `speed`. */
        bounciness?: double,
        /** How fast (12), with `bounciness`. */
        speed?: double,
        /** How strongly it pulls (40), with `friction`. */
        tension?: double,
        /** How much it is slowed (7), with `tension`. */
        friction?: double,
        /** The spring's stiffness (100), with `damping` and `mass`. */
        stiffness?: double,
        /** How much it is slowed (10). */
        damping?: double,
        /** The weight on it (1). */
        mass?: double,
        /** Milliseconds before it starts. */
        delay?: double,
        /** React Native's; taken, not needed here. */
        useNativeDriver?: bool,
        /** React Native's; taken, not used. */
        isInteraction?: bool,
    };

    /** The spring's arithmetic. Not for apps. */
    public static class SpringPhysics
    {
        /**
         * @param state The spring's state.
         * @param now The clock.
         * @returns Whether it is at rest.
         */
        public extern static function step(state: double[], now: double): bool;

        /**
         * @param value Origami's tension.
         * @returns Stiffness.
         */
        public static function stiffnessFromOrigami(value: double): double { return (value - 30.0) * 3.62 + 194.0; }

        /**
         * @param value Origami's friction.
         * @returns Damping.
         */
        public static function dampingFromOrigami(value: double): double { return (value - 8.0) * 3.0 + 25.0; }

        /**
         * SpringConfig.fromBouncinessAndSpeed, as written there: [stiffness, damping].
         *
         * @param bounciness How bouncy.
         * @param speed How fast.
         * @returns [stiffness, damping].
         */
        public static function fromBouncinessAndSpeed(bounciness: double, speed: double): double[]
        {
            let b = (bounciness / 1.7) / 20.0;
            b = b * 0.8;
            const s = (speed / 1.7) / 20.0;
            const bouncyTension = 0.5 + s * (200.0 - 0.5);
            const nobounce = SpringPhysics.nobounce(bouncyTension);
            const t = 2.0 * b - b * b;
            const bouncyFriction = t * 0.01 + (1.0 - t) * nobounce;
            return [SpringPhysics.stiffnessFromOrigami(bouncyTension), SpringPhysics.dampingFromOrigami(bouncyFriction)];
        }

        private static function nobounce(tension: double): double
        {
            if (tension <= 18.0) { return 0.0007 * Math.pow(tension, 3.0) - 0.031 * Math.pow(tension, 2.0) + 0.64 * tension + 1.28; }
            if (tension <= 44.0) { return 0.000044 * Math.pow(tension, 3.0) - 0.006 * Math.pow(tension, 2.0) + 0.36 * tension + 2.0; }
            return 0.00000045 * Math.pow(tension, 3.0) - 0.000332 * Math.pow(tension, 2.0) + 0.1078 * tension + 5.84;
        }
    }

    /** A spring to a number. */
    public class SpringAnimation extends Animation
    {
        /**
         * to, start, stiffness, damping, mass, initial velocity, frame time, last time, last position, last velocity,
         * overshoot clamping, rest displacement, rest speed, position (the native step's layout).
         */
        public state: double[] = new double[14];
        private delay: double;
        private onUpdate: (value: double) => void;
        private frame: int = -1;
        private timeout: int = -1;

        /**
         * @param config The spring.
         */
        public SpringAnimation(config: SpringConfig)
        {
            const toValue: double = config.toValue;
            const velocity: double = config.velocity ?? 0.0;
            self.state[0] = toValue;
            self.state[5] = velocity;
            self.state[9] = velocity;
            self.state[10] = (config.overshootClamping ?? false) ? 1.0 : 0.0;
            self.state[11] = config.restDisplacementThreshold ?? 0.001;
            self.state[12] = config.restSpeedThreshold ?? 0.001;
            self.delay = config.delay ?? 0.0;
            const physical = config.stiffness != null || config.damping != null || config.mass != null;
            const bouncy = config.bounciness != null || config.speed != null;
            const origami = config.tension != null || config.friction != null;
            if ((physical && (bouncy || origami)) || (bouncy && origami))
            {
                throw new ArgumentException("You can define one of bounciness/speed, tension/friction, or stiffness/damping/mass, but not more than one");
            }
            if (physical)
            {
                self.state[2] = config.stiffness ?? 100.0;
                self.state[3] = config.damping ?? 10.0;
                self.state[4] = config.mass ?? 1.0;
            }
            else if (bouncy)
            {
                const made = SpringPhysics.fromBouncinessAndSpeed(config.bounciness ?? 8.0, config.speed ?? 12.0);
                self.state[2] = made[0];
                self.state[3] = made[1];
                self.state[4] = 1.0;
            }
            else
            {
                self.state[2] = SpringPhysics.stiffnessFromOrigami(config.tension ?? 40.0);
                self.state[3] = SpringPhysics.dampingFromOrigami(config.friction ?? 7.0);
                self.state[4] = 1.0;
            }
            if (self.state[2] <= 0.0) { throw new ArgumentException("Stiffness value must be greater than 0"); }
            if (self.state[3] <= 0.0) { throw new ArgumentException("Damping value must be greater than 0"); }
            if (self.state[4] <= 0.0) { throw new ArgumentException("Mass value must be greater than 0"); }
        }

        /**
         * @param fromValue Where it starts.
         * @param onUpdate Hears each frame's value.
         * @param onEnd Hears it end.
         * @param previous What ran before (its speed is kept).
         * @param value The value.
         */
        public override function start(fromValue: double, onUpdate: (value: double) => void, onEnd: EndCallback, previous: Animation, value: AnimatedValue)
        {
            self.begin(onEnd);
            self.state[1] = fromValue;
            self.state[8] = fromValue;
            self.onUpdate = onUpdate;
            self.state[7] = AnimationFrames.now;
            self.state[6] = 0.0;
            if (previous is SpringAnimation spring)
            {
                self.state[8] = spring.state[8];
                self.state[9] = spring.state[9];
                self.state[5] = spring.state[9];
                self.state[7] = spring.state[7];
            }
            const go = () => { self.timeout = -1; self.update(); };
            if (self.delay > 0.0) { self.timeout = AnimationFrames.after(self.delay, go); } else { go(); }
        }

        private function update()
        {
            self.frame = -1;
            const resting = SpringPhysics.step(self.state, AnimationFrames.now);
            self.onUpdate(self.state[13]);
            if (!self.active) { return; }
            if (resting)
            {
                if (self.state[2] != 0.0)
                {
                    self.state[8] = self.state[0];
                    self.state[9] = 0.0;
                    self.onUpdate(self.state[0]);
                }
                self.notifyEnd({ finished: true });
                return;
            }
            self.frame = AnimationFrames.request(() => { self.update(); });
        }

        /** Stops it. */
        public override function stop()
        {
            super.stop();
            if (self.timeout >= 0) { AnimationFrames.cancel(self.timeout); self.timeout = -1; }
            if (self.frame >= 0) { AnimationFrames.cancel(self.frame); self.frame = -1; }
            self.notifyEnd({ finished: false });
        }
    }

    /** How Animated.decay slows a value. */
    public type DecayConfig = {
        /** Its starting speed, per millisecond. */
        velocity: any,
        /** What the speed is multiplied by each millisecond (0.998). */
        deceleration?: double,
        /** React Native's; taken, not needed here. */
        useNativeDriver?: bool,
        /** React Native's; taken, not used. */
        isInteraction?: bool,
    };

    /** Slowing from a speed until it stops. */
    public class DecayAnimation extends Animation
    {
        private startTime: double;
        private lastValue: double;
        private fromValue: double;
        private deceleration: double;
        private velocity: double;
        private onUpdate: (value: double) => void;
        private frame: int = -1;

        /**
         * @param velocity Its starting speed, per millisecond.
         * @param deceleration Its slowing (0.998).
         */
        public DecayAnimation(velocity: double, deceleration: double)
        {
            self.velocity = velocity;
            self.deceleration = deceleration;
        }

        /**
         * @param fromValue Where it starts.
         * @param onUpdate Hears each frame's value.
         * @param onEnd Hears it end.
         * @param previous What ran before.
         * @param value The value.
         */
        public override function start(fromValue: double, onUpdate: (value: double) => void, onEnd: EndCallback, previous: Animation, value: AnimatedValue)
        {
            self.begin(onEnd);
            self.lastValue = fromValue;
            self.fromValue = fromValue;
            self.onUpdate = onUpdate;
            self.startTime = AnimationFrames.now;
            self.frame = AnimationFrames.request(() => { self.update(); });
        }

        private function update()
        {
            self.frame = -1;
            const now = AnimationFrames.now;
            const value = self.fromValue + (self.velocity / (1.0 - self.deceleration)) * (1.0 - Math.exp(-(1.0 - self.deceleration) * (now - self.startTime)));
            self.onUpdate(value);
            if (Math.abs(self.lastValue - value) < 0.1)
            {
                self.notifyEnd({ finished: true });
                return;
            }
            self.lastValue = value;
            if (self.active) { self.frame = AnimationFrames.request(() => { self.update(); }); }
        }

        /** Stops it. */
        public override function stop()
        {
            super.stop();
            if (self.frame >= 0) { AnimationFrames.cancel(self.frame); self.frame = -1; }
            self.notifyEnd({ finished: false });
        }
    }

    // ---- composite animations ---------------------------------------------------------------------------

    /**
     * What Animated.timing, spring, sequence... give: started, stopped, put back.
     *
     * @example
     * Animated.timing(fade, { toValue: 1 }).start();
     */
    public abstract class CompositeAnimation
    {
        /** Starts it. */
        public function start() { self.start(null); }

        /**
         * Starts it.
         *
         * @param callback Hears it end: `{ finished }`.
         * @example
         * Animated.timing(fade, { toValue: 1, duration: 300 }).start(r => { if (r.finished) { done(); } });
         */
        public abstract function start(callback: EndCallback);

        /** Stops it where it is. */
        public abstract function stop();

        /** Stops it and puts its values back where they started. */
        public abstract function reset();
    }

    /** One value's animation, made anew each start. */
    public class ValueAnimation extends CompositeAnimation
    {
        private value: AnimatedValue;
        private make: () => Animation;

        /**
         * @param value The value.
         * @param make Makes its animation.
         */
        public ValueAnimation(value: AnimatedValue, make: () => Animation) { self.value = value; self.make = make; }

        /**
         * @param callback Hears it end.
         */
        public override function start(callback: EndCallback) { self.value.animate(self.make(), callback); }

        /** Stops it. */
        public override function stop() { self.value.stopAnimation(); }

        /** Puts it back. */
        public override function reset() { self.value.resetAnimation(); }
    }

    /** One after another. */
    public class SequenceAnimation extends CompositeAnimation
    {
        private animations: CompositeAnimation[];
        private current: int = 0;

        /**
         * @param animations In order.
         */
        public SequenceAnimation(animations: CompositeAnimation[]) { self.animations = animations; }

        /**
         * @param callback Hears the last end, or one stopped.
         */
        public override function start(callback: EndCallback)
        {
            if (self.animations.length == 0)
            {
                if (callback != null) { callback({ finished: true }); }
                return;
            }
            let onComplete: EndCallback = null;
            onComplete = (result: EndResult) => {
                if (!result.finished)
                {
                    if (callback != null) { callback(result); }
                    return;
                }
                self.current++;
                if (self.current == self.animations.length)
                {
                    self.current = 0;
                    if (callback != null) { callback(result); }
                    return;
                }
                self.animations[self.current].start(onComplete);
            };
            self.animations[self.current].start(onComplete);
        }

        /** Stops the one running. */
        public override function stop() { if (self.current < self.animations.length) { self.animations[self.current].stop(); } }

        /** Puts them all back. */
        public override function reset()
        {
            for (let i = 0; i < self.animations.length; i++) { if (i <= self.current) { self.animations[i].reset(); } }
            self.current = 0;
        }
    }

    /** All at once. */
    public class ParallelAnimation extends CompositeAnimation
    {
        private animations: CompositeAnimation[];
        private stopTogether: bool;
        private doneCount: int = 0;
        private ended: bool[];

        /**
         * @param animations Together.
         * @param stopTogether One stopped stops them all.
         */
        public ParallelAnimation(animations: CompositeAnimation[], stopTogether: bool)
        {
            self.animations = animations;
            self.stopTogether = stopTogether;
            self.ended = new bool[animations.length];
        }

        /**
         * @param callback Hears them all end.
         */
        public override function start(callback: EndCallback)
        {
            if (self.doneCount == self.animations.length)
            {
                if (callback != null) { callback({ finished: true }); }
                return;
            }
            for (let i = 0; i < self.animations.length; i++)
            {
                const index = i;
                const done: EndCallback = (result: EndResult) => {
                    self.ended[index] = true;
                    self.doneCount++;
                    if (self.doneCount == self.animations.length)
                    {
                        self.doneCount = 0;
                        if (callback != null) { callback(result); }
                        return;
                    }
                    if (!result.finished && self.stopTogether) { self.stop(); }
                };
                self.animations[i].start(done);
            }
        }

        /** Stops them all. */
        public override function stop()
        {
            for (let i = 0; i < self.animations.length; i++)
            {
                if (!self.ended[i]) { self.animations[i].stop(); }
                self.ended[i] = true;
            }
        }

        /** Puts them all back. */
        public override function reset()
        {
            for (let i = 0; i < self.animations.length; i++)
            {
                self.animations[i].reset();
                self.ended[i] = false;
                self.doneCount = 0;
            }
        }
    }

    /** How Animated.loop repeats. */
    public type LoopConfig = {
        /** How many times (-1: for ever). */
        iterations?: int,
        /** Put back where it started before each (true). */
        resetBeforeIteration?: bool,
    };

    /** Again and again. */
    public class LoopAnimation extends CompositeAnimation
    {
        private animation: CompositeAnimation;
        private iterations: int;
        private resetBeforeIteration: bool;
        private isFinished: bool;
        private iterationsSoFar: int = 0;

        /**
         * @param animation What repeats.
         * @param iterations How many times (-1: for ever).
         * @param resetBeforeIteration Put back before each.
         */
        public LoopAnimation(animation: CompositeAnimation, iterations: int, resetBeforeIteration: bool)
        {
            self.animation = animation;
            self.iterations = iterations;
            self.resetBeforeIteration = resetBeforeIteration;
        }

        /**
         * @param callback Hears it end.
         */
        public override function start(callback: EndCallback)
        {
            if (self.animation == null || self.iterations == 0)
            {
                if (callback != null) { callback({ finished: true }); }
                return;
            }
            let restart: EndCallback = null;
            restart = (result: EndResult) => {
                if (self.isFinished || self.iterationsSoFar == self.iterations || !result.finished)
                {
                    if (callback != null) { callback(result); }
                    return;
                }
                self.iterationsSoFar++;
                if (self.resetBeforeIteration) { self.animation.reset(); }
                self.animation.start(restart);
            };
            restart({ finished: true });
        }

        /** Stops it. */
        public override function stop() { self.isFinished = true; self.animation.stop(); }

        /** Puts it back. */
        public override function reset()
        {
            self.iterationsSoFar = 0;
            self.isFinished = false;
            self.animation.reset();
        }
    }

    // ---- Animated ---------------------------------------------------------------------------------------

    /** How Animated.parallel runs. */
    public type ParallelConfig = {
        /** One stopped stops them all (true). */
        stopTogether?: bool,
    };

    /** What else Animated.event does. */
    public type EventConfig = {
        /** Also hears the event. */
        listener?: Events.HandlerOf,
    };

    /**
     * React Native's Animated: values that move, the animations that move them, and components that follow.
     *
     * @example
     * const fade = useAnimatedValue(0);
     * useEffect(() => { Animated.timing(fade, { toValue: 1, duration: 300 }).start(); }, []);
     * <Animated.View style={{ opacity: fade }} />
     */
    public static class Animated
    {
        /** A number that moves: `new Animated.Value(0)` (in a component, useAnimatedValue). */
        public class Value extends AnimatedValue
        {
            /**
             * @param value Its first value (0).
             */
            public Value(value: double = 0.0) { super(value); }
        }

        /** Two numbers moving together. */
        public class ValueXY extends AnimatedValueXY
        {
            /** At 0, 0. */
            public ValueXY() { super(); }

            /**
             * @param value Where it starts.
             */
            public ValueXY(value: XY) { super(value); }
        }

        /** A colour that moves. */
        public class Color extends AnimatedColor
        {
            /** Black. */
            public Color() { super(); }

            /**
             * @param color A CSS colour.
             */
            public Color(color: string) { super(color); }
        }

        /**
         * From where it is to `toValue` over `duration` ms (500) along `easing` (inOut(ease)), after `delay` ms.
         *
         * @param value The value moved.
         * @param config Where to, how long, along what.
         * @returns The animation: `.start()`.
         * @example
         * Animated.timing(fade, { toValue: 1, duration: 300, easing: Easing.out(Easing.cubic) }).start();
         */
        public static function timing(value: AnimatedNode, config: TimingConfig): CompositeAnimation
        {
            if (value is AnimatedColor color)
            {
                const to = color.targets(config.toValue);
                return new ParallelAnimation([
                    Animated.timing(color.r, { toValue: to[0], duration: config.duration, easing: config.easing, delay: config.delay }),
                    Animated.timing(color.g, { toValue: to[1], duration: config.duration, easing: config.easing, delay: config.delay }),
                    Animated.timing(color.b, { toValue: to[2], duration: config.duration, easing: config.easing, delay: config.delay }),
                    Animated.timing(color.a, { toValue: to[3], duration: config.duration, easing: config.easing, delay: config.delay }),
                ], false);
            }
            if (value is AnimatedValueXY xy)
            {
                const to: any = config.toValue;
                return new ParallelAnimation([
                    Animated.timing(xy.x, { toValue: to.x, duration: config.duration, easing: config.easing, delay: config.delay }),
                    Animated.timing(xy.y, { toValue: to.y, duration: config.duration, easing: config.easing, delay: config.delay }),
                ], false);
            }
            const single = (AnimatedValue)value;
            const toValue: double = config.toValue;
            const duration = config.duration ?? 500.0;
            const delay = config.delay ?? 0.0;
            const easing = config.easing;
            return new ValueAnimation(single, () => new TimingAnimation(toValue, duration, easing, delay));
        }

        /**
         * A spring to `toValue`: stiffness/damping/mass, tension/friction (40, 7) or bounciness/speed (8, 12).
         *
         * @param value The value moved.
         * @param config Where to, and the spring.
         * @returns The animation: `.start()`.
         * @example
         * Animated.spring(scale, { toValue: 1, bounciness: 12 }).start();
         */
        public static function spring(value: AnimatedNode, config: SpringConfig): CompositeAnimation
        {
            if (value is AnimatedColor color)
            {
                const to = color.targets(config.toValue);
                return new ParallelAnimation([
                    Animated.spring(color.r, { ...config, toValue: to[0] }), Animated.spring(color.g, { ...config, toValue: to[1] }),
                    Animated.spring(color.b, { ...config, toValue: to[2] }), Animated.spring(color.a, { ...config, toValue: to[3] }),
                ], false);
            }
            if (value is AnimatedValueXY xy)
            {
                const to: any = config.toValue;
                const vx: SpringConfig = { ...config, toValue: to.x };
                const vy: SpringConfig = { ...config, toValue: to.y };
                return new ParallelAnimation([Animated.spring(xy.x, vx), Animated.spring(xy.y, vy)], false);
            }
            const single = (AnimatedValue)value;
            return new ValueAnimation(single, () => new SpringAnimation(config));
        }

        /**
         * Slowing from `velocity` (per ms) by `deceleration` (0.998) a ms, until it stops.
         *
         * @param value The value moved.
         * @param config Its speed and slowing.
         * @returns The animation: `.start()`.
         */
        public static function decay(value: AnimatedNode, config: DecayConfig): CompositeAnimation
        {
            if (value is AnimatedValueXY xy)
            {
                const v: any = config.velocity;
                return new ParallelAnimation([
                    Animated.decay(xy.x, { velocity: v.x, deceleration: config.deceleration }),
                    Animated.decay(xy.y, { velocity: v.y, deceleration: config.deceleration }),
                ], false);
            }
            const single = (AnimatedValue)value;
            const velocity: double = config.velocity;
            const deceleration = config.deceleration ?? 0.998;
            return new ValueAnimation(single, () => new DecayAnimation(velocity, deceleration));
        }

        /**
         * One after another; a stopped one stops the rest.
         *
         * @param animations In order.
         * @returns The sequence.
         */
        public static function sequence(animations: CompositeAnimation[]): CompositeAnimation { return new SequenceAnimation(animations); }

        /**
         * All at once; one stopped stops them all.
         *
         * @param animations Together.
         * @returns The animation.
         */
        public static function parallel(animations: CompositeAnimation[]): CompositeAnimation { return new ParallelAnimation(animations, true); }

        /**
         * All at once.
         *
         * @param animations Together.
         * @param config Whether one stopped stops them all.
         * @returns The animation.
         */
        public static function parallel(animations: CompositeAnimation[], config: ParallelConfig): CompositeAnimation
        {
            return new ParallelAnimation(animations, config.stopTogether ?? true);
        }

        /**
         * Nothing for `time` ms: a pause in a sequence.
         *
         * @param time Milliseconds.
         * @returns The pause.
         */
        public static function delay(time: double): CompositeAnimation
        {
            return Animated.timing(new AnimatedValue(0.0), { toValue: 0, delay: time, duration: 0 });
        }

        /**
         * Each starting `time` ms after the one before, together.
         *
         * @param time Milliseconds between starts.
         * @param animations Them.
         * @returns The animation.
         */
        public static function stagger(time: double, animations: CompositeAnimation[]): CompositeAnimation
        {
            const staggered = new CompositeAnimation[animations.length];
            for (let i = 0; i < animations.length; i++) { staggered[i] = Animated.sequence([Animated.delay(time * i), animations[i]]); }
            return Animated.parallel(staggered);
        }

        /**
         * For ever, put back before each time.
         *
         * @param animation What repeats.
         * @returns The loop.
         */
        public static function loop(animation: CompositeAnimation): CompositeAnimation { return new LoopAnimation(animation, -1, true); }

        /**
         * Again and again.
         *
         * @param animation What repeats.
         * @param config How many times, and whether put back.
         * @returns The loop.
         */
        public static function loop(animation: CompositeAnimation, config: LoopConfig): CompositeAnimation
        {
            return new LoopAnimation(animation, config.iterations ?? -1, config.resetBeforeIteration ?? true);
        }

        /**
         * a + b, moving as they do.
         *
         * @param a A value or a number.
         * @param b Another.
         * @returns The sum.
         */
        public static function add(a: any, b: any): AnimatedNode { return new AnimatedAddition(AnimatedNodes.of(a), AnimatedNodes.of(b)); }

        /**
         * a - b, moving as they do.
         *
         * @param a A value or a number.
         * @param b Another.
         * @returns The difference.
         */
        public static function subtract(a: any, b: any): AnimatedNode { return new AnimatedSubtraction(AnimatedNodes.of(a), AnimatedNodes.of(b)); }

        /**
         * a × b, moving as they do.
         *
         * @param a A value or a number.
         * @param b Another.
         * @returns The product.
         */
        public static function multiply(a: any, b: any): AnimatedNode { return new AnimatedMultiplication(AnimatedNodes.of(a), AnimatedNodes.of(b)); }

        /**
         * a ÷ b, moving as they do.
         *
         * @param a A value or a number.
         * @param b Another.
         * @returns The quotient.
         */
        public static function divide(a: any, b: any): AnimatedNode { return new AnimatedDivision(AnimatedNodes.of(a), AnimatedNodes.of(b)); }

        /**
         * a mod m, from 0 to m.
         *
         * @param a The value.
         * @param modulus m.
         * @returns The node.
         */
        public static function modulo(a: AnimatedNode, modulus: double): AnimatedNode { return new AnimatedModulo(a, modulus); }

        /**
         * The value's changes summed and kept between min and max: a header that hides as a list scrolls down.
         *
         * @param a The value.
         * @param min The least.
         * @param max The most.
         * @returns The node.
         */
        public static function diffClamp(a: AnimatedNode, min: double, max: double): AnimatedNode { return new AnimatedDiffClamp(a, min, max); }

        /**
         * A handler that puts an event's numbers into values.
         *
         * @param argMapping Where each number goes: `[{ y: scrollY }]`.
         * @returns The handler.
         * @example
         * <ScrollView onScroll={Animated.event([{ y: scrollY }])} />
         */
        public static function event(argMapping: any[]): Events.HandlerOf { return Animated.event(argMapping, null); }

        /**
         * A handler that puts an event's numbers into values, and calls a listener.
         *
         * @param argMapping Where each number goes.
         * @param config Its `listener`.
         * @returns The handler.
         */
        public static function event(argMapping: any[], config: EventConfig): Events.HandlerOf
        {
            return (e: any) => {
                if (argMapping.length > 0) { Animated.mapInto(argMapping[0], e); }
                if (config != null && config.listener != null) { config.listener(e); }
            };
        }

        private static function mapInto(mapping: any, value: any)
        {
            if (mapping == null || value == null) { return; }
            if (mapping is AnimatedValue single) { const number: double = value; single.setValue(number); return; }
            if (mapping is AnimatedValueXY xy) { xy.x.setValue(value.x); xy.y.setValue(value.y); return; }
            foreach (const key in Object.keys(mapping)) { Animated.mapInto(mapping[key], value[key]); }
        }

        // ---- the animated components: their style (and transform) may hold animated values ----

        /**
         * A View whose style may hold animated values: it renders again (only itself) as they move.
         *
         * @example
         * <Animated.View style={{ opacity: fade, transform: [{ translateY: slide }] }} />
         */
        public static function View({
            key = "", style = null, className = "", cls = "", pointerEvents = "", anchor = "", onHoverIn = null, onHoverOut = null,
            onDragStart = null, onDrag = null, onDragEnd = null, touchAction = "", onMove = null, onWheel = null, onCancel = null,
            onLayout = null, focusScope = false, focusable = false, onFocus = null, onBlur = null, onPointerDown = null,
            onPointerEnter = null, onPointerLeave = null, onPointerMove = null, onPointerUp = null, onTouchStart = null,
            onTouchMove = null, onTouchEnd = null, children = null,
        }: ViewProps): Tag
        {
            return Components.use("Animated.View", key, () => {
                const resolved = useAnimatedProps(style);
                return React.Native.View({ style: resolved, cls, className, pointerEvents, anchor, onHoverIn, onHoverOut, onDragStart, onDrag,
                    onDragEnd, touchAction, onMove, onWheel, onCancel, onLayout, focusScope, focusable, onFocus, onBlur, onPointerDown,
                    onPointerEnter, onPointerLeave, onPointerMove, onPointerUp, onTouchStart, onTouchMove, onTouchEnd, children });
            });
        }

        /** A Text whose style may hold animated values. */
        public static function Text({ key = "", style = null, className = "", cls = "", numberOfLines = 0, children = null }: TextProps): Tag
        {
            return Components.use("Animated.Text", key, () => {
                const resolved = useAnimatedProps(style);
                return React.Native.Text({ style: resolved, cls, className, numberOfLines, children });
            });
        }

        /** An Image whose style may hold animated values. */
        public static function Image({ key = "", style = null, className = "", cls = "", source = "", icon = "", tintColor = "", resizeMode = "", imageType = "" }: ImageProps): Tag
        {
            return Components.use("Animated.Image", key, () => {
                const resolved = useAnimatedProps(style);
                return React.Native.Image({ style: resolved, cls, className, source, icon, tintColor, resizeMode, imageType });
            });
        }

        /** A ScrollView whose style may hold animated values. */
        public static function ScrollView({ key = "", style = null, className = "", cls = "", horizontal = false, contentContainerStyle = null, focusGroup = true, children = null }: ScrollViewProps): Tag
        {
            return Components.use("Animated.ScrollView", key, () => {
                const resolved = useAnimatedProps(style);
                return React.Native.ScrollView({ style: resolved, cls, className, horizontal, contentContainerStyle, focusGroup, children });
            });
        }

        /**
         * A style (any props value) with every animated value in it replaced by what it is now; `found` gets them.
         *
         * Not for apps.
         *
         * @param value The style.
         * @param found Gets the values in it.
         * @returns It as it is now.
         */
        public static function resolve(value: any, found: List<AnimatedNode>): any
        {
            if (value == null || value is string || value is double || value is int || value is bool || value is long || value is float) { return value; }
            if (value is AnimatedNode node)
            {
                found.add(node);
                return node.getValue();
            }
            if (value is any[] items)
            {
                const before = found.count();
                const made = new any[items.length];
                for (let i = 0; i < items.length; i++) { made[i] = Animated.resolve(items[i], found); }
                return found.count() == before ? value : made;
            }
            if (value is Tag) { return value; }
            const before = found.count();
            const made: any = {};
            foreach (const key in Object.keys(value)) { made[key] = Animated.resolve(value[key], found); }
            return found.count() == before ? value : made;
        }
    }

    /**
     * A value made once for this component (React Native's useAnimatedValue).
     *
     * @param initialValue Its first value.
     * @returns The value.
     * @example
     * const fade = useAnimatedValue(0);
     */
    public function useAnimatedValue(initialValue: double): AnimatedValue
    {
        const held = useRef<AnimatedValue>(null);
        if (held.value == null) { held.value = new AnimatedValue(initialValue); }
        return held.value;
    }

    /**
     * A ValueXY made once for this component.
     *
     * @param initialValue Where it starts.
     * @returns The value.
     */
    public function useAnimatedValueXY(initialValue: XY): AnimatedValueXY
    {
        const held = useRef<AnimatedValueXY>(null);
        if (held.value == null) { held.value = new AnimatedValueXY(initialValue); }
        return held.value;
    }

    /**
     * A Color made once for this component.
     *
     * @param initialValue A CSS colour.
     * @returns The value.
     */
    public function useAnimatedColor(initialValue: string): AnimatedColor
    {
        const held = useRef<AnimatedColor>(null);
        if (held.value == null) { held.value = new AnimatedColor(initialValue); }
        return held.value;
    }

    /**
     * Props with animated values in them, as they are now; this component renders again when one moves.
     *
     * @param props The props.
     * @returns Them as they are now.
     */
    public function useAnimatedProps(props: any): any
    {
        const tick = useState(0);
        const found = new List<AnimatedNode>();
        const resolved = Animated.resolve(props, found);
        const watched = useRef<List<AnimatedNode>>(null);
        const stops = useRef<List<() => void>>(null);
        useLayoutEffect(() => {
            const was = watched.value;
            let same = was != null && was.count() == found.count();
            if (same) { for (let i = 0; i < found.count(); i++) { if (was.get(i) != found.get(i)) { same = false; break; } } }
            if (same) { return; }
            if (stops.value != null) { foreach (const stop in stops.value) { stop(); } }
            const now = new List<() => void>();
            foreach (const node in found) { now.add(node.watch(() => { tick.set(t => t + 1); })); }
            watched.value = found;
            stops.value = now;
        });
        useLayoutEffect(() => {
            return () => {
                if (stops.value != null) { foreach (const stop in stops.value) { stop(); } }
                stops.value = null;
                watched.value = null;
            };
        }, []);
        return resolved;
    }
}
