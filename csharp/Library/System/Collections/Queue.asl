module System.Collections
{
    import { InvalidOperationException } from System;

    /**
     * First in, first out.
     *
     * First in, first out, over a circular buffer.
     *
     * Circular rather than shifting: taking from the front of an array means moving everything after
     * it, so a queue built that way costs N squared to drain. Here both ends are an index.
     *
     * @example
     * const jobs = new Queue<Job>();
     * jobs.enqueue(job);
     * const next = jobs.dequeue();
     */
    public class Queue<T> implements ICollection<T>
    {
        private items: T[];
        private head: int;
        private _count: int;

        /** An empty queue. */
        public Queue() { self.items = new T[8]; self.head = 0; self._count = 0; }

        /**
         * @returns How many items it holds.
         */
        public function count(): int { return self._count; }

        /**
         * Adds an item at the back (enqueue).
         *
         * @param value The item.
         */
        public function add(value: T) { self.enqueue(value); }

        /**
         * Adds an item at the back.
         *
         * @param value The item.
         */
        public function enqueue(value: T)
        {
            if (self._count == self.items.length) { self.grow(); }
            const at = (self.head + self._count) % self.items.length;
            self.items[at] = value;
            self._count = self._count + 1;
        }

        /**
         * Takes the front item out (an error when empty).
         *
         * @returns The item.
         */
        public function dequeue(): T
        {
            if (self._count == 0) { throw new InvalidOperationException("the queue is empty"); }
            const value = self.items[self.head];
            self.head = (self.head + 1) % self.items.length;
            self._count = self._count - 1;
            return value;
        }

        /**
         * @returns The front item, left in (an error when empty).
         */
        public function peek(): T
        {
            if (self._count == 0) { throw new InvalidOperationException("the queue is empty"); }
            return self.items[self.head];
        }

        /**
         * @param value An item.
         * @returns Whether an equal one is in it.
         */
        public function contains(value: T): bool
        {
            for (let i = 0; i < self._count; i = i + 1)
            {
                const item = self.items[(self.head + i) % self.items.length];
                if (item == value || item != null && item.equals(value)) { return true; }
            }
            return false;
        }

        /**
         * Not for a queue: only the front comes out.
         *
         * @param value An item.
         * @returns false.
         */
        public function remove(value: T): bool { return false; }

        /** Takes everything out. */
        public function clear() { self.head = 0; self._count = 0; }

        /**
         * @returns A cursor from the front.
         */
        public function getIterator(): Iterator<T>
        {
            const order = new List<T>();
            for (let i = 0; i < self._count; i = i + 1)
            {
                order.add(self.items[(self.head + i) % self.items.length]);
            }
            return order.getIterator();
        }

        private function grow()
        {
            const grown = new T[self.items.length * 2];
            // Unrolled into order while copying: the buffer wraps, and the new one should not start
            // wrapped for no reason.
            for (let i = 0; i < self._count; i = i + 1)
            {
                grown[i] = self.items[(self.head + i) % self.items.length];
            }
            self.items = grown;
            self.head = 0;
        }
    }
}
