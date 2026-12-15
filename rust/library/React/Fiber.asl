module React
{
    import { List, Map } from System.Collections;

    /**
     * One node of the tree that PERSISTS between renders: tags are made every render and thrown away,
     * fibers are matched against them and kept. A hook is state that belongs to a fiber - kept while the
     * fiber is matched (same type, same key, same place), gone when it is not.
     */
    public class Fiber
    {
        /** Its tag's type. */
        public type: string;

        /** Its tag's key. */
        public key: string;

        private static nextId: int = 1;

        /** A number nothing else has while this fiber lives: what the host calls the element it drew. */
        public id: int;

        /** The tag it rendered last: the same object again (and nothing dirty below) means nothing to do. */
        public element: Tag;

        /** The fiber above it. */
        public parent: Fiber;

        /** The fibers under it. */
        public children: List<Fiber> = new List<Fiber>();

        // Hook storage, in call order: the index a hook reads is its position, which is why hooks
        // cannot be called conditionally
        private slots: List<Slot> = new List<Slot>();
        private _provided: Map<int, Slot> = new Map<int, Slot>();

        /** Who to tell when this fiber's state changes. */
        public owner: Surface;

        /** Its own state changed (a `Set` on one of its hooks): it renders again even with the same tag. */
        public dirty: bool;

        /** Something below it changed: the render walks through it to there, without rendering it. */
        public childDirty: bool;

        /** Whether it draws something of its own (an intrinsic), rather than being a component or a group. */
        public draws: bool;

        /** What is drawn right under it changed: its children are placed again at the end of the render. */
        public misplaced: bool;

        /** Its drawn children as the host was last told them (null: not yet). */
        public placed: List<int> = null;

        /**
         * The contexts it read last render (useContext, use) and the values it got: a memo component renders again
         * when one of them changed above it, as React's context propagation makes it.
         */
        public contextIds: List<int> = null;

        /** The values it got from them. */
        public contextValues: List<any> = null;

        /** Their defaults. */
        public contextFallbacks: List<any> = null;

        /**
         * Notes a context it read. Not for apps.
         *
         * @param id The context.
         * @param value What it got.
         * @param fallback The context's default.
         */
        public function readContext(id: int, value: any, fallback: any)
        {
            if (self.contextIds == null) { self.contextIds = new List<int>(); self.contextValues = new List<any>(); self.contextFallbacks = new List<any>(); }
            self.contextIds.add(id);
            self.contextValues.add(value);
            self.contextFallbacks.add(fallback);
        }

        /**
         * Whether every context it read still gives it what it got.
         *
         * @returns Whether.
         */
        public function contextsUnchanged(): bool
        {
            if (self.contextIds == null) { return true; }
            for (let i = 0; i < self.contextIds.count(); i++)
            {
                const now: any = Hooks.nearest(self.parent, self.contextIds.get(i), self.contextFallbacks.get(i));
                const was: any = self.contextValues.get(i);
                if (now != was) { return false; }
            }
            return true;
        }

        /**
         * @param type Its tag's type.
         * @param key Its tag's key.
         * @param parent The fiber above.
         * @param owner The surface it is on.
         */
        public Fiber(type: string, key: string, parent: Fiber, owner: Surface)
        {
            self.id = Fiber.nextId;
            Fiber.nextId = Fiber.nextId + 1;
            self.type = type;
            self.key = key;
            self.parent = parent;
            self.owner = owner;
        }

        /**
         * @param type A tag's type.
         * @param key A tag's key.
         * @returns Whether that tag is this fiber's.
         */
        public function matches(type: string, key: string): bool { return self.type == type && self.key == key; }

        /**
         * @returns How many hooks it has.
         */
        public function slotCount(): int { return self.slots.count(); }

        /**
         * @param index A hook's place.
         * @returns Its storage, or null.
         */
        public function slotAt(index: int): Slot
        {
            if (index < 0 || index >= self.slots.count()) { return null; }
            return self.slots.get(index);
        }

        /**
         * @param index A hook's place.
         * @param slot Its storage.
         */
        public function putSlot(index: int, slot: Slot)
        {
            while (self.slots.count() <= index) { self.slots.add(null); }
            self.slots.set(index, slot);
        }

        /**
         * Gives a context's value to what is under it.
         *
         * @param contextId The context.
         * @param value Its value's cell.
         */
        public function provide(contextId: int, value: Slot) { self._provided[contextId] = value; }

        /**
         * @param contextId The context.
         * @returns The value's cell it gives, or null.
         */
        public function provided(contextId: int): Slot
        {
            if (self._provided.has(contextId)) { return self._provided[contextId]; }
            return null;
        }

        /**
         * The fiber a hook's `Set` reports to: it and every ancestor marked, so the next render walks
         * down to it even through parents that did not change.
         */
        public function invalidate()
        {
            self.dirty = true;
            let at = self.parent;
            while (at != null && !at.childDirty) { at.childDirty = true; at = at.parent; }
            if (self.owner != null) { self.owner.schedule(); }
        }

        /**
         * Leaving the tree, as React's deletions go: every insertion and layout cleanup in it, parent before
         * child, then every passive one (useEffect's, subscriptions) the same way; and what it drew taken away.
         *
         * @param commit Where what it drew is taken away.
         * @param topmost Whether it is the top of what leaves.
         */
        public function unmount(commit: Commit, topmost: bool)
        {
            self.releaseSlots(true);
            self.releaseSlots(false);
            self.detach(commit, topmost);
        }

        private function releaseSlots(early: bool)
        {
            for (let i = 0; i < self.slots.count(); i++)
            {
                const slot = self.slots.get(i);
                if (slot == null) { continue; }
                const isEarly = slot is EffectSlot effect && effect.phase != Hooks.passivePhase;
                if (isEarly == early) { slot.release(); }
            }
            for (let i = 0; i < self.children.count(); i++) { self.children.get(i).releaseSlots(early); }
        }

        private function detach(commit: Commit, topmost: bool)
        {
            if (self.draws && topmost && commit != null) { commit.removed(self.id); }
            const below = topmost && !self.draws;
            for (let i = 0; i < self.children.count(); i++) { self.children.get(i).detach(commit, below); }
            if (self.draws && self.owner != null) { self.owner.forget(self); }
            self.children.clear();
        }
    }
}
