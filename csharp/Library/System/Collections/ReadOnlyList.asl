module System.Collections
{
    import { Func, Action } from System;

    /**
     * A list nobody can change through it, over one somebody can.
     *
     * A list nobody can add to, over one somebody can. It holds the same storage rather than a copy, so
     * handing one out costs an object and no walking - which is how a type exposes state without giving
     * it away.
     */
    public class ReadOnlyList<T> implements IReadOnlyList<T>
    {
        private items: IReadOnlyList<T>;

        /**
         * @param items The list it shows.
         */
        public ReadOnlyList(items: IReadOnlyList<T>) { self.items = items; }

        /**
         * @returns How many items it holds.
         */
        public function count(): int { return self.items.count(); }

        /**
         * The item at an index (an error past either end).
         *
         * @param index From 0.
         * @returns The item.
         */
        public function get(index: int): T { return self.items.get(index); }

        /**
         * @param value An item.
         * @returns Whether an equal one is in it.
         */
        public function contains(value: T): bool { return self.items.contains(value); }

        /**
         * @param value An item.
         * @returns Where the first equal one is, or -1.
         */
        public function indexOf(value: T): int { return self.items.indexOf(value); }

        /**
         * @returns A cursor at the start: what `foreach` walks.
         */
        public function getIterator(): Iterator<T> { return self.items.getIterator(); }

        /**
         * @returns The last item (an error when empty).
         */
        public function last(): T { return self.toList().last(); }

        /**
         * @returns The first item (an error when empty).
         */
        public function first(): T { return self.toList().first(); }

        /**
         * @param test Whether an item is the one.
         * @returns Its index, or -1.
         */
        public function findIndex(test: Func<T, bool>): int { return self.toList().findIndex(test); }

        /**
         * @param test Whether an item is the one.
         * @param fallback What is given back when none is.
         * @returns The first item the test accepts.
         */
        public function find(test: Func<T, bool>, fallback: T): T { return self.toList().find(test, fallback); }

        /**
         * @param start From where.
         * @param count How many (past the end: what is there).
         * @returns A new list.
         */
        public function slice(start: int, count: int): List<T> { return self.toList().slice(start, count); }

        /**
         * The items a test accepts, as a new list.
         *
         * @param keep Whether to keep an item.
         * @returns The new list.
         * @example
         * const alive = mobs.where(m => m.health > 0);
         */
        public function where(keep: Func<T, bool>): List<T> { return self.toList().where(keep); }

        /**
         * Each item changed into something else, as a new list.
         *
         * @param change Makes what an item becomes.
         * @returns The new list.
         */
        public function select<R>(change: Func<T, R>): List<R> { return self.toList().select(change); }

        /**
         * @param change Makes what an item becomes, from it and its index.
         * @returns The new list.
         */
        public function select<R>(change: Func<T, int, R>): List<R> { return self.toList().select(change); }

        /**
         * @returns Whether it holds anything.
         */
        public function some(): bool { return self.toList().some(); }

        /**
         * @param test A test.
         * @returns Whether any item passes it.
         */
        public function some(test: Func<T, bool>): bool { return self.toList().some(test); }

        /**
         * @param test A test.
         * @returns Whether every item passes it.
         */
        public function all(test: Func<T, bool>): bool { return self.toList().all(test); }

        /**
         * @param test A test.
         * @returns How many items pass it.
         */
        public function count(test: Func<T, bool>): int { return self.toList().count(test); }

        /**
         * @param pick A whole number of each item.
         * @returns Their sum.
         */
        public function sum(pick: Func<T, int>): int { return self.toList().sum(pick); }

        /**
         * @param pick A long of each item.
         * @returns Their sum.
         */
        public function sum(pick: Func<T, long>): long { return self.toList().sum(pick); }

        /**
         * @param pick A number of each item.
         * @returns Their sum.
         */
        public function sum(pick: Func<T, double>): double { return self.toList().sum(pick); }

        /**
         * @param pick A number of each item.
         * @returns Their average (0 when empty).
         */
        public function average(pick: Func<T, double>): double { return self.toList().average(pick); }

        /**
         * The item with the least key.
         *
         * @param key A number of each item.
         * @returns The item (an error when empty).
         */
        public function minBy(key: Func<T, double>): T { return self.toList().minBy(key); }

        /**
         * The item with the greatest key.
         *
         * @param key A number of each item.
         * @returns The item (an error when empty).
         */
        public function maxBy(key: Func<T, double>): T { return self.toList().maxBy(key); }

        /**
         * @param test A test.
         * @returns The first item that passes it (an error when none does).
         */
        public function first(test: Func<T, bool>): T { return self.toList().first(test); }

        /**
         * @param test A test.
         * @returns The first item that passes it, or the type's default (null, 0).
         */
        public function firstOrDefault(test: Func<T, bool>): T { return self.toList().firstOrDefault(test); }

        /**
         * @param key A number of each item.
         * @returns A sorted copy, least first.
         */
        public function orderBy(key: Func<T, double>): List<T> { return self.toList().orderBy(key); }

        /**
         * A sorted copy by a key, greatest first (stable).
         *
         * @param key A number of each item.
         * @returns The copy.
         */
        public function orderByDescending(key: Func<T, double>): List<T> { return self.toList().orderByDescending(key); }

        /**
         * @param count How many.
         * @returns The first items, as a new list.
         */
        public function take(count: int): List<T> { return self.toList().take(count); }

        /**
         * @param count How many.
         * @returns The items after the first ones, as a new list.
         */
        public function skip(count: int): List<T> { return self.toList().skip(count); }

        /**
         * @returns A copy, as a List.
         */
        public function toList(): List<T>
        {
            const made = new List<T>(self.count());
            for (let i = 0; i < self.count(); i++) { made.add(self.get(i)); }
            return made;
        }

        /**
         * Calls a function with each item, in order.
         *
         * @param act What is done with an item.
         */
        public function forEach(act: Action<T>) { self.toList().forEach(act); }

        /**
         * @returns The items as an array.
         */
        public function toArray(): T[] { return self.toList().toArray(); }

        /** The item at an index: `list[0]`, `list[0] = x`. */
        public self[index: int]: T { public get { return self.items.get(index); } }
    }
}
