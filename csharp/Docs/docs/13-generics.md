# Generics

A generic class or function takes types as parameters, written in `<>`. It is written once, and works for each type it
is given, checked as that type.

## Generic classes

<!-- keywords: generic, <T> -->

```asl
import { Debug } from System.Diagnostics;

class Box<T>
{
    public value: T;

    public Box(value: T) { self.value = value; }

    public function map<U>(f: (v: T) => U): Box<U>
    {
        return new Box<U>(f(self.value));
    }
}

class Pair<A, B>
{
    public first: A;
    public second: B;

    public Pair(first: A, second: B)
    {
        self.first = first;
        self.second = second;
    }
}

const numbers = new Box<int>(4);
const texts = numbers.map<string>(v => "n" + v);
Debug.log(texts.value);                   // n4
Debug.log(numbers.map(v => v * 2.5).value);   // 10.0

const pair = new Pair<string, int>("corn", 3);
Debug.log(pair.first + pair.second);      // corn3

const nested = new Box<Box<string>>(new Box<string>("in"));
Debug.log(nested.value.value);            // in
```

In `numbers.map(v => v * 2.5)`, `U` is worked out from what the function returns: a `double`.

A generic class can be extended, by a generic class or by one that fixes its type:

```asl
import { Debug } from System.Diagnostics;

class Box<T>
{
    public value: T;
    public Box(value: T) { self.value = value; }
}

class Labelled<T> extends Box<T>
{
    public label: string;
    public Labelled(value: T, label: string)
    {
        super(value);
        self.label = label;
    }
}

class IntBox extends Box<int>
{
    public IntBox() { super(7); }
}

Debug.log(new Labelled<bool>(true, "on").label);   // on
Debug.log(new IntBox().value + 1);                 // 8
```

## Generic functions

```asl
import { Debug } from System.Diagnostics;

function first<T>(items: T[]): T
{
    return items[0];
}

function describe<A, B>(a: A, b: B): string
{
    return $"{a} and {b}";
}

Debug.log(first(["x", "y"]));       // x
Debug.log(first<int>([5, 6]));      // 5
Debug.log(describe(1, "b"));        // 1 and b
```

The types are worked out from the arguments, or given in `<>`. A type parameter has no default: `<T = int>` is not
ASL.

## Constraints

<!-- keywords: constraint, extends, implements -->

`<T extends Base>` says each `T` must be a `Base` or extend it; `implements` names interfaces it must have. Inside, a
`T` is used as what its constraint says:

```asl
import { Debug } from System.Diagnostics;
import { List } from System.Collections;

interface IScored
{
    function score(): int;
}

class Animal
{
    public name: string;
    public Animal(name: string) { self.name = name; }
}

class Dog extends Animal implements IScored
{
    public Dog(name: string) { super(name); }
    public function score(): int { return self.name.length; }
}

class Kennel<T extends Animal implements IScored>
{
    private items = new List<T>();

    public function add(item: T) { self.items.add(item); }

    public function total(): int
    {
        let sum = 0;
        foreach (const a in self.items) sum += a.score();    // IScored's method
        return sum;
    }

    public function names(): string
    {
        return self.items.select(a => a.name).toList().join(", ");   // Animal's field
    }
}

const kennel = new Kennel<Dog>();
kennel.add(new Dog("rex"));
kennel.add(new Dog("fido"));
Debug.log(kennel.total());    // 7
Debug.log(kennel.names());    // rex, fido
```

A type that does not meet the constraint is an error:

```asl error
interface IScored
{
    function score(): int;
}

class Kennel<T implements IScored> { }
class Stone { }

const k = new Kennel<Stone>();   // error ASL418
```

A function's type parameters take constraints too:

```asl
import { Debug } from System.Diagnostics;
import { IComparable } from System;

function largest<T implements IComparable<T>>(items: T[]): T
{
    let best = items[0];
    foreach (const item in items)
    {
        if (item.compareTo(best) > 0) best = item;
    }
    return best;
}

class Level implements IComparable<Level>
{
    public n: int;
    public Level(n: int) { self.n = n; }
    public function compareTo(other: Level): int { return self.n - other.n; }
}

Debug.log(largest([new Level(3), new Level(9), new Level(4)]).n);   // 9
```

## Generic interfaces

```asl
import { Debug } from System.Diagnostics;

interface IStore<T>
{
    function put(item: T): void;
    function count(): int;
}

class Shelf implements IStore<string>
{
    private n = 0;
    public function put(item: string): void { self.n++; }
    public function count(): int { return self.n; }
}

const store: IStore<string> = new Shelf();
store.put("a");
store.put("b");
Debug.log(store.count());   // 2
```

The library's collections are generic: `List<T>`, `Map<K, V>`, `Set<T>`, `Promise<T>`, `Func<T, R>`. Generics nest:
`Map<string, List<Box<int>>>`.
