module System.Collections
{
    import { Func, Action } from System;

    /**
     * A list that grows: items in order, read and written by index.
     *
     * A growing array. Capacity doubles, because growing by a constant makes appending N items cost N
     * squared - and four to start, because most lists are short.
     *
     * @example
     * const names = new List<string>();
     * names.add("Ana");
     * names[0];                         // "Ana"
     * names.where(n => n.length > 2).map(n => n.toUpper());
     */
    public class List<T> implements IList<T>, ICollection<T>
    {
        private items: T[];
        private _count: int;

        /** An empty list. */
        public List() { self.items = new T[4]; self._count = 0; }

        /**
         * An empty list with room for this many before it grows.
         *
         * @param capacity How many.
         */
        public List(capacity: int) { self.items = new T[capacity < 4 ? 4 : capacity]; self._count = 0; }



        /**
         * @returns How many items it holds.
         */
        public function count(): int { return self._count; }

        /**
         * The item at an index (an error past either end).
         *
         * @param index From 0.
         * @returns The item.
         */
        public function get(index: int): T
        {
            if (index < 0 || index >= self._count) { List<T>.outside(index, self._count); }
            return self.items[index];
        }

        /**
         * Replaces the item at an index (an error past either end).
         *
         * @param index From 0.
         * @param value The new item.
         */
        public function set(index: int, value: T)
        {
            if (index < 0 || index >= self._count) { List<T>.outside(index, self._count); }
            self.items[index] = value;
        }

        // The throws, each in a function that does nothing else: what keeps Get, Set and the rest small
        // enough to run as plain code.
        private static function outside(index: int, count: int)
        {
            throw new IndexOutOfRange("index " + index + " is outside a list of " + count);
        }

        private static function empty(end: string)
        {
            throw new OutOfRangeException("an empty list has no " + end + " element");
        }

        /** The item at an index: `list[0]`, `list[0] = x`. */
        public self[index: int]: T
        {
            public get { return self.get(index); }
            public set { self.set(index, value); }
        }

        /**
         * Adds an item at the end.
         *
         * @param value The item.
         */
        public function add(value: T)
        {
            if (self._count == self.items.length) { self.reserve(self._count + 1); }
            self.items[self._count] = value;
            self._count = self._count + 1;
        }

        /**
         * Puts an item at an index, moving those after it along.
         *
         * @param index From 0 to count.
         * @param value The item.
         */
        public function insert(index: int, value: T)
        {
            if (index < 0 || index > self._count)
            {
                throw new IndexOutOfRange("cannot insert at " + index + " in a list of " + self._count);
            }
            self.reserve(self._count + 1);
            let at = self._count;
            while (at > index)
            {
                self.items[at] = self.items[at - 1];
                at = at - 1;
            }
            self.items[index] = value;
            self._count = self._count + 1;
        }

        /**
         * Takes out the item at an index, moving those after it back.
         *
         * @param index From 0.
         */
        public function removeAt(index: int)
        {
            if (index < 0 || index >= self._count) { List<T>.outside(index, self._count); }
            let at = index;
            while (at < self._count - 1)
            {
                self.items[at] = self.items[at + 1];
                at = at + 1;
            }
            self._count = self._count - 1;
        }

        /**
         * Takes out the first item equal to this one.
         *
         * @param value The item.
         * @returns Whether there was one.
         */
        public function remove(value: T): bool
        {
            const at = self.indexOf(value);
            if (at < 0) { return false; }
            self.removeAt(at);
            return true;
        }

        /** Takes everything out. */
        public function clear() { self._count = 0; }

        // Equal as `==` says, or (`deep`) as the item's own `equals` does (a struct or class that says what equal is)
        // Whether an item's own `equals` is asked after `==`: not for text, numbers and flags, where `==` already
        // compares what they hold; decided once for each item type
        private static deep: bool = !List<T>.plain(typeof(T));

        private static function plain(t: Type): bool
        {
            return t == typeof(string) || t == typeof(int) || t == typeof(long) || t == typeof(double) || t == typeof(float)
                || t == typeof(char) || t == typeof(byte) || t == typeof(bool);
        }

        /**
         * @param value An item.
         * @returns Where the first equal one is, or -1.
         */
        public function indexOf(value: T): int
        {
            const deep = List<T>.deep;
            for (let i = 0; i < self._count; i = i + 1)
            {
                const item = self.items[i];
                if (item == value || deep && item != null && item.equals(value)) { return i; }
            }
            return 0 - 1;
        }

        /**
         * @param value An item.
         * @returns Whether an equal one is in it.
         */
        public function contains(value: T): bool { return self.indexOf(value) >= 0; }

        /**
         * @returns A cursor at the start: what `foreach` walks.
         */
        public function getIterator(): Iterator<T> { return new ListIterator<T>(self); }

        // ---- the rest of what a list is asked to do -----------------------------------------------

        /** How two items compare: negative if `a` comes first, positive if `b` does, 0 if either may. */
        public type Ordering<TItem> = (a: TItem, b: TItem) => int;

        /**
         * @returns The last item (an error when empty).
         */
        public function last(): T
        {
            if (self._count == 0) { List<T>.empty("last"); }
            return self.items[self._count - 1];
        }

        /**
         * @returns The first item (an error when empty).
         */
        public function first(): T
        {
            if (self._count == 0) { List<T>.empty("first"); }
            return self.items[0];
        }

        /**
         * @returns Whether it holds nothing.
         */
        public function isEmpty(): bool { return self._count == 0; }

        /**
         * Adds every item of another list at the end.
         *
         * @param other The list.
         */
        public function addRange(other: IReadOnlyList<T>)
        {
            for (let i = 0; i < other.count(); i++) { self.add(other.get(i)); }
        }

        /**
         * @param value An item.
         * @returns Where the last equal one is, or -1.
         */
        public function lastIndexOf(value: T): int
        {
            const deep = List<T>.deep;
            for (let i = self._count - 1; i >= 0; i--)
            {
                const item = self.items[i];
                if (item == value || deep && item != null && item.equals(value)) { return i; }
            }
            return 0 - 1;
        }

        /**
         * The first element the test accepts, and where it was. `findIndex` answers -1 when nothing
         * matches; `find` needs a fallback, because there is no value of `T` that means "no answer".
         *
         * @param test Whether an item is the one.
         * @returns Its index, or -1.
         */
        public function findIndex(test: Func<T, bool>): int
        {
            for (let i = 0; i < self._count; i++)
            {
                if (test(self.items[i])) { return i; }
            }
            return 0 - 1;
        }

        /**
         * @param test Whether an item is the one.
         * @param fallback What is given back when none is.
         * @returns The first item the test accepts.
         */
        public function find(test: Func<T, bool>, fallback: T): T
        {
            const at = self.findIndex(test);
            if (at < 0) { return fallback; }
            return self.items[at];
        }

        /** Reversed where it lies, rather than copied - this is the list, not a view of it. */
        public function reverse()
        {
            let low = 0;
            let high = self._count - 1;
            while (low < high)
            {
                const held = self.items[low];
                self.items[low] = self.items[high];
                self.items[high] = held;
                low++;
                high--;
            }
        }

        /**
         * Sorts it in place, in the items' own order: numbers by value, text by its characters, a class by its own
         * compareTo. Stable: equal items keep their order.
         *
         * A merge sort, so equal elements keep the order they were in - which is what lets a list be
         * sorted by one key and then another without the first sort being undone.
         * In the elements' own order: numbers by value, strings by their characters, a class by its
         * own CompareTo.
         */
        public function sort()
        {
            if (self._count < 2 || Sorting.sortItems(self.items, self._count)) { return; }
            self.sortBy(null);
        }

        /**
         * Sorts it in place by an ordering. Stable: equal items keep their order.
         *
         * @param order Negative if `a` comes first, positive if `b` does.
         * @example
         * players.sort((a, b) => b.score - a.score);
         */
        public function sort(order: Ordering<T>)
        {
            if (self._count > 1) { self.sortBy(order); }
        }

        /**
         * Sorts it in place by a comparer. Stable: equal items keep their order.
         *
         * @param comparer Its `compare(left, right)`: negative if `left` comes first, positive if `right` does.
         */
        public function sort(comparer: IComparer<T>)
        {
            self.sort((left, right) => comparer.compare(left, right));
        }

        private function sortBy(order: Ordering<T>)
        {
            const copy = new T[self._count];
            self.copyInto(copy);
            self.sortRange(order, copy, self.items, 0, self._count - 1);
        }

        // `from` and `into` hold the same items between low and high; those of `into` end sorted. The two change places at
        // each halving, so what is merged is never copied back
        private function sortRange(order: Ordering<T>, from: T[], into: T[], low: int, high: int)
        {
            if (high - low < 6)
            {
                for (let i = low + 1; i <= high; i++)
                {
                    const item = into[i];
                    let at = i;
                    while (at > low && (order == null ? into[at - 1].compareTo(item) : order(into[at - 1], item)) > 0)
                    {
                        into[at] = into[at - 1];
                        at--;
                    }
                    into[at] = item;
                }
                return;
            }

            const mid = low + (high - low) / 2;
            self.sortRange(order, into, from, low, mid);
            self.sortRange(order, into, from, mid + 1, high);

            let left = low;
            let right = mid + 1;
            let at = low;

            // Halves already in order (a list sorted before, or nearly) are only copied
            let compared = order == null ? from[mid].compareTo(from[right]) : order(from[mid], from[right]);
            if (compared > 0)
            {
                while (left <= mid && right <= high)
                {
                    // `<= 0` and not `< 0`: on a tie the left element goes first, which is what makes it stable.
                    // No ordering: the elements' own
                    compared = order == null ? from[left].compareTo(from[right]) : order(from[left], from[right]);
                    if (compared <= 0) { into[at] = from[left]; left++; }
                    else { into[at] = from[right]; right++; }
                    at++;
                }
            }
            while (left <= mid) { into[at] = from[left]; left++; at++; }
            while (right <= high) { into[at] = from[right]; right++; at++; }
        }

        /**
         * A copy of part of it. `count` past the end is not an error - it takes what is there, which is
         * what makes paging through a list not need a bounds check at every call site.
         *
         * @param start From where.
         * @param count How many (past the end: what is there).
         * @returns A new list.
         */
        public function slice(start: int, count: int): List<T>
        {
            const made = new List<T>();
            if (start < 0) { start = 0; }
            for (let i = start; i < self._count && i < start + count; i++) { made.add(self.items[i]); }
            return made;
        }

        // ---- queries: `xs.where(x => x > 1).select(x => x * 10).sum(x => x)` -------

        /**
         * The items a test accepts, as a new list.
         *
         * @param keep Whether to keep an item.
         * @returns The new list.
         * @example
         * const alive = mobs.where(m => m.health > 0);
         */
        public function where(keep: Func<T, bool>): List<T>
        {
            const made = new List<T>();
            for (let i = 0; i < self._count; i++) { if (keep(self.items[i])) { made.add(self.items[i]); } }
            return made;
        }

        /**
         * Each item changed into something else, as a new list.
         *
         * @param change Makes what an item becomes.
         * @returns The new list.
         */
        public function select<R>(change: Func<T, R>): List<R>
        {
            const made = new List<R>(self._count);
            for (let i = 0; i < self._count; i++) { made.add(change(self.items[i])); }
            return made;
        }

        /**
         * With each element's index too: `items.select((item, i) => <Slot index={i} item={item} />)`
         *
         * @param change Makes what an item becomes, from it and its index.
         * @returns The new list.
         */
        public function select<R>(change: Func<T, int, R>): List<R>
        {
            const made = new List<R>(self._count);
            for (let i = 0; i < self._count; i++) { made.add(change(self.items[i], i)); }
            return made;
        }

        /**
         * Each item changed into something else, as a new list (`select`'s TypeScript name).
         *
         * @param change Makes what an item becomes.
         * @returns The new list.
         * @example
         * items.map(item => <Row key={item.id} item={item} />)
         */
        public function map<R>(change: Func<T, R>): List<R> { return self.select(change); }

        /**
         * Each item and its index changed into something else, as a new list.
         *
         * @param change Makes what an item becomes, from it and its index.
         * @returns The new list.
         */
        public function map<R>(change: Func<T, int, R>): List<R> { return self.select(change); }

        /**
         * The items a test accepts, as a new list (`where`'s TypeScript name).
         *
         * @param keep Whether to keep an item.
         * @returns The new list.
         */
        public function filter(keep: Func<T, bool>): List<T> { return self.where(keep); }

        /**
         * The items a test accepts, from each item and its index.
         *
         * @param keep Whether to keep an item.
         * @returns The new list.
         */
        public function filter(keep: Func<T, int, bool>): List<T>
        {
            const made = new List<T>();
            for (let i = 0; i < self._count; i++) { if (keep(self.items[i], i)) { made.add(self.items[i]); } }
            return made;
        }

        /**
         * @param test A test.
         * @returns Whether every item passes it (true when empty).
         */
        public function every(test: Func<T, bool>): bool { return self.all(test); }

        /**
         * @param value An item.
         * @returns Whether an equal one is in it.
         */
        public function includes(value: T): bool { return self.indexOf(value) >= 0; }

        /**
         * Folds the items into one value, first to last.
         *
         * @param step The value so far and an item, to the next value.
         * @param initial The value to start from.
         * @returns The value.
         * @example
         * const total = prices.reduce((sum, p) => sum + p, 0);
         */
        public function reduce<R>(step: Func<R, T, R>, initial: R): R
        {
            let made = initial;
            for (let i = 0; i < self._count; i++) { made = step(made, self.items[i]); }
            return made;
        }

        /**
         * The items as text, between separators.
         *
         * @param separator What goes between (",").
         * @returns The text.
         */
        public function join(separator = ","): string { return string.join(separator, self.toArray()); }

        /**
         * @returns Whether it holds anything.
         */
        public function some(): bool { return self._count > 0; }

        /**
         * @param test A test.
         * @returns Whether any item passes it.
         */
        public function some(test: Func<T, bool>): bool
        {
            for (let i = 0; i < self._count; i++) { if (test(self.items[i])) { return true; } }
            return false;
        }

        /**
         * @param test A test.
         * @returns Whether every item passes it.
         */
        public function all(test: Func<T, bool>): bool
        {
            for (let i = 0; i < self._count; i++) { if (!test(self.items[i])) { return false; } }
            return true;
        }

        /**
         * @param test A test.
         * @returns How many items pass it.
         */
        public function count(test: Func<T, bool>): int
        {
            let found = 0;
            for (let i = 0; i < self._count; i++) { if (test(self.items[i])) { found++; } }
            return found;
        }

        /**
         * @param pick A whole number of each item.
         * @returns Their sum.
         */
        public function sum(pick: Func<T, int>): int
        {
            let total = 0;
            for (let i = 0; i < self._count; i++) { total += pick(self.items[i]); }
            return total;
        }

        /**
         * @param pick A long of each item.
         * @returns Their sum.
         */
        public function sum(pick: Func<T, long>): long
        {
            let total = 0L;
            for (let i = 0; i < self._count; i++) { total += pick(self.items[i]); }
            return total;
        }

        /**
         * @param pick A number of each item.
         * @returns Their sum.
         */
        public function sum(pick: Func<T, double>): double
        {
            let total = 0.0;
            for (let i = 0; i < self._count; i++) { total += pick(self.items[i]); }
            return total;
        }

        /**
         * @param pick A number of each item.
         * @returns Their average (0 when empty).
         */
        public function average(pick: Func<T, double>): double
        {
            if (self._count == 0) { List<T>.empty("average"); }
            return self.sum(pick) / self._count;
        }

        /**
         * The item with the least key.
         *
         * @param key A number of each item.
         * @returns The item (an error when empty).
         */
        public function minBy(key: Func<T, double>): T
        {
            if (self._count == 0) { List<T>.empty("least"); }
            let best = self.items[0];
            let bestKey = key(best);
            for (let i = 1; i < self._count; i++) { const k = key(self.items[i]); if (k < bestKey) { best = self.items[i]; bestKey = k; } }
            return best;
        }

        /**
         * The item with the greatest key.
         *
         * @param key A number of each item.
         * @returns The item (an error when empty).
         */
        public function maxBy(key: Func<T, double>): T
        {
            if (self._count == 0) { List<T>.empty("greatest"); }
            let best = self.items[0];
            let bestKey = key(best);
            for (let i = 1; i < self._count; i++) { const k = key(self.items[i]); if (k > bestKey) { best = self.items[i]; bestKey = k; } }
            return best;
        }

        /**
         * @param test A test.
         * @returns The first item that passes it (an error when none does).
         */
        public function first(test: Func<T, bool>): T
        {
            for (let i = 0; i < self._count; i++) { if (test(self.items[i])) { return self.items[i]; } }
            throw new InvalidOperationException("no element matches");
        }

        /**
         * @param test A test.
         * @returns The first item that passes it, or the type's default (null, 0).
         */
        public function firstOrDefault(test: Func<T, bool>): T
        {
            for (let i = 0; i < self._count; i++) { if (test(self.items[i])) { return self.items[i]; } }
            let nothing: T;
            return nothing;
        }

        /**
         * A sorted copy, by a key: numbers by value (stable, so ties keep their order).
         *
         * @param key A number of each item.
         * @returns A sorted copy, least first.
         */
        public function orderBy(key: Func<T, double>): List<T>
        {
            // Each item is asked for its key once, and the keys sorted
            const keys = new double[self._count];
            for (let i = 0; i < keys.length; i++) { keys[i] = key(self.items[i]); }
            const order = Sorting.orderOf(keys, false);
            const made = new List<T>(order.length);
            for (let i = 0; i < order.length; i++) { made.add(self.items[order[i]]); }
            return made;
        }

        /**
         * A sorted copy by a key, greatest first (stable).
         *
         * @param key A number of each item.
         * @returns The copy.
         */
        public function orderByDescending(key: Func<T, double>): List<T>
        {
            // Each item is asked for its key once, and the keys sorted
            const keys = new double[self._count];
            for (let i = 0; i < keys.length; i++) { keys[i] = key(self.items[i]); }
            const order = Sorting.orderOf(keys, true);
            const made = new List<T>(order.length);
            for (let i = 0; i < order.length; i++) { made.add(self.items[order[i]]); }
            return made;
        }

        /**
         * @param count How many.
         * @returns The first items, as a new list.
         */
        public function take(count: int): List<T> { return self.slice(0, count); }

        /**
         * @param count How many.
         * @returns The items after the first ones, as a new list.
         */
        public function skip(count: int): List<T> { return self.slice(count, self._count); }

        /**
         * @returns A copy, as a List.
         */
        public function toList(): List<T> { return self.slice(0, self._count); }

        /**
         * Calls a function with each item, in order.
         *
         * @param act What is done with an item.
         */
        public function forEach(act: Action<T>)
        {
            for (let i = 0; i < self._count; i++) { act(self.items[i]); }
        }

        /**
         * @returns The items as an array.
         */
        public function toArray(): T[]
        {
            const made = new T[self._count];
            self.copyInto(made);
            return made;
        }

        private function reserve(wanted: int)
        {
            if (wanted <= self.items.length) { return; }
            let size = self.items.length * 2;
            while (size < wanted) { size = size * 2; }
            const grown = new T[size];
            self.copyInto(grown);
            self.items = grown;
        }

        private function copyInto(to: T[])
        {
            if (Copying.copyItems(self.items, to, self._count)) { return; }
            for (let i = 0; i < self._count; i++) { to[i] = self.items[i]; }
        }
    }

    // Sorting what needs no script to compare, done natively
    internal static class Sorting
    {
        // Sorts the first items of an array of numbers or text in their own order; false, and nothing done, for any other
        public extern static function sortItems(items, count: int): bool;

        // The indexes of the items these are the keys of, in their order (equal ones as they are)
        public extern static function orderOf(keys: double[], descending: bool): int[];
    }

    // Copying items at once, done natively
    internal static class Copying
    {
        // Copies the first items of an array into another of the same kind; false, and nothing done, for structs, which
        // are each copied as their own
        public extern static function copyItems(from, into, count: int): bool;
    }

    /** A cursor, and its own object - so two loops over one list do not share a position. */
    public class ListIterator<T> implements Iterator<T>
    {
        private list: IReadOnlyList<T>;
        private at: int;

        /**
         * @param list The list.
         */
        public ListIterator(list: IReadOnlyList<T>) { self.list = list; self.at = 0 - 1; }

        /**
         * @returns Whether there is another item.
         */
        public function next(): bool
        {
            self.at = self.at + 1;
            return self.at < self.list.count();
        }

        /**
         * @returns The item where it is.
         */
        public function current(): T { return self.list.get(self.at); }
    }
}
