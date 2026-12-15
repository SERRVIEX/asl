# Generators

## yield

<!-- keywords: yield, Iterable, generator -->

A function that uses `yield value;` gives an `Iterable<T>`: a sequence made as it is read.

```asl
import { Debug } from System.Diagnostics;
import { Iterable } from System.Collections;

function squares(n: int): Iterable<int>
{
    for (let i = 1; i <= n; i++) yield i * i;
}

let all = "";
foreach (const sq in squares(4)) all += $"[{sq}]";
Debug.log(all);   // [1][4][9][16]
```

`yield break;` ends the sequence:

```asl
import { Debug } from System.Diagnostics;
import { Iterable } from System.Collections;

function upTo(items: int[], stop: int): Iterable<int>
{
    foreach (const item in items)
    {
        if (item == stop) yield break;
        yield item;
    }
}

let seen = "";
foreach (const n in upTo([3, 5, 0, 8], 0)) seen += n;
Debug.log(seen);   // 35
```

## Generators are lazy

Nothing runs until a value is asked for, and only as far as asked. A generator may even never end:

```asl
import { Debug } from System.Diagnostics;
import { Iterable } from System.Collections;

let made = 0;
function naturals(): Iterable<int>
{
    let n = 0;
    while (true)
    {
        made++;
        yield n++;
    }
}

foreach (const v in naturals())
{
    if (v == 3) break;
}
Debug.log(made);   // 4
```

## Leaving early closes it

Leaving its `foreach` by `break`, `return` or an exception closes the generator: its `finally` blocks run.

```asl
import { Debug } from System.Diagnostics;
import { Iterable } from System.Collections;

function guarded(): Iterable<int>
{
    try
    {
        yield 1;
        yield 2;
        yield 3;
    }
    finally
    {
        Debug.log("closed");
    }
}

foreach (const v in guarded())
{
    Debug.log(v);
    if (v == 2) break;
}
```

It prints `1`, `2`, then `closed`. When the loop's body threw, that exception wins over one thrown while closing. On a
`break` or a `return`, an exception from closing goes on.

## Iterating by hand

<!-- keywords: getIterator, next, current -->

`getIterator()` gives an iterator: `next()` moves to the next item and says whether there is one, and `current()` reads
it:

```asl
import { Debug } from System.Diagnostics;
import { Iterable } from System.Collections;

function squares(n: int): Iterable<int>
{
    for (let i = 1; i <= n; i++) yield i * i;
}

const it = squares(3).getIterator();
let sum = 0;
while (it.next()) sum += it.current();
Debug.log(sum);   // 14
```

## Your own sequences

A class that implements `Iterable<T>`, with a `getIterator()`, works with `foreach`. A generator method writes it:

```asl
import { Debug } from System.Diagnostics;
import { Iterable, Iterator } from System.Collections;

class Countdown implements Iterable<int>
{
    private from: int;
    public Countdown(from: int) { self.from = from; }

    private function values(): Iterable<int>
    {
        for (let i = self.from; i > 0; i--) yield i;
    }

    public function getIterator(): Iterator<int>
    {
        return self.values().getIterator();
    }
}

let text = "";
foreach (const n in new Countdown(3)) text += n;
Debug.log(text);   // 321
```

`Query` (`System.Linq`) works on any `Iterable`: `Query.where(squares(10), x => x % 2 == 0)`. See
[Collections](#collections).
