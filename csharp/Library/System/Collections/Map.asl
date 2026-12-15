module System.Collections
{
    import { IHashable } from System;

    /**
     * Keys to values (a dictionary). Walked in `foreach`, it gives its entries: `foreach (const [key, value] in map)`.
     *
     * Open addressing with linear probing, over three parallel arrays.
     *
     * The key is required to be hashable: the constraint is what
     * makes `key.getHashCode()` resolve to the key's own implementation rather than dispatching on the
     * root - and dispatching on the root means an int arrives where an object was expected.
     *
     * Parallel arrays rather than an array of entry structs: a lookup walks KEYS only, and an array of
     * entries would pull a value into cache for every key it rejects.
     *
     * @example
     * const ages = new Map<string, int>();
     * ages.set("Ana", 30);
     * ages["Ana"];                     // 30
     * ages.getOr("Bo", 0);             // 0
     */
    public class Map<TKey, TValue> implements IMap<TKey, TValue>
    {
        private _keys: TKey[];
        private _values: TValue[];
        private used: bool[];
        private _count: int;
        private before: int[];
        private after: int[];
        private first = -1;
        private last = -1;
        // Equality and hashing of the keys given from outside (null: the keys' own)
        private comparer: IEqualityComparer<TKey>?;

        /** An empty map. */
        public Map()
        {
            self._keys = new TKey[8];
            self._values = new TValue[8];
            self.used = new bool[8];
            self.before = new int[8];
            self.after = new int[8];
            self._count = 0;
        }

        /**
         * An empty map whose keys are the same when a comparer says so.
         *
         * @param comparer Their equality and hashing.
         */
        public Map(comparer: IEqualityComparer<TKey>)
        {
            self._keys = new TKey[8];
            self._values = new TValue[8];
            self.used = new bool[8];
            self.before = new int[8];
            self.after = new int[8];
            self._count = 0;
            self.comparer = comparer;
        }

        /**
         * @returns How many entries it has.
         */
        public function count(): int { return self._count; }

        /**
         * @param key A key.
         * @returns Whether it has it.
         */
        public function has(key: TKey): bool { return self.find(key) >= 0; }

        /**
         * The value of a key (an error when it has none: KeyNotFound).
         *
         * @param key The key.
         * @returns Its value.
         */
        public function get(key: TKey): TValue
        {
            const at = self.find(key);
            if (at < 0) { throw new KeyNotFound("no entry for that key"); }
            return self._values[at];
        }

        /**
         * Gives a key its value, replacing what it had.
         *
         * @param key The key.
         * @param value Its value.
         */
        public function set(key: TKey, value: TValue)
        {
            // Grown at half full: past that, linear probing spends longer walking than reading.
            if ((self._count + 1) * 2 > self._keys.length) { self.grow(); }

            // `slot`, written out: this is the path every lookup takes
            const comparer = self.comparer;
            let h = comparer == null ? key.getHashCode() : comparer.getHashCode(key);
            h = (h ^ (h >>> 16)) * -2048144789;
            h = h ^ (h >>> 13);
            let at = h & (self._keys.length - 1);
            const deep = Map<TKey, TValue>.deep;
            while (self.used[at])
            {
                const k = self._keys[at];
                if (comparer == null ? k == key || deep && k.equals(key) : comparer.equals(k, key))
                {
                    self._values[at] = value;
                    return;
                }
                at = (at + 1) & (self._keys.length - 1);
            }
            self.before[at] = self.last;
            self.after[at] = -1;
            if (self.last < 0) { self.first = at; } else { self.after[self.last] = at; }
            self.last = at;
            self.used[at] = true;
            self._keys[at] = key;
            self._values[at] = value;
            self._count = self._count + 1;
        }

        /** The value of a key: `map[key]`, `map[key] = value`. */
        public self[key: TKey]: TValue
        {
            public get { return self.get(key); }
            public set { self.set(key, value); }
        }

        /**
         * Takes a key and its value out.
         *
         * @param key The key.
         * @returns Whether it was there.
         */
        public function removeKey(key: TKey): bool
        {
            const at = self.find(key);
            if (at < 0) { return false; }
            self._count = self._count - 1;
            if (self.before[at] < 0) { self.first = self.after[at]; } else { self.after[self.before[at]] = self.after[at]; }
            if (self.after[at] < 0) { self.last = self.before[at]; } else { self.before[self.after[at]] = self.before[at]; }

            // The hole closed by moving back what the run after it carried (a probe stops at the first
            // empty slot, so a hole would hide them) - in place, nothing made: an entry moves into the
            // hole when the slot it wants is not between the hole and where it sits
            const mask = self._keys.length - 1;
            let hole = at;
            let next = (at + 1) & mask;
            while (self.used[next])
            {
                const wants = self.slot(self._keys[next]);
                const between = hole <= next ? (wants > hole && wants <= next) : (wants > hole || wants <= next);
                if (!between)
                {
                    self._keys[hole] = self._keys[next];
                    self._values[hole] = self._values[next];
                    self.before[hole] = self.before[next];
                    self.after[hole] = self.after[next];
                    if (self.before[hole] < 0) { self.first = hole; } else { self.after[self.before[hole]] = hole; }
                    if (self.after[hole] < 0) { self.last = hole; } else { self.before[self.after[hole]] = hole; }
                    hole = next;
                }
                next = (next + 1) & mask;
            }

            // What the last hole held let go, so a removed value is not kept alive
            let noKey: TKey;
            let noValue: TValue;
            self.used[hole] = false;
            self._keys[hole] = noKey;
            self._values[hole] = noValue;
            return true;
        }

        /**
         * The entry, not the value: a map is a collection of its entries, which is what makes one
         * walkable by the same `foreach` a list uses.
         *
         * @param entry The entry; only its key counts.
         * @returns Whether it was there.
         */
        public function remove(entry: KeyValue<TKey, TValue>): bool { return self.removeKey(entry.key); }

        /**
         * Adds an entry (its key given its value).
         *
         * @param entry The entry.
         */
        public function add(entry: KeyValue<TKey, TValue>) { self.set(entry.key, entry.value); }

        /**
         * @param entry An entry; only its key counts.
         * @returns Whether the key is there.
         */
        public function contains(entry: KeyValue<TKey, TValue>): bool { return self.has(entry.key); }

        /** Takes everything out. */
        public function clear()
        {
            for (let i = 0; i < self.used.length; i = i + 1) { self.used[i] = false; }
            self._count = 0;
            self.first = -1;
            self.last = -1;
        }

        /**
         * A copy in insertion order, so writing to the map while walking the result cannot go wrong.
         * Every value, in the same order `Keys` gives their keys.
         *
         * @returns The values.
         */
        public function values(): IReadOnlyList<TValue>
        {
            const found = new List<TValue>();
            for (let i = self.first; i >= 0; i = self.after[i])
            {
                if (self.used[i]) { found.add(self._values[i]); }
            }
            return found;
        }

        /**
         * The value, or the fallback when there is none. `get` throws because a missing key is usually
         * a mistake; this is for the times it is not, and it saves the `has` then `get` that looks the
         * key up twice.
         *
         * @param key The key.
         * @param fallback What is given back when it is not there.
         * @returns Its value, or the fallback.
         */
        public function getOr(key: TKey, fallback: TValue): TValue
        {
            const at = self.find(key);
            if (at < 0) { return fallback; }
            return self._values[at];
        }

        /**
         * One lookup that answers both questions. `found` is written either way, so a caller that
         * ignores the result still gets a defined value.
         *
         * @param key The key.
         * @param found Gets its value, or the fallback.
         * @param fallback What `found` gets when it is not there.
         * @returns Whether it was there.
         */
        public function tryGet(key: TKey, out found: TValue, fallback: TValue): bool
        {
            const at = self.find(key);
            if (at < 0) { found = fallback; return false; }
            found = self._values[at];
            return true;
        }

        /**
         * @returns Whether it has nothing.
         */
        public function isEmpty(): bool { return self._count == 0; }

        /**
         * @returns The keys, in the order they were added (a copy).
         */
        public function keys(): IReadOnlyList<TKey>
        {
            const found = new List<TKey>();
            for (let i = self.first; i >= 0; i = self.after[i])
            {
                if (self.used[i]) { found.add(self._keys[i]); }
            }
            return found;
        }

        /**
         * @returns A cursor over its entries: what `foreach` walks.
         */
        public function getIterator(): Iterator<KeyValue<TKey, TValue>>
        {
            const entries = new List<KeyValue<TKey, TValue>>();
            for (let i = self.first; i >= 0; i = self.after[i])
            {
                if (self.used[i])
                {
                    let entry: KeyValue<TKey, TValue>;
                    entry.key = self._keys[i];
                    entry.value = self._values[i];
                    entries.add(entry);
                }
            }
            return entries.getIterator();
        }

        // The table is a power of two - eight, doubling - so the mask IS the modulo, and a modulo is a
        // divide: the most expensive integer instruction there is, on the path every lookup takes.
        //
        // It settles the sign at the same time, which is why the negation this used to do is gone.
        private function slot(key: TKey): int
        {
            // Mixed first: keys in a row (ids, tokens) would otherwise sit in one long run, and every
            // probe and every removal would walk all of it
            const comparer = self.comparer;
            let h = comparer == null ? key.getHashCode() : comparer.getHashCode(key);
            h = (h ^ (h >>> 16)) * -2048144789;
            h = h ^ (h >>> 13);
            return h & (self._keys.length - 1);
        }

        // The same key: the same value, or (`deep`) a key whose own `equals` says so (a class keyed by what it holds, not
        // by which object it is)
        // Whether a key's own `equals` is asked after `==`: not for text, numbers and flags, where `==` already
        // compares what they hold; decided once for each key type
        private static deep: bool = !Map<TKey, TValue>.plain(typeof(TKey));

        private static function plain(t: Type): bool
        {
            return t == typeof(string) || t == typeof(int) || t == typeof(long) || t == typeof(double) || t == typeof(float)
                || t == typeof(char) || t == typeof(byte) || t == typeof(bool);
        }

        private function find(key: TKey): int
        {
            // `slot`, written out: this is the path every lookup takes
            const comparer = self.comparer;
            let h = comparer == null ? key.getHashCode() : comparer.getHashCode(key);
            h = (h ^ (h >>> 16)) * -2048144789;
            h = h ^ (h >>> 13);
            let at = h & (self._keys.length - 1);
            let walked = 0;
            const deep = Map<TKey, TValue>.deep;
            while (self.used[at] && walked < self._keys.length)
            {
                const k = self._keys[at];
                if (comparer == null ? k == key || deep && k.equals(key) : comparer.equals(k, key)) { return at; }
                at = (at + 1) & (self._keys.length - 1);
                walked = walked + 1;
            }
            return 0 - 1;
        }

        private function grow()
        {
            const oldKeys = self._keys;
            const oldValues = self._values;
            const oldAfter = self.after;
            const oldFirst = self.first;
            const size = oldKeys.length * 2;

            self._keys = new TKey[size];
            self._values = new TValue[size];
            self.used = new bool[size];
            self.before = new int[size];
            self.after = new int[size];
            self.first = -1;
            self.last = -1;
            self._count = 0;

            for (let i = oldFirst; i >= 0; i = oldAfter[i])
            {
                self.set(oldKeys[i], oldValues[i]);
            }
        }
    }
}
