module React
{
    import { List, Map } from System.Collections;

    /** One screen's tree, for a host that draws it (for example, Frame). */
    public class Screen extends Surface
    {
        private element: Tag;

        /** Its name in the screen stack. */
        public name: string;

        /**
         * @param name Its name.
         * @param element What it shows.
         */
        public Screen(name: string, element: Tag) { self.name = name; self.element = element; }

        /**
         * @returns "screen".
         */
        public override function kind(): string { return "screen"; }

        protected override function compose(): Tag { return self.element; }

        /**
         * What it shows, replaced; the next frame draws the difference.
         *
         * @param element What it shows now.
         */
        public function show(element: Tag) { self.element = element; self.schedule(); }
    }

    /**
     * The screens a script shows, through the host's screen stack: `Screens.present("shop", <Shop />,
     * { layer: "dialog", transition: "zoom" })`, `Screens.dismiss("shop")`. Layers are the host's
     * ("screen", "panel", "dialog", "alert", "overlay"); transitions "fade", "zoom", "slide-up",
     * "slide-down", "slide-left", "slide-right", "none".
     */
    public static class Screens
    {
        /** Makes a list's row from its index. */
        public type RowRenderer = (index: int) => Tag;

        /** Called every frame with the seconds since the last. */
        public type FrameHandler = (seconds: double) => void;

        private static screens: Map<string, Screen> = new Map<string, Screen>();
        private static order: List<string> = new List<string>();
        private static requests: List<any> = new List<any>();
        private static taken: Commit = new Commit();
        private static _styles = null;
        private static _rows: Map<string, RowRenderer> = new Map<string, RowRenderer>();
        private static frames: Map<string, FrameHandler> = new Map<string, FrameHandler>();
        private static _data: Map<string, any> = new Map<string, any>();

        /**
         * Shows a screen over the others (or what it shows replaced, when it is up already).
         *
         * @param name Its name: what dismisses it.
         * @param element What it shows.
         * @param options Its `layer` ("screen", "panel", "dialog", "alert", "overlay") and `transition` ("fade",
         * "zoom", "slide-up", "slide-down", "slide-left", "slide-right", "none").
         * @example
         * Screens.present("shop", <Shop />, { layer: "dialog", transition: "zoom" });
         */
        public static function present(name: string, element: Tag, { layer = "screen", transition = "fade" }: { layer?: string, transition?: string })
        {
            if (Screens.screens.has(name))
            {
                Screens.screens.get(name).show(element);
                return;
            }

            Screens.screens.set(name, new Screen(name, element));
            Screens.order.add(name);
            Screens.requests.add({ op: "present", name: name, layer: layer, transition: transition });
        }

        /**
         * Something else asked of the host ({ op: "input", mode: "auto" }...): taken with the screens' requests.
         *
         * @param request What is asked: `{ op, ... }`.
         */
        public static function request(request) { Screens.requests.add(request); }

        /**
         * Takes a screen away.
         *
         * @param name Its name.
         * @param options Its `transition`.
         */
        public static function dismiss(name: string, { transition = "fade" }: { transition?: string })
        {
            if (!Screens.screens.has(name)) { return; }
            Screens.requests.add({ op: "dismiss", name: name, transition: transition });
        }

        /**
         * What a screen shows, replaced, without presenting it again.
         *
         * @param name The screen's name.
         * @param element What it shows now.
         */
        public static function show(name: string, element: Tag)
        {
            if (Screens.screens.has(name)) { Screens.screens.get(name).show(element); }
        }

        /**
         * @param name A screen's name.
         * @returns Whether it is up.
         */
        public static function isPresented(name: string): bool { return Screens.screens.has(name); }

        /**
         * Data supplied by the host for this name, or null if there is no matching entry.
         *
         * @param name Its name.
         * @returns Its data (parsed JSON).
         * @example
         * const shop = Screens.data("shop");
         * shop.offers[0].title
         */
        public static function data(name: string): any { return Screens._data.has(name) ? Screens._data.get(name) : null; }

        /**
         * The host giving it.
         *
         * Not for apps.
         *
         * @param name Its name.
         * @param text JSON.
         */
        public static function provide(name: string, text: string) { Screens._data.set(name, JSON.parse(text)); }

        /**
         * Class styles for every screen: { "slot": {...}, "slot:hover": {...}, "slot:pressed": {...} }.
         *
         * @param sheet Class names to styles.
         */
        public static function styles(sheet)
        {
            Screens._styles = sheet;
            Screens.requests.add({ op: "styles" });
        }

        /**
         * Called every frame with the seconds since the last, until `every(name, null)`: a clock, a
         * countdown, anything that moves on its own.
         *
         * @param name Its name.
         * @param handler Called with the seconds since the last frame; null stops it.
         */
        public static function every(name: string, handler: FrameHandler)
        {
            if (handler == null) { Screens.frames.removeKey(name); return; }
            Screens.frames.set(name, handler);
        }

        /**
         * A list's row maker, kept by the list's name.
         *
         * Not for apps.
         *
         * @param name The list's name.
         * @param render Makes a row.
         */
        public static function rows(name: string, render: RowRenderer) { Screens._rows.set(name, render); }

        // ---- what the host calls ----------------------------------------------------------------

        /**
         * The present/dismiss/styles asked for since the last call, as JSON text.
         *
         * Not for apps.
         *
         * @returns The requests as JSON.
         */
        public static function takeRequests(): string
        {
            if (Screens.requests.count() == 0) { return ""; }
            const all = JSON.stringify(Screens.requests);
            Screens.requests = new List<any>();
            return all;
        }

        /**
         * Not for apps.
         *
         * @returns The class styles as JSON.
         */
        public static function styleSheet(): string { return Screens._styles == null ? "{}" : JSON.stringify(Screens._styles); }

        /**
         * A screen's operations this frame (see Commit): `take` first, then its numbers and its texts.
         *
         * Not for apps.
         *
         * @param name The screen.
         * @returns Whether it changed.
         */
        public static function take(name: string): bool
        {
            if (!Screens.screens.has(name)) { return false; }
            Screens.taken = Screens.screens.get(name).take();
            return !Screens.taken.isEmpty();
        }

        /**
         * Not for apps.
         *
         * @returns The screen's operations taken.
         */
        public static function ops(): long[] { return Screens.taken.ops(); }

        /**
         * Not for apps.
         *
         * @returns The screen's texts taken.
         */
        public static function strings(): string[] { return Screens.taken.strings.toArray(); }

        /**
         * The host has taken a screen off for good.
         *
         * Not for apps.
         *
         * @param name The screen.
         */
        public static function gone(name: string)
        {
            if (!Screens.screens.has(name)) { return; }
            Screens.screens.get(name).dispose();
            Screens.screens.removeKey(name);
            Screens.order.remove(name);
        }

        /**
         * An event from the host: which screen, which element, which event, and what it said (JSON text).
         *
         * Not for apps.
         *
         * @param screen The screen.
         * @param id The element.
         * @param eventName The event.
         * @param argument What it said.
         * @returns Whether something heard it.
         */
        public static function fire(screen: string, id: int, eventName: string, argument: string): bool
        {
            if (!Screens.screens.has(screen)) { return false; }
            return Screens.screens.get(screen).fire(id, eventName, JSON.parse(argument.length == 0 ? "{}" : argument));
        }

        /**
         * The host asks a responder question of an element (`onStartShouldSetResponder`...). Not for apps.
         *
         * @param screen The screen.
         * @param id The element.
         * @param prop The question.
         * @param argument What it said.
         * @returns The answer.
         */
        public static function ask(screen: string, id: int, prop: string, argument: string): bool
        {
            if (!Screens.screens.has(screen)) { return false; }
            return Screens.screens.get(screen).ask(id, prop, JSON.parse(argument.length == 0 ? "{}" : argument));
        }

        /**
         * The host's frame: the `every` handlers run. Not for apps.
         *
         * @param seconds Since the last.
         */
        public static function frame(seconds: double)
        {
            const handlers = new List<FrameHandler>();
            foreach (const name in Screens.frames.keys()) { handlers.add(Screens.frames.get(name)); }
            foreach (const handler in handlers) { handler(seconds); }
        }

        /**
         * A row of a FlatList: its renderer is the list's `rows` prop.
         *
         * Not for apps.
         *
         * @param screen The screen.
         * @param id The list.
         * @param index The row.
         * @returns The row as JSON.
         */
        public static function rowOf(screen: string, id: int, index: int): string
        {
            if (!Screens.screens.has(screen)) { return ""; }
            const made = Screens.screens.get(screen).row(id, index);
            return made == null ? "" : made.toText();
        }

        /**
         * A list's row by the list's name, as JSON. Not for apps.
         *
         * @param list The list's name.
         * @param index The row.
         * @returns The row.
         */
        public static function row(list: string, index: int): string
        {
            if (!Screens._rows.has(list)) { return ""; }
            const made = Screens._rows.get(list)(index);
            return made == null ? "" : made.toText();
        }
    }
}
