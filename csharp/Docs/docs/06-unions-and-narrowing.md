# Unions and narrowing

## Unions and literal types

<!-- keywords: union, |, literal type -->

A union type holds a value of any of its members. A literal type holds exactly one value: `"row"` is the type whose only
value is the text `"row"`.

```asl
import { Debug } from System.Diagnostics;

type Direction = "row" | "column";
type Size = "small" | "large" | int;

let dir: Direction = "row";
let size: Size = "small";
size = 12;
let maybe: string | null = null;

Debug.log(dir);                  // row
Debug.log(dir.length);           // 3
Debug.log(size == 12);           // true
Debug.log(maybe == null);        // true
```

A value that is none of the members is an error:

```asl error
type Direction = "row" | "column";
const dir: Direction = "diagonal";   // error ASL423
```

- A union of strings is held as a string and used as one: `dir == "row"`, `dir.length`.
- A union of different kinds is used only after narrowing it to one of its members, with `is` (below). Only `==` and
  `!=` take it as it is.

A `?:` written where a union is wanted is checked branch by branch:

```asl
import { Debug } from System.Diagnostics;

type Direction = "row" | "column";

function layout(wide: bool): Direction
{
    return wide ? "row" : "column";
}

Debug.log(layout(false));        // column
```

## Narrowing

<!-- keywords: narrowing, is -->

What a check proves is known wherever the program can only arrive having passed it. After `s is int n`, `n` is an
`int`; after an early `return`, the rest knows the other case:

```asl
import { Debug } from System.Diagnostics;

type Size = "small" | "large" | int;

function describe(s: Size): string
{
    if (s is int n) return "number " + (n + 1);
    return "word " + s;           // here s is a string
}

Debug.log(describe(4));           // number 5
Debug.log(describe("large"));     // word large
```

| Check | After it |
|---|---|
| `x != null` | an `int?` is an `int` |
| `u is string` | a `string \| int` is a `string`, and in the `else` an `int` |
| `a is Dog` | an `Animal` is a `Dog` |
| `x = 5` | an `int?` is an `int` |

```asl
import { Debug } from System.Diagnostics;

class Animal { }
class Dog extends Animal
{
    public function fetch(): string { return "ball"; }
}

function play(a: Animal): string
{
    if (a is Dog) return a.fetch();   // a is a Dog here
    return "nothing";
}

function next(x: int?): int
{
    if (x == null) return 0;
    return x + 1;                     // x is an int from here on
}

Debug.log(play(new Dog()));           // ball
Debug.log(play(new Animal()));        // nothing
Debug.log(next(41));                  // 42
```

### Where it holds

- In the branch the check guards.
- After an early `return`, `throw`, `break` or `continue`.
- On the right of `&&` and `||`.
- In each side of `?:`, and in a loop's body: `while (x != null && x > 0)`.

```asl
import { Debug } from System.Diagnostics;

function big(n: int?): bool
{
    return n != null && n > 3;     // on the right of &&, n is an int
}

function size(n: int?): string
{
    return n == null ? "none" : $"{n * 2}";
}

Debug.log(big(5));                 // true
Debug.log(big(null));              // false
Debug.log(size(4));                // 8
```

It applies to locals, parameters, `self`, statics, and the fields read off them:

```asl
import { Debug } from System.Diagnostics;

type Card = { title: string, level?: int };

function nextLevel(card: Card): int
{
    if (card.level == null) return 1;
    return card.level + 1;          // card.level is an int here
}

Debug.log(nextLevel({ title: "a" }));            // 1
Debug.log(nextLevel({ title: "b", level: 4 }));  // 5
```

### What ends it

A write ends it, and a loop forgets what its body writes. A function written inside another knows only what never
changes. A narrowed field is checked again where it is read, so if another reference cleared it meanwhile, the read
throws an exception instead of giving a wrong value.

## Type predicates

<!-- keywords: predicate, x is T -->

A function can say what it proves. The return type `p is Cat` says that the parameter `p` is a `Cat` wherever the
function returned `true`:

```asl
import { Debug } from System.Diagnostics;

class Pet
{
    public name: string;
    public Pet(name: string) { self.name = name; }
}

class Cat extends Pet
{
    public Cat(name: string) { super(name); }
    public function purr(): string { return self.name + " purrs"; }
}

function isCat(p: Pet): p is Cat
{
    return p is Cat;
}

const pets: Pet[] = [new Pet("Rex"), new Cat("Tom")];
foreach (const p in pets)
{
    if (isCat(p)) Debug.log(p.purr());   // Tom purrs
}
```

A call to it narrows as `is` does: in the branch, after an early `return`, and on the right of `&&`.
