module System.Collections
{
    /**
     * Values kept once each: whether one is in it, and nothing else.
     *
     * Membership and nothing else. The same open-addressed table Map uses, without the values - which
     * is why it is here rather than written as a `Map<T, bool>`: half the memory, and a probe walks
     * half as much.
     *
     * @example
     * const seen = new Set<string>();
     * if (seen.addNew(id)) { ... }    // the first time only
     */
    public class Set<T> implements ICollection<T>
    {
        // Whether an item's own `equals` is asked after `==`: not for text, numbers and flags, where `==` already
        // compares what they hold; decided once for each item type
        private static deep: bool = !Set<T>.plain(typeof(T));

        private items: T[];
        private used: bool[];
        private _count: int;
        // Equality and hashing given from outside (null: the items' own)
        private comparer: IEqualityComparer<T>?;

        /** An empty set. */
        public Set() { self.items = new T[8]; self.used = new bool[8]; self._count = 0; }

        /**
         * An empty set whose items are the same when a comparer says so.
         *
         * @param comparer Their equality and hashing.
         */
        public Set(comparer: IEqualityComparer<T>)
        {
            self.items = new T[8];
            self.used = new bool[8];
            self._count = 0;
            self.comparer = comparer;
        }

        /**
         * @returns How many values it holds.
         */
        public function count(): int { return self._count; }

        /**
         * @param value A value.
         * @returns Whether it is in it.
         */
        public function contains(value: T): bool { return self.find(value) >= 0; }

        /**
         * True when it was not already there, which is what makes `if (seen.add(x))` the shape every
         * dedup loop wants.
         *
         * @param value The value.
         * @returns Whether it was new.
         */
        public function addNew(value: T): bool
        {
            if ((self._count + 1) * 2 > self.items.length) { self.grow(); }
            // Written out: this is the path every add takes
            const comparer = self.comparer;
            let at = (comparer == null ? value.getHashCode() : comparer.getHashCode(value)) & (self.items.length - 1);
            const deep = Set<T>.deep;
            while (self.used[at])
            {
                const item = self.items[at];
                if (comparer == null ? item == value || deep && item.equals(value) : comparer.equals(item, value)) { return false; }
                at = (at + 1) & (self.items.length - 1);
            }
            self.used[at] = true;
            self.items[at] = value;
            self._count = self._count + 1;
            return true;
        }

        /**
         * Adds a value (nothing when it is there).
         *
         * @param value The value.
         */
        public function add(value: T) { self.addNew(value); }

        /**
         * Takes a value out.
         *
         * @param value The value.
         * @returns Whether it was there.
         */
        public function remove(value: T): bool
        {
            const at = self.find(value);
            if (at < 0) { return false; }
            self.used[at] = false;
            self._count = self._count - 1;

            // The run after a hole goes back in, or a probe would stop at the hole and miss what
            // follows. Collected first, because re-inserting while walking moves what is walked.
            const moved = new List<T>();
            let next = (at + 1) & (self.items.length - 1);
            while (self.used[next])
            {
                moved.add(self.items[next]);
                self.used[next] = false;
                self._count = self._count - 1;
                next = (next + 1) & (self.items.length - 1);
            }
            for (let i = 0; i < moved.count(); i = i + 1) { self.addNew(moved.get(i)); }
            return true;
        }

        /** Takes everything out. */
        public function clear()
        {
            for (let i = 0; i < self.used.length; i = i + 1) { self.used[i] = false; }
            self._count = 0;
        }

        /**
         * @returns A cursor over its values.
         */
        public function getIterator(): Iterator<T>
        {
            const found = new List<T>();
            for (let i = 0; i < self.used.length; i = i + 1)
            {
                if (self.used[i]) { found.add(self.items[i]); }
            }
            return found.getIterator();
        }

        private static function plain(t: Type): bool
        {
            return t == typeof(string) || t == typeof(int) || t == typeof(long) || t == typeof(double) || t == typeof(float)
                || t == typeof(char) || t == typeof(byte) || t == typeof(bool);
        }

        private function find(value: T): int
        {
            // Written out: this is the path every lookup takes
            const comparer = self.comparer;
            let at = (comparer == null ? value.getHashCode() : comparer.getHashCode(value)) & (self.items.length - 1);
            let walked = 0;
            const deep = Set<T>.deep;
            while (self.used[at] && walked < self.items.length)
            {
                const item = self.items[at];
                if (comparer == null ? item == value || deep && item.equals(value) : comparer.equals(item, value)) { return at; }
                at = (at + 1) & (self.items.length - 1);
                walked = walked + 1;
            }
            return 0 - 1;
        }

        private function grow()
        {
            const oldItems = self.items;
            const oldUsed = self.used;
            const size = oldItems.length * 2;
            self.items = new T[size];
            self.used = new bool[size];
            self._count = 0;
            for (let i = 0; i < oldUsed.length; i = i + 1)
            {
                if (oldUsed[i]) { self.addNew(oldItems[i]); }
            }
        }
    }
}
