module React
{
    import { List, Map } from System.Collections;

    /**
     * A style that changes by itself, between renders (Reanimated's animated style): in a `style` list like any other,
     * told when an element takes it and when it lets it go, and writing that element's changes into its surface's
     * commit itself (`Commit.animated`, `Commit.styleEntry`).
     */
    public abstract class LiveStyle
    {
        /**
         * An element took it: what it says now goes to it, and what it says later.
         *
         * @param surface The element's surface.
         * @param id The element.
         */
        public abstract function attach(surface: Surface, id: int);

        /**
         * The element let it go (or is gone): what it set is taken back.
         *
         * @param surface The element's surface.
         * @param id The element.
         * @param gone Whether the element is gone (nothing to take back).
         */
        public abstract function detach(surface: Surface, id: int, gone: bool);
    }

    /**
     * What the host is told to do: made as the tree renders,
     * handed over once a frame as numbers and texts (no parsing). Four numbers an operation:
     * [op, id, a, b], a and b the index of a text in `Strings` (or a number).
     */
    public class Commit
    {
        /** Makes an element: [create, id, type]. */
        public const create: int = 1;   // id, a: type

        /** Takes an element away, and everything under it: [remove, id]. */
        public const remove: int = 2;   // id (and everything under it)

        /** Puts an element in its parent: [place, id, parent id (0 for the screen), index among its siblings]. */
        public const place: int = 3;    // id, a: parent id (0 for the screen), b: index among its siblings

        /** Sets a prop: [set, id, name, its value as text ("" when taken away)]. */
        public const set: int = 4;      // id, a: prop name, b: its value as text ("" when taken away)

        /** Sets a style property: [style, id, property, its value as text ("" when taken away)]. */
        public const style: int = 5;    // id, a: style property, b: its value as text ("" when taken away)

        /** Moves an element: [motion, id, "animate" | "enter" | "exit", it as JSON]. */
        public const motion: int = 6;   // id, a: "animate" | "enter" | "exit", b: it as JSON

        /** Listens for an event: [listen, id, the handler's prop (`onPress`)]. */
        public const listen: int = 7;   // id, a: the handler's prop (`onPress`)

        /** Stops listening: [unlisten, id, the handler's prop]. */
        public const unlisten: int = 8; // id, a: the handler's prop

        /**
         * A number of its motion, set on its canvas item with no restyle or layout: [animated, id, channel, the
         * double's bits]; NaN gives the channel back to the style. Channels: `Commit.opacity`, `translateX`,
         * `translateY`, `scale`, `scaleX`, `scaleY`, `rotate`, `skewX`, `skewY`, `rotateX`, `rotateY` (angles in degrees).
         */
        public const animated: int = 9; // id, a: channel, b: the double's bits

        /**
         * A motion channel bound to a shared value, read natively by the host every frame with no call into the
         * script: [bound, id, channel, the value's id] (-1: unbound, the channel the style's again).
         */
        public const bound: int = 10; // id, a: channel, b: the shared value's id

        /** The motion's channels. */
        public const opacity: int = 0;
        public const translateX: int = 1;
        public const translateY: int = 2;
        public const scale: int = 3;
        public const scaleX: int = 4;
        public const scaleY: int = 5;
        public const rotate: int = 6;
        public const skewX: int = 7;
        public const skewY: int = 8;
        public const rotateX: int = 9;
        public const rotateY: int = 10;

        /** How many motion channels there are. */
        public const channels: int = 11;

        /**
         * The motion channel of a style's `opacity` or a transform's name (`translateX`, `scale`, `rotate`, `skewX`,
         * `rotateY`...), or -1.
         *
         * @param name The name.
         * @returns The channel.
         */
        public static function channelOf(name: string): int
        {
            return name switch
            {
                "opacity" => Commit.opacity,
                "translateX" => Commit.translateX,
                "translateY" => Commit.translateY,
                "scale" => Commit.scale,
                "scaleX" => Commit.scaleX,
                "scaleY" => Commit.scaleY,
                "rotate" => Commit.rotate,
                "rotateZ" => Commit.rotate,
                "skewX" => Commit.skewX,
                "skewY" => Commit.skewY,
                "rotateX" => Commit.rotateX,
                "rotateY" => Commit.rotateY,
                _ => -1,
            };
        }

        /** The surface whose commit it is (what a live style writes into). */
        public owner: Surface = null;

        private _ops: long[] = new long[64];
        private _count: int;

        /** The texts the operations name. */
        public strings: List<string> = new List<string>();

        /**
         * @returns Whether there is nothing to do.
         */
        public function isEmpty(): bool { return self._count == 0; }

        /** Emptied for the next frame, its room kept. */
        public function reset()
        {
            self._count = 0;
            self.strings.clear();
        }

        /**
         * How many numbers there are (four an operation), and them, exactly as many.
         *
         * @returns The count.
         */
        public function count(): int { return self._count; }

        /**
         * @returns The operations' numbers.
         */
        public function ops(): long[]
        {
            const made = new long[self._count];
            for (let i = 0; i < self._count; i++) { made[i] = self._ops[i]; }
            return made;
        }

        private function text(text: string): int
        {
            self.strings.add(text);
            return self.strings.count() - 1;
        }

        private function op(op: int, id: int, a: long, b: long)
        {
            if (self._count + 4 > self._ops.length)
            {
                const grown = new long[self._ops.length * 2];
                for (let i = 0; i < self._count; i++) { grown[i] = self._ops[i]; }
                self._ops = grown;
            }

            self._ops[self._count] = op;
            self._ops[self._count + 1] = id;
            self._ops[self._count + 2] = a;
            self._ops[self._count + 3] = b;
            self._count = self._count + 4;
        }

        /**
         * @param id The element.
         * @param type Its type.
         */
        public function made(id: int, type: string) { self.op(Commit.create, id, self.text(type), 0); }

        /**
         * @param id The element.
         */
        public function removed(id: int) { self.op(Commit.remove, id, 0, 0); }

        /**
         * An element's way in or out changed outside a render (Reanimated's LayoutAnimationConfig taking exits away).
         *
         * @param id The element.
         * @param which "enter" or "exit".
         * @param spec It as JSON ("null": none).
         */
        public function motionChanged(id: int, which: string, spec: string) { self.op(Commit.motion, id, self.text(which), self.text(spec)); }

        /**
         * @param id The element.
         * @param parent Its parent (0: the screen).
         * @param index Its place among its siblings.
         */
        public function placed(id: int, parent: int, index: int) { self.op(Commit.place, id, parent, index); }

        /**
         * A motion channel's number (a live style's), straight to the element's canvas item.
         *
         * @param id The element.
         * @param channel `Commit.opacity`, `Commit.translateX`...
         * @param value The number (NaN: the style's again).
         */
        public function animated(id: int, channel: int, value: double) { self.op(Commit.animated, id, channel, Commit.bitsOf(value)); }

        /**
         * A motion channel bound to a shared value: the host reads the value natively every frame.
         *
         * @param id The element.
         * @param channel `Commit.opacity`, `Commit.translateX`...
         * @param shared The shared value's id (-1: unbound).
         */
        public function boundTo(id: int, channel: int, shared: int) { self.op(Commit.bound, id, channel, shared); }

        /**
         * One style entry (a live style's that is no motion channel: a width, a colour).
         *
         * @param id The element.
         * @param property The style property.
         * @param value Its value (null: taken away).
         */
        public function styleEntry(id: int, property: string, value) { self.op(Commit.style, id, self.text(property), self.text(Commit.shown(value))); }

        /**
         * One prop (a live prop's).
         *
         * @param id The element.
         * @param name The prop.
         * @param value Its value (null: taken away).
         */
        public function propEntry(id: int, name: string, value) { self.op(Commit.set, id, self.text(name), self.text(Commit.shown(value))); }

        /**
         * What changed between two tags' props, as operations: values by value, style entry by entry,
         * handlers only when one appears or goes (which one runs is read when the event comes).
         *
         * @param id The element.
         * @param was Its last tag, or null.
         * @param now Its tag now.
         */
        public function props(id: int, was: Tag, now: Tag)
        {
            const size = now.size;
            let lived = false;
            let livesWas = null;
            let livesNow = null;
            for (let i = 0; i < size; i++)
            {
                const name = now.names[i];
                const value = now.values[i];

                // Made by the same code, the last tag has the same prop in the same place
                let before = null;
                if (was != null)
                {
                    if (i < was.size && was.names[i] == name) { before = was.values[i]; }
                    else { before = was.get(name); }
                }

                if (before == value && before != null) { continue; }
                if (name.startsWith("on") && Events.isHandler(value))
                {
                    if (before == null) { self.op(Commit.listen, id, self.text(name), 0); }
                    continue;
                }

                if (name == "style")
                {
                    // Live styles after every other prop: what they set wins over the tag's own
                    livesWas = before;
                    livesNow = value;
                    lived = true;
                    self.styles(id, before, value);
                    continue;
                }

                if (Commit.same(before, value)) { continue; }
                if (name == "animate" || name == "enter" || name == "exit")
                {
                    self.op(Commit.motion, id, self.text(name), self.text(JSON.stringify(value)));
                    continue;
                }

                self.op(Commit.set, id, self.text(name), self.text(Commit.shown(value)));
            }

            if (was == null)
            {
                if (lived) { self.lives(id, livesWas, livesNow); }
                return;
            }
            for (let i = 0; i < was.size; i++)
            {
                const name = was.names[i];
                if (i < size && now.names[i] == name) { continue; }
                if (now.get(name) != null) { continue; }
                const had = was.valueAt(i);
                if (name.startsWith("on") && Events.isHandler(had)) { self.op(Commit.unlisten, id, self.text(name), 0); }
                else if (name == "style") { livesWas = was.valueAt(i); livesNow = null; lived = true; self.styles(id, was.valueAt(i), null); }
                else if (name == "animate" || name == "enter" || name == "exit") { self.op(Commit.motion, id, self.text(name), self.text("null")); }
                else { self.op(Commit.set, id, self.text(name), self.text("")); }
            }
            if (lived) { self.lives(id, livesWas, livesNow); }
        }

        // A style against the last: only the entries that changed. A style is an
        // object, or a list, `style={[a, b]}`: the objects in order, a later one's entry winning (null entries,
        // `chosen ? styles.on : null`, are nothing; a list in the list is its objects there, as React Native flattens it)
        private function styles(id: int, was, now)
        {
            // (worked out natively, all at once; entry by entry only when a style holds what is no plain object)
            const changed = Commit.changes(was, now);
            if (changed != null)
            {
                for (let i = 0; i < changed.length; i += 2) { self.op(Commit.style, id, self.text(changed[i]), self.text(changed[i + 1])); }
                return;
            }
            if (now != null && was != null && Commit.same(was, now)) { return; }
            foreach (const key in Commit.keys(now))
            {
                const value = Commit.entry(now, key);
                const before = Commit.entry(was, key);
                if (before != null && Commit.same(before, value)) { continue; }
                self.op(Commit.style, id, self.text(key), self.text(Commit.shown(value)));
            }

            foreach (const key in Commit.keys(was))
            {
                if (Commit.entry(now, key) == null) { self.op(Commit.style, id, self.text(key), self.text("")); }
            }
        }

        // The live styles in a style, as against the last: the new ones attached, the ones gone detached
        private function lives(id: int, was, now)
        {
            if (self.owner == null || (was == null && now == null)) { return; }
            const before = Commit.livesOf(was);
            const after = Commit.livesOf(now);
            if (before == null && after == null) { return; }
            if (before != null) { foreach (const live in before) { if (after == null || !after.contains(live)) { live.detach(self.owner, id, false); } } }
            if (after != null) { foreach (const live in after) { if (before == null || !before.contains(live)) { live.attach(self.owner, id); } } }
        }

        /**
         * The live styles a style holds (in a list, or lists in it), or null when none.
         *
         * @param style The style.
         * @returns Them, or null.
         */
        public static function livesOf(style): List<LiveStyle>
        {
            if (style == null) { return null; }
            if (!(style is LiveStyle) && !(style is any[])) { return null; }
            return Commit.gather(style, null);
        }

        private static function gather(style, found: List<LiveStyle>): List<LiveStyle>
        {
            let into = found;
            if (style is LiveStyle live)
            {
                if (into == null) { into = new List<LiveStyle>(); }
                into.add(live);
                return into;
            }
            if (style is any[] list) { foreach (const one in list) { if (one != null) { into = Commit.gather(one, into); } } }
            return into;
        }

        // The entries a style gives, each once
        private static function keys(style): List<string>
        {
            const keys = new List<string>();
            Commit.collect(style, keys);
            return keys;
        }

        private static function collect(style, keys: List<string>)
        {
            if (style == null || style is LiveStyle) { return; }
            if (style is any[] list)
            {
                foreach (const one in list) { Commit.collect(one, keys); }
                return;
            }
            foreach (const key in Object.keys(style)) { if (!keys.contains(key)) { keys.add(key); } }
        }

        // A style's entry as it ends up: the last object in the list that has it, else null
        private static function entry(style, key: string): any
        {
            if (style == null || style is LiveStyle) { return null; }
            if (style is any[] list)
            {
                for (let i = list.length - 1; i >= 0; i--)
                {
                    const value = Commit.entry(list[i], key);
                    if (value != null) { return value; }
                }
                return null;
            }
            return style[key];
        }

        /**
         * A value as the host reads it: text as it is, anything else as JSON.
         *
         * @param value The value.
         * @returns It as text.
         */
        public static function shown(value): string
        {
            if (value == null) { return ""; }
            if (value is string text) { return text; }
            if (value is Screens.RowRenderer) { return "rows"; }
            return JSON.stringify(value) ?? "";
        }

        /**
         * Two values the same: numbers and text by value, objects and arrays entry by entry, anything else by
         * being the same object (done natively: every style of every element is asked this each render).
         *
         * @param a One.
         * @param b The other.
         * @returns Whether they are the same.
         */
        public static function same(a, b): bool { return a == b || Commit.sameValues(a, b); }
        private extern static function sameValues(a, b): bool;
        private extern static function changes(was, now): string[];
        private extern static function bitsOf(value: double): long;
    }
}
