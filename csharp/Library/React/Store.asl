module React
{
    import { List } from System.Collections;

    // State that does not live in the tree.
    //
    // A hook's state belongs to a fiber, which is right for the things that are genuinely about one
    // component - whether a menu is open, what is typed in a field. It is wrong for the things the
    // whole application is about. Which object is selected is not the inspector's business or the
    // hierarchy's; both are looking at the same fact, and if either one owns it, the other has to be
    // told, and then there are two of them and they disagree.
    //
    // So: one value, outside the tree, that anything can read and anything can write, and everything
    // reading it re-renders when it changes. That is what a store is, and it is the same shape
    // Zustand settled on - a value, a setter, and a hook that subscribes - because it is the smallest
    // thing that works.
    //
    // What makes it cheap is the selector. A component subscribes to a FUNCTION OF the state rather
    // than to the state, and it re-renders only when what that function returns changes. So a store
    // holding the whole editor's state can back thirty panels and a click that changes the selection
    // will re-render the ones that asked about the selection.

    /**
     * What a component asks a store about: a part of its state (`s => s.coins`). "Did this change?" is the
     * only question put to it, answered as dependencies are: numbers and text by value, objects
     * by being the same object.
     */
    public type Selector<T> = (state: T) => any;

    /**
     * State outside the tree that anything can read and write: what the whole app is about (the player's coins, the
     * selection). Components read it with useStore and render again only when what they picked changes.
     *
     * @example
     * const money = new Store<Money>({ coins: 0 });
     * money.change(m => ({ ...m, coins: m.coins + 10 }));
     * const coins = useStore(money, m => m.coins);
     */
    public class Store<T>
    {
        /** The next value from the current one. */
        public type Update = (current: T) => T;

        /** Picks the part a component reads. */
        public type Pick<R> = (state: T) => R;

        /** Hears a write. */
        public type Watcher = () => void;

        private value: T;

        // Subscribers, as the surfaces to poke. A fiber would be finer, but a store outlives any
        // particular fiber and a surface is what actually schedules - and the fiber is re-rendered by
        // its own dirty mark anyway.
        private watchers: List<Fiber> = new List<Fiber>();

        // Which of the fiber's hooks each watch is: a component asking a store twice (useStore with two selectors)
        // is watched for both, re-rendered when either moves
        private slots: List<int> = new List<int>();

        // What each watcher last saw through its selector, so a write can tell who actually cares.
        private seen: List<any> = new List<any>();
        private selectors: List<Selector<T>> = new List<Selector<T>>();

        private _version: int;

        // Listeners outside any component (Zustand's subscribe): told after every write
        private listeners: List<Watcher> = new List<Watcher>();

        /**
         * @param initial Its first value.
         */
        public Store(initial: T) { self.value = initial; }

        /**
         * @returns The value now.
         */
        public function get(): T { return self.value; }

        /**
         * @returns How many times it has been written.
         */
        public function version(): int { return self._version; }

        /**
         * @returns How many components watch it.
         */
        public function watcherCount(): int { return self.watchers.count(); }

        /**
         * Write by replacement.
         *
         * @param next The new value.
         */
        public function set(next: T)
        {
            self.value = next;
            self._version = self._version + 1;
            self.notify();
        }

        /**
         * Write by transformation, which is what almost every write actually is - and doing it in one
         * call is what keeps a read-modify-write from being interleaved with somebody else's.
         *
         * @param update The next value from the current one.
         * @example
         * money.change(m => ({ ...m, coins: m.coins + 1 }));
         */
        public function change(update: Update)
        {
            self.value = update(self.value);
            self._version = self._version + 1;
            self.notify();
        }

        /**
         * Listen to every write from outside a component (an effect, a game system, useSyncExternalStore):
         * what it gives back stops it.
         *
         * @param listener Hears every write.
         * @returns What stops it.
         */
        public function subscribe(listener: Watcher): Cleanup
        {
            self.listeners.add(listener);
            return () => { self.listeners.remove(listener); };
        }

        // Tell the watchers whose slice actually moved.
        //
        // The selector is re-run for each watcher and its result compared against what that watcher
        // last saw. That is the whole of the optimisation, and it is why a store can be big: the cost
        // of a write is the selectors, not the components.
        private function notify()
        {
            for (let i = 0; i < self.watchers.count(); i++)
            {
                const watcher = self.watchers.get(i);
                if (watcher == null) { continue; }
                const now = self.selectors.get(i)(self.value);
                if (Commit.same(now, self.seen.get(i))) { continue; }
                self.seen.set(i, now);
                watcher.invalidate();
            }
            if (self.listeners.count() > 0) { foreach (const listener in self.listeners.toList()) { listener(); } }
        }

        /**
         * Register a fiber's interest. Called by `watch`; the slot it returns is what the fiber
         * gives back when it leaves.
         *
         * Not for apps.
         *
         * @param fiber The fiber.
         * @param slot Its hook's slot.
         * @param selector What it picks.
         * @param seen What it picked now.
         */
        public function watch(fiber: Fiber, slot: int, selector: Selector<T>, seen)
        {
            const at = self.indexOf(fiber, slot);
            if (at >= 0)
            {
                self.selectors.set(at, selector);
                self.seen.set(at, seen);
                return;
            }
            self.watchers.add(fiber);
            self.slots.add(slot);
            self.selectors.add(selector);
            self.seen.add(seen);
        }

        /**
         * A fiber's watch in a slot ended. Not for apps.
         *
         * @param fiber The fiber.
         * @param slot Its hook's slot.
         */
        public function unwatch(fiber: Fiber, slot: int)
        {
            const at = self.indexOf(fiber, slot);
            if (at < 0) { return; }
            self.watchers.removeAt(at);
            self.slots.removeAt(at);
            self.selectors.removeAt(at);
            self.seen.removeAt(at);
        }

        // A fiber's watch made by its hook in that slot
        private function indexOf(fiber: Fiber, slot: int): int
        {
            for (let i = 0; i < self.watchers.count(); i++)
            {
                if (self.watchers.get(i) == fiber && self.slots.get(i) == slot) { return i; }
            }
            return -1;
        }
    }

    /**
     * The cell `watch` keeps, so that leaving the tree unsubscribes. Without this a store would
     * hold every fiber that ever read it.
     */
    public class Subscription<T> extends Slot
    {
        private store: Store<T>;
        private fiber: Fiber;
        private slot: int;

        /**
         * @param store The store.
         * @param fiber The fiber watching.
         * @param slot Its hook's slot.
         */
        public Subscription(store: Store<T>, fiber: Fiber, slot: int) { self.store = store; self.fiber = fiber; self.slot = slot; }

        /** Stops the watch: its fiber left the tree. */
        public override function release() { self.store.unwatch(self.fiber, self.slot); }
    }
}
