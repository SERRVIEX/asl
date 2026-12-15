# Collections

Arrays are built in. The rest is in `System.Collections`: `List`, `Map`, `Set`, `Queue`, `Stack` and `PriorityQueue`.

## Arrays

<!-- keywords: array, T[], length -->

An array has a fixed length: `[1, 2, 3]`, or `new int[4]`, four zeros.

```asl
import { Debug } from System.Diagnostics;

const primes = [2, 3, 5, 7];
Debug.log(primes.length);         // 4
Debug.log(primes[0]);             // 2
primes[0] = 1;
Debug.log(primes.join(", "));     // 1, 3, 5, 7

const empty = new string[2];
Debug.log(empty[0] == null);      // true

const grid = new int[3][];        // an array of arrays
grid[0] = [1, 2];
Debug.log(grid[0][1]);            // 2
```

### Array methods

Each method that makes something gives a new array, and leaves the one it is called on as it was:

```asl
import { Debug } from System.Diagnostics;

const prices = [4, 1, 7, 3];

Debug.log(prices.map(p => p * 2).join(","));                  // 8,2,14,6
Debug.log(prices.map((p, i) => $"{i}:{p}").join(" "));        // 0:4 1:1 2:7 3:3
Debug.log(prices.filter(p => p > 2).join(","));               // 4,7,3
Debug.log(prices.reduce((sum, p) => sum + p, 0));             // 15
Debug.log(prices.reduce((a, b) => a > b ? a : b));            // 7
Debug.log(prices.find(p => p > 5) ?? -1);                     // 7
Debug.log(prices.find(p => p > 50) ?? -1);                    // -1
Debug.log(prices.findIndex(p => p == 7));                     // 2
Debug.log(prices.some(p => p > 6));                           // true
Debug.log(prices.every(p => p > 0));                          // true
Debug.log(prices.includes(3));                                // true
Debug.log(prices.indexOf(9));                                 // -1
Debug.log(prices.slice(1, 3).join(","));                      // 1,7
Debug.log(prices.at(-1));                                     // 3
Debug.log(prices.concat([9, 9]).length);                      // 6
Debug.log([1, 2].flatMap(x => [x, x * 10]).join(","));        // 1,10,2,20
```

`slice(start, end)` takes from `start` up to, not with, `end`; `at(-1)` counts from the end, and is `null` outside the
array. `find` gives `null` when none matches, so `??` gives a fallback.

`sort`, `reverse` and `fill` change the array itself, and give it back:

```asl
import { Debug } from System.Diagnostics;

const xs = [3, 1, 2];
xs.sort();
Debug.log(xs.join(","));                        // 1,2,3
xs.sort((a, b) => b - a);
Debug.log(xs.join(","));                        // 3,2,1
Debug.log(xs.reverse().join(","));              // 1,2,3
Debug.log(new int[3].fill(7).join(","));        // 7,7,7

xs.forEach((x, i) => Debug.log($"{i}={x}"));
```

### Spreads and destructuring

```asl
import { Debug } from System.Diagnostics;

const low = [1, 2];
const high = [8, 9];
const all = [...low, 5, ...high];
Debug.log(all.join(","));        // 1,2,5,8,9

const [first, second, ...rest] = all;
Debug.log(first + second);       // 3
Debug.log(rest.join(","));       // 5,8,9
```

## List

<!-- keywords: List, add, remove, insert -->

A `List<T>` grows as items are added. `new List<int> { 1, 2 }` makes one with items, and `new List<int>()` an empty
one:

```asl
import { Debug } from System.Diagnostics;
import { List } from System.Collections;

const list = new List<int> { 5, 3, 8 };
list.add(4);                      // 5,3,8,4
list.insert(0, 9);                // 9,5,3,8,4
list.removeAt(1);                 // 9,3,8,4: by position
list.remove(8);                   // 9,3,4: the first equal one
list[0] = 7;                      // 7,3,4
Debug.log(list.join(","));        // 7,3,4
Debug.log(list[1]);               // 3
Debug.log(list.count());          // 3
Debug.log(list.indexOf(4));       // 2
Debug.log(list.contains(9));      // false
Debug.log(list.first());          // 7
Debug.log(list.last());           // 4
Debug.log(list.isEmpty());        // false

list.addRange(new List<int> { 1, 2 });
list.sort();
Debug.log(list.join(","));        // 1,2,3,4,7
list.reverse();
Debug.log(list.join(","));        // 7,4,3,2,1

const array = list.toArray();     // an int[]
Debug.log(array.length);          // 5
const back = array.toList();      // a List<int> again
list.clear();
Debug.log(list.count());          // 0
```

`list[i]` outside the list throws an `OutOfRangeException`. `contains`, `indexOf` and `remove` compare with `equals`.

### Queries

A list's queries give a new list, or a value, and chain:

```asl
import { Debug } from System.Diagnostics;
import { List } from System.Collections;

const scores = new List<int> { 5, 3, 8, 1, 6 };

Debug.log(scores.where(s => s > 2).select(s => s * 10).join(","));   // 50,30,80,60
Debug.log(scores.map((s, i) => s + i).join(","));                    // 5,4,10,4,10
Debug.log(scores.orderBy(s => s).join(","));                         // 1,3,5,6,8
Debug.log(scores.orderByDescending(s => s).first());                 // 8
Debug.log(scores.take(2).join(","));                                 // 5,3
Debug.log(scores.skip(3).join(","));                                 // 1,6
Debug.log(scores.slice(1, 2).join(","));                             // 3,8
Debug.log(scores.sum(s => s));                                       // 23
Debug.log(scores.average(s => s));                                   // 4.6
Debug.log(scores.count(s => s % 2 == 0));                            // 2
Debug.log(scores.some(s => s > 7));                                  // true
Debug.log(scores.all(s => s > 0));                                   // true
Debug.log(scores.first(s => s > 5));                                 // 8
Debug.log(scores.firstOrDefault(s => s > 99));                       // 0
Debug.log(scores.find(s => s > 99, -1));                             // -1
Debug.log(scores.findIndex(s => s == 1));                            // 3
Debug.log(scores.minBy(s => Math.abs(s - 4)));                       // 5
Debug.log(scores.maxBy(s => s));                                     // 8
Debug.log(scores.reduce((sum, s) => sum + s, 100));                  // 123
```

`firstOrDefault` gives the type's zero when none matches; `find` takes the fallback. `minBy` and `maxBy` give the
first of equal ones. `filter`, `every`, `includes` and `join` are on a list too, as on an array.

A list's `sort` takes the item's own order (`compareTo`), a function, or an `IComparer<T>`:

```asl
import { Debug } from System.Diagnostics;
import { IComparer, List } from System.Collections;

class ByLength implements IComparer<string>
{
    public function compare(a: string, b: string): int { return a.length - b.length; }
}

const words = new List<string> { "ccc", "a", "bb" };
words.sort(new ByLength());
Debug.log(words.join(","));       // a,bb,ccc
words.sort((a, b) => b.length - a.length);
Debug.log(words.join(","));       // ccc,bb,a
```

## Map

<!-- keywords: Map, dictionary, keys, values -->

A `Map<K, V>` holds a value for each key. It keeps the order keys were added in, and removing one does not reorder the
rest:

```asl
import { Debug } from System.Diagnostics;
import { Map } from System.Collections;

const stock = new Map<string, int> { ["corn"] = 4, ["hay"] = 2 };
stock["wheat"] = 9;                       // adds, or replaces
stock.set("hay", 3);

Debug.log(stock["corn"]);                 // 4
Debug.log(stock.get("hay"));              // 3
Debug.log(stock.getOr("rice", 0));        // 0
Debug.log(stock.has("rice"));             // false
Debug.log(stock.count());                 // 3

stock.removeKey("corn");
Debug.log(stock.keys().first());          // hay
Debug.log(stock.values().sum(v => v));    // 12

let found = 0;
if (stock.tryGet("wheat", out found, -1))
{
    Debug.log(found);                     // 9
}

foreach (const entry in stock)
{
    Debug.log($"{entry.key}={entry.value}");
}
foreach (const [name, count] in stock)
{
    Debug.log(name + count);
}
```

`stock["rice"]` and `get` throw when the key is not there; `getOr` and `tryGet` do not. Keys compare with `equals` and
`getHashCode`: a class that overrides both is a key by its value, and a struct is one as it is.

## Set

<!-- keywords: Set -->

A `Set<T>` holds each value once:

```asl
import { Debug } from System.Diagnostics;
import { Set } from System.Collections;

const seen = new Set<string>();
seen.add("ada");
seen.add("ada");
Debug.log(seen.count());              // 1
Debug.log(seen.contains("ada"));      // true
Debug.log(seen.addNew("linus"));      // true
Debug.log(seen.addNew("linus"));      // false
seen.remove("ada");
Debug.log(seen.count());              // 1
```

`addNew` says whether the value was new.

## Queue, Stack, PriorityQueue

<!-- keywords: Queue, Stack, PriorityQueue -->

```asl
import { Debug } from System.Diagnostics;
import { PriorityQueue, Queue, Stack } from System.Collections;

const line = new Queue<string>();          // first in, first out
line.enqueue("a");
line.enqueue("b");
Debug.log(line.dequeue());                 // a
Debug.log(line.peek());                    // b

const plates = new Stack<string>();        // last in, first out
plates.push("a");
plates.push("b");
Debug.log(plates.pop());                   // b
Debug.log(plates.peek());                  // a

const jobs = new PriorityQueue<string>();  // the lowest priority first
jobs.enqueue("low", 5);
jobs.enqueue("urgent", 1);
jobs.enqueue("normal", 3);
Debug.log(jobs.dequeue());                 // urgent
Debug.log(jobs.dequeue());                 // normal
Debug.log(jobs.count());                   // 1
```

Each has `count()` and `clear()`. `Queue`, `Stack` and `Set` work with `foreach` and have `contains`; `dequeue`, `pop`
and `peek` throw when it is empty.

## Your own key: comparers

<!-- keywords: IComparer, IEqualityComparer -->

A `Set` or a `Map` takes an `IEqualityComparer<T>` for keys the same in another way than `equals` says:

```asl
import { Debug } from System.Diagnostics;
import { IEqualityComparer, Set } from System.Collections;

class IgnoreCase implements IEqualityComparer<string>
{
    public function equals(a: string, b: string): bool { return a.toLower() == b.toLower(); }
    public function getHashCode(s: string): int { return s.toLower().getHashCode(); }
}

const names = new Set<string>(new IgnoreCase());
names.add("Ana");
names.add("ANA");
Debug.log(names.count());   // 1
```

## Query: any sequence

<!-- keywords: Query, groupBy, zip, distinct -->

`Query` (`System.Linq`) works on any `Iterable`: arrays, lists, sets, maps and generators.

```asl
import { Debug } from System.Diagnostics;
import { Iterable, List } from System.Collections;
import { Query } from System.Linq;

function squares(n: int): Iterable<int>
{
    for (let i = 1; i <= n; i++) yield i * i;
}

const nums = new List<int> { 5, 3, 8, 1 };

Debug.log(Query.where(squares(4), x => x % 2 == 0).join(","));     // 4,16
Debug.log(Query.distinct([1, 1, 2, 2, 3]).join(","));             // 1,2,3
Debug.log(Query.except(nums, [1, 3]).join(","));                  // 5,8
Debug.log(Query.intersect(nums, [8, 9, 5]).join(","));            // 5,8
Debug.log(Query.concat(nums, [0]).count());                       // 5
Debug.log(Query.zip(nums, [10, 20], (a, b) => a + b).join(","));  // 15,23
Debug.log(Query.chunk(nums, 3).count());                          // 2
Debug.log(Query.fold(nums, 0, (sum, x) => sum + x));              // 17
Debug.log(Query.last(nums, 0));                                   // 1
Debug.log(Query.max(nums, x => x, 0));                            // 8

const groups = Query.groupBy(nums, x => x % 2 == 0 ? "even" : "odd");
Debug.log(groups["odd"].join(","));                               // 5,3,1
Debug.log(groups["even"].join(","));                              // 8
```

`Arrays.from(sequence)` (`System`) makes an array of any `Iterable`.
