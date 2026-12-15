# any and object

## any

<!-- keywords: any -->

`any` holds anything, and anything can be done with it. What is done is looked up on what it holds, when the code runs:

```asl
import { Debug } from System.Diagnostics;

let a: any = 5;
Debug.log(a + 1);          // 6
Debug.log(a * 1.5);        // 7.5
Debug.log(a == 5);         // true

a = "five";
Debug.log(a.length);       // 4
Debug.log(a.toUpper());    // FIVE

a = [1, 2, 3];
a[1] = 20;
Debug.log(a);              // [1,20,3]

a = null;
Debug.log(a == null);      // true
```

A parameter written without a type is an `any`, and so is `let x = null;`.

> **Note:** Prefer types. Every use of an `any` costs a lookup while the code runs; typed code is decided when it
> compiles.

## Members through any

Fields, properties, methods, indexers and operators are found on the value it holds. This works for strings, numbers,
arrays, collections, objects, structs, enums, functions and host objects alike. A member that is not there reads as
`null`:

```asl
import { Debug } from System.Diagnostics;
import { List } from System.Collections;

class Puppy
{
    public name: string;
    public tricks = 0;
    public Puppy(name: string) { self.name = name; }
    public function speak(): string { return "yip"; }
    public legs: int { get { return 4; } }
}

enum Mood { Calm, Angry }

const pet: any = new Puppy("bit");
Debug.log(pet.speak());    // yip
pet.tricks = 4;
Debug.log(pet.tricks);     // 4
Debug.log(pet.legs);       // 4
Debug.log(pet.wings);      // null

const list: any = new List<int> { 3, 1, 2 };
list.add(0);
list.sort();
Debug.log(list[0]);        // 0

const mood: any = Mood.Angry;
Debug.log(mood);           // Angry
```

A value a field cannot take throws an exception where it is assigned. Arithmetic on text through an `any` reads the
text as a number, and gives `NaN` when it is not one:

```asl
import { Debug } from System.Diagnostics;

const two: any = "2";
const ab: any = "ab";
Debug.log(two * 3);        // 6.0
Debug.log(ab * 3);         // NaN
```

## Functions through any

`f(...)` calls the function an `any` holds. An arrow put in an `any` needs no parameter types: its parameters are `any`,
and a function that returns nothing gives `null`:

```asl
import { Debug } from System.Diagnostics;

function twice(x: int): int { return x * 2; }

const f: any = x => x * 3;
Debug.log(f(5));           // 15

const g: any = twice;      // a function as a value
Debug.log(g(21));          // 42
```

The arguments of such a call:

- are worked out once each, from left to right;
- when **missing**, take the function's defaults, or `null` when there is none;
- when **extra**, are ignored, unless a `...rest` parameter collects them;
- are converted as assigning them to the parameter would convert them.

An explicit `null` is an argument, so it does not select a default.

```asl
import { Debug } from System.Diagnostics;

function greet(name: string, mark = "!"): string { return "hi " + name + mark; }

const h: any = (x, y) => "" + x + y;
Debug.log(h(1));           // 1null
Debug.log(h(1, 2, 3));     // 12

const g: any = greet;
Debug.log(g("Ada"));       // hi Ada!
Debug.log(g("Ada", "?"));  // hi Ada?
```

A function in an `any` goes back into a function type: `const k: (x: int) => int = f;`.

## From any to a type

An `any` goes into any type with no cast, checked as it goes:

```asl
import { Debug } from System.Diagnostics;
import { InvalidCastException } from System;

class Dog { }
class Bird { }

const number: any = 3;
const i: int = number;
const d: double = number;
Debug.log(i);              // 3
Debug.log(d);              // 3.0

const pet: any = new Dog();
const dog: Dog = pet;
try
{
    const bird: Bird = pet;
}
catch (InvalidCastException e)
{
    Debug.log("not a bird");   // not a bird
}
```

A struct put in an `any` is a copy of its own.

## Sorting out what an any holds

Test what it holds with `is`, and use it as that type in the branch:

```asl
import { Debug } from System.Diagnostics;
import { List } from System.Collections;

class Animal
{
    public function name(): string { return "animal"; }
}

const mixed = new List<any> { 1, "two", new Animal(), null };
foreach (const m in mixed)
{
    if (m is int n) Debug.log(n + 1);
    else if (m is string s) Debug.log(s.length);
    else if (m is Animal a) Debug.log(a.name());
    else Debug.log("null");
}
```

It prints `2`, `3`, `animal` and `null`.

## object

<!-- keywords: object -->

`object` holds anything too, but nothing can be done with it until `is` or a cast says what it is. Use it for values
that must be checked before they are used. `object` is C#'s `object`; `any` is C#'s `dynamic`.

```asl
import { Debug } from System.Diagnostics;

function read(key: string): object
{
    return key == "name" ? "Ada" : 7;
}

const name = read("name");
if (name is string s) Debug.log(s.length);   // 3

const count = (int)read("count");            // a cast, checked when it runs
Debug.log(count + 1);                        // 8
```

```asl error
const u: object = "text";
const n = u.length;   // error ASL310
```
