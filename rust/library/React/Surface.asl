module React
{
    import { List, Map } from System.Collections;

    /**
     * A tree with a host under it: the fiber root, the render pass, the effects, and what the host is to
     * be told. A `ScreenStack`, a `Dock` and a `Screen` differ only in what they compose.
     */
    public abstract class Surface
    {
        private root: Fiber;
        private dirty: bool = true;
        private renders: int;
        private commit: Commit = new Commit();
        private spare: Commit = new Commit();
        // The fibers whose drawn children changed this render (each the nearest that draws, or the root)
        private misplaced: List<Fiber> = new List<Fiber>();

        // The drawn fibers by id (what an event from the host names)
        private hosts: Map<int, Fiber> = new Map<int, Fiber>();

        /**
         * @returns What it is: "stack", "dock", "screen".
         */
        public abstract function kind(): string;

        // The tree to render
        protected abstract function compose(): Tag;

        /** Asks for a render next frame. */
        public function schedule() { self.dirty = true; }

        /**
         * @returns Whether it is to render.
         */
        public function needsRender(): bool { return self.dirty; }

        /**
         * @returns How many renders it has done.
         */
        public function renderCount(): int { return self.renders; }

        /**
         * @returns Its root fiber.
         */
        public function rootFiber(): Fiber { return self.root; }

        // ---- what the reconciler tells it ----------------------------------------------------------------

        /**
         * @returns What it is to tell the host.
         */
        public function commits(): Commit
        {
            self.commit.owner = self;
            return self.commit;
        }

        /**
         * Notes a fiber that draws. Not for apps.
         *
         * @param fiber The fiber.
         */
        public function made(fiber: Fiber)
        {
            self.hosts.set(fiber.id, fiber);
            self.commit.made(fiber.id, fiber.type);
        }

        /**
         * Forgets a fiber that drew. Not for apps.
         *
         * @param fiber The fiber.
         */
        public function forget(fiber: Fiber)
        {
            // Its live styles let it go
            if (fiber.element != null)
            {
                const lives = Commit.livesOf(fiber.element.get("style"));
                if (lives != null) { foreach (const live in lives) { live.detach(self, fiber.id, true); } }
            }
            self.hosts.removeKey(fiber.id);
        }

        /**
         * Notes that what is under a fiber came, went or moved. Not for apps.
         *
         * @param fiber The fiber.
         */
        public function moved(fiber: Fiber)
        {
            let at = fiber;
            while (!at.draws && at.parent != null) { at = at.parent; }
            // (noted again: what is in it was noted since, and it is placed before that)
            at.misplaced = true;
            self.misplaced.add(at);
        }

        // ---- a frame ---------------------------------------------------------------------------------------

        /**
         * One frame's work: answers whether it did anything (a surface nobody touched costs one bool).
         *
         * @returns Whether it rendered.
         */
        public function update(): bool
        {
            if (!self.dirty) { return false; }
            self.dirty = false;
            self.renders = self.renders + 1;

            let composed = self.compose();
            if (composed == null) { composed = new Tag(Element.fragment, ""); }
            const was = self.root;
            self.root = Reconciler.render(self, null, was, composed);
            // What is drawn now and how it lies, parents before what is in them (a parent is noted after its children)
            if (self.root != was) { self.moved(self.root); }
            for (let i = self.misplaced.count() - 1; i >= 0; i--)
            {
                const fiber = self.misplaced.get(i);
                if (!fiber.misplaced) { continue; }
                fiber.misplaced = false;
                if (fiber == self.root || self.hosts.has(fiber.id)) { self.place(fiber); }
            }
            self.misplaced.clear();

            Reconciler.flush();
            return true;
        }

        /**
         * Renders until nothing is dirty, or until it is clear something is not settling.
         *
         * @returns How many renders it took.
         */
        public function settle(): int
        {
            let passes = 0;
            while (self.dirty && passes < Surface.maxPasses) { self.update(); passes = passes + 1; }
            return passes;
        }

        /** Renders a frame may take before it is clear something does not settle. */
        public const maxPasses: int = 10;

        /**
         * What the host is to do, taken: a frame's operations (empty when nothing changed). Good until the
         * next `take`, which reuses it (two buffers, kept between frames).
         *
         * @returns The operations.
         */
        public function take(): Commit
        {
            self.update();
            const taken = self.commit;
            self.spare.reset();
            self.commit = self.spare;
            self.spare = taken;
            return taken;
        }

        // Where what is drawn right under a fiber sits (through components and groups, which draw nothing), told only
        // when it changed
        private function place(fiber: Fiber)
        {
            const children = new List<int>();
            Surface.drawnBelow(fiber, children);
            const was = fiber.placed;
            if (was != null && was.count() == children.count())
            {
                let same = true;
                for (let i = 0; i < children.count(); i++) { if (was.get(i) != children.get(i)) { same = false; break; } }
                if (same) { return; }
            }
            const parent = fiber.draws ? fiber.id : 0;
            for (let i = 0; i < children.count(); i++) { self.commit.placed(children.get(i), parent, i); }
            fiber.placed = children;
        }

        // The drawn fibers right under one: a drawn fiber's own children, flattened through what draws nothing
        private static function drawnBelow(fiber: Fiber, into: List<int>)
        {
            if (fiber == null) { return; }
            foreach (const child in fiber.children)
            {
                if (child.draws) { into.add(child.id); }
                else { Surface.drawnBelow(child, into); }
            }
        }

        // ---- events --------------------------------------------------------------------------------------

        /**
         * The host says an element heard an event: its current handler runs.
         *
         * @param id The element.
         * @param eventName The event.
         * @param argument What it said.
         * @returns Whether a handler ran.
         */
        public function fire(id: int, eventName: string, argument): bool
        {
            if (!self.hosts.has(id)) { return false; }
            const fiber = self.hosts.get(id);
            if (fiber.element == null) { return false; }
            const prop = Events.propOf(eventName);
            return Events.deliver(fiber.element.get(prop), prop, id, argument);
        }

        /**
         * The host asks an element's responder question: its handler's answer.
         *
         * @param id The element.
         * @param prop The question: "onStartShouldSetResponder".
         * @param argument What the host said.
         * @returns The answer (false when it has no handler).
         */
        public function ask(id: int, prop: string, argument): bool
        {
            if (!self.hosts.has(id)) { return false; }
            const fiber = self.hosts.get(id);
            if (fiber.element == null) { return false; }
            return Events.ask(fiber.element.get(prop), prop, id, argument);
        }

        /**
         * Fires an event at a fiber's element (tests).
         *
         * @param fiber The fiber.
         * @param eventName The event.
         * @returns Whether a handler ran.
         */
        public function fire(fiber: Fiber, eventName: string): bool { return fiber != null && self.fire(fiber.id, eventName, {}); }

        /**
         * A FlatList's row `index`, made by its current renderer.
         *
         * @param id The list.
         * @param index The row.
         * @returns The row.
         */
        public function row(id: int, index: int): Tag
        {
            if (!self.hosts.has(id)) { return null; }
            const fiber = self.hosts.get(id);
            if (!(fiber.element.get("rows") is Screens.RowRenderer render)) { return null; }
            return render(index);
        }

        /** Takes the whole tree down: every cleanup runs. */
        public function dispose()
        {
            if (self.root != null) { self.root.unmount(self.commit, true); }
            self.root = null;
        }

        // ---- looking at it (a host, a test) ------------------------------------------------------------

        /**
         * @param type A type.
         * @returns The first fiber of it, or null.
         */
        public function find(type: string): Fiber { return self.nth(type, 0); }

        /**
         * @param type A type.
         * @param index Which.
         * @returns That fiber of it, or null.
         */
        public function nth(type: string, index: int): Fiber
        {
            const found = new List<Fiber>();
            Surface.gather(self.root, type, found);
            if (index < 0 || index >= found.count()) { return null; }
            return found.get(index);
        }

        /**
         * @param type A type.
         * @returns How many fibers of it there are.
         */
        public function countOf(type: string): int
        {
            const found = new List<Fiber>();
            Surface.gather(self.root, type, found);
            return found.count();
        }

        private static function gather(fiber: Fiber, type: string, into: List<Fiber>)
        {
            if (fiber == null) { return; }
            if (fiber.draws && fiber.type == type) { into.add(fiber); }
            foreach (const child in fiber.children) { Surface.gather(child, type, into); }
        }

        /**
         * What is drawn, as one line: `div('text' button)`
         *
         * @returns The line.
         */
        public function describe(): string
        {
            const parts = new List<string>();
            Surface.describeBelow(self.root, parts);
            return string.join(" ", parts);
        }

        private static function describeBelow(fiber: Fiber, into: List<string>)
        {
            foreach (const child in fiber.children)
            {
                if (!child.draws) { Surface.describeBelow(child, into); continue; }
                into.add(Surface.describeOne(child));
            }
        }

        private static function describeOne(fiber: Fiber): string
        {
            if (fiber.type == Element.text) { return "'" + fiber.element.text("value") + "'"; }
            const inner = new List<string>();
            Surface.describeBelow(fiber, inner);
            return inner.count() == 0 ? fiber.type : fiber.type + "(" + string.join(" ", inner) + ")";
        }
    }
}
