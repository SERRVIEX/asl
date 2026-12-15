# Async and promises

ASL runs on one thread, with an event loop. Nothing runs at the same time as anything else, and a script never stops
to wait: what takes time (a timer, the network, the disk) hands back a `Promise<T>`, a value that is not there yet.

## async and await

<!-- keywords: async, await, Promise -->

An `async function` returns a `Promise`. It may stop at an `await` until what it waits for settles, and goes on from
there; the rest of the program runs meanwhile. What it returns is the promise's value:

```asl
import { Debug } from System.Diagnostics;
import { Promise } from System;

async function slowDouble(n: int): Promise<int>
{
    await Promise.delay(10);           // 10 ms later
    return n * 2;
}

async function main(): Promise<void>
{
    const a = await slowDouble(4);
    const b = await slowDouble(a);
    Debug.log(b);
}

Debug.log("before");                   // before
main();
Debug.log("after");                    // after
```

It prints `before`, `after`, then `16`: `main()` runs to its first `await`, and the line after the call runs while it
waits. `await` is written only inside an `async` function; `Promise<void>` is a promise with no value.

An arrow can be `async` too:

```asl
import { Debug } from System.Diagnostics;
import { Promise } from System;

const later = async (text: string): Promise<string> =>
{
    await Promise.delay(5);
    return text.toUpper();
};

later("done").then(text => Debug.log(text));   // DONE
```

## Exceptions in async code

An exception thrown in an `async` function rejects its promise, and `await` on a rejected promise throws it, so
`try` and `catch` work across `await`:

```asl
import { Debug } from System.Diagnostics;
import { Exception, InvalidOperationException, Promise } from System;

async function load(name: string): Promise<string>
{
    await Promise.delay(5);
    if (name == "") throw new InvalidOperationException("no name");
    return "loaded " + name;
}

async function main(): Promise<void>
{
    try
    {
        Debug.log(await load("save1"));   // loaded save1
        Debug.log(await load(""));
    }
    catch (InvalidOperationException e)
    {
        Debug.log("failed: " + e.message());   // failed: no name
    }
}

main();
```

## Making promises

<!-- keywords: new Promise, resolve, reject -->

`new Promise<T>((resolve, reject) => { ... })` makes a promise its function settles: `resolve(value)` fulfils it,
`reject(exception)` rejects it. `Promise.resolve(value)` and `Promise.reject<T>(exception)` make one settled already:

```asl
import { Debug } from System.Diagnostics;
import { Exception, Promise, setTimeout } from System;

function wait(ms: int, value: string): Promise<string>
{
    return new Promise<string>((resolve, reject) => {
        setTimeout(() => resolve(value), ms);
    });
}

async function main(): Promise<void>
{
    Debug.log(await wait(5, "waited"));            // waited
    Debug.log(await Promise.resolve(42));          // 42
    try
    {
        await Promise.reject<int>(new Exception("refused"));
    }
    catch (Exception e)
    {
        Debug.log(e.message());                    // refused
    }
}

main();
```

## then, catch, finally

<!-- keywords: then, catch, finally -->

Without `await`, `then` says what follows once a promise settles, and gives a new promise of that:

```asl
import { Debug } from System.Diagnostics;
import { Exception, Promise } from System;

Promise.resolve(3)
    .then(n => n * 2)                       // a value: the next promise has it
    .then(n => Debug.log(n));

Promise.reject<int>(new Exception("lost"))
    .then(n => n + 1)                       // skipped: the rejection goes on
    .catch(e => -1)                         // a rejection turned into a value
    .then(n => Debug.log(n));

Promise.resolve("x")
    .finally(() => Debug.log("either way"))
    .then(v => Debug.log(v));
```

The first chain prints `6`, the second `-1`, the third `either way` then `x`. Each step runs after the one before has
settled, so the three chains take turns: the lines come as `either way`, `6`, `x`, `-1`.

When the function given to `then` returns a promise, the next promise waits for it, so `then` can chain async work:

```asl
import { Debug } from System.Diagnostics;
import { Promise } from System;

async function slowDouble(n: int): Promise<int>
{
    await Promise.delay(5);
    return n * 2;
}

slowDouble(2)
    .then(n => slowDouble(n))
    .then(n => Debug.log(n));   // 8
```

`then(onFulfilled, onRejected)` takes both at once: what either returns fulfils the next promise.

## Many at once

<!-- keywords: Promise.all, Promise.race, Promise.delay -->

```asl
import { Debug } from System.Diagnostics;
import { Promise } from System;

async function after(ms: int, value: int): Promise<int>
{
    await Promise.delay(ms);
    return value;
}

async function main(): Promise<void>
{
    // all: every value, in the order given, once the last is there (or the first rejection)
    const all = await Promise.all([after(20, 1), after(5, 2), after(10, 3)]);
    Debug.log(all.join(", "));      // 1, 2, 3

    // race: the first to settle
    const first = await Promise.race([after(20, 1), after(5, 2)]);
    Debug.log(first);               // 2
}

main();
```

The three `after` calls of `Promise.all` wait at the same time: it takes 20 ms, not 35.

## Timers

<!-- keywords: setTimeout, setInterval, clearTimeout, clearInterval, queueMicrotask -->

| Function | Runs |
|---|---|
| `setTimeout(job, ms)` | once, `ms` milliseconds later; gives an id |
| `setInterval(job, ms)` | every `ms` milliseconds; gives an id |
| `clearTimeout(id)`, `clearInterval(id)` | not any more |
| `queueMicrotask(job)` | once what runs now ends, before any timer |
| `Promise.delay(ms)` | a promise that settles `ms` milliseconds later |

```asl
import { Debug } from System.Diagnostics;
import { clearInterval, clearTimeout, queueMicrotask, setInterval, setTimeout } from System;

const cancelled = setTimeout(() => Debug.log("never"), 10);
clearTimeout(cancelled);

let ticks = 0;
let ticker = 0;
ticker = setInterval(() => {
    ticks++;
    if (ticks == 3)
    {
        clearInterval(ticker);
        Debug.log("three ticks");
    }
}, 5);

queueMicrotask(() => Debug.log("microtask"));
Debug.log("now");   // now
```

It prints `now`, `microtask`, then `three ticks` 15 ms later; `never` is never printed.

`setInterval`'s id is a `let` given its value after: the function given to it reads the id, and a variable whose type
is worked out from its value cannot be read in that same value:

```asl error
import { clearInterval, setInterval } from System;

const id = setInterval(() => clearInterval(id), 5);   // error ASL320
```

Writing its type works too: `const id: int = setInterval(() => clearInterval(id), 5);`.

## Who runs the loop

The host does. Microtasks, and what a promise's settling queued, run at the end of every call into the script. Timers
run when the host turns the loop, which a game does once a frame (`script.RunEventLoop()`). A tool waits out a promise
the script returned with `script.RunUntilSettled(value)`, and `asl-run` goes on while timers wait.

## fetch: the network

<!-- keywords: fetch, Response, Headers, HttpRequest -->

`fetch(url, init)` sends a request and gives a promise of the `Response`:

```asl compiles
import { Debug } from System.Diagnostics;
import { JSON, Promise, fetch } from System;

type Score = { name: string, points: int };

async function sendScore(score: Score): Promise<void>
{
    const response = await fetch("https://api.example.com/scores", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(score),
        timeout: 10000
    });

    if (!response.ok)
    {
        Debug.warn($"refused: {response.status} {response.statusText}");
        return;
    }

    const best: any = await response.json();
    Debug.log("best: " + best.points);
    Debug.log("type: " + response.headers.get("content-type"));
}

sendScore({ name: "ada", points: 120 });
```

| `RequestInit` field | |
|---|---|
| `method` | `"GET"` when not given; `POST`, `PUT`, `PATCH`, `DELETE`, ... |
| `headers` | an object of names and values |
| `body` | the body, as text |
| `redirect` | `"follow"` (the default), or `"manual"` |
| `timeout` | milliseconds before it is given up with a rejection (100 s when not given) |

A `Response` has `status`, `statusText`, `ok` (a 2xx status), `url`, `redirected`, `headers`, and `text()`, `json()`
and `clone()`. Its `Headers` has `append`, `set`, `get`, `has`, `delete` and `forEach`, and finds names in any case.

`HttpRequest` (`System.Net`) builds the same request step by step:

```asl compiles
import { Debug } from System.Diagnostics;
import { Promise } from System;
import { HttpRequest } from System.Net;

async function main(): Promise<void>
{
    const response = await HttpRequest.post("https://api.example.com/saves")
        .header("Authorization", "Bearer abc")
        .json("{\"slot\":1}")
        .send();
    Debug.log(response.isOk() ? response.body : "failed " + response.status);
}

main();
```

> **Note:** A request goes only to a domain the host approved, and every redirect is checked too; otherwise the promise
> rejects with `'host' is not an approved domain`. Only http and https are allowed. See [Hosting](#hosting).
