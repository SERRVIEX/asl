# Names and forms

A declaration writes the name first and the type after it. This chapter shows how names are written, the shape of each
kind of declaration, and comments.

## Naming

<!-- keywords: camelCase, PascalCase -->

| What | Case | Examples |
|---|---|---|
| functions, methods, properties | camelCase | `add`, `toString()`, `list.removeAt(0)`, `Math.floorToInt(x)` |
| fields and variables, a module's too | camelCase | `self.health`, `let visits = 0;` |
| parameters and locals | camelCase | `function price(item: int)`, `const total = 3;` |
| classes, structs, interfaces, enums, `type`s, modules | PascalCase | `List<T>`, `IPet`, `type CardProps`, `module Game.Shop` |
| enum members | PascalCase | `Mood.Calm` |
| UI components (functions used as tags) | PascalCase | `function InventoryPanel()`, `<InventoryPanel />` |
| hooks | camelCase, starting with `use` | `useState`, `useInventory` |

Capitals inside a name count as one word: `uiScale`, `isNaN`, `toJSON`. When a method already uses a name, the private
field behind it takes an underscore:

```asl
import { Debug } from System.Diagnostics;

class Counter
{
    private _count = 0;

    public function count(): int { return self._count; }
    public function bump() { self._count++; }
}

const counter = new Counter();
counter.bump();
counter.bump();
Debug.log(counter.count());   // 2
```

A host that calls into a script uses these same names: `script.Call("Game.Shop.price", 2)`.

## The shape of declarations

Every declaration names first, then gives the type after a colon. One program with each kind:

```asl
import { Debug } from System.Diagnostics;

type Handler = (value: int) => void;              // a function type, named
type Size = "small" | "large";                    // a union of texts, named

interface IShape
{
    function area(): double;                      // what an implementer has
}

class Square implements IShape
{
    public side: double;                          // a field: name, then type
    public label = "square";                      // or its value, which gives the type
    public static made = 0;                       // one for the whole class

    public Square(side: double)                   // a constructor: the class's name
    {
        self.side = side;
        Square.made++;
    }

    public function area(): double { return self.side * self.side; }   // a method

    public perimeter: double { get { return self.side * 4; } }         // a property
}

function describe(shape: IShape, size: Size = "small"): string   // a function, a parameter with a default
{
    return $"{size}: {shape.area()}";
}

const square = new Square(3);
Debug.log(describe(square));            // small: 9.0
Debug.log(square.perimeter);            // 12.0
Debug.log(Square.made);                 // 1

const show: Handler = value => Debug.log(value * 2);
show(21);                               // 42
```

The rest of the forms each have a chapter: indexers and operators in [Classes](#classes), `ref` and `out` in
[Functions](#functions), generics in [Generics](#generics).

## const and let

<!-- keywords: const, let -->

A local is `const` when it is set once, and `let` when it is assigned again. The type comes from the value:

```asl
import { Debug } from System.Diagnostics;

const name = "Ada";          // a string, set once
let score = 0;               // an int, written again
score = score + 5;
let ratio: double = 1;       // a type written: 1 is held as a double
let found: string? = null;   // null alone says nothing of the type, so it is written
let later: int;              // no value yet: its type is written
later = 7;

Debug.log(name);             // Ada
Debug.log(score);            // 5
Debug.log(ratio);            // 1.0
Debug.log(found ?? "none");  // none
Debug.log(later);            // 7
```

A `const` written again is an error:

```asl error
const limit = 10;
limit = 11;          // error ASL425: 'limit' is a const and cannot be assigned
```

A `let` with neither a type nor a value is an error too: `let x;` does not say what `x` holds.

## Statements and blocks

A statement ends with `;`. A block is statements in braces. Every function body and every branch may be a block:

```asl
import { Debug } from System.Diagnostics;

const hp = 25;
if (hp < 30)
{
    Debug.log("hurt");          // hurt
    Debug.log("find a potion"); // find a potion
}
else Debug.log("fine");
```

## Comments

<!-- keywords: //, /*, /** -->

```asl
import { Debug } from System.Diagnostics;

// a line comment, to the end of the line
/* a block comment,
   over several lines */
const n = 1 /* or inside a line */ + 1;
Debug.log(n);   // 2
```

### Doc comments

A doc comment, `/** ... */`, sits directly above what it documents. Editors show it on hover, and each `@param` beside
its argument while a call is written:

```asl
import { Debug } from System.Diagnostics;

/**
 * The price of a number of items, with the tax.
 *
 * @param count How many, 0 or more.
 * @param each The price of one.
 * @returns What they cost together.
 * @throws ArgumentException When `count` is below 0.
 * @example
 * total(3, 10)   // 35
 */
function total(count: int, each: int): int
{
    return count * each + 5;
}

Debug.log(total(3, 10));   // 35
```

- The first paragraph says what it is or does. It is Markdown: `code`, **bold**, lists.
- `@param name` once for each parameter, in order. `@returns` for what it gives back (not for `void`).
- `@throws Type` for what it throws, and when. `@example` is code, to the next tag.
- `@see` points at what goes with it. `@deprecated` says what to use instead. `@typeParam T` describes a type
  parameter.
- A field, a property, a type or an enum member takes the description alone.
