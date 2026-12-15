# Exceptions

An exception stops what is running and goes up through the calls until a `catch` takes it. Errors at run time
(`null`, an index outside an array, division by zero) are exceptions too, so a script can never crash its host.

## throw, try, catch, finally

<!-- keywords: throw, try, catch, finally -->

```asl
import { Debug } from System.Diagnostics;
import { ArgumentException, InvalidOperationException } from System;

function attempt(fail: bool): string
{
    try
    {
        if (fail) throw new InvalidOperationException("boom");
        return "worked";
    }
    catch (ArgumentException e)                // tried in order: the first that fits takes it
    {
        return "bad argument";
    }
    catch (InvalidOperationException e)
    {
        return "caught " + e.message();
    }
    finally
    {
        Debug.log("finally");
    }
}

Debug.log(attempt(false));   // worked
Debug.log(attempt(true));    // caught boom
```

Each call prints `finally` first: `finally` runs however the `try` ends, normally, by an exception, or by `return`,
`break` or `continue`. A `catch` for a type takes its subtypes too: `catch (Exception e)` takes every exception.

## Rethrowing and causes

<!-- keywords: throw;, because, cause -->

`throw;` in a `catch` sends the same exception on. A new exception can carry the one that caused it, with
`because(cause)`:

```asl
import { Debug } from System.Diagnostics;
import { Exception, FormatException, InvalidOperationException } from System;

function load(): int
{
    try
    {
        return int.parse("x");
    }
    catch (FormatException e)
    {
        throw new InvalidOperationException("the save is broken").because(e);
    }
}

try
{
    load();
}
catch (InvalidOperationException e)
{
    Debug.log(e.message());                    // the save is broken
    Debug.log(e.cause().getType().name);       // FormatException
}

try
{
    try { throw new Exception("first"); }
    catch (Exception e) { throw; }
}
catch (Exception e)
{
    Debug.log(e.message());                    // first
}
```

`e.toString()` writes the exception's type, its message, and its causes.

## Your own exceptions

<!-- keywords: extends Exception -->

```asl
import { Debug } from System.Diagnostics;
import { Exception } from System;

class GameError extends Exception
{
    public code: int;

    public GameError(message: string, code: int)
    {
        super(message);
        self.code = code;
    }
}

try
{
    throw new GameError("no save", 7);
}
catch (GameError e)
{
    Debug.log(e.message() + " " + e.code);   // no save 7
}
```

## using

<!-- keywords: using, IDisposable, dispose -->

`using` gives back what a value holds (a file, a connection, a lock) when a block ends. The value implements
`IDisposable`, and its `dispose()` runs however the block ends: normally, by `return`, or by an exception:

```asl
import { Debug } from System.Diagnostics;
import { IDisposable, InvalidOperationException } from System;

class Door implements IDisposable
{
    public final name: string;
    public Door(name: string) { self.name = name; }
    public function dispose(): void { Debug.log("closed " + self.name); }
}

using (const front = new Door("front"))
{
    Debug.log("inside");                     // inside
}

try
{
    using (const back = new Door("back"))
    {
        throw new InvalidOperationException("stuck");
    }
}
catch (InvalidOperationException e)
{
    Debug.log(e.message());                  // stuck
}

const side = new Door("side");
using (side) { }                             // a value made before works too
```

It prints `inside`, `closed front`, `closed back`, `stuck` and `closed side`: the door is closed before the exception
reaches its `catch`.

## The exceptions

| Exception | When |
|---|---|
| `Exception` | the root of all |
| `ArgumentException` | a bad argument |
| `OutOfRangeException` | an index or a value outside its range (an `ArgumentException`) |
| `InvalidOperationException` | an operation that does not apply now |
| `FormatException` | text that does not parse |
| `NullReferenceException` | a member used on `null` |
| `DivideByZeroException` | integer division by zero |
| `InvalidCastException` | a cast, or an `any` into a type, that does not fit |
| `IOException` | the disk |
| `NotImplementedException` | not written yet |
| `StackOverflowException` | calls nested deeper than the stack allows |
| `TimeoutException` | a regular expression running past two seconds |

## Faults are exceptions

```asl
import { Debug } from System.Diagnostics;
import { DivideByZeroException, Exception, NullReferenceException } from System;

try
{
    const zero = 0;
    const q = 5 / zero;
}
catch (DivideByZeroException e)
{
    Debug.log("division by zero");          // division by zero
}

try
{
    const arr = new int[2];
    arr[5] = 1;
}
catch (Exception e)
{
    Debug.log(e.message());                 // index 5 is outside an array of 2
}

try
{
    const name: string? = null;
    const n = name!.length;
}
catch (NullReferenceException e)
{
    Debug.log("null");                      // null
}
```

An exception no script catches stops the call and goes to the host, with a code: `ASL801` null, `ASL802` an index,
`ASL804` division by zero, and `ASL800` for the script's own.
