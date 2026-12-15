module System.Collections
{
    /**
     * Anything `foreach` walks: it gives an Iterator.
     *
     * What `foreach` lowers against. The language names these two, so they are a contract rather than a
     * convention - a type implementing them works with the loop the language already has.
     */
    public interface Iterable<T>
    {
        function getIterator(): Iterator<T>;
    }

    /** A cursor over a collection: `next()` moves it on, `current()` reads where it is. */
    public interface Iterator<T>
    {
        function next(): bool;
        function current(): T;
    }

    /**
     * An array as an Iterable: what an array is where an Iterable<T> is wanted (`Query.where([1, 2, 3], ...)`), as an
     * array is in the languages this one takes after. Its items, in order; the array is not copied.
     */
    public final class ArrayItems<T> implements Iterable<T>, Iterator<T>
    {
        private items: T[];
        private at: int;

        /**
         * @param items The array.
         */
        public ArrayItems(items: T[]) { self.items = items; self.at = -1; }

        /**
         * @returns A cursor at the start.
         */
        public function getIterator(): Iterator<T> { return new ArrayItems<T>(self.items); }

        /**
         * @returns Whether there is another item.
         */
        public function next(): bool { self.at = self.at + 1; return self.at < self.items.length; }

        /**
         * @returns The item where it is.
         */
        public function current(): T { return self.items[self.at]; }
    }
}
