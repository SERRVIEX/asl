# Hosting

Reference `csharp/ASL.csproj` in a .NET 8 application. The examples below use C# to compile and run ASL.

## Running a script

<!-- keywords: ASLScript, Forge, Run, Call -->

```csharp
using System;
using ASL;

const string source = """
    import { Debug } from System.Diagnostics;

    function twice(n: int): int { return n * 2; }

    Debug.log("loaded");
    return twice(21);
    """;

using ASLScript script = ASLScript.Forge(source, new ASLOptions
{
    FileName = "game.asl",
    TimeLimit = TimeSpan.FromMilliseconds(50),
});

object? result = script.Run();                               // the top-level statements: 42
int four = script.Call<int>("twice", 2);                     // a function by its name (a module's: "Game.Rules.twice")
Func<int, int> twice = script.Function<int, int>("twice");   // looked up once, called often
Console.WriteLine($"{result} {four} {twice(5)}");            // 42 4 10
```

- `ASLScript.Forge(source, options)` compiles the script, and throws an `ASLCompileException` listing its errors when it
  does not compile.
- `Run()` runs the top-level statements; a script with none runs `Program.run`, `Program.main`, or its one `run` or
  `main`.
- Several files are one program: pass the others as `ASLOptions.Sources`.
- `script.Dispose()` frees what the script holds.

## Promises and the event loop

```csharp
using ASL;

const string source = """
    import { Promise } from System;

    async function load(): Promise<int>
    {
        await Promise.delay(100);
        return 7;
    }

    return load();
    """;

using ASLScript script = ASLScript.Forge(source, new ASLOptions());
object? value = script.RunUntilSettled(script.Run());   // 7, once the promise settles

// A game turns the loop once a frame instead:
long waitMs = script.RunEventLoop();                    // -1 when no timer waits
```

Microtasks run at the end of every call into the script. Timers run when the host turns the loop.

## Several scripts compiled once

<!-- keywords: ASLProgram -->

Scripts that share modules (a game's UIs: each `App.asl` with the components, screens and stores they import) can be
compiled as one program: the shared modules parsed, checked and made into bytecode once, then a script for each entry.

```csharp
using System.Collections.Generic;
using ASL;

SourceFile[] entries = [new SourceFile("ui/menu/App.asl", menuSource), new SourceFile("ui/hud/App.asl", hudSource)];
SourceFile[] shared = [new SourceFile("ui/shared/Theme.asl", themeSource)];

ASLProgram program = ASLProgram.Compile(entries, shared);
IReadOnlyList<ASLScript> scripts = program.Start();      // one per entry, in order
```

Each script is its own, as if compiled alone: its own statics (two entries do not share a store), host bindings,
event loop and objects. Only the compiling is shared. A compile error anywhere fails the whole program, naming its
file.

## Expressions

<!-- keywords: ASLExpression -->

An `ASLExpression` is one expression over numbers, for data that holds a formula (a curve, a condition):

```csharp
using ASL;

using ASLExpression curve = ASLExpression.Compile("smoothstep(0, 1, t) * height", "t", "height");
double y = curve.Evaluate(0.5, 10);                     // 5

using ASLExpression hot = ASLExpression.Compile("clamp((temp - 0.3) * 2, 0, 1) > 0.5 and y > 40", "temp", "y");
bool burning = hot.IsTrue(0.9, 64);                     // true
```

Its variables are passed in the order named. It has `clamp`, `lerp`, `smoothstep`, `sin`, `cos`, `tan` and the rest of
`Math`. Its errors point into the expression as written.

## Binding the host's functions

<!-- keywords: extern, Bind -->

A script declares what the host provides as an `extern`:

```asl compiles
// file: Main.asl
import { Debug } from System.Diagnostics;

Debug.log(Game.Bridge.Native.playerName() + " " + Game.Bridge.Native.twice(21));

// file: Bridge.asl
module Game.Bridge
{
    public static class Native
    {
        public extern static function twice(x: int): int;
        public extern static function playerName(): string;
    }
}
```

and the host binds each by its qualified name before running:

```csharp
using ASL.Runtime;                             // Value, ScriptContext

script.Bind("Game.Bridge.Native.twice", (context, args) => Value.Int(args[0].Bits * 2));
script.Bind("Game.Bridge.Native.playerName", (context, args) => ScriptContext.Text("Ada"));
script.Run();                                           // Ada 42
```

An `extern` called before it is bound throws `NotImplementedException`.

## What reaches outside

The host grants anything that reaches outside the process:

- **The disk**: `System.IO`'s `File` and `Directory` are bound by the host, or not there at all. A game can give a
  script its save folder alone.
- **The network** goes only to approved domains, every redirect checked too:

```csharp
ASLRuntime.ApprovedDomains.Approve("api.example.com", "*.example.com");   // every script ("*" for anything)
var options = new ASLOptions { ApprovedDomains = new ASLDomains("api.example.com") };   // one script
```

## Limits

<!-- keywords: TimeLimit, MemoryLimit, ASLLimitException -->

| Limit | Default |
|---|---|
| `TimeLimit`: one call's running time | 10 s |
| `MemoryLimit`: one script's memory | 512 MB |
| `ASLRuntime.MemoryLimit`: all scripts together | 1 GB (a host may set up to 64 GB) |

```csharp
try
{
    script.Call("Game.Rules.update");
}
catch (ASLLimitException limit)
{
    Console.WriteLine($"stopped: {limit.Limit}");       // Time, Memory, Cancelled...
}

script.SetTimeLimit(TimeSpan.FromSeconds(2));           // from the next call on: more while it loads
script.Cancel();                                         // from any thread: what runs stops within microseconds
```

Past a limit the script is stopped and the host goes on. A loop that never ends cannot hang a game.

## Errors

Compile errors are numbered and point at the code:

```text
game.asl(12,12): error ASL309: no name 'scroe' in scope [name/unknown-name]
  12 |     return scroe + 1;
     |            ^^^^^
```

An exception the script does not catch reaches the host as an `ASLException`, with the script's own type and message
(`ScriptType`, `ScriptMessage`) and a code: `ASL801` null, `ASL802` an index, `ASL804` division by zero, `ASL800` an
exception the script threw itself.
