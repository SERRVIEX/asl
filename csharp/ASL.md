# ASL — the language

ASL 1.0 (Advanced Scripting Language) is a statically typed scripting language. The compiler
generates bytecode for Forge, a virtual machine with its own garbage collector.
The [C#](README.md) and [Rust](../rust/README.md) implementations share a bytecode format.
Explore the [standard library](Library/System/) or see [Writing UI in ASL](UI.md).

Declarations put the name before the type: `name: string`, `age: int { get; set; }`,
`function add(a: int, b: int): int`. Functions use braces for their bodies, in modules and classes alike.
Constructors are named as their class. Properties, indexers and operators are described below.

## Names

| what | how | examples |
|---|---|---|
| functions, methods, properties | camelCase | `add`, `toString()`, `list.removeAt(0)`, `Math.floorToInt(x)`, `Screens.present(...)` |
| fields and variables (a module's too) | camelCase | `self.health`, `let visits = 0;`, `const styles = StyleSheet.create({...});` |
| parameters and locals | camelCase | `function price(item: int)`, `const total = ...` |
| classes, structs, interfaces, enums, `type`s, modules | PascalCase | `List<T>`, `IPet`, `type CardProps = {...}`, `module Game.Shop` |
| enum members | PascalCase | `Mood.Calm` |
| UI components (a function markup names as a tag) | PascalCase | `function InventoryPanel(): Tag`, `<InventoryPanel />` |
| hooks | camelCase, `use` first | `useState`, `useInventory` |
| constants written in capitals | as written | `Math.PI()`, `Math.E()`, `double.NaN`, `JSON` |

Words in capitals inside a name are a word: `uiScale`, `isNaN`, `toJSON`. A private field is named like any other
(`private items: T[];`); when a method already has the name, the field takes an underscore (`private _count: int;`
beside `count()`). The host that calls into a script uses these names too: `script.Call("Game.Shop.price", 2)`.

## Doc comments

What is public is documented with a doc comment, TSDoc's style, directly above it (attributes may sit between). Editors
show it on hover, and each `@param` beside its argument while a call is written:

```asl
/**
 * Shows a notification now, or schedules it for later.
 *
 * @param request What it says (`content`) and when (`trigger`: null for now, a number of seconds, or a trigger).
 * @returns The notification's identifier, to cancel it with.
 * @throws InvalidOperationException When the platform has no notifications.
 * @example
 * await scheduleNotificationAsync({ content: { title: "Ready" }, trigger: 60 });
 */
public async function scheduleNotificationAsync(request: NotificationRequestInput): Promise<string> { ... }
```

- The first paragraph says what it is or does. More paragraphs may follow. It is Markdown: `code`, **bold**, lists.
- `@param name` once for each parameter, in order: what it is, what it takes, its default when that matters.
- `@returns` for what it gives back (not for `void`). `@throws Type` for what it throws, and when.
- `@example` is code: everything after it, to the next tag.
- `@see` points at what goes with it. `@deprecated` says what to use instead.
- A field, a property, a type or an enum member: the description alone. A type's own parameters: `@typeParam T`.
- `//` comments are for the code's reader and say why. `/** */` is for whoever calls it.

## Files, modules, imports

A file is either a **module** — `module Game.Shop { ... }` — or a **script** (statements at the top, run
once; it may declare classes and functions of its own). A module holds types, and also **functions and
fields of its own, with no class around them** (static):

```asl
module Game.Shop
{
    import { List } from System.Collections;

    public tax = 5;                              // public: importable, or Game.Shop.tax
    const prices = numbers(3);                   // no modifier = private: every file of Game.Shop
    internal function mark(): string { return "!"; }   // internal: the module's family (all of Game.*)

    public function price(item: int): int { return prices[item] + tax; }
    function numbers(n: int): List<int> { const made = new List<int>(n); for (let i = 0; i < n; i++) { made.add(i * 10); } return made; }
}
```

Fields are set when the module loads, in order. Import names:

```asl
import { List, Map } from System.Collections;     // types from a module
import { Math, Random } from System;
import { price, tax } from Game.Shop;             // a module's public functions and fields, used bare
import { View, Text } from React.Native;
import { useState } from React.Hooks;      // from a CLASS: its public statics, used bare
```

`Game.Shop.price(2)` also works without an import. An import is checked as it is written, used or not: from a module or
a type there is, each name one it has, none private to another module, and no name from two places.

Several files are one program (the host passes the others as `ASLOptions.Sources`; `Tools/asl-run <folder>`
runs `Main.asl` with the folder's other files, or a UI folder's `App.asl`, its `App` mounted as React's
`root.render(<App />)` does).
`ASLScript.Run()` runs the top-level statements first; without those it chooses `Program.run`, `Program.main`,
or the sole `run` or `main` function. Generated methods use `invoke` for closures and `main` for a script body,
with a numeric suffix when that name occurs in the file.

## Types and values

`bool byte char int long float double string any object` and `void`. Literals: `42`, `42L`, `1.5`, `1.5f`,
`'c'`, `"text"`, `"""raw multi-line"""`, `@"C:\verbatim ""q"""`, `0xFF`, `0b1010`, `1_000`. Integer division is integer (`7 / 2`
is 3). A double prints with its point (`3.0`); a float with its own digits.

A real converted to an integer truncates toward zero and wraps modulo the target width, on every machine.
NaN and either infinity become zero. This applies to casts, constant expressions and real values read from `any`:
`(int)3e10` is `-64771072`, `(byte)300.7` is `44`, and `(long)1e19` is `-8446744073709551616`.
Real-to-`char` conversion wraps to unsigned 16 bits; character literals and text still hold whole Unicode code points.
`Math.floorToInt`, `ceilToInt` and `roundToInt` first apply their rounding rule, then the same integer conversion;
`roundToInt` rounds halves away from zero.

```asl
const name = "Ada";                // the type inferred, never written again (an error to)
let later: int;                    // no value yet: its type written
let score = 0;                     // let only for what is written again
let ratio: double = 1;             // a type, when one is needed, after the name
let maybe: int? = null;            // nullable value
const counts = new int[8];
const words = ["a", "b"];          // a string[]
const rows = new int[3][];         // jagged (no int[,])
```

An array literal takes a common element type when its items fit one: `[2, 4, 5]` is `int[]`, `[1, 2.5]` is
`double[]`. Mixed kinds form a union: `[2, 'c', "hello", { name: "hehe" }]` is
`(int | char | string | { name: string })[]`. Narrow an item with `is` before using a member specific to its kind.
An array's `getType()` reports its actual array type, including through `any`.

Locals are `const`, `let` only for one assigned again. Their types are inferred (`const rows = items.map(...)`,
`const ask = useGame("nav")`); a type is written where one is needed — parameters, fields with no value, `let shown: Item? = null;`.

Object types, unions and aliases:

```asl
type Card = { title: string, price: int, rare?: bool };   // an object type: an object literal where one is wanted becomes it
const card: Card = { title: "Wheat", price: 3 };           // checked: a field it has not, or one it needs and lacks, is an error
type Direction = "row" | "column";                         // a union of literal types
type Size = "small" | "large" | int;
let size: Size = "small";                                   // "huge" or 1.5 would be an error
size = 12;
if (size is int n) { n = n + 1; }                           // narrowed before it is used as one of its members
let maybe: string | null = null;
```

**Narrowing**: what a check proves is known where control can only arrive having passed it. After `x != null` an
`int?` is an `int`; after `u is string` a `string | int` is a `string` (and in the `else` an `int`); after `a is Dog`
an `Animal` is a `Dog`; after `x = 5` an `int?` is an `int`. It holds in the branch, after an early `return`,
`throw`, `break` or `continue` (`if (card.level == null) return;`), on the right of `&&` and `||`, in each side of
`?:` and in a loop's body (`while (x != null && x > 0)`). It applies to locals, parameters, `self`, statics and the
fields read off them (`card.price.bucks`). A write ends it, a loop forgets what it writes, and a function written
inside knows only what its constants are. A narrowed read is checked, so one made wrong elsewhere (another reference
clearing the field) is an exception where it is read.

An object literal standing alone has its own type: `let a = { d: 23, asd: "asd", ad: {} };` is a
`{ d: int, asd: string, ad: {} }` (`a.d` an int, `a.x` an error), `let rows = [{ n: 1 }, { n: 2 }];` an array of
them. An object type is its fields: one written in place (`p: { x: int, y?: int }`), one named with `type`, and a
literal's with the same fields are the same type. An object type's fields are named by what it holds — data read
from JSON keeps its keys as they are written there.
Keywords are names in object keys and after a dot: `{ default: "phone" }`, `{ default?: string }`, `options.default`.

`any` holds anything, and anything is done with it — `a.name`, `a.name = 3`, `a[i]`, `a + 1`, `a < b` — looked up on
what it holds when it runs (a missing member is `null`, a value a field cannot take an exception there); it goes into
any type with no cast, checked as it goes (`const s: string = a.name;`). `object` holds anything too, but nothing is
done with it until `is` or a cast narrows it. Prefer types; `any` costs a lookup each use.

Writing a new field on a script object through `any` adds it: `const o: any = {}; o.name = "x";`.
Aliases see the same fields. Added fields can hold any kind of value; `Object.keys`, object spread, JSON and printing
include them. Typed objects keep their declared fields: a field absent from their type is a compile error.

Calls work the same way: `a.method(...)` finds the member on the value it holds, and `f(...)` calls the function it
holds. This includes strings, numbers, arrays, collections, script objects, boxed structs, delegates and host objects.
An arrow assigned to `any`, or passed to a dynamic call, needs no parameter types: `const f: any = x => x * 2;`
and `f(3)` gives `6`. Parameters with no type or default are `any`; an omitted return gives `null`.

Dynamic arguments are evaluated once, from left to right. Missing arguments use the function's defaults, or `null`
when there is no default; extra arguments are ignored, and `...rest` collects them into its array. An explicit `null`
is an argument, so it does not select a default. Each supplied value is converted as assignment to the parameter
would convert it (including unboxing numbers to the requested kind). Functions cross typed boundaries too:
`const g: (x: int) => int = f;` works, and putting `g` back in an `any` retains the original function's argument rules.
ASL overloads are selected from the values supplied; ordinary typed calls retain their compile-time checks.
Properties use their getters and setters through `any`, including inherited ones; script indexers use the same
argument conversions as calls (`grid[1, 1]`, `list[0] = 7`). A boxed `char` keeps its character and an enum keeps its
member name, type and numeric equality.

Dynamic numeric operators convert strings, booleans and null as JavaScript does: `"2" * 3` through `any` gives
`6.0`, `"ab" * 3` gives a boxed `double.NaN`, and `null` converts to zero. Coercion gives a double so NaN and infinity
remain representable; operations on two existing numeric boxes keep ASL's numeric kinds. Comparisons with NaN are
false (`!=` is true), and two strings compare as text. Typed arithmetic retains its compile-time operand rules.

A union of strings is held as a string and used as one (`d == "row"`, `d.length`); a union of different kinds is held
as `any` and is narrowed with `is` before use (only `==` and `!=` take it as it is, comparing what it holds:
`size == "large"`). `c ? "column" : "row"` where a union (or an object type) is wanted is checked branch by branch.
A `type` names any type: `type Rows = List<Card>;`.

`let` is for what changes, `const` for what is set once (a `const` is a binding never written again — any value, a
list or a call's result too, not only a constant). Inference is done when compiling, so they are exactly as fast as
a written type; only `any` is looked at while running. A module's own fields take them too —
`const styles = StyleSheet.create({...});`, `let visits = 0;` — and `for (let i = 0; ...)`,
`foreach (const item in items)`. A value that says nothing of its type needs it written: `let shown: Item? = null;`,
`const twice: Func<int, int> = x => x * 2;`.

Text: `$"hp {hp} of {max}"`, with width and format: `$"{gold,8:N0}"`, `{ratio:P0}`, `{x:0.00}`, `{id:D3}`.
Numeric formats use English conventions (`$"{0.25:P0}"` is `25%`). `$@"..."` is verbatim with holes.
`string.format("{0} has {1:0.0} hp", name, hp)` as C#'s (`String.format` the same); a keyword's statics are on it:
`int.parse`, `double.tryParse`, `string.join`. `Debug.log(x)` takes any value (an `object`), no `"" +`.
`string.join(", ", parts)` takes an array or read-only list of any element type; `StringBuilder.append(value)` takes
any value (null adds nothing). `string.isEmpty(s)`, methods `length substring indexOf contains startsWith endsWith
replace split trim toUpper toLower charAt`, `text[i]`, `foreach (const c in text)` (its characters). Lengths and
positions are code points: `"😀".length` is 1, and a `char` is a whole code point. `substring(start)` takes the rest
of the text; `substring(start, count)` takes that many characters. `substring` and `charAt` outside the text give
`""` and `'\0'`; `text[i]` outside it is an exception. A null `string` joins as nothing (`"[" + none + "]"` is
`[]`); any other null (an `any`, an `int?`) writes `null`. Numbers from text: `int.parse(s)`,
`let n: int; int.tryParse(s, out n)`, `double.parse`, `long.parse`, `bool.parse`, `int.maxValue` — strictly: a sign,
digits, for a real a point and an exponent, no spaces. `char.isLetter(c) isDigit isWhiteSpace toUpper toLower`. An
array's or a string's length: `.length`. A double prints its shortest digits with its point (`3.0`, `0.1`, `1E+21`), a
float its own (`0.33333334`); the three that are no number print `NaN`, `Infinity`, `-Infinity`, which `double.parse`
reads back. `double.isNaN(x)` tests for NaN.

Operators: arithmetic, `== != < <= > >=`, `&& || !`, bitwise `& | ^ ~ << >> >>>`, `?:`, `??`, `??=`,
`a?.b` (null when `a` is null; an `int` member gives `int?`), `value!` (not null), `x is Dog d` (tests and names),
`x as Dog`, casts `(int)x`, `typeof(T)`.

`JSON.parse(text)` makes real objects (each of the object type its keys make), arrays and numbers, as an `any` — read
them as one (`data.cards[0].title`), or put them in a type (`let shop: Shop = JSON.parse(text);`: made that type field
by field, a missing field or one of the wrong kind an exception naming it). `JSON.stringify(value)` writes objects by
their fields, structs too, arrays, lists, numbers (`-0` is `0`, `NaN` and the infinities
`null`) and strings; `JSON.stringify(value, ["only", "these"], 2)` keeps those keys (at every depth) and indents (a
number of spaces, or the text given). The third argument is optional: `JSON.stringify(value, ["b"])`.
Bad text throws `Unexpected token ... at position n` (or `Unexpected end of JSON input`, `Unterminated string ...`).

TOML and XML are typed (`import { TOML, TomlTable, TomlArray, TomlValue, XML, XmlElement } from System;`).
`TOML.parse(text)` gives a `TomlTable`: read by a dotted path (`doc["server.port"]` a `TomlValue?`, the union
`string | int | long | double | bool | TomlTable | TomlArray`, or typed: `doc.getInt("server.port", 8080)`,
`getString`, `getLong`, `getDouble`, `getBool`, `getTable`, `getArray`), written with `doc["a.b"] = 1` or
`doc.set(path, value)` (null removes; the tables on the way are made), `has`, `remove`, `keys()`; a `TomlArray` reads
`arr[0]`, `arr.getInt(0)`, `add`, `set`, `removeAt`, `values()`, `tables()`. `TOML.stringify(doc)` (and `"" + doc`)
writes it back. `XML.parse(text)` gives the root `XmlElement`: `name`, `text`, `count`, `el[0]` (its first child),
`el["id"]` (an attribute, `string?`; `el["id"] = "x"` sets it, `null` removes), `attributes()`, `children(name)`,
`find(name)`, `findAll(name)`, `add(child)`, `remove(child)`, `innerText()`, `new XmlElement("item", "text")`;
`XML.stringify(el, indent)` and `XML.escape(text)`. A value of the wrong kind throws, naming the path
(`TOML: 'port' is a string, not an int`).

An optional field may be not there, so its type takes `null` too: `rare?: bool` is a `bool?`, `level?: int` an `int?`
(a reference is one already). Not given, it is `null` and JSON leaves it out; a JSON `null` given for it is the same as
leaving it out. Read one with a fallback (`card.level ?? 1`); a `bool?` is a condition as it is (`if (card.rare)`: null
is false). Destructured with a default, it is the type itself: `{ short = false }: { short?: bool }` gives a `bool`.

Objects: `{ ...card, price: 4 }` (spread: a later field of a name wins), `{ title, price }` (shorthand),
`Object.keys(o)`, `o["name"]` (a member by its name; an array's `"0"` its first item), functions as fields
(`{ twice: (x: int) => x * 2 }`, their parameters typed). A value of one object type goes where another is wanted when
it has every field that one needs (`let c: Card = { title, price };`). `"" + o` writes an object or an array as JSON.
A struct put in an `any` (or a `List<any>`) is a copy of its own, its members read through the `any` as an object's. Written
through it they reach what is in the `any`, however deep (`card.pos.x = 4`), while `const p = card.pos;` is a copy again.
An array of structs taken from an `any` is asked for as what it is (`value as Vec[]`; `value as any[]` is null).

Object types are made of others: `A & B` has every field of both (one in both is needed if either
needs it; two types nothing is both of are an error), `Omit<T, "a" | "b">` and `Pick<T, "a">` leave out or keep
fields, `Partial<T>` makes every field optional and `Required<T>` every one needed. A field's name may be quoted
(`"aria-label"?: string`). A conditional is checked branch by branch where a union is wanted: `on ? "auto" : "none"`
is an argument of `"auto" | "none" | "box-none"`.

```asl
type PressableProps = Omit<ViewProps, "style"> & { style?: any, onPress?: (e: GestureResponderEvent) => void };
```

`Record<string, V>` (written too `{ [key: string]: V }`) is an object of fields named when it runs, each a V:
held as an `any` (a loose object, JSON's), read by a key (`prices["corn"]`, `prices.corn`) it gives a V,
written (`prices[k] = 3`, `counts[k] += 1`) it takes one. An object written in place is one when every field is a V, an
`any` is one as it is (`const stock: Record<string, int> = JSON.parse(text);`), and it goes where an `any` is wanted
(`Object.keys(prices)`). Keyed by a union of texts (`Record<Side, int>`), only those keys are written in place.
`keyof T` is the union of a type's public field and property names (`"title" | "price"`).

Tuples hold a type for each item: `const t: [string, int] = ["a", 1]; t[1]` is an int; a tuple is an array of its
items' union. Spreads: `[...a, x]`, `f(...items)` (`Math.max(...values)`); a tuple spread in a call gives each item as
an argument.

```asl
const { title, price = 0, ...rest } = card;       // destructuring a local, as in parameters
const [first, second = 2, ...others] = list;      // an array's, a tuple's, a List's items
foreach (const [key, value] in Object.entries(o)) { ... }
```

## Classes, structs, interfaces, enums

```asl
public class Animal
{
    public name: string;                                  // fields: a name, then its type
    protected age: int;
    public static count = 0;                              // or its value's
    public legs: int { public get { return 4; } }          // property with a body
    public weight: int { get; set; } = 1;                  // automatic property, with a start value

    public Animal(name: string) { self.name = name; Animal.count++; }    // a constructor: the class's name
    public virtual function sound(): string { return "..."; }
}

public class Dog extends Animal implements IPet
{
    public Dog(name: string) { super(name); }
    public override function sound(): string { return "woof" + super.sound(); }
    public self[i: int]: int { public get { return i; } }  // indexer
}

public interface IPet { function sound(): string; }
public abstract class Shape { public abstract function area(): double; }
public struct Vec { public x: float; public y: float; }   // a value: copied on assignment, zero when declared
public enum Mood { Calm, Angry = 4 }
public enum Tab { Home = "home", Bag = "bag" }            // a text enum: Tab.Home is "home", a Tab is its text
public static class Util { public static function twice(x: int): int { return x * 2; } }
```

Operators declare their result after the parameters (`public static operator +(a: Vec, b: Vec): Vec`).
Conversions use `public static implicit operator(m: Money): int` or
`public static explicit operator(m: Money): byte`, followed by their body. A binary operator is used only when both operands implicitly convert to its parameters; otherwise,
arithmetic uses the numbers the operands implicitly convert to. Generics: `class Box<T>`, `function pick<T>(a: T): T`,
constraints `<T extends Base implements I>`.

A class can have several indexers, told apart by their index types (`self[i: int]: XmlElement` and
`self[name: string]: string?`): `x[0]` takes the int one, `x["id"]` the string one (the exact types first, then the one
the index converts to). An assignment `x[i] = v` needs a setter on the chosen indexer itself (`root[0] = x` is an error
when only the string indexer can be set); through an `any` the indexer is chosen when it runs.
A type parameter converts to its base and interface constraints. A conditional with a value and null can produce
a nullable value (`give ? 7 : null` as `int?`); spreading an optional field keeps it nullable once.
An enum of texts is the union of its texts (`"home" | "bag"`), held as a string, its members constants of
it (`Tab.Home`), JSON writing its text; all of an enum's values are texts or none.
A struct always has its zero constructor (`new Vec()`), even when it declares other constructors.
Structs may hold structs, at any depth, and classes hold structs and other classes. A struct inside another is part of it:
copying the outer one copies the inner one, and `a.box.max.y = 3` changes `a` itself. A struct cannot hold itself, directly
or through another struct (ASL454); a class, a nullable (`next: Node?`) or an array (`children: Node[]`) can.
A struct is its values and nothing more: in a class, in an array (`new Vec[1000]` is one block) and in another struct they
lie one after another, as C#'s do, with no object behind them: a `float`, an `int` and a `char` take 4 bytes, a `byte` and
a `bool` 1, the rest 8 (a `Vec` of three floats is 12 bytes). A class's own fields take 8 each. Only a generic struct (`Pair<T>`) stays an object inside
its owner. A lambda shares a struct local either side changes; in a struct's own method it has a copy of `self`.
`typeof(Dog)` and `new Dog("rex").getType()` print `Dog`; their `.name` and `.qualifiedName` fields remain available,
and what kind it is as fields too, as C#'s `Type` has them: `isClass`, `isStruct`, `isEnum`, `isInterface`, `isArray`,
`isPrimitive`, `isValueType`, `isGeneric`.
A class that has `public function compareTo(other: Dog): int` is ordered by it (`list.sort()`); every value has
`toString()`, `equals(other)` and `getHashCode()`, which a class may override. A struct that overrides neither is equal
field by field, as in C#: `==`, `equals` and `getHashCode` (and so a `Set<Vec>` or a `Map<Vec, T>`) compare what it
holds; `int?` compares its value (`n == 5`, `n == m`). An order or an equality given from outside is C#'s:
`IComparer<T>` (`compare(left, right)`, `list.sort(new ByScore())`) and `IEqualityComparer<T>` (`equals(left, right)`,
`getHashCode(value)`, `new Set<string>(new NoCase())`, `new Map<string, int>(new NoCase())`), from System.Collections.

Reflection is C#'s, on `Type` (System's `FieldInfo`, `PropertyInfo`, `MethodInfo`, `Types`): `getFields()`,
`getField(name)`, `getProperties()`, `getProperty(name)`, `getMethods()`, `getMethod(name)`, `getBaseType()`,
`getInterfaces()`, `isAssignableFrom(other)`; a field's or property's `getValue(target)` and `setValue(target, value)`
(null for a static; a value of the wrong type refused), a method's `invoke(target, ...arguments)`, its `parameterNames`
and `parameterTypes`. The public members only, inherited ones too; through an `any` the same (`x.getType().getFields()`).
A program finds and makes its own classes as C#'s `Assembly.GetTypes()` and `Activator.CreateInstance<T>` do:
`Types.getClasses()` (every class that can be made: not abstract, static or generic), `typeof(IPlugin).getImplementations()`
(the classes that extend or implement it), `Types.createInstance<IPlugin>(type, ...arguments)` (by its public constructor
taking as many, as `new` makes it; an error when none does or the object is no `IPlugin`).
Attributes are C#'s: a class extending `Attribute`, written `@Tag("mob", weight: 2)` before a declaration (a type, a
field, a property, a method, a parameter, a lambda's parameter, an enum member), made as `new Tag("mob") { weight = 2 }` would be, its arguments constants (a literal, a
const, an enum member, `typeof`). A name that is no such class is an error (ASL319), as are arguments its constructor
does not take (ASL429) and ones that are not constants (ASL453). Read back with `getAttributes()` (an `Attribute[]`),
`getAttribute<Tag>()` (a `Tag?`) and `hasAttribute<Tag>()`, on a type or a member, and a method's parameter's with
`getParameterAttributes(i)` and `getParameterAttribute<Tag>(i)`. The compiler acts on `@Obsolete`
(`@Obsolete("use run")`: every use warns, ASL813, with the text), `@Sequential` (a struct's fields laid out in the
order written) and `@Inline` (a call to a method whose body is one `return <expression>;` is that expression pasted
where the call is, receiver and arguments evaluated once each in order; quietly called as before when it is virtual,
abstract, an interface's or a struct's instance method, generic, async, takes `ref`/`out`/the rest, its answer makes a
function, reaches `super` or awaits, or it reaches itself).

## Methods and functions

Functions are written the same in a module and in a class: `function`, the parameters `name: Type`, the return type
after them (left out, it is what the body returns). A parameter with no type is `any` (`function show(value)`), as is
`let x = null;` and a field of a type written without one (`{ style?, title: string }`).

```asl
function add(a: int, b: int): int { return a + b; }        // in a script, functions need no class
function greet(name: string, punctuation = "!") { return "hi " + name + punctuation; }   // greet("Ada"): a default may be left out
function label(text?: string): string { return text ?? "none"; }                          // optional: null when not given
function sum(...values: int[]): int { ... }                 // sum(1, 2, 3)
function fill(out a: int, ref b: int) { a = 1; b++; }
function length(in v: Vector3): double { return Math.sqrt(v.x * v.x + v.y * v.y + v.z * v.z); }   // length(v): no copy

type FormatProps = { width?: int, pad?: string };
function format(text: string, { width = 8, pad = " " }: FormatProps): string { ... }      // format("x", { width: 4 })
```

References are C#'s. `ref` and `out` pass a variable to be written (`fill(out a, ref b)`). `in` passes it to be only
read: a struct goes by reference with no copy (`in` may be written at the call or left out; a value that is no variable
goes through a copy). Writing it, or a field of a struct through it, is an error (ASL425), and a method of the struct
runs on a copy. A `ref`, `out` or `in` parameter cannot be used by an anonymous function, nor taken by an async
function or an iterator (ASL440): the variable it names may be gone by then. A ref local is another name for a variable: `ref p = ref items[i];` (a local, a parameter, a field, an
array's element) writes there (`p.x = 1`, `p++`); `ref final p = ref items[i];` only reads. A ref local names what
it named when declared, cannot be held by an anonymous function, nor declared in an async function or an iterator
(ASL440). A property or an indexer is a call and has no variable to name (ASL439).

Destructured props (`{ width = 8, pad }: FormatProps`) are passed by name: `format("x", { width: 4 })`, and in markup
`<Card label="x" />`.
A prop may be renamed (`{ title: heading }`; a quoted one has to be: `{ "aria-label": label = "" }`), and the last
may be `...rest`: an object of the type's other fields, passed on whole (`<View {...rest} />`). In markup a spread
gives every field of an object (`<Card {...props} title="x" />`), merged in the order written: a
later attribute wins, and a spread's optional field only when it is there. A dashed attribute nothing takes
(`data-id="7"`) is let through. The destructuring may take only some of the type's fields: the others
are still accepted, and type-checked, and nothing reads them (`<View testID="x" />` where View takes no `testID`).

Functions as values: `type Op = (a: int, b: int) => int;`, `Func<int, int>`, `Action<string>`.
A function type is a delegate, as in C# (`Func` and `Action` are the System library's own), and joins as C#'s
multicast delegates: a function-typed field is an event (`public changed: Action<int> = null;`,
`health.changed += hud.onHp;`, `health.changed -= hud.onHp;`, `self.changed?.invoke(hp);` calls each in order).
A method named and not called is one too (`const add = list.add;`); a struct's keeps the struct as it was then. One of
several overloads needs its type written (`const twice: (x: int) => int = Numbers.twice;`).
`-` takes out the last added; two functions are equal (`==`) when they are the same method on the same object. A class
may declare an in-place operator, as C# 14: `public operator +=(x: T) { ... }`.
Function types are structural: aliases with the same parameters and return type accept each other's values, and
`is` tests a function by them too (an `Action<MouseEvent>` is a `MouseHandler`).
A function may take fewer parameters than it is passed: `const h: (e: Event) => void = () => go();`,
`xs.map(x => x * 2)` over a `(item, index)` overload; among overloads the one passing the fewest it does not take wins.
A parameter written `any` takes whatever it is passed (`onPress={(e: any) => ...}` where a
`GestureHandler` is wanted); a function whose parameters are written as an overload's (or a union member's) is that one
before one its `any` only takes (`useCallback((e: any) => ...)` is the `HandlerOf` overload).
A function whose parameters are all written has its own type where a type parameter is wanted
(`useCallback((e: GestureResponderEvent) => ..., [])` gives that function's type); among overloads the one that is not
generic wins a tie, as in C#.
A union of function types (`((e: LayoutChangeEvent) => void) | Events.HandlerOf`) takes a function written in place as
the first member it fits, its body checked against each (`e => use(e.layout)` is the one whose `e` has a `layout`), and
`is` tells them apart; a function value of one of them stays that one; with `any` in the union a function none of them
is is that `any`.
A function must accept the arguments the target signature supplies, and its result must fit that signature's
return type; a `void` target discards the result. A library extern can be a fallback value (`chosen ?? Math.floor`).
Overload applicability checks an arrow's result as well as its parameters. An `any` argument prefers a value
parameter over a function parameter when both apply, so `state.set(event.value)` selects the value overload.

A function declared inside another sees its locals and may call itself (`function walk(n: int): int { ... }` in a
body). A type predicate is a return type saying what a parameter is where the function returned true:
`function isCard(x: any): x is Card { return x is Card; }`, then `if (isCard(v)) v.title`. An arrow may write its
return type (`(x: int): string => ...`); an object literal may hold methods (`{ save() { ... } }`) and computed keys
(`{ [key]: value }`).

```asl
const twice: Func<int, int> = x => x * 2;           // arrow: its parameters' types from the function type it is given to
const add: Func<int, int, int> = (a, b) => { return a + b; };
const square = (x: int) => x * x;                    // typed parameters: a Func of its own
list.sort((a, b) => a.age - b.age);
```

Closures share the variables they use. A `for` loop's own variable is a new one each pass, as `foreach`'s is: a
function made in a pass keeps that pass's value — `for (let i = 0; i < 3; i++) { fs.add(() => i); }` gives 0, 1, 2
(markup made in a loop too: `<Row item={items[i]} />` is each row's own), and one that changes `i` changes the loop's.
`self` in nested closures keeps the original enclosing instance through every level, including after its method returns.

## Control flow

`if/else`, `while`, `do/while`, `for`, `foreach (const x in list)`, `break`, `continue`, `return`,
`switch` statement (`case 1: ... break;`, strings, enums), and switch as a value:

```asl
const state = hp switch { <= 0 => "dead", < 30 => "hurt", 1 or 2 => "low", _ when boss => "boss", _ => "fine" };
```

A function that uses `yield value;` returns an `Iterable<T>`. Leaving its `foreach` by `break`, `return` or a body
exception resumes the generator as a return, running its active `finally` blocks. A body exception wins over an
exception from closing; on a break or return, a close exception propagates. Closing resumes once, as JavaScript's
IteratorClose does: a `yield` inside `finally` can suspend cleanup again, and a later iteration resumes it.

Errors: `throw new InvalidOperationException("why")`, `try { } catch (FormatException e) { e.message() }
finally { }`. Exceptions: `Exception`, `ArgumentException`, `OutOfRangeException`,
`InvalidOperationException`, `FormatException`, `NullReferenceException`, `DivideByZeroException`,
`InvalidCastException`, `IOException`, `NotImplementedException`; `class MyError extends Exception`.
Calls past Forge's available stack raise a catchable `StackOverflowException`, including calls through `any`.
The depth available depends on the host thread's stack and the function's frame.

## Asynchrony: promises

One thread, an event loop, and promises: nothing runs at the same time as anything else. A `Promise<T>` is a value
that is not there yet; `async function load(): Promise<string> { ... }` may stop at an `await` and goes on where it
stopped once what it waited for settles.

```asl
async function loadText(path: string): Promise<string> { return await File.readAllTextAsync(path); }
const ready = Promise.resolve(5);
new Promise<int>((resolve, reject) => { resolve(3); }).then(n => n * 2).catch(e => 0);
const save = async (id: string): Promise<bool> => { await store.write(id); return true; };   // an async arrow
load().then(async text => await parse(text));   // a callback giving a promise: then's is flattened
Promise.all([a, b]);  Promise.race([a, b]);  Promise.delay(250);
setTimeout(() => tick(), 100);  setInterval(update, 1000);  clearTimeout(id);  queueMicrotask(job);
```

The host runs the loop: what a call into the script queued runs after it, and timers once a frame
(`ASLScript.RunEventLoop()`; `RunUntilSettled(value)` waits out a promise a call returned). A script never blocks
waiting.

The network, as promises: `fetch(url, { method, headers, body, redirect, timeout })` gives a `Promise<Response>`
(`status`, `statusText`, `ok`, `url`, `redirected`, `headers`, `text()`, `json()`, `clone()`); `Headers` has `append set
get has delete forEach`, its names in any case. A request goes only to a domain the host approved, every redirect
checked too (otherwise it rejects: `'host' is not an approved domain`), http and https only. `Http` is built on it.

```asl
const response = await fetch("https://api.example.com/scores", { method: "POST", body: JSON.stringify(score) });
if (response.ok) { const best = await response.json(); }
```

## Collections and queries (System.Collections)

Arrays have methods (`System.Arrays`): `map filter forEach flatMap reduce find findLast findIndex
findLastIndex some every includes indexOf lastIndexOf join slice concat at`, and `reverse sort fill` that change the array
where it lies and give it back. Callbacks take the element, or the element and its index:
`names.map((name, i) => <Row key={name} index={i} />)`, `prices.reduce((sum, p) => sum + p, 0)`. A `List` has
`map filter reduce every includes join` too, beside the names below.

`List<T>`: `add insert removeAt remove clear count() get set [i] indexOf contains reverse sort()
sort((a, b) => ...) slice toArray first last findIndex find`, and queries in a chain:
`where select (also (item, i) => ...) some all count(pred) sum minBy maxBy average first firstOrDefault
orderBy orderByDescending take skip toList forEach`. A `List` written by `JSON.stringify` (or into markup) is an array.

`IReadOnlyList<T>` and `ReadOnlyList<T>` expose the same query methods, including `toList`, `select` and `sum`.

`Map<K, V>`: `set get getOr has tryGet removeKey keys values count`, `m["k"] = v`, `foreach (const pair in
m)` (`pair.key`, `pair.value`). Iteration, `keys()` and `values()` keep insertion order: updating a key keeps its position,
removing and reinserting it puts it last. These enumerations use snapshots.
`Set<T>`, `Queue<T>` (`enqueue dequeue peek`), `Stack<T>` (`push pop peek`),
`PriorityQueue`. Initialized in place: `new List<int> { 1, 2 }`, `new Map<string, int> { ["a"] = 1 }`,
objects too: `new Dog("rex") { weight = 3 }`.

## Standard library (System)

`Math`: `abs min max clamp floor ceil round sqrt pow sin cos tan atan lerp inverseLerp smoothStep
moveTowards repeat pingPong sign floorToInt roundToInt`, `Math.PI()`, `Math.tau()` (`floorToInt` accepts float or double;
`round` halves away from zero,
`mod` is IEEE's remainder, `abs(-0)` is `0`). `const r = new Random(seed)`: `nextInt nextDouble nextBool range(min, max)
chance(p) gaussian weightedPick` — splitmix64, the seed its state (`new Random(0).nextLong()` is
`0xe220a8397b1dcdaf`, as everywhere), an int or long `range` `[min, max)` over any width (`int.minValue` to
`int.maxValue` too), a float one `[min, max]`.
A string has more methods, from `System.Texts`: `padStart padEnd slice at includes replaceAll repeat
lastIndexOf trimStart trimEnd localeCompare` (`"7".padStart(3, "0")`, `name.slice(-4)`, `"abc".at(-1)`); `Object` has
`values entries fromEntries assign` beside `keys`, from `System.Objects`.
`System.Text`: `Strings` (`padLeft repeat compare slice ...`; `padLeft("a", 4, "xy")` is exactly four wide, `xyxa`;
white space is Unicode's, as `trim()`'s), `Numbers` (`parseInt(s, out ok)`; `fixed(x, places)` rounds the double's
exact value, a half away from zero — `fixed(0.125, 2)` is `0.13`, `fixed(9.995, 2)` `9.99` —),
`StringBuilder`, `Regex` (patterns as the native engine reads them, positions in code points; a call stops after two seconds with a
`TimeoutException`). `DateTime` (UTC, any year — `-0001-03-01T00:00:00Z` before year 0; `fromParts` carries a month
or a day out of its range over; `parse` reads ISO-8601 strictly: `yyyy-MM-dd`, then after `T` or a
space `HH:mm`, `:ss`, `.fff`, and `Z` or an offset, every part in its range; `dayName({ language, short })`,
`monthName(...)` and `format("dddd, d MMMM yyyy", { language })` in a language's names, `DateTime.language` the
default, which `setLocale` sets; the CLI, tests and browser build enable culture data, and standard format patterns
use the requested language's conventions), `TimeSpan`, `Guid` (`newV4`, `newV7`), `Path` (`withoutExtension("a/b.tar.gz")` is
`a/b.tar`; `C:a` is not absolute, `\a` is), `File`, `Directory`, `Uri` (scheme and host in lower case, a port 0 to
65535, `[::1]` hosts), `fetch`, `Http`; `System.Security`: `SHA256`, `SHA1`, `MD5`, `CRC32`, `Bytes`.

**The library's work is native.** The ASL files say what there is and declare the work `extern`; the native work is in
`Forge/ForgeLibrary*.cs` (one class, a file a part: Math, Text, Security, System, Time, IO, Net), and a call to one is
a single native instruction. A new library function is an `extern` in its class and a handler there, found by the
extern's qualified name (`System.Text.Strings.repeat`), and by its signature as well when overloads share the name
(`System.Random.range(ii)i`, `System.Math.clamp(fff)f`). An extern taken as a value (`Math.floor` as a `Func`) works:
the compiler makes it a function of its own. Written in ASL are only what calls back into a script or works on any
element type: the collections, queries with a lambda, the UI runtime.

## Running and hosting

```csharp
using ASL;
using ASLScript script = ASLScript.Forge(source, new ASLOptions { FileName = "a.asl", TimeLimit = TimeSpan.FromMilliseconds(50) });
object result = script.Run();                         // the script's top, or its run()
int n = script.Call<int>("Module.Class.method", 1, 2);
Func<int, int> f = script.Function<int, int>("twice"); // typed, no boxing
using var curve = ASLExpression.Compile("smoothstep(0, 1, t)", "t"); double w = curve.Evaluate(0.5);
```

A host's own functions are bound by the qualified name of the `extern` they stand for (`script.Bind("Game.Bridge.twice", ...)`).
What reaches outside the process is the host's to grant: the disk (`System.IO.File.readAllText`, `writeAllText`,
`exists`, `delete`, `move`, `copyFile`, `size`, `modifiedAt`..., `System.IO.Directory.exists`, `create`, `remove`,
`list`, `current`, `temporary`) is bound by the host or not at all, and the network goes only to approved domains:
`ASLRuntime.ApprovedDomains.Approve("api.example.com", "*.example.com")` for every script (`"*"` anything, empty at
first), `ASLOptions.ApprovedDomains` for one.

Limits: a call runs at most `TimeLimit` (10 s), a script holds at most `MemoryLimit` (512 MB), all scripts
together at most 1 GB (`ASLRuntime.MemoryLimit`, a host may raise it to 64 GB; `script.MemoryHeld` says what one holds); past one the script is stopped with `ASLLimitException`
and control returns to the host. Call `script.Cancel()` from any thread. `script.SetTimeLimit(t)` changes `TimeLimit` from the next call on. Compile errors are numbered (`error ASL309: no name
'scroe' in scope`, with the line and a caret); faults have codes (`ASL801` null, `ASL802` index, `ASL804`
division by zero, `ASL800` the script's own).

## Tests and tools

`Tests/` (xUnit, `dotnet test Tests -c Release`): `Unit/`, `Language/`, `Library/` and `E2E/` (examples against their
goldens, programs of several files, whole apps driven by events, the command line), `Tests/README.md`.
`Tools/asl-run <file.asl | folder>` runs a script or a UI folder (`--check` compiles it); `--bench` runs the benchmarks.

## In VS Code

The [ASL extension](Tools/vscode/README.md) includes a grammar, snippets and a language server.
It checks code as you type and supports hover, completion, navigation, references and renaming.
