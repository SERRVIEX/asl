# ASL's tests

One xUnit project (`ASL.Tests.csproj`) against ASL's own sources, in four layers, a folder each:

| Folder | What | Run it |
|---|---|---|
| `Unit/` | The parts of the compiler and Forge one by one: lexer, parser, diagnostics (every error a source that makes it), declarations, binding, the type system, bytecode, Forge against recorded answers, the runtime, the collector under load, lifetimes and limits, the hosting API, expressions | `dotnet test Tests --filter FullyQualifiedName~Tests.Unit` |
| `Language/` | The language a feature a file: classes, closures, async, generics, iterators, patterns, narrowing, unions, numbers, text... each a table of named cases with exact answers | `--filter FullyQualifiedName~Tests.Language` |
| `Library/` | The standard library and React: collections, array methods, text, Math, Random, dates; React's elements, hooks and effect order, React Native's components and APIs, the UI on the headless ScreenStack, Expo | `--filter FullyQualifiedName~Tests.Library` |
| `E2E/` | End to end: every example against its golden (`GoldenTests`), programs of several files loaded as a host loads them (`ProgramTests`), whole apps of several files mounted and driven by typing and pressing (`AppTests`), the command line as a process (`CommandLineTests`) | `--filter FullyQualifiedName~Tests.E2E` |

`Support/` holds what they share. `corpus/` is the example programs (and `corpus/game/`, a program of seven files),
`golden/` what each prints (`golden/programs/` the multi-file ones', `golden/bench/` the benchmarks', `golden/recorded/`
Forge's recorded answers: `ASL_RECORD=1` records one a new test has none for).

```sh
dotnet test Tests -c Release                         # everything, about a minute
dotnet test Tests -c Release --filter FullyQualifiedName~Tests.E2E
dotnet run -c Release --project Tools/asl-run        # the examples against their goldens
dotnet run -c Release --project Tools/asl-run -- --bench   # the benchmarks (best of runs, ms)
```

A test is a case with its exact answer: a new feature comes with its cases in the file of its area, a new example
with its golden, a new app scenario in `AppTests`.

The optional bridge tests use a host implementation of the channel API. Set
`ASL_TEST_BRIDGE` to the absolute path of its `Bridge.asl` file before running
`dotnet test` or `cargo test` to exercise it in both runtimes.
