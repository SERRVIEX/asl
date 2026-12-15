# Interfaces

An interface lists the methods and properties a class promises to have. Code written against the interface works with
every class that implements it.

## Declaring and implementing

<!-- keywords: interface, implements -->

```asl
import { Debug } from System.Diagnostics;

interface INamed
{
    function name(): string;
}

interface ISpeaker extends INamed       // an interface extends others: it has their members too
{
    function speak(): string;
}

class Sheep implements ISpeaker
{
    public function name(): string { return "dolly"; }
    public function speak(): string { return "baa"; }
}

class Robot implements ISpeaker
{
    public function name(): string { return "r2"; }
    public function speak(): string { return "beep"; }
}

const speakers: ISpeaker[] = [new Sheep(), new Robot()];
foreach (const s in speakers) Debug.log(s.name() + ": " + s.speak());
```

It prints `dolly: baa` and `r2: beep`. A class that implements `ISpeaker` owes the members of both interfaces; leaving
one out is an error:

```asl error
interface ISpeaker
{
    function speak(): string;
}

class Mute implements ISpeaker { }   // error ASL414: 'speak' is not written
```

An interface's methods have no bodies (C#'s default interface methods are not in ASL): a body shared by several classes
goes in an abstract class they extend.

```asl error
interface ISpeaker
{
    function speak(): string { return "..."; }   // error ASL228: an interface only names what its classes write
}
```

A class extends one class and implements any number of interfaces: `class Dog extends Animal implements IPet, ISpeaker`.
An abstract class can leave an interface's methods abstract, for a class further down to write.

## Properties in interfaces

An interface may ask for properties:

```asl
import { Debug } from System.Diagnostics;

interface IShape
{
    area: double { get; }
    function describe(): string;
}

class Square implements IShape
{
    public side: double;
    public Square(side: double) { self.side = side; }

    public area: double { get { return self.side * self.side; } }
    public function describe(): string { return $"a square of {self.area}"; }
}

const shape: IShape = new Square(3);
Debug.log(shape.area);         // 9.0
Debug.log(shape.describe());   // a square of 9.0
```

## Testing for an interface

```asl
import { Debug } from System.Diagnostics;

interface INamed
{
    function name(): string;
}

interface IPet
{
    function pat(): string;
}

class Dog implements INamed, IPet
{
    public function name(): string { return "rex"; }
    public function pat(): string { return "wag"; }
}

class Stone implements INamed
{
    public function name(): string { return "stone"; }
}

const things: INamed[] = [new Dog(), new Stone()];
foreach (const thing in things)
{
    if (thing is IPet pet) Debug.log(thing.name() + " " + pet.pat());   // rex wag
}
```

## Generic interfaces

An interface can take type parameters. A class can name itself in its own `implements`:

```asl
import { Debug } from System.Diagnostics;

interface ICopy<T>
{
    function copy(): T;
}

class Sheep implements ICopy<Sheep>
{
    public generation = 0;

    public function copy(): Sheep
    {
        return new Sheep() { generation = self.generation + 1 };
    }
}

const copier: ICopy<Sheep> = new Sheep();
Debug.log(copier.copy().copy().generation);   // 2
```

## The library's interfaces

| Interface | Has | Lets |
|---|---|---|
| `IComparable<T>` | `compareTo(other)` | ordering: `sort()`, `orderBy` |
| `IEquatable<T>` | `equals(other)` | equality in collections |
| `IDisposable` | `dispose()` | `using`: see [Exceptions](#exceptions) |
| `IFormattable` | `format(pattern)` | formats in `$"{x:pattern}"` |
| `Iterable<T>` | | `foreach` over it |
| `IComparer<T>` | `compare(a, b)` | an order given from outside: `list.sort(comparer)` |
| `IEqualityComparer<T>` | `equals(a, b)`, `getHashCode(x)` | an equality given from outside, for `Set` and `Map` |

```asl
import { Debug } from System.Diagnostics;
import { IComparable } from System;
import { List } from System.Collections;

class Score implements IComparable<Score>
{
    public points: int;
    public Score(points: int) { self.points = points; }
    public function compareTo(other: Score): int { return self.points - other.points; }
}

const scores = new List<Score> { new Score(30), new Score(10), new Score(20) };
scores.sort();
Debug.log(scores.select(s => s.points).toList().join(" "));   // 10 20 30
```

`IComparer<T>` and `IEqualityComparer<T>` are shown in [Collections](#collections).
