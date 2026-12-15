# Classes

A class describes objects: the data each holds (fields and properties) and what it does (methods). `new` makes an
object of it.

## Declaring a class

<!-- keywords: class, self, new -->

```asl
import { Debug } from System.Diagnostics;

class Animal
{
    public name: string;                   // a field: its name, then its type
    public age = 0;                        // a field with a start value: its type is the value's

    public Animal(name: string)            // a constructor: named as the class
    {
        self.name = name;
    }

    public function describe(): string     // a method
    {
        return $"{self.name} ({self.age})";
    }
}

const cat = new Animal("Tom");
cat.age = 3;
Debug.log(cat.describe());     // Tom (3)
Debug.log(cat.name);           // Tom
```

Inside a class, `self` is the object. A field without a value starts at its type's zero: `0`, `false` or `null`.

## Constructors

<!-- keywords: constructor -->

A constructor is named as its class. A class may have several, told apart by their parameters. A class without one
has an empty one:

```asl
import { Debug } from System.Diagnostics;

class Point
{
    public x: int;
    public y: int;

    public Point() { }

    public Point(x: int, y: int)
    {
        self.x = x;
        self.y = y;
    }

    public Point(both: int)
    {
        self.x = both;
        self.y = both;
    }
}

Debug.log(new Point().x);         // 0
Debug.log(new Point(2, 3).y);     // 3
Debug.log(new Point(5).x);        // 5
```

### Object initializers

<!-- keywords: object initializer -->

`new T(...) { field = value, ... }` sets fields and properties right after the constructor:

```asl
import { Debug } from System.Diagnostics;

class Dog
{
    public name = "";
    public tricks = 0;
}

const fido = new Dog() { name = "fido", tricks = 5 };
Debug.log(fido.name);      // fido
Debug.log(fido.tricks);    // 5
```

## Fields

### Static fields

<!-- keywords: static -->

A `static` field belongs to the class, not to each object. It is read through the class's name:

```asl
import { Debug } from System.Diagnostics;

class Ticket
{
    public static issued = 0;
    public number: int;

    public Ticket()
    {
        Ticket.issued++;
        self.number = Ticket.issued;
    }
}

new Ticket();
const second = new Ticket();
Debug.log(second.number);    // 2
Debug.log(Ticket.issued);    // 2
```

### Final fields

<!-- keywords: final -->

A `final` field is written where it is declared or in a constructor of its class, and nowhere else:

```asl
import { Debug } from System.Diagnostics;

class Mob
{
    public final id: int;
    public final kind = "mob";

    public Mob(id: int) { self.id = id; }
}

const mob = new Mob(7);
Debug.log(mob.id);       // 7
Debug.log(mob.kind);     // mob
```

```asl error
class Mob
{
    public final id: int;
    public Mob(id: int) { self.id = id; }

    public function reset() { self.id = 0; }   // error ASL425: 'id' is final
}
```

`const` is for a local that is set once; `final` is for a field set once, when the object is made. The object a
`final` field holds can still change inside: `final` keeps the field from naming another one.

## Properties

<!-- keywords: property, get, set, value -->

A property is read and written like a field, but runs code to do it. Automatic properties hold their value
themselves; others compute it:

```asl
import { Debug } from System.Diagnostics;

class Grid
{
    private cells: int[];

    public width: int { get; private set; }           // automatic; only the class sets it
    public weight: int { get; set; } = 1;             // automatic, with a start value
    public size: int                                  // computed
    {
        get { return self.cells.length; }
    }

    private _title = "";
    public title: string                              // both accessors written
    {
        get { return self._title; }
        set { self._title = value.trim(); }           // value: what is being assigned
    }

    public Grid(width: int, height: int)
    {
        self.width = width;
        self.cells = new int[width * height];
    }
}

const grid = new Grid(4, 3);
grid.weight = 3;
grid.title = "  map ";
Debug.log(grid.width);      // 4
Debug.log(grid.size);       // 12
Debug.log(grid.weight);     // 3
Debug.log(grid.title);      // map
```

```asl error
class Grid
{
    public width: int { get; private set; }
}

const grid = new Grid();
grid.width = 5;   // error ASL425: its set is private
```

## Indexers

<!-- keywords: indexer, self[ -->

An indexer lets an object be read and written with `[...]`. It is written `self[parameters]: Type`:

```asl
import { Debug } from System.Diagnostics;

class Grid
{
    private cells: int[];
    private width: int;

    public Grid(width: int, height: int)
    {
        self.width = width;
        self.cells = new int[width * height];
    }

    public self[x: int, y: int]: int
    {
        get { return self.cells[y * self.width + x]; }
        set { self.cells[y * self.width + x] = value; }
    }
}

const grid = new Grid(3, 3);
grid[2, 1] = 9;
grid[2, 1] += 1;
Debug.log(grid[2, 1]);      // 10
Debug.log(grid[0, 0]);      // 0
```

A class may have several indexers, told apart by the types of their indices:

```asl
import { Debug } from System.Diagnostics;
import { List } from System.Collections;

class Row
{
    private names = new List<string>();
    private values = new List<int>();

    public function add(name: string, value: int)
    {
        self.names.add(name);
        self.values.add(value);
    }

    public self[i: int]: int
    {
        get { return self.values[i]; }
    }

    public self[name: string]: int
    {
        get { return self.values[self.names.indexOf(name)]; }
    }
}

const row = new Row();
row.add("hp", 30);
row.add("mp", 12);
Debug.log(row[1]);        // 12
Debug.log(row["hp"]);     // 30
```

The indexer whose parameters are the indices' own types is used first, then the first one the indices convert to.

## Methods

<!-- keywords: method -->

A method is a function of a class, written with `function`. A `static` method belongs to the class, and has no `self`:

```asl
import { Debug } from System.Diagnostics;

class Temperature
{
    public celsius: double;

    public Temperature(celsius: double) { self.celsius = celsius; }

    public function fahrenheit(): double
    {
        return self.celsius * 9 / 5 + 32;
    }

    public static function fromFahrenheit(f: double): Temperature
    {
        return new Temperature((f - 32) * 5 / 9);
    }
}

Debug.log(new Temperature(100).fahrenheit());          // 212.0
Debug.log(Temperature.fromFahrenheit(32).celsius);     // 0.0
```

Methods can be overloaded as functions are: see [Overloads](#functions--overloads).

## Static classes

<!-- keywords: static class -->

A class of statics only is a `static class`. It cannot be made with `new`:

```asl
import { Debug } from System.Diagnostics;

static class Util
{
    public static count = 0;

    public static function twice(x: int): int
    {
        Util.count++;
        return x * 2;
    }
}

Debug.log(Util.twice(4));   // 8
Debug.log(Util.count);      // 1
```

## Inheritance

<!-- keywords: extends, super, virtual, override, abstract -->

A class `extends` one other class, and has everything it has. `super(...)` calls the base's constructor, first in a
constructor, and `super.method()` calls the base's version of a method:

```asl
import { Debug } from System.Diagnostics;

abstract class Animal
{
    protected name: string;

    public Animal(name: string) { self.name = name; }

    public abstract function speak(): string;               // each subclass writes its own

    public virtual function describe(): string               // a subclass may replace it
    {
        return self.name + " says " + self.speak();
    }
}

class Dog extends Animal
{
    public Dog(name: string) { super(name); }
    public override function speak(): string { return "woof"; }
}

class Puppy extends Dog
{
    public Puppy(name: string) { super(name); }
    public override function speak(): string { return "yip"; }
    public override function describe(): string { return "little " + super.describe(); }
}

Debug.log(new Dog("rex").describe());     // rex says woof
Debug.log(new Puppy("bit").describe());   // little bit says yip

const zoo: Animal[] = [new Dog("a"), new Puppy("b")];
foreach (const animal in zoo) Debug.log(animal.speak());
```

The loop prints `woof` and `yip`: an object held as its base type still runs its own overrides.

- `virtual` methods can be replaced with `override`.
- `abstract` methods have no body and must be replaced. Only an `abstract class` has them, and it cannot be made with
  `new`.
- A class that implements interfaces names them after `implements`: see [Interfaces](#interfaces).

## Access

<!-- keywords: public, private, protected, internal -->

| Modifier | Seen from |
|---|---|
| `public` | everywhere |
| `protected` | the class and the classes that extend it |
| `private` | the class only |
| `internal` | the module and its family (`Game.*`) |

A member written without one is `public`:

```asl error
class Safe
{
    private code = 1234;
    label = "safe";                 // public
}

const safe = new Safe();
const name = safe.label;
const c = safe.code;   // error ASL311: 'code' is private in 'Safe'
```

## Testing and converting classes

```asl
import { Debug } from System.Diagnostics;

class Animal { }
class Dog extends Animal
{
    public tricks = 2;
}
class Bird extends Animal { }

const some: Animal = new Dog();
Debug.log(some is Dog);        // true
Debug.log(some is Animal);     // true
Debug.log(some is Bird);       // false
Debug.log(some as Bird);       // null
if (some is Dog d) Debug.log(d.tricks);   // 2
Debug.log(((Dog)some).tricks); // 2
```

`(Bird)some` throws an `InvalidCastException`. See [Type operators](#operators--type-operators).

## toString, equals, getHashCode and compareTo

<!-- keywords: toString, equals, getHashCode, compareTo -->

Every value has `toString()`, `equals(other)` and `getHashCode()`, and a class may override them:

- `"" + value` and `$"{value}"` use `toString()`.
- `equals` and `getHashCode` are what `List.contains`, `Set` and `Map` keys use.
- `==` stays identity, unless the class declares `operator ==`.
- A class with `compareTo(other)` is ordered by it: `list.sort()`.

```asl
import { Debug } from System.Diagnostics;
import { List } from System.Collections;

class Card
{
    public rank: int;
    public suit: string;

    public Card(rank: int, suit: string)
    {
        self.rank = rank;
        self.suit = suit;
    }

    public override function toString(): string { return $"{self.rank}{self.suit}"; }

    public override function equals(other: any): bool
    {
        return other is Card c && c.rank == self.rank && c.suit == self.suit;
    }

    public override function getHashCode(): int { return self.rank * 31 + self.suit.length; }

    public function compareTo(other: Card): int { return self.rank - other.rank; }
}

const hand = new List<Card> { new Card(9, "h"), new Card(2, "s"), new Card(5, "d") };
Debug.log($"{hand[0]}");                       // 9h
Debug.log(hand.contains(new Card(2, "s")));    // true
Debug.log(new Card(2, "s") == new Card(2, "s"));   // false
hand.sort();
Debug.log(hand.join(" "));                     // 2s 5d 9h
```

## Operators and conversions

<!-- keywords: operator, implicit, explicit, operator += -->

A class or a struct can declare operators and conversions, as statics:

```asl
import { Debug } from System.Diagnostics;

struct Money
{
    public cents: int;

    public Money(cents: int) { self.cents = cents; }

    public static operator +(a: Money, b: Money): Money { return new Money(a.cents + b.cents); }
    public static operator -(a: Money): Money { return new Money(-a.cents); }
    public static operator ==(a: Money, b: Money): bool { return a.cents == b.cents; }
    public static operator !=(a: Money, b: Money): bool { return a.cents != b.cents; }
    public static operator <(a: Money, b: Money): bool { return a.cents < b.cents; }
    public static operator >(a: Money, b: Money): bool { return a.cents > b.cents; }

    public static implicit operator(m: Money): int { return m.cents; }        // used with no cast
    public static explicit operator(m: Money): byte { return (byte)m.cents; } // needs (byte)m

    public override function toString(): string { return $"${self.cents / 100}.{self.cents % 100:D2}"; }
}

const a = new Money(250);
const b = new Money(199);
Debug.log(a + b);                  // $4.49
Debug.log((-a).cents);             // -250
Debug.log(a == new Money(250));    // true
Debug.log(b < a);                  // true

const n: int = a;                  // implicit: no cast
Debug.log(n);                      // 250
Debug.log((byte)new Money(300));   // 44
Debug.log(a + 7);                  // 257
```

A binary operator is used when both sides convert to its parameters. Otherwise the numbers the sides convert to are
used: `a + 7` is `250 + 7`.

### In-place operators

A class may declare `+=` (and the other compound operators) itself, as C# 14 does. It is not static, takes one
parameter and returns nothing. `a += x` then calls it on what `a` holds, instead of `a = a + x`:

```asl
import { Debug } from System.Diagnostics;
import { List } from System.Collections;

class Bag
{
    public items = new List<string>();

    public operator +=(item: string)
    {
        self.items.add(item);
    }
}

class Player
{
    public final bag = new Bag();
}

const player = new Player();
player.bag += "apple";          // works on a final field: nothing is stored back
player.bag += "rope";
Debug.log(player.bag.items.join(", "));   // apple, rope
```
