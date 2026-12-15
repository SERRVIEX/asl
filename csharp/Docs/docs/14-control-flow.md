# Control flow

## if and else

<!-- keywords: if, else -->

```asl
import { Debug } from System.Diagnostics;

function state(hp: int): string
{
    if (hp <= 0)
    {
        return "dead";
    }
    else if (hp < 30)
    {
        return "hurt";
    }
    else
    {
        return "fine";
    }
}

Debug.log(state(0));     // dead
Debug.log(state(12));    // hurt
Debug.log(state(80));    // fine
```

A condition is a `bool`, or a `bool?` where `null` counts as false. A branch of one statement needs no braces:
`if (x > 0) count++;`.

## Loops

<!-- keywords: for, while, do, loop -->

### for

`for (start; condition; step)` runs its body while the condition holds:

```asl
import { Debug } from System.Diagnostics;

let sum = 0;
for (let i = 1; i <= 4; i++)
{
    sum += i;
}
Debug.log(sum);      // 10

let countdown = "";
for (let i = 3; i > 0; i--) countdown += i;
Debug.log(countdown);   // 321
```

### while and do

`while` tests before each pass; `do ... while` tests after it, so its body runs at least once:

```asl
import { Debug } from System.Diagnostics;

let n = 1;
while (n < 100) n *= 3;
Debug.log(n);        // 243

let tries = 0;
do
{
    tries++;
}
while (tries < 0);
Debug.log(tries);    // 1
```

### foreach

<!-- keywords: foreach, in -->

`foreach (const item in items)` runs once for each item of an array, a list, a map, a set, a string or a generator:

```asl
import { Debug } from System.Diagnostics;
import { List, Map } from System.Collections;

let letters = "";
foreach (const c in "abc") letters = c + letters;
Debug.log(letters);       // cba

const names = new List<string> { "Ada", "Linus" };
let total = 0;
foreach (const name in names) total += name.length;
Debug.log(total);         // 8

const ages = new Map<string, int> { ["Ada"] = 36, ["Linus"] = 21 };
foreach (const pair in ages) Debug.log($"{pair.key} {pair.value}");
```

The last loop prints `Ada 36` and `Linus 21`. A string's items are its characters.

A `foreach` can take each item apart, as `const [a, b] = ...` does:

```asl
import { Debug } from System.Diagnostics;
import { Object } from System;

const rows: [string, int][] = [["corn", 2], ["hay", 1]];
foreach (const [label, count] in rows) Debug.log($"{label}: {count}");

const counts: any = { corn: 2, hay: 1 };
let sum = 0;
foreach (const [key, value] in Object.entries(counts)) sum += value;
Debug.log(sum);           // 3
```

### break and continue

<!-- keywords: break, continue -->

`break` leaves the innermost loop; `continue` goes on to its next pass:

```asl
import { Debug } from System.Diagnostics;

let s = "";
for (let i = 0; i < 10; i++)
{
    if (i == 2) continue;
    if (i == 5) break;
    s += i;
}
Debug.log(s);    // 0134
```

## switch

<!-- keywords: switch, case, default -->

A `switch` statement runs the case that matches. Each case ends with `break`, `return`, `continue` or `throw`; several
cases may share one body:

```asl
import { Debug } from System.Diagnostics;

function size(word: string): int
{
    let n: int;
    switch (word)
    {
        case "a":
            n = 1;
            break;
        case "bb":
        case "cc":
            n = 2;
            break;
        default:
            n = 0;
            break;
    }
    return n;
}

Debug.log(size("a"));     // 1
Debug.log(size("cc"));    // 2
Debug.log(size("zzz"));   // 0
```

A switch takes numbers, strings, chars and enums.

## Switch as a value

<!-- keywords: switch expression, when, pattern, _ -->

`value switch { pattern => result, ... }` picks a value by patterns, tried in order:

```asl
import { Debug } from System.Diagnostics;

function state(hp: int, boss: bool): string
{
    return hp switch
    {
        <= 0 => "dead",
        < 30 => "hurt",
        50 or 60 => "half",
        _ when boss => "boss",
        _ => "fine"
    };
}

Debug.log(state(-1, false));   // dead
Debug.log(state(10, false));   // hurt
Debug.log(state(60, false));   // half
Debug.log(state(90, true));    // boss
Debug.log(state(90, false));   // fine
```

| Pattern | Matches |
|---|---|
| `5`, `"row"`, `Mood.Calm` | that value |
| `< 30`, `<= 0`, `> 100` | a comparison |
| `1 or 2` | either one |
| `int`, `string`, `Animal` | a value of that type |
| `int n`, `Animal a` | that type, and names it |
| `null` | null |
| `_` | anything |
| `pattern when condition` | the pattern, when the condition holds too |

```asl
import { Debug } from System.Diagnostics;

class Animal
{
    public function name(): string { return "cat"; }
}

function kindOf(value: any): string
{
    return value switch
    {
        int n when n > 100 => "big int",
        int => "int",
        string s => "string of " + s.length,
        Animal a => "animal " + a.name(),
        null => "null",
        _ => "other"
    };
}

Debug.log(kindOf(500));            // big int
Debug.log(kindOf(5));              // int
Debug.log(kindOf("abc"));          // string of 3
Debug.log(kindOf(new Animal()));   // animal cat
Debug.log(kindOf(null));           // null
Debug.log(kindOf(2.5));            // other
```

When no pattern matches, the switch throws an exception: end it with `_` when anything may come.

## return

<!-- keywords: return -->

`return value;` leaves a function with its value, and `return;` leaves a `void` one. A script's top level can `return`
too: the value is what the host's `script.Run()` gives back.

```asl
import { Debug } from System.Diagnostics;

function find(items: int[], wanted: int): int
{
    for (let i = 0; i < items.length; i++)
    {
        if (items[i] == wanted) return i;
    }
    return -1;
}

Debug.log(find([4, 7, 9], 7));   // 1
Debug.log(find([4, 7, 9], 5));   // -1
```
