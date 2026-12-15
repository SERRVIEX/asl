module System
{
    import { List, Iterable } from System.Collections;

    /**
     * What an array can do, as in TypeScript: `[1, 2, 3].map(x => x * 2)`. Called as the array's own methods.
     *
     * What an array can do, as in TypeScript: `[1, 2, 3].map(x => x * 2)`, `names.filter(n => n.length > 3)`,
     * `items.reduce((sum, item) => sum + item.price, 0)`. The compiler calls these for a method asked of an
     * array: `items.map(f)` is `Arrays.map(items, f)`. The callbacks take the element, or the element and its index.
     * Those that make a new array leave the one they were called on as it was; `reverse`, `sort` and `fill` change it
     * where it lies and give it back.
     */
    public static class Arrays
    {
        /**
         * Each element changed into something else, as a new array.
         *
         * @param array The array.
         * @param change Makes what an element becomes.
         * @returns The new array.
         * @example
         * [1, 2, 3].map(x => x * 2)   // [2, 4, 6]
         */
        public static function map<T, R>(array: T[], change: Func<T, R>): R[]
        {
            const made = new R[array.length];
            for (let i = 0; i < array.length; i++) { made[i] = change(array[i]); }
            return made;
        }

        /**
         * Each element and its index changed into something else.
         *
         * @param array The array.
         * @param change Makes what an element becomes, from it and its index.
         * @returns The new array.
         */
        public static function map<T, R>(array: T[], change: Func<T, int, R>): R[]
        {
            const made = new R[array.length];
            for (let i = 0; i < array.length; i++) { made[i] = change(array[i], i); }
            return made;
        }

        /**
         * The elements a test keeps, as a new array.
         *
         * @param array The array.
         * @param keep Whether to keep one.
         * @returns The new array.
         */
        public static function filter<T>(array: T[], keep: Func<T, bool>): T[]
        {
            const kept = new List<T>(array.length);
            for (let i = 0; i < array.length; i++) { if (keep(array[i])) { kept.add(array[i]); } }
            return kept.toArray();
        }

        /**
         * The elements a test keeps, from each and its index.
         *
         * @param array The array.
         * @param keep Whether to keep one.
         * @returns The new array.
         */
        public static function filter<T>(array: T[], keep: Func<T, int, bool>): T[]
        {
            const kept = new List<T>(array.length);
            for (let i = 0; i < array.length; i++) { if (keep(array[i], i)) { kept.add(array[i]); } }
            return kept.toArray();
        }

        /**
         * Calls a function with each element.
         *
         * @param array The array.
         * @param act What is done with one.
         */
        public static function forEach<T>(array: T[], act: Action<T>)
        {
            for (let i = 0; i < array.length; i++) { act(array[i]); }
        }

        /**
         * Calls a function with each element and its index.
         *
         * @param array The array.
         * @param act What is done with one.
         */
        public static function forEach<T>(array: T[], act: Action<T, int>)
        {
            for (let i = 0; i < array.length; i++) { act(array[i], i); }
        }

        /**
         * Each element changed into an array, all of them in one.
         *
         * @param array The array.
         * @param change Makes an element's array.
         * @returns The new array.
         */
        public static function flatMap<T, R>(array: T[], change: Func<T, R[]>): R[]
        {
            const made = new List<R>(array.length);
            for (let i = 0; i < array.length; i++)
            {
                const part = change(array[i]);
                for (let j = 0; j < part.length; j++) { made.add(part[j]); }
            }
            return made.toArray();
        }

        /**
         * From the first element on, each step given what the last one made: `prices.reduce((sum, p) => sum + p, 0)`
         *
         * @param array The array.
         * @param step The value so far and an element, to the next value.
         * @param initial The value to start from.
         * @returns The value.
         */
        public static function reduce<T, R>(array: T[], step: Func<R, T, R>, initial: R): R
        {
            let made = initial;
            for (let i = 0; i < array.length; i++) { made = step(made, array[i]); }
            return made;
        }

        /**
         * Folds the elements into one value, each step given its index too.
         *
         * @param array The array.
         * @param step The value so far, an element and its index, to the next value.
         * @param initial The value to start from.
         * @returns The value.
         */
        public static function reduce<T, R>(array: T[], step: Func<R, T, int, R>, initial: R): R
        {
            let made = initial;
            for (let i = 0; i < array.length; i++) { made = step(made, array[i], i); }
            return made;
        }

        /**
         * With no first value: the first element is it (an empty array has none to give).
         *
         * @param array The array.
         * @param step The value so far and an element, to the next.
         * @returns The value.
         */
        public static function reduce<T>(array: T[], step: Func<T, T, T>): T
        {
            if (array.length == 0) { throw new InvalidOperationException("Reduce of empty array with no initial value"); }
            let made = array[0];
            for (let i = 1; i < array.length; i++) { made = step(made, array[i]); }
            return made;
        }

        /**
         * The first element that matches, or null.
         *
         * @param array The array.
         * @param test Whether it is the one.
         * @returns The element, or null.
         */
        public static function find<T>(array: T[], test: Func<T, bool>): T?
        {
            for (let i = 0; i < array.length; i++) { if (test(array[i])) { return array[i]; } }
            return null;
        }

        /**
         * The last element that matches, or null.
         *
         * @param array The array.
         * @param test Whether it is the one.
         * @returns The element, or null.
         */
        public static function findLast<T>(array: T[], test: Func<T, bool>): T?
        {
            for (let i = array.length - 1; i >= 0; i--) { if (test(array[i])) { return array[i]; } }
            return null;
        }

        /**
         * Where the first match is, or -1.
         *
         * @param array The array.
         * @param test Whether it is the one.
         * @returns Its index, or -1.
         */
        public static function findIndex<T>(array: T[], test: Func<T, bool>): int
        {
            for (let i = 0; i < array.length; i++) { if (test(array[i])) { return i; } }
            return -1;
        }

        /**
         * Where the last match is, or -1.
         *
         * @param array The array.
         * @param test Whether it is the one.
         * @returns Its index, or -1.
         */
        public static function findLastIndex<T>(array: T[], test: Func<T, bool>): int
        {
            for (let i = array.length - 1; i >= 0; i--) { if (test(array[i])) { return i; } }
            return -1;
        }

        /**
         * @param array The array.
         * @param test A test.
         * @returns Whether any element passes it.
         */
        public static function some<T>(array: T[], test: Func<T, bool>): bool
        {
            for (let i = 0; i < array.length; i++) { if (test(array[i])) { return true; } }
            return false;
        }

        /**
         * @param array The array.
         * @param test A test.
         * @returns Whether every element passes it.
         */
        public static function every<T>(array: T[], test: Func<T, bool>): bool
        {
            for (let i = 0; i < array.length; i++) { if (!test(array[i])) { return false; } }
            return true;
        }

        /**
         * @param array The array.
         * @param value A value.
         * @returns Whether an equal one is in it.
         */
        public static function includes<T>(array: T[], value: T): bool { return Arrays.indexOf(array, value) >= 0; }

        /**
         * @param array The array.
         * @param value A value.
         * @returns Where the first equal one is, or -1.
         */
        public static function indexOf<T>(array: T[], value: T): int
        {
            for (let i = 0; i < array.length; i++) { if (array[i] == value) { return i; } }
            return -1;
        }

        /**
         * @param array The array.
         * @param value A value.
         * @returns Where the last equal one is, or -1.
         */
        public static function lastIndexOf<T>(array: T[], value: T): int
        {
            for (let i = array.length - 1; i >= 0; i--) { if (array[i] == value) { return i; } }
            return -1;
        }

        /**
         * The elements as text, between them `separator` (a comma when none is given).
         *
         * @param array The array.
         * @param separator What goes between (",").
         * @returns The text.
         */
        public static function join<T>(array: T[], separator = ","): string { return string.join(separator, array); }

        /**
         * From `start` up to (not with) `end`; either counted from the end when it is negative.
         *
         * @param array The array.
         * @param start From (0).
         * @param end Up to, not with (the end).
         * @returns The new array.
         */
        public static function slice<T>(array: T[], start = 0, end = int.maxValue): T[]
        {
            const from = Arrays.place(start, array.length);
            const to = Arrays.place(end, array.length);
            const made = new T[to > from ? to - from : 0];
            for (let i = 0; i < made.length; i++) { made[i] = array[from + i]; }
            return made;
        }

        /**
         * The elements of both, as a new array.
         *
         * @param array The first.
         * @param more The second.
         * @returns The new array.
         */
        public static function concat<T>(array: T[], more: T[]): T[]
        {
            const made = new T[array.length + more.length];
            for (let i = 0; i < array.length; i++) { made[i] = array[i]; }
            for (let i = 0; i < more.length; i++) { made[array.length + i] = more[i]; }
            return made;
        }

        /**
         * The items of any collection (a list, a set, a map's pairs), in its order, as a new array.
         *
         * @param items The collection.
         * @returns The new array.
         */
        public static function from<T>(items: Iterable<T>): T[]
        {
            const listed = new List<T>();
            foreach (const item in items) { listed.add(item); }
            return listed.toArray();
        }

        /**
         * What `[a, ...more, b]` is made by: the parts in order, each one spread an array whose items are put in one by
         * one, each other part one item. The compiler checks the types; each item is made a `T` here.
         *
         * @param parts The items and the arrays spread.
         * @param spreads Which parts are spread.
         * @returns The new array.
         */
        public static function spread<T>(parts: any[], spreads: bool[]): T[]
        {
            let count = 0;
            for (let i = 0; i < parts.length; i++)
            {
                if (!spreads[i]) { count++; continue; }
                const part = parts[i];
                if (part != null) { count += part.length; }
            }

            const made = new T[count];
            let at = 0;
            for (let i = 0; i < parts.length; i++)
            {
                if (!spreads[i]) { made[at++] = parts[i]; continue; }
                const part = parts[i];
                if (part == null) { continue; }
                for (let j = 0; j < part.length; j++) { made[at++] = part[j]; }
            }

            return made;
        }

        /**
         * The element at `index`, counted from the end when it is negative (`at(-1)` the last).
         *
         * @param array The array.
         * @param index The index.
         * @returns The element, or null past either end.
         */
        public static function at<T>(array: T[], index: int): T?
        {
            const i = index < 0 ? array.length + index : index;
            if (i < 0 || i >= array.length) { return null; }
            return array[i];
        }

        /**
         * Reverses it where it lies.
         *
         * @param array The array.
         * @returns The same array.
         */
        public static function reverse<T>(array: T[]): T[]
        {
            let low = 0;
            let high = array.length - 1;
            while (low < high)
            {
                const held = array[low];
                array[low] = array[high];
                array[high] = held;
                low++;
                high--;
            }
            return array;
        }

        /**
         * Sorts it where it lies, in the elements' own order (stable).
         *
         * In the elements' own order, or by `compare` (negative: a first); equal ones keep their order.
         *
         * @param array The array.
         * @returns The same array.
         */
        public static function sort<T>(array: T[]): T[]
        {
            if (Arrays.sortItems(array, array.length)) { return array; }
            const list = Arrays.listOf(array);
            list.sort();
            return Arrays.copyBack(list, array);
        }

        /**
         * Sorts it where it lies by a comparison (stable).
         *
         * @param array The array.
         * @param compare Negative if `a` comes first.
         * @returns The same array.
         */
        public static function sort<T>(array: T[], compare: Func<T, T, int>): T[]
        {
            const list = Arrays.listOf(array);
            list.sort(compare);
            return Arrays.copyBack(list, array);
        }

        /**
         * Every element set to one value.
         *
         * @param array The array.
         * @param value The value.
         * @returns The same array.
         */
        public static function fill<T>(array: T[], value: T): T[]
        {
            for (let i = 0; i < array.length; i++) { array[i] = value; }
            return array;
        }

        /**
         * @param array The array.
         * @returns Its elements in a new List.
         */
        public static function toList<T>(array: T[]): List<T> { return Arrays.listOf(array); }

        // Sorts the first items of an array of numbers or text in their own order; false, and nothing done, for any other
        private extern static function sortItems(items, count: int): bool;

        // A position as slice reads one: negative from the end, then kept inside 0..length
        private static function place(at: int, length: int): int
        {
            if (at < 0) { return Math.max(0, length + at); }
            return Math.min(at, length);
        }

        private static function listOf<T>(array: T[]): List<T>
        {
            const list = new List<T>(array.length);
            for (let i = 0; i < array.length; i++) { list.add(array[i]); }
            return list;
        }

        private static function copyBack<T>(list: List<T>, array: T[]): T[]
        {
            for (let i = 0; i < array.length; i++) { array[i] = list[i]; }
            return array;
        }
    }
}
