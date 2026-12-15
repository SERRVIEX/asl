# Operators

## Arithmetic

<!-- keywords: ++, --, % -->

`+ - * / %`, unary `-` and `+`, and `++` and `--` before or after a variable. `x++` gives the value before it adds
one, `++x` the value after:

```asl
import { Debug } from System.Diagnostics;

let x = 5;
const a = x++;
Debug.log(a);              // 5
Debug.log(x);              // 6
const b = ++x;
Debug.log(b);              // 7

Debug.log(2 + 3 * 4);      // 14
Debug.log((2 + 3) * 4);    // 20
Debug.log(7 / 2);          // 3
Debug.log(7 % 3);          // 1
Debug.log(-x);             // -7
```

Integers stay integers: `7 / 2` is `3`. See [Numbers](#types-and-values--numbers) for overflow, mixed kinds and
division by zero.

## Assignment

<!-- keywords: +=, -=, *=, /=, <<= -->

`=`, and the compound forms `+= -= *= /= %= &= |= ^= <<= >>= >>>= ??=`. `x += 4` is `x = x + 4`:

```asl
import { Debug } from System.Diagnostics;

let x = 10;
x += 4;
Debug.log(x);              // 14
x *= 2;
Debug.log(x);              // 28
x <<= 1;
Debug.log(x);              // 56
x %= 5;
Debug.log(x);              // 1

let b: byte = 250;
b += 10;                   // keeps the byte: wraps past 255
Debug.log(b);              // 4
```

## Comparison and equality

<!-- keywords: ==, !=, <, <=, >, >= -->

`== != < <= > >=` give a `bool`.

- Numbers compare by value, across their kinds: `42 == 42.0`.
- Strings compare by their text.
- Objects compare by identity: two objects are equal only when they are one. A class can change that with
  `operator ==` or `equals`.
- Structs compare field by field.
- Functions are equal when they are the same method on the same object.

```asl
import { Debug } from System.Diagnostics;

class Card
{
    public price: int;
    public Card(price: int) { self.price = price; }
}

struct Point
{
    public x: int;
    public y: int;
}

Debug.log(42 == 42.0);              // true
Debug.log("te" + "xt" == "text");   // true
Debug.log(3 < 2);                   // false

const a = new Card(10);
const b = new Card(10);
Debug.log(a == b);                  // false
Debug.log(a == a);                  // true

const p = new Point() { x = 1, y = 2 };
const q = new Point() { x = 1, y = 2 };
Debug.log(p == q);                  // true
```

Text is ordered with `compareTo`, which gives a negative int, zero, or a positive int:

```asl
import { Debug } from System.Diagnostics;

Debug.log("apple".compareTo("banana") < 0);   // true
Debug.log("b".compareTo("b"));                // 0
```

## Logical

<!-- keywords: &&, ||, ! -->

`&&` (and), `||` (or) and `!` (not). The right side of `&&` and `||` runs only when it decides the answer:

```asl
import { Debug } from System.Diagnostics;

let checks = 0;
function check(result: bool): bool
{
    checks++;
    return result;
}

Debug.log(true && !false);            // true
Debug.log(false && check(true));      // false
Debug.log(checks);                    // 0
Debug.log(true || check(true));       // true
Debug.log(checks);                    // 0
Debug.log(false || check(true));      // true
Debug.log(checks);                    // 1
```

## Bitwise

<!-- keywords: &, |, ^, ~, <<, >>, >>> -->

`&` (and), `|` (or), `^` (exclusive or), `~` (not), `<<` and `>>` (shifts). `>>` keeps the sign; `>>>` fills with
zeros:

```asl
import { Debug } from System.Diagnostics;

Debug.log(0b1100 & 0b1010);   // 8
Debug.log(0b1100 | 0b1010);   // 14
Debug.log(0b1100 ^ 0b1010);   // 6
Debug.log(~0);                // -1
Debug.log(1 << 4);            // 16
Debug.log(-16 >> 2);          // -4
Debug.log(-16 >>> 28);        // 15
```

Flag enums combine with them: see [Enums and flags](#enums-and-flags).

## The conditional operator

<!-- keywords: ?: -->

`condition ? a : b` is `a` when the condition is true, and `b` otherwise:

```asl
import { Debug } from System.Diagnostics;

const hp = 70;
const size = hp > 50 ? "big" : "small";
Debug.log(size);                       // big

const give = false;
const bonus: int? = give ? 7 : null;   // a value and null: an int?
Debug.log(bonus ?? 0);                 // 0
```

## Null operators

<!-- keywords: ??, ?., ??=, ! -->

| Operator | Gives |
|---|---|
| `a ?? b` | `a`, or `b` when `a` is `null` |
| `a ??= b` | sets `a` to `b` only when `a` is `null` |
| `a?.b` | `a.b`, or `null` when `a` is `null` |
| `a?.f()` | calls `f`, or gives `null` when `a` is `null` |
| `a!` | `a`, which must not be `null`: it throws a `NullReferenceException` when it is |

```asl
import { Debug } from System.Diagnostics;

class Dog
{
    public legs = 4;
    public function bark(): string { return "woof"; }
}

let dog: Dog? = null;
Debug.log(dog?.legs ?? 0);          // 0
Debug.log(dog?.bark() ?? "quiet");  // quiet

dog ??= new Dog();
Debug.log(dog?.legs);               // 4
Debug.log(dog!.bark());             // woof
```

`a?.legs` on an `int` member gives an `int?`: it may be `null`.

## Type operators

<!-- keywords: is, as, typeof, getType -->

| Operator | Gives |
|---|---|
| `x is T` | whether `x` holds a `T` |
| `x is T name` | the same, and names the value as a `T` where it is true |
| `x as T` | `x` as a `T`, or `null` when it is not one |
| `(T)x` | `x` as a `T`; a conversion for numbers, and an `InvalidCastException` when an object is not one |
| `typeof(T)` | the type `T`, as a value |
| `x.getType()` | the type of what `x` holds |

```asl
import { Debug } from System.Diagnostics;

class Animal { }
class Dog extends Animal
{
    public function fetch(): string { return "ball"; }
}
class Cat extends Animal { }

const pet: Animal = new Dog();
Debug.log(pet is Dog);                  // true
Debug.log(pet is Cat);                  // false
if (pet is Dog d) Debug.log(d.fetch()); // ball
Debug.log(pet as Cat == null);          // true
Debug.log(((Dog)pet).fetch());          // ball
Debug.log(typeof(Dog).name);            // Dog
Debug.log(pet.getType().name);          // Dog
```

`is` also takes patterns: `x is > 0`, `x is { name: string }`. See [Switch as a value](#control-flow--switch-as-a-value).

## Joining text with +

`+` with a string on either side joins text. It works from left to right, so the order matters:

```asl
import { Debug } from System.Diagnostics;

Debug.log("a" + 1 + 2);       // a12
Debug.log(1 + 2 + "a");       // 3a
Debug.log("x" + 2.5);         // x2.5
Debug.log("x" + 'y');         // xy
Debug.log('a' + 1);           // 98

const none: string? = null;
Debug.log("[" + none + "]");  // []
Debug.log("" + [1, 2]);       // [1,2]
```

A `char` and an `int` add as numbers. A null `string` joins as nothing; any other `null` writes `null`. An object or
an array is written as JSON. For text with values in it, `$"..."` is clearer: see [Interpolation and formats](#standard-library--interpolation-and-formats).

## Precedence

From tightest to loosest:

| Operators | |
|---|---|
| `x.y  f(x)  a[i]  x++  x--  x!  x?.y` | primary |
| `+x  -x  !x  ~x  ++x  --x  (T)x` | unary |
| `*  /  %` | multiplicative |
| `+  -` | additive |
| `<<  >>  >>>` | shift |
| `<  >  <=  >=  is  as` | relational |
| `==  !=` | equality |
| `&` | |
| `^` | |
| `\|` | |
| `&&` | |
| `\|\|` | |
| `??` | |
| `?:` | conditional |
| `=  +=  ...  ??=  =>` | assignment, arrows |

```asl
import { Debug } from System.Diagnostics;

Debug.log(1 + 2 * 3 == 7 && true);    // true
Debug.log(1 << 2 + 1);                // 8
const none: int? = null;
Debug.log(none ?? 1 + 1);             // 2
```

Types can declare their own operators: see [Operators and conversions](#classes--operators-and-conversions).
