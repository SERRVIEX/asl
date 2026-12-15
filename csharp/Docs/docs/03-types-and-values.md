# Types and values

## The built-in types

<!-- keywords: bool, char, byte, int, long, float, double, string, void -->

| Type | Holds | Example |
|---|---|---|
| `bool` | `true` or `false` | `const alive = true;` |
| `byte` | 0 to 255 | `const b: byte = 255;` |
| `char` | one Unicode code point | `const c = 'A';` |
| `int` | 32-bit integer | `const hp = 100;` |
| `long` | 64-bit integer | `const big = 42L;` |
| `float` | 32-bit real | `const f = 1.5f;` |
| `double` | 64-bit real | `const d = 1.5;` |
| `string` | text | `const s = "text";` |
| `any` | anything, looked at when it runs | `let x: any = 5;` |
| `object` | anything, used only after a check | `const u: object = 5;` |
| `void` | no value: what a function gives that gives nothing | `function log(s: string): void` |

```asl
import { Debug } from System.Diagnostics;

const alive = true;
const b: byte = 255;
const letter = 'A';
const hp = 100;
const big = 42L;
const f = 1.5f;
const d = 1.5;
const text = "text";

Debug.log(alive);                  // true
Debug.log(b);                      // 255
Debug.log(letter);                 // A
Debug.log(hp);                     // 100
Debug.log(big);                    // 42
Debug.log(f);                      // 1.5
Debug.log(d);                      // 1.5
Debug.log(text);                   // text
Debug.log(typeof(long).name);      // long
```

Every value also has `toString()`, `equals(other)` and `getHashCode()`:

```asl
import { Debug } from System.Diagnostics;

Debug.log((42).toString() + "!");   // 42!
Debug.log("a".equals("a"));         // true
Debug.log(7.equals(7L));            // true
```

## Literals

<!-- keywords: true, false, 0x, 0b -->

```asl
import { Debug } from System.Diagnostics;

const whole = 42;            // int
const wide = 42L;            // long
const real = 1.5;            // double
const single = 1.5f;         // float
const letter = 'c';          // char
const text = "text";         // string
const hex = 0xFF;            // int, written in hexadecimal
const bits = 0b1010;         // int, written in binary
const million = 1_000_000;   // underscores separate digits

Debug.log(hex);              // 255
Debug.log(bits);             // 10
Debug.log(million);          // 1000000
Debug.log(whole + wide);     // 84
```

### Raw strings

<!-- keywords: """ -->

A raw string, between `"""` and `"""`, holds quotes and backslashes as they are written. On one line it holds what is
between the quotes. Over several lines, as in C#, its text starts on the line after the opening quotes, and the closing
quotes stand on a line of their own: their indentation is taken off every line.

```asl
import { Debug } from System.Diagnostics;

const one = """a "quoted" \word""";
Debug.log(one);              // a "quoted" \word

const lines = """
    first line
      indented two
    last line
    """;
Debug.log(lines.split("\n").length);   // 3
Debug.log("[" + lines.split("\n")[1] + "]");   // [  indented two]
```

Text beside the quotes of a raw string over several lines would be lost, so it is an error:

```asl error
const lost = """text here
and here""";   // error ASL114
```

### Verbatim strings

<!-- keywords: @"", verbatim -->

As in C#, `@"..."` holds backslashes as written, `""` is a quote in it, and it may run over lines. `$@"..."` (or
`@$"..."`) is a verbatim string with holes:

```asl
import { Debug } from System.Diagnostics;

const folder = "saves";
Debug.log(@"C:\games\new");             // C:\games\new
Debug.log(@"say ""hi""");               // say "hi"
Debug.log($@"C:\games\{folder}");      // C:\games\saves
```

Escapes in a string or a char: `\n` (new line), `\t` (tab), `\\`, `\"`, `\'`, `\0`, `é` (a code point):

```asl
import { Debug } from System.Diagnostics;

Debug.log("café");      // café
Debug.log("say \"hi\"");     // say "hi"
Debug.log("a\\b");           // a\b
```

## Numbers

### Arithmetic

Integer division is integer, and it rounds toward zero. `%` is the remainder, with the sign of the left side:

```asl
import { Debug } from System.Diagnostics;

Debug.log(7 / 2);       // 3
Debug.log(-7 / 2);      // -3
Debug.log(7 % 3);       // 1
Debug.log(-7 % 3);      // -1
Debug.log(7 / 2.0);     // 3.5
Debug.log(1 + 2L);      // 3
```

Mixing kinds gives the wider kind: an `int` and a `long` give a `long`; an integer and a `double` give a `double`.

```asl
import { Debug } from System.Diagnostics;

const sum = 1 + 2L;
const mixed = 2 * 1.5;
Debug.log(sum.getType().name);     // long
Debug.log(mixed.getType().name);   // double
```

### Overflow and the values that are not numbers

Integers wrap when they pass their range. Dividing an integer by zero throws `DivideByZeroException`; a real divided by
zero gives an infinity:

```asl
import { Debug } from System.Diagnostics;

let b: byte = 255;
b++;
Debug.log(b);                     // 0
Debug.log(int.maxValue + 1);      // -2147483648
Debug.log(0.1 + 0.2);             // 0.30000000000000004
Debug.log(1f / 3f);               // 0.33333334
Debug.log(1.0 / 0.0);             // Infinity
Debug.log(-1.0 / 0.0);            // -Infinity
Debug.log(0.0 / 0.0);             // NaN
Debug.log(double.isNaN(0.0 / 0.0));   // true
```

`NaN` never equals anything, itself included: test it with `double.isNaN(x)`. The same value compares equal across
kinds:

```asl
import { Debug } from System.Diagnostics;

const nan = 0.0 / 0.0;
Debug.log(nan == nan);     // false
Debug.log(42 == 42L);      // true
Debug.log(42 == 42.0);     // true
Debug.log(1.5f == 1.5);    // true
Debug.log('A' == 65);      // true
```

### Limits

<!-- keywords: maxValue, minValue -->

```asl
import { Debug } from System.Diagnostics;

Debug.log(int.maxValue);     // 2147483647
Debug.log(int.minValue);     // -2147483648
Debug.log(long.maxValue);    // 9223372036854775807
Debug.log(double.NaN);       // NaN
```

### How numbers print

A `double` prints its shortest exact digits, always with its point. A `float` prints its own digits:

```asl
import { Debug } from System.Diagnostics;

Debug.log(3.0);              // 3.0
Debug.log(0.1);              // 0.1
Debug.log(1e21);             // 1E+21
Debug.log(2.5f);             // 2.5
Debug.log(1.0 / 3.0);        // 0.3333333333333333
```

To choose the digits, format the number: `$"{x:0.00}"`. See [Interpolation and formats](#standard-library--interpolation-and-formats).

### Conversions

<!-- keywords: cast -->

`(T)value` converts a value to a type. A real becomes an integer by dropping its fraction (toward zero), then wrapping
into the type's range. `NaN` and the infinities become `0`, on every machine:

```asl
import { Debug } from System.Diagnostics;

Debug.log((int)3.99);            // 3
Debug.log((int)-3.99);           // -3
Debug.log((char)66);             // B
Debug.log((int)'a');             // 97
Debug.log((int)4294967297L);     // 1
Debug.log((double)7);            // 7.0
Debug.log((int)3e10);            // -64771072
Debug.log((byte)300.7);          // 44
Debug.log((int)(0.0 / 0.0));     // 0
```

A conversion that loses nothing needs no cast: an `int` goes into a `long` or a `double` as it is. One that may lose
something needs the cast, and so does a `long` to a `double` (a `double` holds only 53 bits exactly):

```asl
import { Debug } from System.Diagnostics;

const small = 7;
const wide: long = small;        // no cast: nothing is lost
const real: double = small;
const back = (int)wide;          // a cast: a long may not fit an int
const fromWide = (double)wide;   // a cast: a long may not fit a double exactly
Debug.log(wide + back);          // 14
Debug.log(real + fromWide);      // 14.0
```

To round a real instead of dropping its fraction: `Math.floorToInt`, `Math.ceilToInt` and `Math.roundToInt` (halves away
from zero):

```asl
import { Debug } from System.Diagnostics;
import { Math } from System;

Debug.log(Math.floorToInt(2.7));    // 2
Debug.log(Math.ceilToInt(2.1));     // 3
Debug.log(Math.roundToInt(2.5));    // 3
Debug.log(Math.roundToInt(-2.5));   // -3
```

### Numbers from text

<!-- keywords: parse, tryParse -->

```asl
import { Debug } from System.Diagnostics;

Debug.log(int.parse("-12"));          // -12
Debug.log(double.parse("2.5"));       // 2.5
Debug.log(long.parse("9000000000"));  // 9000000000
Debug.log(bool.parse("true"));        // true

let n: int;
const ok = int.tryParse("42", out n);
Debug.log(ok);                          // true
Debug.log(n + 1);                       // 43
Debug.log(int.tryParse("4 2", out n));  // false
```

Parsing is strict: a sign, digits, and for a real a point and an exponent. A space, or anything else, is a
`FormatException` from `parse` and `false` from `tryParse`:

```asl
import { Debug } from System.Diagnostics;
import { FormatException } from System;

try
{
    int.parse(" 1");
}
catch (FormatException e)
{
    Debug.log("not a number");   // not a number
}
```

## Nullable values

<!-- keywords: null, int?, ?? -->

A type ending in `?` also takes `null`. Classes and `string` take `null` already; numbers, `bool`, `char` and structs
take it with `?`:

```asl
import { Debug } from System.Diagnostics;

let maybe: int? = null;
Debug.log(maybe ?? 9);         // 9
maybe = 3;
Debug.log(maybe! + 1);         // 4
Debug.log(maybe == 3);         // true

let label: string? = null;
label ??= "filled";            // set only when null
Debug.log(label);              // filled
```

- `a ?? b` is `a`, or `b` when `a` is `null`.
- `a ??= b` sets `a` to `b` only when `a` is `null`.
- `value!` says the value is not `null`, and throws if it is.
- `a?.b` reads `b`, or gives `null` when `a` is `null`.

After a check that a value is not `null`, it is used as the type without `?`:

```asl
import { Debug } from System.Diagnostics;

function twice(n: int?): int
{
    if (n == null) return 0;
    return n * 2;               // n is an int here
}

Debug.log(twice(4));            // 8
Debug.log(twice(null));         // 0
```

See [Narrowing](#unions-and-narrowing--narrowing).

## Arrays

<!-- keywords: array, new int[] -->

An array holds a fixed number of items of one type. `new T[n]` makes one of zeros (or `null`s, or `false`s); a literal
makes one of its items:

```asl
import { Debug } from System.Diagnostics;

const counts = new int[4];         // [0, 0, 0, 0]
counts[1] += 3;
Debug.log(counts);                 // [0,3,0,0]
Debug.log(counts.length);          // 4

const words = ["a", "b", "c"];     // a string[]
Debug.log(words[2]);               // c

const rows = new int[2][];         // an array of arrays
rows[0] = [1, 2];
rows[1] = [3];
Debug.log(rows[0][1] + rows[1][0]);   // 5
```

Reading outside an array throws an `OutOfRangeException`. There are no `int[,]` arrays: use arrays of arrays.

### The type of a literal

A literal takes the type its items share: `[2, 4, 5]` is an `int[]`, `[1, 2.5]` a `double[]`. Items of different kinds
make a union, and an item is narrowed with `is` before a member of one kind is used:

```asl
import { Debug } from System.Diagnostics;

const mixed = [2, "hello", { name: "rex" }];   // (int | string | { name: string })[]
foreach (const item in mixed)
{
    if (item is { name: string } named) Debug.log(named.name);   // rex
}
```

### Spreads

`...` puts every item of another array in place:

```asl
import { Debug } from System.Diagnostics;

const some = [1, 2, 3];
const all = [0, ...some, 4];
Debug.log(all);                    // [0,1,2,3,4]
```

Arrays have many methods (`map`, `filter`, `sort`, `join`...): see [Collections](#collections).

## Tuples

<!-- keywords: tuple -->

A tuple is an array with a type for each item:

```asl
import { Debug } from System.Diagnostics;

const entry: [string, int] = ["corn", 2];
Debug.log(entry[0]);               // corn
Debug.log(entry[1] + 1);           // 3

const rows: [string, int][] = [["corn", 2], ["hay", 1]];
let total = 0;
foreach (const [name, count] in rows) total += count;
Debug.log(total);                  // 3
```

A tuple is also an array of its items' union: `[string, int]` is a `(string | int)[]` too.

## Destructuring

<!-- keywords: destructuring, ...rest -->

A local can take an object's fields or an array's items by name:

```asl
import { Debug } from System.Diagnostics;

type Card = { title: string, price: int, rare?: bool };
const card: Card = { title: "Wheat", price: 3, rare: true };

const { title, price = 0, ...rest } = card;
Debug.log(title);                  // Wheat
Debug.log(price);                  // 3
Debug.log(rest);                   // {"rare":true}

const { title: heading } = card;   // renamed
Debug.log(heading);                // Wheat

const [first, second = 2, ...others] = [1, 5, 7, 9];
Debug.log(first);                  // 1
Debug.log(second);                 // 5
Debug.log(others);                 // [7,9]
```

- A default (`price = 0`) is used when the field or the item is not there.
- `...rest` takes what is left: the other fields, or the other items.
- An array, a tuple and a `List` destructure the same way; so does each item of a `foreach`.
