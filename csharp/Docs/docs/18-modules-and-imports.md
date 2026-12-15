# Modules and imports

## Scripts and modules

<!-- keywords: module, script -->

A program is one file or several. Each file is either:

- a **script**: statements at its top, run once from the first line. It may declare its own classes and functions, and
  can `return` a value to the host;
- a **module**: `module Game.Shop { ... }`, holding types, and functions and fields with no class around them.

The examples below that have several files show each after a `// file: Name.asl` line. Run as a folder, the program
starts at `Main.asl`.

```asl files
// file: Main.asl
import { Debug } from System.Diagnostics;
import { price, tax } from Game.Shop;

Debug.log(tax);                  // 5
Debug.log(price(2));             // 25
Debug.log(Game.Shop.price(1));   // 15

// file: Shop.asl
module Game.Shop
{
    import { List } from System.Collections;

    public tax = 5;                       // public: other modules use it
    const prices = numbers(3);            // no modifier: the module's own

    public function price(item: int): int { return prices[item] + tax; }

    function numbers(n: int): List<int>
    {
        const made = new List<int>();
        for (let i = 0; i < n; i++) made.add(i * 10);
        return made;
    }
}
```

A module's fields are set as it loads, each after the fields it reads, so their order across files does not matter.

## Who sees what

<!-- keywords: public, internal, private -->

| Written | Seen by |
|---|---|
| `public` | every file |
| `internal` | the module's family: `Game.Shop` and `Game.Bank` share `Game` |
| nothing | the module itself, in all its files |

Several files can be one module, and they see each other's members as their own:

```asl files
// file: Main.asl
import { Debug } from System.Diagnostics;
import { total } from Game.Shop;
import { fee } from Game.Bank;

Debug.log(total());   // 30
Debug.log(fee());     // 2

// file: ShopItems.asl
module Game.Shop
{
    const items = [10, 20];
    internal const discount = 2;
}

// file: ShopTotal.asl
module Game.Shop
{
    public function total(): int
    {
        let sum = 0;
        foreach (const item in items) sum += item;   // the module's own, from its other file
        return sum;
    }
}

// file: Bank.asl
module Game.Bank
{
    import { discount } from Game.Shop;              // internal: Game.Bank is of the same family

    public function fee(): int { return discount; }
}
```

A module outside the family, or a script, cannot reach `discount`:

```asl files
// file: Main.asl
import { Debug } from System.Diagnostics;
import { discount } from Game.Shop;

Debug.log(discount);   // error ASL311

// file: Shop.asl
module Game.Shop
{
    internal const discount = 2;
}
```

## Imports

<!-- keywords: import, from -->

`import { A, B } from Module;` names what a file uses: types, a module's public functions and fields, and the public
statics of a class:

```asl
import { Debug } from System.Diagnostics;
import { List, Map } from System.Collections;
import { Math, PI } from System.Math;

const sides = new List<int> { 3, 4 };
const names = new Map<int, string> { [3] = "triangle", [4] = "square" };
Debug.log(names[sides[1]]);           // square
Debug.log(Math.floorToInt(PI()));     // 3
```

`import { PI } from System.Math` takes the static of the class `Math` by itself: it is then written `PI()`, without
`Math.`.

A name written whole needs no import: `System.Math.max(1, 2)`, `Game.Shop.price(2)`.

Each import is checked, used or not:

- the module or type must exist;
- each name must be one it has, and not private to another module;
- no name may come from two places.

```asl error
import { Lisst } from System.Collections;   // error ASL309
```

## Naming a type

<!-- keywords: type alias -->

`type Name = Type;` gives a type a second name. Written `public` in a module, other files import it as they import a
class; without, it is the file's own, or its module's. A name takes type parameters too:

```asl
import { Debug } from System.Diagnostics;
import { List } from System.Collections;

type Clock = System.DateTime;
type Names = List<string>;
type Pair<T> = { a: T, b: T };

Debug.log(Clock.fromUnixMilliseconds(0).year());   // 1970

const names = new Names();
names.add("Ada");
Debug.log(names.count());                          // 1

const p: Pair<int> = { a: 1, b: 2 };
Debug.log(p.a + p.b);                              // 3
```

A `public type` in a module changes, with one line, every use of it in the program:

```asl files
// file: Main.asl
import { Debug } from System.Diagnostics;
import { Money, half } from Game.Bank;

const price: Money = 5;
Debug.log(half(price));   // 2.5

// file: Bank.asl
module Game.Bank
{
    public type Money = double;

    public function half(m: Money): Money { return m / 2; }
}
```

## Where a program starts

`script.Run()` runs a script's top-level statements. A program with none starts at `Program.run`, `Program.main`, or
the only `run` or `main` function there is:

```asl
import { Debug } from System.Diagnostics;

class Program
{
    public static function main(): void
    {
        Debug.log("started");   // started
    }
}
```

A host passes a program's other files as `ASLOptions.Sources`. `asl-run <folder>` runs the folder's `Main.asl` with all
its other files; for a UI folder, `App.asl`, its `App` mounted.

## The standard modules

| Module | Holds |
|---|---|
| `System` | `Math`, `Random`, `DateTime`, `TimeSpan`, `Guid`, `Promise`, `fetch`, `JSON`, the exceptions, `Platform`, `Format` |
| `System.Collections` | `List`, `Map`, `Set`, `Queue`, `Stack`, `PriorityQueue`, `KeyValue`, their interfaces |
| `System.Text` | `Strings`, `Numbers`, `StringBuilder`, `Regex` |
| `System.IO` | `File`, `Directory`, `Path` |
| `System.Net` | `Uri`, `HttpRequest`, `HttpResponse` |
| `System.Security` | `SHA256`, `SHA1`, `MD5`, `CRC32`, `Bytes` |
| `System.Diagnostics` | `Debug` |
| `React` and below | the UI: see [UI in ASL](#ui-in-asl) |
