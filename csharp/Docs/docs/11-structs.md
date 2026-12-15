# Structs

A struct is a value: assigning it, passing it or storing it copies it. Use structs for small data such as vectors,
colours, money and grid positions. Everything a class has, a struct has too, except inheritance.

## Declaring a struct

<!-- keywords: struct -->

```asl
import { Debug } from System.Diagnostics;

struct Vec
{
    public x: int;
    public y: int;

    public Vec(x: int, y: int)
    {
        self.x = x;
        self.y = y;
    }

    public function length2(): int { return self.x * self.x + self.y * self.y; }

    public static operator +(a: Vec, b: Vec): Vec { return new Vec(a.x + b.x, a.y + b.y); }
    public static operator *(a: Vec, k: int): Vec { return new Vec(a.x * k, a.y * k); }

    public override function toString(): string { return $"({self.x},{self.y})"; }
}

const a = new Vec(1, 2);
const b = new Vec(3, 4);
Debug.log(a + b);             // (4,6)
Debug.log(a * 3);             // (3,6)
Debug.log(b.length2());       // 25
```

## Values are copied

<!-- keywords: copy, value type -->

```asl
import { Debug } from System.Diagnostics;

struct Vec
{
    public x: int;
    public y: int;
}

const a = new Vec() { x = 1, y = 2 };
let b = a;                    // a copy
b.x = 10;
Debug.log(a.x);               // 1
Debug.log(b.x);               // 10

function bump(v: Vec): Vec
{
    v.x += 100;               // changes its own copy
    return v;
}

const bumped = bump(a);
Debug.log(bumped.x);          // 101
Debug.log(a.x);               // 1
```

A collection keeps its own copy too: change what `list[0]` gives, then write it back with `list[0] = changed`:

```asl
import { Debug } from System.Diagnostics;
import { List } from System.Collections;

struct Vec
{
    public x: int;
}

const list = new List<Vec> { new Vec() { x = 1 } };
let first = list[0];
first.x = 5;
Debug.log(list[0].x);         // 1
list[0] = first;
Debug.log(list[0].x);         // 5
```

To change a struct where it lies, pass it `ref`, or name it with a ref local:

```asl
import { Debug } from System.Diagnostics;

struct Vec
{
    public x: int;
}

function bumpInPlace(ref v: Vec)
{
    v.x += 100;
}

let r = new Vec() { x = 1 };
bumpInPlace(ref r);
Debug.log(r.x);               // 101

const points = [new Vec(), new Vec()];
ref p = ref points[1];
p.x += 1;
Debug.log(points[1].x);       // 1
```

See [ref, out and in](#functions--ref-out-and-in).

## Zero values

<!-- keywords: zero value -->

A struct declared with no value is all zeros, and `new Vec()` makes one even when the struct declares other
constructors. An array of structs starts with every item zero, and its items are changed in place:

```asl
import { Debug } from System.Diagnostics;

struct Vec
{
    public x: int;
    public y: int;
    public Vec(x: int, y: int) { self.x = x; self.y = y; }
}

let zero: Vec;
Debug.log(zero.x + zero.y);   // 0
Debug.log(new Vec().x);       // 0

const arr = new Vec[2];
arr[1].y = 5;
Debug.log(arr[1].y);          // 5
Debug.log(arr[0].y);          // 0
```

## Equality

<!-- keywords: struct equality -->

A struct that does not declare `equals` and `getHashCode` compares field by field. Two structs with the same field
values are `==`, `equals`, and have the same hash, so a struct works as a `Set` item or a `Map` key:

```asl
import { Debug } from System.Diagnostics;
import { Set } from System.Collections;

struct Cell
{
    public x: int;
    public y: int;
    public Cell(x: int, y: int) { self.x = x; self.y = y; }
}

const a = new Cell(1, 2);
const b = new Cell(1, 2);
Debug.log(a == b);                              // true
Debug.log(a.equals(b));                         // true
Debug.log(a.getHashCode() == b.getHashCode());  // true

const visited = new Set<Cell>();
visited.add(a);
Debug.log(visited.contains(new Cell(1, 2)));    // true
```

Fields are compared by value: numbers as numbers, text by its characters, a struct field by its own `equals`, and an
object field by its `equals`. A struct that declares `equals` uses its own.

## Field order

<!-- keywords: @Sequential -->

A struct's fields are laid out as the engine chooses. `@Sequential` keeps them in the order written, for a host that
reads the memory:

```asl
import { Debug } from System.Diagnostics;
import { Sequential } from System;

@Sequential
struct Pixel
{
    public r: byte;
    public g: byte;
    public b: byte;
}

const p = new Pixel() { r = 255 };
Debug.log(p.r);               // 255
```

## Structs in any and JSON

A struct put in an `any` is a copy of its own: changing it there changes only that copy. Its fields and methods are
reached through the `any`. JSON writes a struct by its fields:

```asl
import { Debug } from System.Diagnostics;

struct Vec
{
    public x: int;
    public y: int;
    public function length2(): int { return self.x * self.x + self.y * self.y; }
}

const v = new Vec() { x = 1, y = 2 };
const held: any = v;
held.x = 9;
Debug.log(held.length2());        // 85
Debug.log(v.x);                   // 1
Debug.log(JSON.stringify(v));     // {"x":1,"y":2}
```
