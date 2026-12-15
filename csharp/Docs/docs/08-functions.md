# Functions

## Declaring functions

<!-- keywords: function, return -->

A function is written the same way everywhere: at the top of a script, in a module, and in a class. The parameters
write their types after their names, and the return type comes after the parameters:

```asl
import { Debug } from System.Diagnostics;

function add(a: int, b: int): int
{
    return a + b;
}

function shout(text: string)          // no return type written: it is what the body returns
{
    return text.toUpper() + "!";
}

function log(text: string): void      // void: it returns nothing
{
    Debug.log(text);
}

Debug.log(add(2, 3));                 // 5
Debug.log(shout("hey"));              // HEY!
log("done");                          // done
```

A parameter written without a type holds `any`: `function show(value)`.

## Overloads

<!-- keywords: overload -->

Several functions may share a name when their parameters differ. A call takes the one its arguments fit best:

```asl
import { Debug } from System.Diagnostics;

function describe(n: int): string { return "an int"; }
function describe(n: double): string { return "a double"; }
function describe(text: string): string { return "text"; }
function describe(a: int, b: int): string { return "two ints"; }

Debug.log(describe(1));         // an int
Debug.log(describe(1.5));       // a double
Debug.log(describe("x"));       // text
Debug.log(describe(1, 2));      // two ints
```

## Default, optional and rest parameters

<!-- keywords: default, optional, ...rest, rest -->

```asl
import { Debug } from System.Diagnostics;

function greet(name: string, mark = "!"): string   // a default: used when the argument is left out
{
    return "hi " + name + mark;
}

function label(text?: string): string             // optional: null when left out
{
    return text ?? "none";
}

function sum(...values: int[]): int               // the rest: every other argument, as an array
{
    let total = 0;
    foreach (const v in values) total += v;
    return total;
}

Debug.log(greet("Ada"));        // hi Ada!
Debug.log(greet("Ada", "?"));   // hi Ada?
Debug.log(label());             // none
Debug.log(label("x"));          // x
Debug.log(sum(1, 2, 3));        // 6
Debug.log(sum());               // 0
Debug.log(sum([4, 5]));         // 9
```

## Spreading arguments

`...array` in a call gives each item as its own argument. A tuple gives each item to its own parameter:

```asl
import { Debug } from System.Diagnostics;
import { Math } from System;

function sum(...values: int[]): int
{
    let total = 0;
    foreach (const v in values) total += v;
    return total;
}

function show(label: string, count: int): string
{
    return label + " x" + count;
}

const numbers = [1, 2, 3];
Debug.log(sum(...numbers));          // 6
Debug.log(Math.max(...[3, 9, 4]));   // 9

const entry: [string, int] = ["corn", 2];
Debug.log(show(...entry));           // corn x2
```

## Parameters by name

<!-- keywords: props, destructured parameter -->

A parameter written as an object, `{ width = 8, fill = "." }: PadProps`, takes its arguments by name, each with its
default. It is how UI components take their props:

```asl
import { Debug } from System.Diagnostics;

type PadProps = { width?: int, fill?: string };

function pad(text: string, { width = 8, fill = "." }: PadProps): string
{
    let s = text;
    while (s.length < width) s = s + fill;
    return s;
}

Debug.log(pad("x", { width: 4 }));             // x...
Debug.log(pad("x", { }));                      // x.......
Debug.log(pad("x", { width: 3, fill: "-" }));  // x--
```

No object is made for each call: underneath they are named arguments. In markup they are attributes:
`<Card label="x" />`.

A name can be renamed (`{ title: heading }`), and the last may be `...rest`, an object of the other fields:

```asl
import { Debug } from System.Diagnostics;

type CardProps = { title: string, price?: int, rare?: bool };

function card({ title: heading, ...rest }: CardProps): string
{
    return heading + " " + JSON.stringify(rest);
}

Debug.log(card({ title: "Hay", price: 2 }));   // Hay {"price":2}
```

## ref, out and in

<!-- keywords: ref, out, in -->

Arguments are passed by value: a function gets a copy of a number or a struct, and a reference to an object. `ref`,
`out` and `in` pass the caller's variable itself:

| Parameter | The function |
|---|---|
| `ref x: T` | reads and writes the caller's variable |
| `out x: T` | must write the caller's variable before it returns |
| `in x: T` | reads the caller's variable, with no copy; it cannot write it |

```asl
import { Debug } from System.Diagnostics;

function fill(out a: int, ref b: int)
{
    a = 1;
    b++;
}

let a: int;
let b = 1;
fill(out a, ref b);
Debug.log(a);    // 1
Debug.log(b);    // 2
```

A struct passed by `ref` is changed in place:

```asl
import { Debug } from System.Diagnostics;

struct Point
{
    public x: int;
    public y: int;
}

function moveRight(ref p: Point)
{
    p.x += 10;
}

function moveCopy(p: Point)
{
    p.x += 10;            // changes the copy only
}

let p = new Point() { x = 1, y = 2 };
moveCopy(p);
Debug.log(p.x);           // 1
moveRight(ref p);
Debug.log(p.x);           // 11
```

`in` passes a struct with no copy, which makes a big struct faster to pass. It is written at the call or left out:

```asl
import { Debug } from System.Diagnostics;
import { Math } from System;

struct Vector3
{
    public x: double;
    public y: double;
    public z: double;
}

function length(in v: Vector3): double
{
    return Math.sqrt(v.x * v.x + v.y * v.y + v.z * v.z);
}

const v = new Vector3() { x = 2, y = 3, z = 6 };
Debug.log(length(v));        // 7.0
Debug.log(length(in v));     // 7.0
```

```asl error
struct Vector3
{
    public x: double;
}

function reset(in v: Vector3)
{
    v.x = 0;   // error ASL425: an in parameter is read only
}
```

- An `in` parameter cannot be written, nor a field of a struct through it (ASL425), nor passed on as `ref` (ASL439).
- A method of the struct called on it runs on a copy.
- An `in` that holds an object can still write the object's fields.

A `ref`, `out` or `in` parameter names a variable of the caller, which may be gone later. So a function written inside
cannot use one, and an async function or an iterator cannot take one (ASL440).

### Ref locals

<!-- keywords: ref local, ref final -->

A ref local is another name for a variable: a local, a parameter, a field, or an array's item. Writing to it writes
there:

```asl
import { Debug } from System.Diagnostics;

struct Point
{
    public x: int;
}

const points = [new Point(), new Point()];
ref p = ref points[1];
p.x = 9;
Debug.log(points[1].x);   // 9

const counts = [3, 4];
ref first = ref counts[0];
first++;
Debug.log(counts[0]);     // 4

ref final q = ref points[1];
Debug.log(q.x);           // 9
```

- A ref local names the variable it named when it was declared: in `ref e = ref items[i];`, changing `i` later does not
  move `e`.
- `ref final` only reads.
- A property or an indexer has no variable to name, so `ref` to one is an error (ASL439).
- A ref local cannot be used by a function written inside, nor declared in an async function or an iterator (ASL440).

## Functions as values

<!-- keywords: Func, Action, lambda, =>, arrow -->

A function is a value: it can be held in a variable, passed and returned. Its type is written
`(parameters) => result`, or with the library's `Func` and `Action`:

| Type | Is |
|---|---|
| `(a: int, b: int) => int` | takes two ints, returns an int |
| `Func<int, int, int>` | the same: the last type is the result |
| `Action<string>` | takes a string, returns nothing |
| `Action` | takes nothing, returns nothing |

An arrow writes a function in place: `(parameters) => expression`, or `(parameters) => { statements }`:

```asl
import { Debug } from System.Diagnostics;

type Op = (a: int, b: int) => int;

const twice: Func<int, int> = x => x * 2;           // the parameter's type comes from Func<int, int>
const add: Func<int, int, int> = (a, b) => { return a + b; };
const square = (x: int) => x * x;                    // typed parameters: a Func of its own
const minus: Op = (p, q) => p - q;
const say: Action<string> = s => Debug.log(s);
const label = (x: int): string => "n" + x;           // its return type written

Debug.log(twice(4));          // 8
Debug.log(add(2, 3));         // 5
Debug.log(square(5));         // 25
Debug.log(minus(9, 4));       // 5
say("hello");                 // hello
Debug.log(label(3));          // n3
```

The `=>` is always written: `(x: int) { ... }` is an error (ASL227).

A named function, a method and a library function are values too:

```asl
import { Debug } from System.Diagnostics;
import { Math } from System;

function twice(x: int): int { return x * 2; }
function square(x: int): int { return x * x; }

function compose(f: Func<int, int>, g: Func<int, int>): Func<int, int>
{
    return x => g(f(x));
}

const floor: Func<double, double> = Math.floor;
Debug.log(compose(twice, square)(3));   // 36
Debug.log(floor(2.7));                  // 2.0
```

### Fitting a function type

- Function types are structural: two types with the same parameters and result accept each other's values.
- A function may take fewer parameters than it is given: `xs.map(x => x * 2)` fits a callback of `(item, index)`.
- A function whose result is wanted as `void` has its result dropped.

```asl
import { Debug } from System.Diagnostics;

type Handler = (value: int, index: int) => void;

let total = 0;
const onlyValue: Handler = value => { total += value; };   // takes fewer than it is given
onlyValue(5, 0);
Debug.log(total);                                          // 5

type Twice = (x: int) => int;
type Double = (n: int) => int;
const t: Twice = x => x * 2;
const d: Double = t;                                       // the same shape: the same type
Debug.log(d(21));                                          // 42
```

Two functions are equal (`==`) when they are the same method on the same object.

### Delegates

<!-- keywords: delegate -->

A function type is a delegate, as in C#: `type HpChanged = (hp: int) => void;` is C#'s
`delegate void HpChanged(int hp);`. `Func` and `Action` are declared that way in the library, up to four arguments.

## Events

<!-- keywords: event, +=, -=, invoke -->

Functions join as C#'s delegates do: `a + b` is one function that calls `a` and then `b`, and `a - b` is `a` without
`b`. So a field of a function type is an event:

```asl
import { Debug } from System.Diagnostics;
import { List } from System.Collections;

class Health
{
    public changed: Action<int> = null;
    public died: Action = null;
    private hp = 100;

    public function damage(n: int)
    {
        self.hp -= n;
        self.changed?.invoke(self.hp);         // every handler, in the order they were added
        if (self.hp <= 0) self.died?.invoke();
    }
}

class Hud
{
    public shown = "";
    public function onHp(hp: int) { self.shown = $"hp {hp}"; }
}

const health = new Health();
const hud = new Hud();
const log = new List<string>();

health.changed += hud.onHp;                    // a method
health.changed += hp => log.add($"{hp}");      // a function written in place
health.died += () => log.add("dead");

health.damage(30);
Debug.log(hud.shown);                          // hp 70

health.changed -= hud.onHp;                    // hud no longer hears
health.damage(80);
Debug.log(hud.shown);                          // hp 70
Debug.log(log.join(", "));                     // 70, -10, dead
```

- `+=` adds to the end; the same function added twice is called twice.
- `-=` takes out the last place the function stands; nothing happens when it is not there.
- A call runs the functions that were there when it started.
- Taking out the last function leaves `null`, so call with `?.invoke(...)`.
- A joined `Func` gives the last function's result.
- A class may declare its own `+=`: see [Operators and conversions](#classes--operators-and-conversions).

## Closures

<!-- keywords: closure -->

A function made inside another keeps the variables it uses, and shares them:

```asl
import { Debug } from System.Diagnostics;

function counter(): Func<int>
{
    let n = 0;
    return () => { n++; return n; };
}

const c = counter();
c();
c();
Debug.log(c());      // 3

const other = counter();
Debug.log(other());  // 1
```

A `for` loop's variable is a new one each pass, as a `foreach`'s is, so a function made in a pass keeps that pass's
value:

```asl
import { Debug } from System.Diagnostics;
import { List } from System.Collections;

const fs = new List<Func<int>>();
for (let i = 0; i < 3; i++) fs.add(() => i);
Debug.log(fs[0]() + fs[1]() + fs[2]());   // 3
```

`self` in a function written in a method is the method's object, at any depth and after the method returns.

## Functions inside functions

A function can be declared inside another's body. It sees the locals around it, and may call itself:

```asl
import { Debug } from System.Diagnostics;

function total(items: int[]): int
{
    function add(sum: int, i: int): int
    {
        return i == items.length ? sum : add(sum + items[i], i + 1);
    }

    return add(0, 0);
}

Debug.log(total([1, 2, 3]));   // 6
```

## Generic functions

A function can take types as parameters, written in `<>`:

```asl
import { Debug } from System.Diagnostics;

function first<T>(items: T[]): T
{
    return items[0];
}

Debug.log(first(["x", "y"]));   // x
Debug.log(first<int>([5, 6]));  // 5
```

The types are worked out from the arguments, or written. See [Generics](#generics).

## Recursion

```asl
import { Debug } from System.Diagnostics;
import { StackOverflowException } from System;

function fib(n: int): int
{
    return n < 2 ? n : fib(n - 1) + fib(n - 2);
}

function forever(n: int): int
{
    return forever(n + 1) + 1;
}

Debug.log(fib(20));   // 6765

try
{
    forever(0);
}
catch (StackOverflowException e)
{
    Debug.log("too deep");   // too deep
}
```

Calls past the available stack throw a `StackOverflowException`, which can be caught. How deep that is depends on the
host's stack and the function: about 4,000 levels on a 1 MB thread.
