# Enums and flags

## Enums

<!-- keywords: enum -->

An enum names a fixed set of values. Its members count up from 0, or from the last value given:

```asl
import { Debug } from System.Diagnostics;

enum Mood { Calm, Happy = 4, Angry }       // Calm 0, Happy 4, Angry 5

const m = Mood.Happy;
Debug.log(m);                       // Happy
Debug.log((int)m);                  // 4
Debug.log((int)Mood.Angry);         // 5
Debug.log((Mood)0);                 // Calm
Debug.log(m == Mood.Happy);         // true
Debug.log(Mood.Calm < Mood.Angry);  // true
```

An enum prints its member's name. Members compare by their numbers.

### In a switch

```asl
import { Debug } from System.Diagnostics;

enum Mood { Calm, Happy, Angry }

function describe(m: Mood): string
{
    switch (m)
    {
        case Mood.Calm:
            return "calm";
        case Mood.Happy:
            return "happy";
        default:
            return "other";
    }
}

function emoji(m: Mood): string
{
    return m switch { Mood.Happy => ":)", Mood.Angry => ">:(", _ => ":|" };
}

Debug.log(describe(Mood.Happy));    // happy
Debug.log(emoji(Mood.Angry));       // >:(
```

## Enums of texts

<!-- keywords: text enum -->

An enum's members may be texts:

```asl
import { Debug } from System.Diagnostics;

enum Weather { Sunny = "sunny", Rain = "rain" }

const w = Weather.Rain;
Debug.log(w);                        // rain
Debug.log(w == "rain");              // true

const read: Weather = "sunny";       // one of its texts goes where a Weather is wanted
Debug.log(read == Weather.Sunny);    // true
Debug.log(JSON.stringify({ sky: w }));   // {"sky":"rain"}
```

Such an enum is the union of its texts (`"sunny" | "rain"`), held as a string. JSON writes a member as its text, and
reads it back. An enum's values are all texts or all numbers:

```asl error
enum Mixed { A = 1, B = "b" }   // error ASL450
```

## Flags

<!-- keywords: flags -->

A `flags` enum's members are bits, combined with `|` and tested with `&`:

```asl
import { Debug } from System.Diagnostics;

flags Perm { None = 0, Read = 1, Write = 2, Run = 4 }

let p = Perm.Read | Perm.Run;
Debug.log((int)p);                         // 5
Debug.log((p & Perm.Run) != Perm.None);    // true
Debug.log((p & Perm.Write) != Perm.None);  // false

p = p | Perm.Write;                        // add a bit
Debug.log((int)p);                         // 7
p = p & ~Perm.Read;                        // take one out
Debug.log((int)p);                         // 6
```
