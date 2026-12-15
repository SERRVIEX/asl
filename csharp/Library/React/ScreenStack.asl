module React
{
    import { List } from System.Collections;

    /**
     * The game's surface: a stack of screens, the last one on top.
     *
     * A stack rather than a single tree because that is what a game's UI does - a menu opens over the
     * HUD, a dialog opens over the menu, and closing one puts back exactly what was under it. Keeping
     * the ones underneath MOUNTED is the point: their state, their subscriptions and their scroll
     * positions are still there when the thing above them closes, because their fibers never left the
     * tree.
     *
     * Everything else - hooks, effects, keys, bail-out - comes from `Surface` unchanged.
     */
    public class ScreenStack extends Surface
    {
        private stack: List<Tag> = new List<Tag>();
        private names: List<string> = new List<string>();

        /**
         * @returns "stack".
         */
        public override function kind(): string { return "stack"; }

        // Compose the whole stack, bottom to top, each under its own key so that pushing one does not
        // make every screen below it look like a changed version of a different screen.
        protected override function compose(): Tag
        {
            // Each screen under its own name, so pushing one does not look like a change to those below
            const screens = new List<Tag>();
            for (let i = 0; i < self.stack.count(); i++)
            {
                const group = new Tag(Element.fragment, self.names.get(i));
                group.children = new List<Tag> { self.stack.get(i) };
                screens.add(group);
            }
            return Element.group(screens);
        }

        /**
         * Opens a screen over the others.
         *
         * @param name Its name.
         * @param element What it shows.
         */
        public function push(name: string, element: Tag)
        {
            self.stack.add(element);
            self.names.add(name);
            self.schedule();
        }

        /**
         * Replace what is on top without disturbing anything under it.
         *
         * @param name Its name.
         * @param element What it shows.
         */
        public function set(name: string, element: Tag)
        {
            const at = self.names.indexOf(name);
            if (at < 0) { self.push(name, element); return; }
            self.stack.set(at, element);
            self.schedule();
        }

        /** Closes the screen on top. */
        public function pop()
        {
            if (self.stack.count() == 0) { return; }
            self.stack.removeAt(self.stack.count() - 1);
            self.names.removeAt(self.names.count() - 1);
            self.schedule();
        }

        /**
         * Close one by name wherever it is, which is what a screen that closes itself needs - it does
         * not know whether something opened over it in the meantime.
         *
         * @param name The screen.
         * @returns Whether it was open.
         */
        public function close(name: string): bool
        {
            const at = self.names.indexOf(name);
            if (at < 0) { return false; }
            self.stack.removeAt(at);
            self.names.removeAt(at);
            self.schedule();
            return true;
        }

        /**
         * @returns How many screens are open.
         */
        public function depth(): int { return self.stack.count(); }

        /**
         * @param name A screen's name.
         * @returns Whether it is open.
         */
        public function has(name: string): bool { return self.names.indexOf(name) >= 0; }

        /**
         * @returns The name of the screen on top, or "".
         */
        public function top(): string
        {
            if (self.names.count() == 0) { return ""; }
            return self.names.last();
        }
    }
}
