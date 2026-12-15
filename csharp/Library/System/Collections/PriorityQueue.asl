module System.Collections
{
    import { InvalidOperationException } from System;

    /**
     * The item of smallest priority first: a path finder's open set, a scheduler's tasks.
     *
     * Smallest priority first, over a binary heap.
     *
     * The priority is a separate number rather than something asked of the element, because
     * the thing being queued usually has no natural order, and
     * the one it is queued BY is computed at the call site anyway - a path's cost so far plus its
     * estimate, a task's deadline, a draw call's depth.
     *
     * A heap rather than a sorted list: pushing is a walk up one branch, not an insert that moves
     * everything after it. Both ends cost the height of the tree and nothing else.
     *
     * @example
     * const open = new PriorityQueue<Node>();
     * open.enqueue(start, 0);
     * const best = open.dequeue();
     */
    public class PriorityQueue<T>
    {
        private items: T[];
        private priorities: int[];
        private _count: int;

        /** An empty queue. */
        public PriorityQueue()
        {
            self.items = new T[8];
            self.priorities = new int[8];
            self._count = 0;
        }

        /**
         * @returns How many items it holds.
         */
        public function count(): int { return self._count; }

        /**
         * Adds an item.
         *
         * @param value The item.
         * @param priority Its priority: smaller comes out first.
         */
        public function enqueue(value: T, priority: int)
        {
            if (self._count == self.items.length) { self.grow(); }
            let at = self._count;
            self.items[at] = value;
            self.priorities[at] = priority;
            self._count = self._count + 1;

            // Up while it is cheaper than its parent.
            while (at > 0)
            {
                const parent = (at - 1) / 2;
                if (self.priorities[parent] <= self.priorities[at]) { break; }
                self.swap(at, parent);
                at = parent;
            }
        }

        /**
         * Takes the item of smallest priority out (an error when empty).
         *
         * @returns The item.
         */
        public function dequeue(): T
        {
            if (self._count == 0) { throw new InvalidOperationException("the queue is empty"); }
            const best = self.items[0];

            // The last element moves to the root and sinks: the tree stays complete, which is what
            // keeps it an array with no holes.
            self._count = self._count - 1;
            self.items[0] = self.items[self._count];
            self.priorities[0] = self.priorities[self._count];

            let at = 0;
            for (;;)
            {
                const left = at * 2 + 1;
                const right = left + 1;
                let smallest = at;
                if (left < self._count && self.priorities[left] < self.priorities[smallest])
                {
                    smallest = left;
                }
                if (right < self._count && self.priorities[right] < self.priorities[smallest])
                {
                    smallest = right;
                }
                if (smallest == at) { break; }
                self.swap(at, smallest);
                at = smallest;
            }
            return best;
        }

        /**
         * @returns The item of smallest priority, left in (an error when empty).
         */
        public function peek(): T
        {
            if (self._count == 0) { throw new InvalidOperationException("the queue is empty"); }
            return self.items[0];
        }

        /** Takes everything out. */
        public function clear() { self._count = 0; }

        private function swap(a: int, b: int)
        {
            const item = self.items[a];
            self.items[a] = self.items[b];
            self.items[b] = item;
            const priority = self.priorities[a];
            self.priorities[a] = self.priorities[b];
            self.priorities[b] = priority;
        }

        private function grow()
        {
            const items = new T[self.items.length * 2];
            const priorities = new int[self.items.length * 2];
            for (let i = 0; i < self._count; i = i + 1)
            {
                items[i] = self.items[i];
                priorities[i] = self.priorities[i];
            }
            self.items = items;
            self.priorities = priorities;
        }
    }
}
