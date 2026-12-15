# Standard library

The library is declared in ASL files (`Library/System/`) and its work is done natively, so a call into it costs one
instruction.

## Math

<!-- keywords: Math, abs, min, max, clamp, floor, round, sqrt, lerp -->

```asl
import { Debug } from System.Diagnostics;
import { Math } from System;

Debug.log(Math.abs(-3));                 // 3
Debug.log(Math.min(2, 5));               // 2
Debug.log(Math.max(2.5, 1.0));           // 2.5
Debug.log(Math.clamp(15, 0, 10));        // 10
Debug.log(Math.sign(-2.5));              // -1

Debug.log(Math.floor(-1.5));             // -2.0
Debug.log(Math.ceil(-1.5));              // -1.0
Debug.log(Math.round(2.5));              // 3.0
Debug.log(Math.round(-2.5));             // -3.0
Debug.log(Math.floorToInt(-0.5));        // -1
Debug.log(Math.ceilToInt(0.2));          // 1
Debug.log(Math.roundToInt(2.5));         // 3

Debug.log(Math.sqrt(16.0));              // 4.0
Debug.log(Math.cbrt(27.0));              // 3.0
Debug.log(Math.pow(2.0, 10.0));          // 1024.0
Debug.log(Math.log(8.0, 2.0));           // 3.0
Debug.log(Math.degrees(Math.PI()));      // 180.0
```

`round` rounds a half away from zero. Most functions take an `int`, a `float` or a `double`, and give back the kind
they were given; `floorToInt`, `ceilToInt` and `roundToInt` give an `int`.

For games:

```asl
import { Debug } from System.Diagnostics;
import { Math } from System;

Debug.log(Math.lerp(0.0, 10.0, 0.25));           // 2.5
Debug.log(Math.inverseLerp(0.0, 10.0, 2.5));     // 0.25
Debug.log(Math.moveTowards(0.0, 10.0, 3.0));     // 3.0
Debug.log(Math.repeat(7.0, 5.0));                // 2.0
Debug.log(Math.pingPong(7.0, 5.0));              // 3.0
Debug.log(Math.smoothStep(0.0, 1.0, 0.5));       // 0.5
Debug.log(Math.approximately(0.1 + 0.2, 0.3));   // true
Debug.log(Math.isNaN(0.0 / 0.0));                // true
```

| Also | |
|---|---|
| `sin`, `cos`, `tan`, `asin`, `acos`, `atan`, `atan2` | in radians; `radians(d)` and `degrees(r)` convert |
| `exp`, `log(x)`, `log(x, base)` | |
| `mod(a, b)` | IEEE's remainder |
| `lerpUnclamped` | `lerp` past 0 and 1 |
| `isFinite` | not infinite, nor NaN |
| `PI()`, `tau()`, `E()`, `epsilon()` | the constants |

## Random

<!-- keywords: Random, seed, range, chance, shuffle -->

`new Random(seed)` makes a generator whose values the seed decides, the same on every machine; `new Random()` one
seeded by the clock.

```asl
import { Debug } from System.Diagnostics;
import { Random } from System;
import { List } from System.Collections;

const a = new Random(42);
const b = new Random(42);
Debug.log(a.nextInt() == b.nextInt());   // true

const r = new Random(7);
const die = r.range(1, 7);               // an int from 1 to 6: [min, max)
Debug.log(die >= 1 && die <= 6);         // true
const t = r.range(0.0, 1.0);             // a double from 0 to 1: [min, max]
Debug.log(t >= 0.0 && t <= 1.0);         // true

const deck = new List<string> { "a", "b", "c", "d" };
r.shuffle(deck);
Debug.log(deck.count());                 // 4
Debug.log(deck.contains(r.pick(deck)));  // true
```

| Method | Gives |
|---|---|
| `nextInt()`, `nextLong()`, `nextDouble()`, `nextBool()` | any value; a `double` in [0, 1) |
| `range(min, max)` | an int or long in [min, max), a real in [min, max] |
| `chance(p)` | true with the chance `p` (`0.25f`: a quarter of the time) |
| `gaussian({ mean, deviation })` | a value from a bell curve |
| `pick(list)`, `shuffle(list)`, `weightedPick(weights)` | an item; the list mixed in place; an index, by weight |
| `nextChar("abc")`, `fill(bytes)` | a character of the text; random bytes |
| `insideUnitCircle(out x, out y)`, `onUnitSphere(out x, out y, out z)` | a point |

It is splitmix64, with the seed as its state.

## Strings

<!-- keywords: string, substring, split, trim, replace, padStart -->

```asl
import { Debug } from System.Diagnostics;

const s = "Hello, World";
Debug.log(s.length);                       // 12
Debug.log(s.substring(7));                 // World
Debug.log(s.substring(0, 5));              // Hello
Debug.log(s.indexOf("o"));                 // 4
Debug.log(s.lastIndexOf("o"));             // 8
Debug.log(s.contains("World"));            // true
Debug.log(s.startsWith("Hell"));           // true
Debug.log(s.endsWith("!"));                // false
Debug.log(s.toUpper());                    // HELLO, WORLD
Debug.log(s.replace("World", "ASL"));      // Hello, ASL
Debug.log(s.charAt(1));                    // e
Debug.log(s[0]);                           // H
Debug.log("a,b,,c".split(",").length);     // 4
Debug.log("[" + "  x  ".trim() + "]");     // [x]
Debug.log(string.join("-", ["x", "y"]));   // x-y
Debug.log(string.isEmpty(""));             // true
Debug.log("😀a".length);                   // 2
```

Lengths and positions count code points, so an emoji is one. `substring` and `charAt` outside the text give `""` and
`'\0'`; `s[i]` outside it throws.

More:

```asl
import { Debug } from System.Diagnostics;

Debug.log("hello".includes("ell"));           // true
Debug.log("a-b-c".replaceAll("-", "+"));      // a+b+c
Debug.log("7".padStart(3, "0"));              // 007
Debug.log("ab".padEnd(4, "."));               // ab..
Debug.log("ha".repeat(3));                    // hahaha
Debug.log("abc".at(-1));                      // c
Debug.log("photo.png".slice(-4));             // .png
Debug.log("photo.png".slice(0, 5));           // photo
Debug.log("[" + "  x  ".trimStart() + "]");   // [x  ]
Debug.log("[" + "  x  ".trimEnd() + "]");     // [  x]
Debug.log("apple".localeCompare("banana") < 0);   // true
```

`slice(start, end)` goes up to `end`, and counts from the end when negative; `at` gives `null` outside the text.

### Characters

```asl
import { Debug } from System.Diagnostics;

const c = 'a';
Debug.log(char.isLetter(c));       // true
Debug.log(char.isDigit('7'));      // true
Debug.log(char.isWhiteSpace(' ')); // true
Debug.log(char.toUpper(c));        // A
Debug.log((int)c);                 // 97
Debug.log((char)98);               // b
```

### Strings, Numbers, StringBuilder

`System.Text` has more for text:

```asl
import { Debug } from System.Diagnostics;
import { Numbers, StringBuilder, Strings } from System.Text;

Debug.log(Strings.padLeft("a", 4, "xy"));     // xyxa
Debug.log(Strings.padRight("a", 3, "."));     // a..
Debug.log(Strings.reverse("abc"));            // cba
Debug.log(Strings.compare("apple", "banana") < 0);   // true
Debug.log(Strings.lines("one\ntwo").length);  // 2

Debug.log(Numbers.fixed(0.125, 2));           // 0.13
Debug.log(Numbers.fixed(9.995, 2));           // 9.99
let ok = false;
Debug.log(Numbers.parseInt("42", out ok));    // 42
Debug.log(ok);                                // true

const sb = new StringBuilder();
sb.append("hp ");
sb.append(7);
sb.appendLine("!");
sb.append("end");
Debug.log(sb.toString().length);              // 9
```

`Numbers.fixed` rounds the double's exact value, a half away from zero: `9.995` is a little under, so it gives `9.99`.
`StringBuilder` joins many pieces without making a new string each time.

### Numbers from text

```asl
import { Debug } from System.Diagnostics;
import { FormatException } from System;

Debug.log(int.parse("42") + 1);            // 43
Debug.log(double.parse("2.5") * 2);        // 5.0

let n = 0;
Debug.log(int.tryParse("x1", out n));      // false
Debug.log(int.tryParse("17", out n));      // true
Debug.log(n);                              // 17

try
{
    int.parse("seven");
}
catch (FormatException e)
{
    Debug.log("not a number");             // not a number
}
```

### Interpolation and formats

<!-- keywords: $"", interpolation, format -->

`$"..."` puts the value of each `{expression}` in the text; after a `,` a width, after a `:` a format:

```asl
import { Debug } from System.Diagnostics;

const hp = 7;
Debug.log($"hp {hp} of {hp + 3}");    // hp 7 of 10
Debug.log($"[{hp,4}]");               // [   7]
Debug.log($"[{hp,-4}]");              // [7   ]
Debug.log($"{1234567:N0}");           // 1,234,567
Debug.log($"{3.14159:0.00}");         // 3.14
Debug.log($"{hp:D3}");                // 007
Debug.log($"{0.25:P0}");              // 25%
Debug.log($"{{braces}}");             // {braces}
```

`string.format`, as C#'s `string.Format`, takes the pattern and its values apart: `{0}` is the first value, with the
same widths and formats. A hole with no value is a `FormatException`.

```asl
import { Debug } from System.Diagnostics;

const name = "Ada";
Debug.log(string.format("{0} has {1} hp", name, 7));         // Ada has 7 hp
Debug.log(string.format("[{0,5}] {1:0.00} {0}", 42, 3.14159));   // [   42] 3.14 42
Debug.log(String.format("{0}!", name));                       // Ada!
```

A keyword's static helpers are written on the keyword, as in C#: `int.parse`, `double.tryParse`, `string.format`,
`string.join`, `string.isEmpty`. `String.format` is the same as `string.format`.

## Regular expressions

<!-- keywords: Regex -->

```asl
import { Debug } from System.Diagnostics;
import { Regex } from System.Text;

const digits = Regex.compile("[0-9]+");
Debug.log(digits.isMatch("abc123"));            // true
Debug.log(digits.replace("a1b22c", "#"));       // a#b#c

const m = digits.find("ab12cd", 0);
Debug.log(m.success);                           // true
Debug.log(m.start);                             // 2
Debug.log(m.value("ab12cd"));                   // 12
Debug.log(digits.findAll("1 22 333").count());  // 3
```

A pattern is read as .NET reads it. Positions count code points, and a match that runs past two seconds throws a
`TimeoutException`.

## Objects

<!-- keywords: Object.keys, Object.entries -->

`Object` works on loose objects: an `any` made in place, or read from JSON.

```asl
import { Debug } from System.Diagnostics;
import { Object } from System;

const o: any = { a: 1, b: 2 };
Debug.log(Object.keys(o).join(","));                     // a,b
Debug.log(Object.values(o).length);                      // 2
foreach (const [key, value] in Object.entries(o))
{
    Debug.log(key + "=" + value);
}

const made: any = Object.fromEntries([["x", 1], ["y", 2]]);
Debug.log(made.y);                                       // 2

const target: any = { a: 0, c: 3 };
Object.assign(target, o);
Debug.log(Object.keys(target).join(","));                // a,c,b
```

## DateTime and TimeSpan

<!-- keywords: DateTime, TimeSpan, date, time -->

```asl
import { Debug } from System.Diagnostics;
import { DateTime, TimeSpan } from System;

const day = DateTime.fromParts(2026, 10, 13, 12, 30, 0);
Debug.log(day);                                  // 2026-10-13T12:30:00Z
Debug.log(day.year());                           // 2026
Debug.log(day.month());                          // 10
Debug.log(day.dayOfYear());                      // 286
Debug.log(day.addDays(20));                      // 2026-11-02T12:30:00Z
Debug.log(day.add(TimeSpan.fromMinutes(90)));    // 2026-10-13T14:00:00Z
Debug.log(day.startOfMonth());                   // 2026-10-01T00:00:00Z
Debug.log(day.dayName({ }));                     // Tuesday
Debug.log(day.dayName({ language: "fr" }));      // mardi
Debug.log(day.monthName({ short: true }));       // Oct
Debug.log(day.format("dddd, d MMMM yyyy", { language: "en" }));   // Tuesday, 13 October 2026

const later = DateTime.fromParts(2026, 10, 15, 12, 30, 0);
Debug.log(later.isAfter(day));                   // true
Debug.log(later.since(day).totalHours());        // 48
Debug.log(DateTime.isLeapYear(2028));            // true
Debug.log(DateTime.daysInMonth(2026, 2));        // 28

let ok = false;
const parsed = DateTime.parse("2026-02-28T23:00:00Z", out ok);
Debug.log(ok);                                   // true
Debug.log(parsed.addHours(1));                   // 2026-03-01T00:00:00Z
```

Times are UTC. `fromParts` carries a month or a day out of range over (month 13 is January of the next year). `parse`
reads ISO-8601 strictly: `yyyy-MM-dd`, then after `T` or a space `HH:mm`, `:ss`, `.fff`, and `Z` or an offset.
`DateTime.now()` is now. Day and month names come in the language asked for, else in `DateTime.language`.

`TimeSpan.fromDays(n)`, `fromHours`, `fromMinutes`, `fromSeconds` and `fromMilliseconds` make one;
`totalDays()`, `totalHours()`, `totalMinutes()`, `totalSeconds()` read it in whole units, and its `milliseconds` field
exactly.

## Guid

```asl
import { Debug } from System.Diagnostics;
import { Guid } from System;

const id = Guid.newV4();
Debug.log(id.toString().length);   // 36
Debug.log(id.version());           // 4
Debug.log(Guid.newV7().version()); // 7
Debug.log(id.equals(id));          // true
```

`newV4` is random; `newV7` begins with the time, so later ones sort after.

## JSON

<!-- keywords: JSON.parse, JSON.stringify -->

See [Object types and JSON](#object-types-and-json): `JSON.parse(text)` gives an `any`, or a typed value with
`JSON.parse<T>(text)`, and `JSON.stringify(value)` writes any value.

## TOML

<!-- keywords: TOML, TomlTable -->

`TOML.parse(text)` reads a TOML document into a `TomlTable`, and `TOML.stringify(table)` writes one. A path reaches a
value: keys parted by `.`, a key bare or quoted (`site."example.com"`), and `[index]` into arrays (`mods[0].name`).

```asl
import { Debug } from System.Diagnostics;
import { TOML } from System;

const config = TOML.parse("""
    title = "Workshop"

    [server]
    port = 8080

    [[mods]]
    name = "Inventory"

    [[mods]]
    name = "Maps"
    """);

Debug.log(config.getString("title"));            // Workshop
Debug.log(config.getInt("server.port", 80));     // 8080
Debug.log(config.getInt("server.limit", 80));    // 80
Debug.log(config.getString("mods[1].name"));     // Maps

config.set("server.limits.players", 64);         // the tables on the way are made
Debug.log(config.has("server.limits"));          // true
config.remove("title");

foreach (const mod in config.getArray("mods").tables())
{
    Debug.log(mod.getString("name"));
}

Debug.log(TOML.stringify(config).contains("[server.limits]"));   // true
```

A value is a `TomlValue`: `string | int | long | double | bool | TomlTable | TomlArray`. An integer is an `int`, or a
`long` when it does not fit; a date or a time stays its text. `getString`, `getInt`, `getLong`, `getDouble`,
`getBool`, `getTable` and `getArray` give it as that kind, their fallback (or `null`) when the path leads nowhere, and
throw `InvalidCastException` when it is another kind. `getTable` and `getArray` give the document's own: changing them
changes it.

| `TomlTable` | |
|---|---|
| `new TomlTable()` | an empty table |
| `t[path]`, `get(path)` | the value, or `null` |
| `set(path, value)` | sets it (`null` takes it away), and gives the table back |
| `has(path)`, `remove(path)` | whether it is there; takes it away |
| `keys()`, `count` | its keys in order; how many |

| `TomlArray` | |
|---|---|
| `new TomlArray()`, `add(value)` | an empty array; an item put last |
| `a[i]`, `get(i)`, `set(i, value)`, `removeAt(i)` | an item by position |
| `getString(i)`, ..., `getTable(i)`, `getArray(i)` | an item as that kind |
| `length`, `values()`, `tables()` | how many; its items, or its tables |

Text that is not TOML throws a `FormatException` with its line: `TOML line 2: 'a' is already defined`.

## XML

<!-- keywords: XML, XmlElement -->

`XML.parse(text)` reads a document into its root `XmlElement`; `XML.stringify(element)` writes one, indented by two
spaces (`XML.stringify(element, "")` on one line). `XML.escape(text)` makes text safe to put in XML.

```asl
import { Debug } from System.Diagnostics;
import { XML, XmlElement } from System;

const root = XML.parse("""<items><item id="1">Sword</item><item id="2">Shield</item></items>""");
Debug.log(root.name);                     // items
Debug.log(root.count);                    // 2
Debug.log(root[1]["id"]);                 // 2
Debug.log(root.find("item")!.text);       // Sword

foreach (const item in root.children("item"))
{
    Debug.log(item["id"] + " " + item.text);
}

root.add(new XmlElement("item", "Bow").set("id", 3).set("rare", true));
root[0]["id"] = null;                     // the attribute taken away
Debug.log(XML.stringify(root, ""));       // <items><item>Sword</item><item id="2">Shield</item><item id="3" rare="true">Bow</item></items>
Debug.log(XML.escape("a < b"));           // a &lt; b
```

An element has:

- its `name`, with a prefix (`svg:rect`);
- its attributes, in their order: `e[name]`, `attribute(name)`, `set(name, value)`, `removeAttribute(name)`,
  `attributes()` for their names;
- its child elements: `e[i]`, `count`, `children(name?)`, `add(child)`, `remove(child)`;
- its `text`, and `innerText()` with its children's, all the way down.

`find(path)` and `findAll(path)` go down names parted by `/`, with `*` for any (`"region/town"`). The declaration,
comments and the DOCTYPE are passed over. Text that is not XML throws a `FormatException` with its line.

## Files, folders and paths

<!-- keywords: File, Directory, Path -->

```asl compiles
import { Debug } from System.Diagnostics;
import { Directory, File, Path } from System.IO;

const folder = Path.join(Directory.temporary(), "asl-docs-files");
Directory.create(folder);
const save = Path.join(folder, "save.txt");

File.writeAllText(save, "level 1");
File.appendAllText(save, "\nlevel 2");
Debug.log(File.exists(save));                  // true
Debug.log(File.readAllLines(save).count());    // 2
Debug.log(File.size(save));                    // 15

const copy = Path.join(folder, "copy.txt");
File.copy(save, copy, { overwrite: true });
Debug.log(Directory.files(folder).count());    // 2

Debug.log(Path.fileName(save));                // save.txt
Debug.log(Path.extension(save));               // .txt
Debug.log(Path.withoutExtension("a/b.tar.gz"));   // a/b.tar

Directory.delete(folder, { recursive: true });
Debug.log(Directory.exists(folder));           // false
```

| `File` | |
|---|---|
| `readAllText`, `writeAllText`, `appendAllText` | text |
| `readAllLines`, `writeAllLines` | lines |
| `readAllBytes`, `writeAllBytes` | bytes |
| `exists`, `delete`, `move(a, b)`, `copy(a, b, { overwrite })` | |
| `size`, `modifiedAt` | |
| `readAllTextAsync` | a `Promise<string>` |

| `Directory` | |
|---|---|
| `exists`, `create`, `delete(path, { recursive })` | |
| `files(path, { recursive })`, `directories(path)`, `filesWith(path, ".json")` | what is in it |
| `current()`, `temporary()` | |

`Path` has `join`, `fileName`, `directory`, `extension`, `withoutExtension`, `isAbsolute`, `normalise` and
`separator()`.

> **Note:** The disk is the host's to grant: a game may let a script reach only its own save folder.

## Uri

```asl
import { Debug } from System.Diagnostics;
import { Uri } from System.Net;

let ok = false;
const uri = Uri.parse("HTTPS://Example.COM:8080/a/b?x=1&y=two#top", out ok);
Debug.log(ok);                        // true
Debug.log(uri.scheme);                // https
Debug.log(uri.host);                  // example.com
Debug.log(uri.port);                  // 8080
Debug.log(uri.pathPart);              // /a/b
Debug.log(uri.queryValues()["y"]);    // two
Debug.log(uri.fragment);              // top
```

## Hashes

<!-- keywords: SHA256, MD5, CRC32 -->

```asl
import { Debug } from System.Diagnostics;
import { CRC32, MD5, SHA1, SHA256 } from System.Security;

Debug.log(SHA256.ofText("abc"));      // ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad
Debug.log(SHA1.ofText("abc"));        // a9993e364706816aba3e25717850c26c9cd0d89d
Debug.log(MD5.ofText("abc"));         // 900150983cd24fb0d6963f7d28e17f72
Debug.log(CRC32.hexOfText("abc"));    // 352441c2
```

`CRC32.ofText` gives the same as an `int`.

## Debug

```asl
import { Debug } from System.Diagnostics;

const count = 3;
Debug.log("loaded");                               // loaded
Debug.warn("slow frame");
Debug.assert(count > 0, "count went negative");
```

`log`, `warn` and `error` take any value (an `object`, as C#'s `Console.WriteLine` does) and write what its `toString`
gives: `Debug.log(3)`, `Debug.log(list)`, no `"" +` needed. `assert` reports its message when the condition is false. What they write
goes where the host sends it: a game's console, `asl-run`'s output.
