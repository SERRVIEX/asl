# ASL

ASL, the Advanced Scripting Language, is a statically typed scripting language. It compiles to Forge, a native engine with its
own garbage collector, and generates no code at run time, so the same scripts run on a PC, on phones and in the browser.
Its standard library includes a UI library that follows React and React Native.

| What | Where |
|---|---|
| The compiler: lexing, parsing, binding, bytecode | `Lexing/`, `Parsing/`, `Syntax/`, `Semantics/`, `Bytecode/` |
| Forge, the runtime and its native library | `Forge/`, `Runtime/` |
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

MIT licensed: `../LICENSE.md`. The Rust implementation, its twin, is `../rust`.
