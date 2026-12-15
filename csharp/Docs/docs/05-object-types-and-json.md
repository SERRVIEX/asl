# Object types and JSON

An object type is a list of fields. Any object that has those fields fits it.

## Declaring an object type

<!-- keywords: type, object type -->

```asl
import { Debug } from System.Diagnostics;

type Card = { title: string, price: int, rare?: bool };

const card: Card = { title: "Wheat", price: 3 };
Debug.log(card.title);         // Wheat
Debug.log(card.price * 2);     // 6
Debug.log(card);               // {"title":"Wheat","price":3}
```

An object written where a `Card` is wanted becomes a `Card`. It is checked: a field the type does not have, or a
required field that is missing, is an error:

```asl error
type Card = { title: string, price: int };

const card: Card = { title: "Wheat" };   // error ASL423: 'Card' needs 'price'
```

A field written without its type holds `any`: `{ style?, title: string }`.

## Objects have their own types

An object written on its own has the type its fields make:

```asl
import { Debug } from System.Diagnostics;

const a = { d: 23, name: "n", inner: { deep: true } };   // { d: int, name: string, inner: { deep: bool } }
Debug.log(a.d + 1);                // 24
Debug.log(a.inner.deep);           // true

const rows = [{ n: 1 }, { n: 2 }]; // an array of { n: int }
Debug.log(rows[1].n);              // 2
```

Two object types with the same fields are the same type, whether the type is written in place, named with `type`, or
made by an object. An object goes where an object type is wanted when it has every field that type needs:

```asl
import { Debug } from System.Diagnostics;

type Point = { x: int, y: int };

function length2(p: { x: int, y: int }): int
{
    return p.x * p.x + p.y * p.y;
}

const named: Point = { x: 3, y: 4 };
Debug.log(length2(named));            // 25
Debug.log(length2({ x: 1, y: 1 }));   // 2
```

Keywords work as field names: `{ default: "phone" }`, `options.default`.

## Optional fields

<!-- keywords: optional field, ?: -->

A field written `name?: Type` may be missing, so its type also takes `null`: `rare?: bool` is a `bool?`, and
`level?: int` an `int?`.

```asl
import { Debug } from System.Diagnostics;

type Item = { title: string, price: int, rare?: bool, level?: int };
const item: Item = { title: "Hay", price: 1 };

Debug.log(item.rare == null);   // true
Debug.log(item.level ?? 1);     // 1
if (item.rare) Debug.log("rare");
else Debug.log("common");       // common
```

A `bool?` is a condition as it is: `null` is false. JSON leaves a missing optional field out, and a JSON `null` for it
means the same as leaving it out.

## Spreads, shorthand and computed keys

<!-- keywords: spread, shorthand -->

```asl
import { Debug } from System.Diagnostics;

type Card = { title: string, price: int, rare?: bool };
const card: Card = { title: "Wheat", price: 3 };

const rare = { ...card, price: 9, rare: true };   // card's fields; a later field of the same name wins
Debug.log(rare);                                  // {"title":"Wheat","price":9,"rare":true}

const title = "Corn";
const price = 2;
const corn: Card = { title, price };              // shorthand: { title: title, price: price }
Debug.log(corn.title);                            // Corn

const key = "speed";
const made: any = { [key]: 5 };                   // a key worked out when it runs
Debug.log(made.speed);                            // 5
```

## Reading fields by name

<!-- keywords: Object.keys, Object.values, Object.entries, Object.fromEntries -->

`o["name"]` reads a field by its name. `Object` lists an object's fields:

```asl
import { Debug } from System.Diagnostics;
import { Object } from System;

const o: any = { a: 1, b: 2 };
Debug.log(o["a"]);                                 // 1
Debug.log(Object.keys(o));                         // ["a","b"]
Debug.log(Object.values(o));                       // [1,2]
Debug.log(Object.entries(o));                      // [["a",1],["b",2]]
Debug.log(Object.fromEntries([["x", 1], ["y", 2]]));   // {"x":1,"y":2}

foreach (const [name, value] in Object.entries(o))
{
    Debug.log($"{name}={value}");
}
```

It prints `a=1` and `b=2` at the end.

## Functions and methods in objects

A field can hold a function. An object can also have methods, written with their bodies:

```asl
import { Debug } from System.Diagnostics;

const tools = { double: (x: int) => x * 2 };
Debug.log(tools.double(5));    // 10

const box = {
    count: 1,
    label(): string { return "box"; }
};
Debug.log(box.label());        // box
```

## Combining object types

<!-- keywords: &, Omit, Pick, Partial, Required, intersection -->

| Type | Is |
|---|---|
| `A & B` | every field of `A` and of `B` |
| `Omit<T, "a" \| "b">` | `T` without the fields `a` and `b` |
| `Pick<T, "a">` | only the field `a` of `T` |
| `Partial<T>` | `T` with every field optional |
| `Required<T>` | `T` with every field required |

```asl
import { Debug } from System.Diagnostics;

type Named = { name: string };
type Priced = { price: int, rare?: bool };
type Item = Named & Priced;

const item: Item = { name: "Hay", price: 1 };
const cheap: Omit<Item, "rare"> = { name: "Seed", price: 0 };
const label: Pick<Item, "name"> = { name: "Corn" };
const draft: Partial<Item> = { price: 5 };
const full: Required<Priced> = { price: 2, rare: false };

Debug.log(item.name + cheap.name + label.name);   // HaySeedCorn
Debug.log(draft.name ?? "unnamed");               // unnamed
Debug.log(full.rare);                             // false
```

A field's name may be quoted, for names that are not words: `{ "aria-label"?: string }`.

## keyof

<!-- keywords: keyof -->

`keyof T` is the union of a type's public field and property names:

```asl
import { Debug } from System.Diagnostics;

type Card = { title: string, price: int };
type CardKey = keyof Card;        // "title" | "price"

const key: CardKey = "price";
Debug.log(key);                   // price
```

```asl error
type Card = { title: string, price: int };
const key: keyof Card = "weight";   // error ASL423
```

## Record

<!-- keywords: Record, index signature -->

`Record<string, V>` is an object whose fields are named when the program runs, each holding a `V`. It is written too as
`{ [key: string]: V }`:

```asl
import { Debug } from System.Diagnostics;
import { Object } from System;

const prices: Record<string, int> = { corn: 2, wheat: 3 };
prices["hay"] = 1;                       // a new field
prices.corn += 1;
Debug.log(prices["corn"] + prices.hay);  // 4
Debug.log(Object.keys(prices));          // ["corn","wheat","hay"]

const stock: { [item: string]: int } = { seeds: 4 };
Debug.log(stock["seeds"] * 2);           // 8
```

Keyed by a union of texts, a `Record` has exactly those fields:

```asl
import { Debug } from System.Diagnostics;

type Side = "left" | "right";
const pads: Record<Side, int> = { left: 4, right: 8 };
Debug.log(pads.left + pads.right);       // 12
```

A `Record` is held as an `any`. It goes where an `any` is wanted.

## JSON

<!-- keywords: JSON, JSON.parse, JSON.stringify -->

### Reading JSON

`JSON.parse(text)` makes objects, arrays, numbers, strings and booleans, given back as an `any`:

```asl
import { Debug } from System.Diagnostics;

const data = JSON.parse("""{ "cards": [{ "title": "A", "price": 2 }], "ok": true }""");
Debug.log(data.cards[0].title);      // A
Debug.log(data.ok);                  // true
Debug.log(data.missing);             // null
```

Put into a type, it is made that type field by field:

```asl
import { Debug } from System.Diagnostics;

type Card = { title: string, price: int };
type Shop = { cards: Card[], count: int };

const text = """{ "cards": [{ "title": "A", "price": 2 }], "count": 5 }""";
const shop: Shop = JSON.parse(text);
Debug.log(shop.cards[0].price + shop.count);   // 7
```

A missing field, or a field of the wrong kind, throws an exception that names it. Text that is not JSON throws too:

```asl
import { Debug } from System.Diagnostics;
import { Exception } from System;

type Card = { title: string, price: int };

try
{
    const card: Card = JSON.parse("""{ "title": "A" }""");
}
catch (Exception e)
{
    Debug.log(e.message().contains("price"));    // true
}

try
{
    JSON.parse("{ oops");
}
catch (Exception e)
{
    Debug.log(e.message().startsWith("Unexpected token"));   // true
}
```

### Writing JSON

`JSON.stringify(value)` writes objects by their fields (structs too), arrays, lists, numbers and strings:

```asl
import { Debug } from System.Diagnostics;
import { List } from System.Collections;

Debug.log(JSON.stringify({ a: 1, b: "x", c: [1, 2] }));   // {"a":1,"b":"x","c":[1,2]}
Debug.log(JSON.stringify(new List<int> { 1, 2 }));        // [1,2]
Debug.log(JSON.stringify([0.0 / 0.0, -0.0]));            // [null,0]
Debug.log(JSON.stringify({ a: 1, b: 2 }, ["b"]));         // {"b":2}
```

- `NaN` and the infinities are written `null`, and `-0` is `0`.
- The second argument keeps only the keys it lists, at every depth.
- The third indents: a number of spaces, or the text to indent with.

```asl
import { Debug } from System.Diagnostics;

const text = JSON.stringify({ a: 1, b: [2] }, null, 2);
Debug.log(text.split("\n").length);   // 6
```

`"" + value` writes an object or an array as JSON too.

## Adding fields through any

An object held as an `any` takes new fields:

```asl
import { Debug } from System.Diagnostics;
import { Object } from System;

const o: any = {};
o.name = "x";
o["count"] = 3;
Debug.log(Object.keys(o));       // ["name","count"]
Debug.log(JSON.stringify(o));    // {"name":"x","count":3}
```

The fields belong to the object, so every variable holding it sees them. A typed object keeps the fields of its type:
writing a field it does not have is an error.
