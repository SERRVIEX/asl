// Shared values of any kind (Reanimated's SharedValue<T>): a bool, a colour, a number with a unit ("45deg", "50%"), an
// array or an object of them. Put there with `sv.value = x`; animated with `sv.set(withTiming(...))` as a number is,
// each number in it one native channel (a colour four, mixed in linear light as Reanimated mixes them).
//
//     const pressed = useSharedValue(false);
//     const tint = useSharedValue("#2a2f36");
//     tint.set(withTiming(pressed.value ? "#f5c542" : "#2a2f36"));
//     const point = useSharedValue({ x: 0.0, y: 0.0 });
//     point.set(withSpring({ x: 120.0, y: 40.0 }));
module Reanimated
{
    import { List, Map } from System.Collections;
    import { Math } from System;

    /**
     * A shared value of any kind: read with `get()` (or `.value`), set with `set(...)`. Functions that read it run again
     * when it changes, and only then.
     */
    public class SharedValue<T> extends Mutable
    {
        private held: T;
        private shape: ValueShape = null;
        private channels: List<SharedValue> = null;
        private follower: Mapper = null;
        private listeners: Map<int, (value: T) => void> = null;
        private gone: bool = false;

        /**
         * @param value Where it starts.
         */
        public SharedValue(value: T)
        {
            self.held = value;
            Runtime.start();
        }

        /** What it is now; a value written puts it there (an animation moving it stops). */
        public value: T
        {
            get { return self.get(); }
            set { self.set(value); }
        }

        /**
         * What it is now (read in an animated style, the style follows it).
         *
         * @returns It.
         */
        public function get(): T
        {
            Runtime.read(self);
            return self.held;
        }

        /**
         * There at once: an animation moving it stops (its callback hears false).
         *
         * @param value The value.
         */
        public function set(value: T)
        {
            if (self.gone) { return; }
            self.stop();
            self.held = value;
            Runtime.moved(self);
        }

        /**
         * Moves it, each number in it on its own channel (`withTiming("#f5c542")`, `withSpring({ x: 10, y: 0 })`).
         * What has no numbers to move (a bool) is there at once.
         *
         * @param animation The animation.
         */
        public function set(animation: Animation)
        {
            if (self.gone || animation == null) { return; }
            const shape = ValueShape.of(self.held);
            const target = animation.target();
            if (shape.count == 0 || !shape.fits(target))
            {
                // Nothing to move: there at once, its callbacks told it finished
                self.stop();
                const last = animation.lastTarget();
                if (last != null) { self.held = last; }
                Runtime.moved(self);
                animation.finish();
                return;
            }

            // The channels: where it is now, then each animated to its part of the targets
            const from = new List<double>();
            shape.numbers(self.held, from);
            if (self.shape == null || !self.shape.same(shape)) { self.channelsFor(shape); }
            for (let i = 0; i < shape.count; i++)
            {
                const channel = self.channels.get(i);
                if (channel.isAnimating()) { Engine.stop(channel.id); }
                Engine.set(channel.id, from.get(i));
            }
            self.driven = true;
            for (let i = 0; i < shape.count; i++)
            {
                const at = i;
                const spec = animation.specFor(to => shape.numberAt(to, at), i == 0);
                Runtime.animateSpec(self.channels.get(i), spec);
            }
        }

        // Native channels for each number of this shape, and a mapper that makes the value from them as they move
        private function channelsFor(shape: ValueShape)
        {
            self.freeChannels();
            self.shape = shape;
            self.channels = new List<SharedValue>();
            for (let i = 0; i < shape.count; i++) { self.channels.add(new SharedValue(0.0)); }
            self.follower = new Mapper(() => {
                const numbers = new List<double>();
                foreach (const channel in self.channels) { numbers.add(channel.get()); }
                if (!self.driven) { return; }
                self.held = self.shape.make(numbers, 0, self.held);
                foreach (const reader in self.readers) { Runtime.mark(reader); }
                self.tell();
            });
            self.follower.run();
        }

        // Whether its channels make it (an animation set it going; a value set takes it back)
        private driven: bool = false;

        private function stop()
        {
            self.driven = false;
            if (self.channels == null) { return; }
            foreach (const channel in self.channels) { if (channel.isAnimating()) { Engine.stop(channel.id); } }
        }

        private function freeChannels()
        {
            if (self.follower != null) { self.follower.dispose(); self.follower = null; }
            if (self.channels != null) { foreach (const channel in self.channels) { channel.dispose(); } }
            self.channels = null;
            self.shape = null;
        }

        /**
         * Its next value from the one it has.
         *
         * @param change From the value now to the next.
         */
        public function modify(change: (value: T) => T) { self.set(change(self.held)); }

        /**
         * Whether an animation is moving it.
         *
         * @returns Whether it moves.
         */
        public function isAnimating(): bool
        {
            if (self.channels == null) { return false; }
            foreach (const channel in self.channels) { if (channel.isAnimating()) { return true; } }
            return false;
        }

        /** Stops what moves it, where it is. Not for apps (`cancelAnimation(sv)`). */
        public function cancel() { self.stop(); }

        /**
         * Hears each change, by an id of the caller's.
         *
         * @param listenerId The id.
         * @param listener Hears the value.
         */
        public function addListener(listenerId: int, listener: (value: T) => void)
        {
            if (self.listeners == null) { self.listeners = new Map<int, (value: T) => void>(); }
            self.listeners.set(listenerId, listener);
        }

        /**
         * @param listenerId The id given to addListener.
         */
        public function removeListener(listenerId: int) { if (self.listeners != null) { self.listeners.removeKey(listenerId); } }

        /** @returns What it holds (read: the reader follows it). Not for apps. */
        public override function current(): any { return self.get(); }

        /** Tells its listeners. Not for apps. */
        public override function tell(): void
        {
            if (self.listeners == null || self.listeners.count() == 0) { return; }
            foreach (const key in self.listeners.keys()) { self.listeners.get(key)(self.held); }
        }

        /** It is no longer used: its channels are freed. */
        public function dispose()
        {
            if (self.gone) { return; }
            self.gone = true;
            self.freeChannels();
        }

        /**
         * @returns It, as text.
         */
        public override function toString(): string { return "" + self.held; }
    }

    /**
     * How a value is made of numbers (a colour of four, linear light; "45deg" of one; an array or object of its parts'),
     * so it can be taken apart into channels and made again from them. Not for apps.
     */
    public class ValueShape
    {
        /** "number", "unit", "colour", "list", "numbers" (a double[]), "object", or "fixed" (nothing to animate). */
        public kind: string = "fixed";

        /** How many numbers. */
        public count: int = 0;

        public prefix: string = "";
        public suffix: string = "";
        public parts: List<ValueShape> = null;
        public keys: string[] = null;

        /**
         * The shape of a value.
         *
         * @param value The value.
         * @returns Its shape.
         */
        public static function of(value: any): ValueShape
        {
            const made = new ValueShape();
            if (value == null || value is bool) { return made; }
            if (value is double || value is int || value is float || value is long)
            {
                made.kind = "number";
                made.count = 1;
                return made;
            }
            if (value is string text)
            {
                if (isColor(text))
                {
                    made.kind = "colour";
                    made.count = 4;
                    return made;
                }
                const unit = ValueShape.unitOf(text);
                if (unit != null)
                {
                    made.kind = "unit";
                    made.count = 1;
                    made.prefix = unit.prefix;
                    made.suffix = unit.suffix;
                }
                return made;
            }
            if (value is double[] numbers)
            {
                made.kind = "numbers";
                made.count = numbers.length;
                return made;
            }
            if (value is any[] items)
            {
                made.kind = "list";
                made.parts = new List<ValueShape>();
                foreach (const item in items)
                {
                    const part = ValueShape.of(item);
                    made.parts.add(part);
                    made.count = made.count + part.count;
                }
                return made;
            }
            if (value is Mutable) { return made; }
            made.kind = "object";
            made.parts = new List<ValueShape>();
            const keys = new List<string>();
            foreach (const key in Object.keys(value))
            {
                const part = ValueShape.of(value[key]);
                keys.add(key);
                made.parts.add(part);
                made.count = made.count + part.count;
            }
            made.keys = keys.toArray();
            return made;
        }

        /**
         * Whether another value has this shape (an animation's target to this value's).
         *
         * @param value The other.
         * @returns Whether it fits.
         */
        public function fits(value: any): bool { return self.same(ValueShape.of(value)); }

        /**
         * @param other Another shape.
         * @returns Whether they take apart the same way.
         */
        public function same(other: ValueShape): bool
        {
            if (other == null || other.kind != self.kind || other.count != self.count) { return false; }
            if (self.kind == "unit") { return other.prefix == self.prefix && other.suffix == self.suffix; }
            if (self.parts == null) { return true; }
            if (other.parts.count() != self.parts.count()) { return false; }
            for (let i = 0; i < self.parts.count(); i++)
            {
                if (!self.parts.get(i).same(other.parts.get(i))) { return false; }
                if (self.keys != null && self.keys[i] != other.keys[i]) { return false; }
            }
            return true;
        }

        /**
         * A value's numbers, in channel order.
         *
         * @param value The value.
         * @param into Gets them.
         */
        public function numbers(value: any, into: List<double>)
        {
            if (self.kind == "number") { into.add((double)value); return; }
            if (self.kind == "unit") { into.add(ValueShape.unitOf((string)value).number); return; }
            if (self.kind == "colour")
            {
                // Linear light, as Reanimated animates a colour
                const c = convertToRGBA((string)value);
                into.add(Math.pow(c[0], 2.2));
                into.add(Math.pow(c[1], 2.2));
                into.add(Math.pow(c[2], 2.2));
                into.add(c[3]);
                return;
            }
            if (self.kind == "numbers")
            {
                const numbers: double[] = value;
                foreach (const n in numbers) { into.add(n); }
                return;
            }
            if (self.kind == "list")
            {
                const items: any[] = value;
                for (let i = 0; i < self.parts.count(); i++) { self.parts.get(i).numbers(items[i], into); }
                return;
            }
            if (self.kind == "object")
            {
                for (let i = 0; i < self.parts.count(); i++) { self.parts.get(i).numbers(value[self.keys[i]], into); }
            }
        }

        /**
         * One of a value's numbers.
         *
         * @param value The value.
         * @param at Which.
         * @returns The number (0 when it has no such one).
         */
        public function numberAt(value: any, at: int): double
        {
            if (value is double || value is int) { return (double)value; }
            if (!self.fits(value)) { return 0.0; }
            const all = new List<double>();
            self.numbers(value, all);
            return at < all.count() ? all.get(at) : 0.0;
        }

        /**
         * The value made from numbers, in the form of another (an object's type and keys, a list's kind).
         *
         * @param numbers The channels.
         * @param start Where its numbers begin.
         * @param like A value of this shape it is made as.
         * @returns The value.
         */
        public function make(numbers: List<double>, start: int, like: any): any
        {
            if (self.kind == "number") { return numbers.get(start); }
            if (self.kind == "unit") { return self.prefix + ValueShape.text(numbers.get(start)) + self.suffix; }
            if (self.kind == "colour")
            {
                const r = Math.pow(Math.clamp(numbers.get(start), 0.0, 1.0), 1.0 / 2.2);
                const g = Math.pow(Math.clamp(numbers.get(start + 1), 0.0, 1.0), 1.0 / 2.2);
                const b = Math.pow(Math.clamp(numbers.get(start + 2), 0.0, 1.0), 1.0 / 2.2);
                let a = Math.clamp(numbers.get(start + 3), 0.0, 1.0);
                if (a < 0.001) { a = 0.0; }
                return $"rgba({(int)Math.round(r * 255.0)}, {(int)Math.round(g * 255.0)}, {(int)Math.round(b * 255.0)}, {a})";
            }
            if (self.kind == "numbers")
            {
                const made = new double[self.count];
                for (let i = 0; i < self.count; i++) { made[i] = numbers.get(start + i); }
                return made;
            }
            if (self.kind == "list")
            {
                const items: any[] = like;
                const made = new any[items.length];
                for (let i = 0; i < items.length; i++) { made[i] = items[i]; }
                let at = start;
                for (let i = 0; i < self.parts.count(); i++)
                {
                    made[i] = self.parts.get(i).make(numbers, at, items[i]);
                    at = at + self.parts.get(i).count;
                }
                return made;
            }
            if (self.kind == "object")
            {
                // A copy of it, its own type kept, each part made again
                const made: any = { ...like };
                let at = start;
                for (let i = 0; i < self.parts.count(); i++)
                {
                    made[self.keys[i]] = self.parts.get(i).make(numbers, at, like[self.keys[i]]);
                    at = at + self.parts.get(i).count;
                }
                return made;
            }
            return like;
        }

        static function text(value: double): string
        {
            // As JavaScript writes a number: no ".0" on a whole one
            const rounded = Math.round(value * 100000.0) / 100000.0;
            if (rounded == Math.floor(rounded) && Math.abs(rounded) < 1e15) { return "" + (long)rounded; }
            return "" + rounded;
        }

        /**
         * A number with text around it ("45deg", "-12.5%", "translate(3"): Reanimated's prefix and suffix.
         *
         * @param text The text.
         * @returns Its parts, or null when there is no number in it.
         */
        public static function unitOf(text: string): UnitParts
        {
            let i = 0;
            while (i < text.length && ValueShape.isLetter(text.charAt(i))) { i++; }
            const prefix = text.substring(0, i);
            let j = i;
            if (j < text.length && text.charAt(j) == '-') { j++; }
            const digits = j;
            while (j < text.length && ((text.charAt(j) >= '0' && text.charAt(j) <= '9') || text.charAt(j) == '.')) { j++; }
            if (j == digits) { return null; }
            const suffix = text.substring(j);
            for (let k = 0; k < suffix.length; k++) { if (!ValueShape.isLetter(suffix.charAt(k)) && suffix.charAt(k) != '%') { return null; } }
            let number = 0.0;
            if (!Double.tryParse(text.substring(i, j - i), out number)) { return null; }
            const parts = new UnitParts();
            parts.prefix = prefix;
            parts.suffix = suffix;
            parts.number = number;
            return parts;
        }

        static function isLetter(c: char): bool { return (c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z'); }
    }

    /** A number with text around it. Not for apps. */
    public class UnitParts
    {
        public prefix: string = "";
        public number: double = 0.0;
        public suffix: string = "";
    }
}
