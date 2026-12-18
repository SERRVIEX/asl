# ASL 1.0

ASL, the Advanced Scripting Language, is a statically typed scripting language. It compiles to Forge, a native engine with its
own garbage collector, and generates no code at run time, so the same scripts run on a PC, on phones and in the browser.
Its standard library includes a UI library that follows React and React Native.

| What | Where |
|---|---|
| The compiler: lexing, parsing, binding, bytecode | `Lexing/`, `Parsing/`, `Syntax/`, `Semantics/`, `Bytecode/` |
| Forge, the runtime and its native library | `Forge/`, `Runtime/` |
| Scripts compiled to C# for a build | `AOT/` |
| Hosting: `ASLScript`, `ASLOptions`, approved domains | `Scripting/` |
| The standard library, written in ASL and built into the assembly | `Library/System/` |
| The language, in short | `ASL.md` |
| UI in ASL | `UI.md` |
| The docs site (`node Docs/build.mjs` writes `../docs/index.html`) | `Docs/` |
| The tests: unit, language, library, end to end (`Tests/README.md`) | `Tests/` |
| The runner: a script, a UI folder checked, the goldens, the benchmarks | `Tools/asl-run/` |
| What is left to do | `TODO.md` |

```sh
dotnet build ASL.csproj                                    # the assembly (ASL)
dotnet test Tests -c Release                               # the tests
dotnet run --project Tools/asl-run -- file.asl             # run a script
dotnet run -c Release --project Tools/asl-run -- --bench   # the benchmarks
```

For a folder with an `App.asl` or `Main.asl` entry point, the runner, compiler and editor read
the nearest `asl.json`. An `include` list adds shared modules, for example `{"include": ["../common"]}`.

Any .NET program can host ASL by referencing `ASL.csproj`. For examples of compiling a script,
calling a function, and binding a host API, see [Running and hosting](ASL.md#running-and-hosting).

## Calling native functions every frame

Use `BindBorrowed` for synchronous handlers that finish reading their arguments before they return.
It takes the same `HostFunction` as `Bind`. Forge reuses exact-length `Value[]` arrays and gives
nested calls separate buffers.

```csharp
script.BindBorrowed("Game.Input.read", (_, args) => Value.Int(ReadButton(args[0].Bits)));
script.BindBorrowed("Game.Events.dispatch", (context, args) =>
    context.InvokeSpan(args[0].Object, args.AsSpan(1)));
```

The array is valid only during the call. Copy the values needed for deferred work, or use `Bind`
when the handler must keep the array. For callbacks, `context.Invoke(callback, existingArgs)`
uses an existing `Value[]` directly. `InvokeSpan` also accepts a slice or a short collection
expression such as `[Value.Int(id)]`.

After warm-up, numeric arguments and repeated short strings (up to 128 characters) cross the Forge
bridge without managed allocations, and so do a `foreach` and numbers made text. `script.Call`
hands back the small ints (-128 to 1023) and both bools already boxed; a larger number is boxed
each time. Forge keeps script objects and strings in its own storage.

An array crosses as a copy: Forge copies a `ScriptArray` a native returns, or passes to a callback,
into the script's own storage at once, and never keeps it. So a native that returns a few numbers
every frame can fill the same `ScriptArray` each time and return it:

```csharp
var position = new ScriptArray(3, new FieldShape(8, false) { IsNumber = true });
script.BindBorrowed("Game.Bots.position", (_, args) =>
{
    Vector3 at = Bots[(int)args[0].Bits].Position;
    position.Write(0, Value.Real2(at.X));
    position.Write(1, Value.Real2(at.Y));
    position.Write(2, Value.Real2(at.Z));
    return Value.Ref(position);
});
```

One array must not be used twice in the same call's arguments (both would read what was written
last). An array a script passes to a native still arrives as a new `ScriptArray`.

## Compiling scripts into an app

A published app has the scripts it ships compiled into it: its project names them (`ASLShipped`) and imports
`Build/ASL.AOT.targets`. What is loaded at run time, such as an addon, runs as bytecode on Forge, and both call each
other. Every platform and processor .NET publishes for is supported, each publish with the code of its own alone;
`ASLShippedCode` has one ship bytecode instead. `Docs/docs/22-hosting.md` says how; with the runner:

```sh
dotnet run -c Release --project Tools/asl-run -- file.asl --aot /tmp/Compiled.cs
dotnet run -c Release --project Tools/asl-run -p:AOT=/tmp/Compiled.cs -- file.asl
```

MIT licensed: `../LICENSE.md`. The Rust implementation, its twin, is `../rust`.
