module Example
{
    import { List, Map, Set, Queue, Stack, PriorityQueue, ReadOnlyList } from System.Collections;
    import { Query } from System.Linq;

    // The standard library, at a size where an O(n squared) mistake in it would show.
    public class Program
    {
        public static function run(): string
        {
            let text = "";

            // A list that outgrows its capacity many times over.
            const numbers = new List<int>();
            for (let i = 0; i < 20000; i = i + 1) { numbers.add(i); }
            numbers.insert(0, -1);
            numbers.removeAt(1);
            let walked = 0;
            foreach (const n in numbers) { walked = walked + n; }
            text = text + "list=" + numbers.count() + "," + numbers[0] + "," + walked + "\n";

            const view = new ReadOnlyList<int>(numbers);
            text = text + "view=" + view.count() + "," + view[1] + "\n";

            // A map past several growths, then read back.
            const squares = new Map<int, int>();
            for (let i = 0; i < 5000; i = i + 1) { squares.set(i, i * i); }
            let found = 0;
            for (let i = 0; i < 5000; i = i + 1) { found = found + squares.get(i); }
            squares.removeKey(2500);
            text = text + "map=" + squares.count() + "," + found + "," + squares.has(2500) + "\n";

            let pairs = 0;
            foreach (const [key, value] in squares) { pairs = pairs + key; }
            text = text + "pairs=" + pairs + "\n";

            // A set, which is where duplicates go to die.
            const seen = new Set<int>();
            let added = 0;
            for (let i = 0; i < 10000; i = i + 1)
            {
                if (seen.addNew(i % 3000)) { added = added + 1; }
            }
            text = text + "set=" + seen.count() + "," + added + "\n";

            const queue = new Queue<int>();
            for (let i = 0; i < 5000; i = i + 1) { queue.enqueue(i); }
            let drained = 0;
            while (queue.count() > 0) { drained = drained + queue.dequeue(); }
            text = text + "queue=" + drained + "\n";

            const stack = new Stack<int>();
            for (let i = 0; i < 5000; i = i + 1) { stack.push(i); }
            text = text + "stack=" + stack.pop() + "," + stack.count() + "\n";

            // The heap, drained in order - which is the only way to see that it is a heap.
            const heap = new PriorityQueue<int>();
            for (let i = 0; i < 5000; i = i + 1) { heap.enqueue(i, (i * 7919) % 5000); }
            let previous = 0 - 1;
            let ordered = true;
            const first = heap.peek();
            while (heap.count() > 0)
            {
                const taken = heap.dequeue();
                const priority = (taken * 7919) % 5000;
                if (priority < previous) { ordered = false; }
                previous = priority;
            }
            text = text + "heap=" + ordered + "," + first + "\n";

            // Queries over the list.
            const evens = Query.where<int>(numbers, (n: int) => { return n % 2 == 0; });
            const total = Query.sum<int>(evens, (n: int) => { return n; });
            text = text + "linq=" + evens.count() + "," + total
                 + "," + Query.count<int>(numbers, (n: int) => { return n > 19990; })
                 + "," + Query.max<int>(numbers, (n: int) => { return n; }, 0) + "\n";

            const sorted = Query.orderBy<int>(Query.take<int>(numbers, 200),
                                                  (n: int) => { return 0 - n; });
            text = text + "sorted=" + sorted[0] + "," + sorted[199];
            return text;
        }
    }
}
