module System.Collections
{
    import { InvalidOperationException } from System;

    /**
     * Last in, first out.
     *
     * Last in, first out. A list with the ends named, because pushing and popping the back of an array
     * is already what a stack is.
     *
     * @example
     * const undo = new Stack<Edit>();
     * undo.push(edit);
     * const last = undo.pop();
     */
    public class Stack<T> implements ICollection<T>
    {
        private items: List<T>;

        /** An empty stack. */
        public Stack() { self.items = new List<T>(); }

        /**
         * @returns How many items it holds.
         */
        public function count(): int { return self.items.count(); }

        /**
         * @param value An item.
         * @returns Whether an equal one is in it.
         */
        public function contains(value: T): bool { return self.items.contains(value); }

        /** Takes everything out. */
        public function clear() { self.items.clear(); }

        /**
         * Takes out an item wherever it is.
         *
         * @param value The item.
         * @returns Whether it was there.
         */
        public function remove(value: T): bool { return self.items.remove(value); }

        /**
         * Puts an item on top (push).
         *
         * @param value The item.
         */
        public function add(value: T) { self.push(value); }

        /**
         * Puts an item on top.
         *
         * @param value The item.
         */
        public function push(value: T) { self.items.add(value); }

        /**
         * Takes the top item off (an error when empty).
         *
         * @returns The item.
         */
        public function pop(): T
        {
            if (self.items.count() == 0) { throw new InvalidOperationException("the stack is empty"); }
            const value = self.items.get(self.items.count() - 1);
            self.items.removeAt(self.items.count() - 1);
            return value;
        }

        /**
         * @returns The top item, left on (an error when empty).
         */
        public function peek(): T
        {
            if (self.items.count() == 0) { throw new InvalidOperationException("the stack is empty"); }
            return self.items.get(self.items.count() - 1);
        }

        /**
         * Top first, which is the order a stack is read in.
         *
         * @returns A cursor from the top.
         */
        public function getIterator(): Iterator<T>
        {
            const order = new List<T>();
            for (let i = self.items.count() - 1; i >= 0; i = i - 1) { order.add(self.items.get(i)); }
            return order.getIterator();
        }
    }
}
