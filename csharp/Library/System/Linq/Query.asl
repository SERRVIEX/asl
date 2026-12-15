module System.Linq
{
    import { Iterable, Iterator, IReadOnlyList, List, Map, Set, KeyValue } from System.Collections;

    /**
     * Queries over anything `foreach` walks (a list, a map, a set, an array), each answering a new List.
     *
     * Queries over a sequence.
     *
     * Written as static methods taking the sequence, rather than as extension methods on it: the
     * language has no extension methods, and a query is a function of its input either way. `Query.`
     * in front is the whole difference, and it is honest about where the code lives.
     *
     * Every one of these is EAGER - it walks the input and returns a List. Deferred execution
     * would buy composition without intermediate copies, but it would also make a query run at a
     * time nobody wrote down, and the cost of one list per step is a bump allocation. Iterator methods
     * make deferred versions possible later without changing a single call site.
     *
     * @example
     * const names = Query.selectText(players, p => p.name);
     * const byTeam = Query.groupBy(players, p => p.team);
     */
    public static class Query
    {
        /** Whether a value is wanted. */
        public type Predicate<T> = (value: T) => bool;

        /** A whole number of a value. */
        public type Selector<T> = (value: T) => int;

        /** Text of a value. */
        public type Text<T> = (value: T) => string;

        /**
         * The elements a test keeps.
         *
         * @param source The sequence.
         * @param keep Whether to keep one.
         * @returns The list.
         */
        public static function where<T>(source: Iterable<T>, keep: Predicate<T>): List<T>
        {
            const found = new List<T>();
            foreach (const value in source)
            {
                if (keep(value)) { found.add(value); }
            }
            return found;
        }

        /**
         * A whole number of each element.
         *
         * @param source The sequence.
         * @param pick The number of one.
         * @returns The list.
         */
        public static function select<T>(source: Iterable<T>, pick: Selector<T>): List<int>
        {
            const found = new List<int>();
            foreach (const value in source) { found.add(pick(value)); }
            return found;
        }

        /**
         * Text of each element.
         *
         * @param source The sequence.
         * @param pick The text of one.
         * @returns The list.
         */
        public static function selectText<T>(source: Iterable<T>, pick: Text<T>): List<string>
        {
            const found = new List<string>();
            foreach (const value in source) { found.add(pick(value)); }
            return found;
        }

        /**
         * @param source The sequence.
         * @param matches A test.
         * @returns Whether any element passes it.
         */
        public static function some<T>(source: Iterable<T>, matches: Predicate<T>): bool
        {
            foreach (const value in source)
            {
                if (matches(value)) { return true; }
            }
            return false;
        }

        /**
         * @param source The sequence.
         * @param matches A test.
         * @returns Whether every element passes it.
         */
        public static function all<T>(source: Iterable<T>, matches: Predicate<T>): bool
        {
            foreach (const value in source)
            {
                if (!matches(value)) { return false; }
            }
            return true;
        }

        /**
         * @param source The sequence.
         * @param matches A test.
         * @returns How many pass it.
         */
        public static function count<T>(source: Iterable<T>, matches: Predicate<T>): int
        {
            let n = 0;
            foreach (const value in source)
            {
                if (matches(value)) { n = n + 1; }
            }
            return n;
        }

        /**
         * The first match. `found` says whether there was one, because a sequence of ints has no value
         * that can mean "none" - and returning a default silently is how a query answers a question
         * nobody asked.
         *
         * @param source The sequence.
         * @param matches A test.
         * @param found Whether one passed.
         * @returns The first that passed, or the type's default.
         */
        public static function first<T>(source: Iterable<T>, matches: Predicate<T>, out found: bool): T
        {
            foreach (const value in source)
            {
                if (matches(value)) { found = true; return value; }
            }
            found = false;
            let missing: T;
            return missing;
        }

        /**
         * @param source The sequence.
         * @param pick A number of each.
         * @returns Their sum.
         */
        public static function sum<T>(source: Iterable<T>, pick: Selector<T>): int
        {
            let total = 0;
            foreach (const value in source) { total = total + pick(value); }
            return total;
        }

        /**
         * @param source The sequence.
         * @param pick A number of each.
         * @param whenEmpty What an empty one answers.
         * @returns The least.
         */
        public static function min<T>(source: Iterable<T>, pick: Selector<T>, whenEmpty: int): int
        {
            let best = whenEmpty;
            let seen = false;
            foreach (const value in source)
            {
                const n = pick(value);
                if (!seen || n < best) { best = n; seen = true; }
            }
            return best;
        }

        /**
         * @param source The sequence.
         * @param pick A number of each.
         * @param whenEmpty What an empty one answers.
         * @returns The greatest.
         */
        public static function max<T>(source: Iterable<T>, pick: Selector<T>, whenEmpty: int): int
        {
            let best = whenEmpty;
            let seen = false;
            foreach (const value in source)
            {
                const n = pick(value);
                if (!seen || n > best) { best = n; seen = true; }
            }
            return best;
        }

        /**
         * @param source The sequence.
         * @param count How many.
         * @returns The first ones.
         */
        public static function take<T>(source: Iterable<T>, count: int): List<T>
        {
            const found = new List<T>();
            foreach (const value in source)
            {
                if (found.count() >= count) { return found; }
                found.add(value);
            }
            return found;
        }

        /**
         * @param source The sequence.
         * @param count How many.
         * @returns The ones after them.
         */
        public static function skip<T>(source: Iterable<T>, count: int): List<T>
        {
            const found = new List<T>();
            let seen = 0;
            foreach (const value in source)
            {
                seen = seen + 1;
                if (seen > count) { found.add(value); }
            }
            return found;
        }

        /**
         * @param source The sequence.
         * @returns Each value once, in the order first seen.
         */
        public static function distinct<T>(source: Iterable<T>): List<T>
        {
            const seen = new Set<T>();
            const found = new List<T>();
            foreach (const value in source)
            {
                if (seen.addNew(value)) { found.add(value); }
            }
            return found;
        }

        /**
         * @param source The sequence.
         * @returns Its elements in a List.
         */
        public static function toList<T>(source: Iterable<T>): List<T>
        {
            const found = new List<T>();
            foreach (const value in source) { found.add(value); }
            return found;
        }

        /**
         * @param source The sequence.
         * @param wanted A value.
         * @returns Whether an equal one is in it.
         */
        public static function contains<T>(source: Iterable<T>, wanted: T): bool
        {
            foreach (const value in source)
            {
                if (value == wanted) { return true; }
            }
            return false;
        }

        /**
         * A sorted copy, by a key (stable).
         *
         * Two elements with the same key keep the order they came in, which is what makes sorting by one field
         * then another work.
         *
         * @param source The sequence.
         * @param key A number of each.
         * @returns The list, least first.
         */
        public static function orderBy<T>(source: Iterable<T>, key: Selector<T>): List<T>
        {
            return toList<T>(source).orderBy(value => (double)key(value));
        }

        /**
         * @param source The sequence.
         * @returns Its elements, last first.
         */
        public static function reverse<T>(source: Iterable<T>): List<T>
        {
            const forwards = toList<T>(source);
            const backwards = new List<T>();
            for (let i = forwards.count() - 1; i >= 0; i = i - 1) { backwards.add(forwards.get(i)); }
            return backwards;
        }

        // ---- the shapes a query is asked for that the ones above cannot express -------------------

        /** What a value becomes. */
        public type Mapping<T, R> = (value: T) => R;

        /** The running value and a value, to the next running value. */
        public type Folding<T, R> = (running: R, value: T) => R;

        /** Whether two values belong together. */
        public type Pairwise<T> = (a: T, b: T) => bool;

        /** What two values make. */
        public type Pairing<A, B, R> = (first: A, second: B) => R;

        /**
         * Each element changed into anything.
         *
         * @param source The sequence.
         * @param change What one becomes.
         * @returns The list.
         */
        public static function map<T, R>(source: Iterable<T>, change: Mapping<T, R>): List<R>
        {
            const made = new List<R>();
            foreach (const item in source) { made.add(change(item)); }
            return made;
        }

        /**
         * Every element folded into one running value. `start` is what an empty sequence answers with,
         * which is why it is required rather than taken from the first element.
         *
         * @param source The sequence.
         * @param start What it starts from.
         * @param combine The running value and an element, to the next.
         * @returns The value.
         */
        public static function fold<T, R>(source: Iterable<T>, start: R, combine: Folding<T, R>): R
        {
            let running = start;
            foreach (const item in source) { running = combine(running, item); }
            return running;
        }

        /**
         * Each element's own sequence, run together into one.
         *
         * @param source The sequence.
         * @param expand An element's own list.
         * @returns The lists run together.
         */
        public static function flatten<T, R>(source: Iterable<T>, expand: Mapping<T, List<R>>): List<R>
        {
            const made = new List<R>();
            foreach (const item in source)
            {
                foreach (const inner in expand(item)) { made.add(inner); }
            }
            return made;
        }

        /**
         * @param source The sequence.
         * @param fallback What an empty one answers.
         * @returns The last element.
         */
        public static function last<T>(source: Iterable<T>, fallback: T): T
        {
            let found = fallback;
            foreach (const item in source) { found = item; }
            return found;
        }

        /**
         * @param source The sequence.
         * @param pick A number of each.
         * @returns Their average (0 when empty).
         */
        public static function average<T>(source: Iterable<T>, pick: Selector<T>): double
        {
            let total = 0;
            let seen = 0;
            foreach (const item in source) { total = total + pick(item); seen++; }
            if (seen == 0) { return 0.0; }
            return (double)total / (double)seen;
        }

        /**
         * @param first One sequence.
         * @param second Another.
         * @returns Both, one after the other.
         */
        public static function concat<T>(first: Iterable<T>, second: Iterable<T>): List<T>
        {
            const made = new List<T>();
            foreach (const item in first) { made.add(item); }
            foreach (const item in second) { made.add(item); }
            return made;
        }

        /**
         * Runs of at most `size`, in order. What paging and batching are, and what a loop over an
         * index range gets wrong at the end every time.
         *
         * @param source The sequence.
         * @param size The most in a run.
         * @returns The runs.
         */
        public static function chunk<T>(source: Iterable<T>, size: int): List<List<T>>
        {
            const made = new List<List<T>>();
            if (size < 1) { return made; }
            let current = new List<T>();
            foreach (const item in source)
            {
                current.add(item);
                if (current.count() == size) { made.add(current); current = new List<T>(); }
            }
            if (current.count() > 0) { made.add(current); }
            return made;
        }

        /**
         * Everything in `source` that `other` does not also have.
         *
         * @param source The sequence.
         * @param other What to leave out.
         * @returns What is left.
         */
        public static function except<T>(source: Iterable<T>, other: Iterable<T>): List<T>
        {
            const made = new List<T>();
            foreach (const item in source)
            {
                let shared = false;
                foreach (const against in other) { if (item == against) { shared = true; } }
                if (!shared) { made.add(item); }
            }
            return made;
        }

        /**
         * What both sequences have.
         *
         * @param source One sequence.
         * @param other Another.
         * @returns The elements of the first the second has too.
         */
        public static function intersect<T>(source: Iterable<T>, other: Iterable<T>): List<T>
        {
            const made = new List<T>();
            foreach (const item in source)
            {
                let shared = false;
                foreach (const against in other) { if (item == against) { shared = true; } }
                if (shared && !Query.contains<T>(made, item)) { made.add(item); }
            }
            return made;
        }

        /**
         * Elements gathered under a key each of them produces. The lists come out in the order the
         * elements arrived, which is what makes a grouped report read the same way twice.
         *
         * @param source The sequence.
         * @param key An element's key.
         * @returns Each key's elements.
         */
        public static function groupBy<T, K>(source: Iterable<T>, key: Mapping<T, K>): Map<K, List<T>>
        {
            const groups = new Map<K, List<T>>();
            foreach (const item in source)
            {
                const under = key(item);
                if (!groups.has(under)) { groups[under] = new List<T>(); }
                groups[under].add(item);
            }
            return groups;
        }

        /**
         * Two sequences walked together. Stops with the shorter one, because there is nothing to pair
         * the remainder of the longer one with.
         *
         * @param first One sequence.
         * @param second Another.
         * @param join What a pair makes.
         * @returns What the pairs made.
         */
        public static function zip<A, B, R>(first: Iterable<A>, second: Iterable<B>, join: Pairing<A, B, R>): List<R>
        {
            const left = Query.toList<A>(first);
            const right = Query.toList<B>(second);
            const made = new List<R>();
            let shortest = left.count();
            if (right.count() < shortest) { shortest = right.count(); }
            for (let i = 0; i < shortest; i++) { made.add(join(left[i], right[i])); }
            return made;
        }

        /**
         * Anything iterable, sorted into a new list - which is what `Map.keys()` needs, since a map has
         * no order of its own and the list it hands back cannot be sorted in place.
         *
         * @param source The sequence.
         * @param order Negative if `a` comes first.
         * @returns The sorted list.
         */
        public static function sort<T>(source: Iterable<T>, order: List<T>.Ordering<T>): List<T>
        {
            const made = Query.toList<T>(source);
            made.sort(order);
            return made;
        }
    }
}
