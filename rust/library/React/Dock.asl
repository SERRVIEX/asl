module React
{
    import { List } from System.Collections;

    /**
     * The editor's surface: named panels in named areas.
     *
     * The difference from a `ScreenStack` is what "on top" means. A screen stack is ordered by time - the
     * last thing pushed is the thing you are looking at. A dock is ordered by PLACE: an inspector is
     * on the right whether or not it was opened last, and hiding it does not reveal what was under it
     * because nothing was.
     *
     * So a dock composes by area, and a hidden panel is left out of the tree rather than drawn behind
     * something. That is the one real consequence: hiding a panel unmounts it and it loses its state.
     * `keep` is there for the panels that should not - it renders them into the tree marked hidden, so
     * their fibers, and everything their hooks are holding, survive being closed.
     */
    public class Dock extends Surface
    {
        private names: List<string> = new List<string>();
        private areas: List<string> = new List<string>();
        private panels: List<Tag> = new List<Tag>();
        private _shown: List<bool> = new List<bool>();
        private kept: List<bool> = new List<bool>();

        /**
         * @returns "dock".
         */
        public override function kind(): string { return "dock"; }

        protected override function compose(): Tag
        {
            const children = new List<Tag>();
            const keys = new List<string>();
            for (let i = 0; i < self.names.count(); i++)
            {
                const shown = self._shown.get(i);
                if (!shown && !self.kept.get(i)) { continue; }
                children.add(React.Html.panel(self.areas.get(i), self.names.get(i), shown, self.panels.get(i)));
                keys.add(self.names.get(i));
            }
            return Element.groupKeyed(children, keys);
        }

        /**
         * Add a panel, or replace the one already under that name. Replacing is how a panel's content
         * is updated from outside - by name, so the caller does not have to have kept anything.
         *
         * @param name The panel.
         * @param area Its area: "left", "right", "bottom", "center".
         * @param element What it shows.
         */
        public function add(name: string, area: string, element: Tag)
        {
            const at = self.names.indexOf(name);
            if (at >= 0)
            {
                self.areas.set(at, area);
                self.panels.set(at, element);
                self.schedule();
                return;
            }
            self.names.add(name);
            self.areas.add(area);
            self.panels.add(element);
            self._shown.add(true);
            self.kept.add(false);
            self.schedule();
        }

        /**
         * Whether a panel keeps its state while hidden. Off by default, because most panels should
         * cost nothing when closed, and on for the ones where reopening should not start over.
         *
         * @param name The panel.
         * @param keep Whether.
         */
        public function keep(name: string, keep: bool)
        {
            const at = self.names.indexOf(name);
            if (at < 0) { return; }
            self.kept.set(at, keep);
            self.schedule();
        }

        /**
         * Shows or hides a panel.
         *
         * @param name The panel.
         * @param shown Shown.
         */
        public function show(name: string, shown: bool)
        {
            const at = self.names.indexOf(name);
            if (at < 0) { return; }
            if (self._shown.get(at) == shown) { return; }
            self._shown.set(at, shown);
            self.schedule();
        }

        /**
         * @param name A panel.
         * @returns Whether it is shown.
         */
        public function shown(name: string): bool
        {
            const at = self.names.indexOf(name);
            return at >= 0 && self._shown.get(at);
        }

        /**
         * @param name A panel.
         * @returns Whether there was one.
         */
        public function remove(name: string): bool
        {
            const at = self.names.indexOf(name);
            if (at < 0) { return false; }
            self.names.removeAt(at);
            self.areas.removeAt(at);
            self.panels.removeAt(at);
            self._shown.removeAt(at);
            self.kept.removeAt(at);
            self.schedule();
            return true;
        }

        /**
         * @returns How many panels it has.
         */
        public function count(): int { return self.names.count(); }

        /**
         * @param name A panel.
         * @returns Its area, or "".
         */
        public function areaOf(name: string): string
        {
            const at = self.names.indexOf(name);
            if (at < 0) { return ""; }
            return self.areas.get(at);
        }
    }
}
