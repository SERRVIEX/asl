# Tools and tests

## asl-run

<!-- keywords: asl-run -->

`asl-run` runs ASL from the command line. Built once (`dotnet build -c Release Tools/asl-run` in `csharp/`), it is
`Tools/asl-run/bin/Release/net8.0/asl-run`; the Rust twin is `rust/target/release/asl-run`.

```sh
asl-run hello.asl                 # run a file: its Debug.log lines, then what it returned
asl-run hello.asl --plain         # only what it printed and returned
asl-run hello.asl --check         # only compile it: the errors, or nothing
asl-run my-game/                  # a folder: Main.asl with the folder's other files
asl-run my-ui/ --check            # a UI folder: App.asl, its App
asl-run                           # every example of Tests/corpus against its golden
asl-run --bench                   # the benchmarks
```

A promise the script returns is waited for, and the event loop runs on while timers wait, so a script's `setTimeout`
runs before the tool ends.

### Running compiled

<!-- keywords: --aot -->

`--aot` writes the programs' functions as C# and does not run them. Build that file into
`asl-run`, by its full path, and they run compiled:

```sh
asl-run hello.asl --aot /tmp/Compiled.cs                                  # a file or a folder
dotnet build Tools/asl-run -c Release -p:AOT=/tmp/Compiled.cs             # in csharp/
asl-run hello.asl                                                         # its last line counts the functions compiled and interpreted
dotnet build Tools/asl-run -c Release                                     # asl-run without them again
```

These options are the C# `asl-run`'s. An app's build does this by itself: [Hosting](#hosting).

## Warnings

<!-- keywords: warning, lint, asl-ignore -->

Code that runs but is likely wrong is a warning (yellow in the editor), never an error:

| Warning | For |
|---|---|
| ASL802 `unused-local`, ASL803 `unused-import`, ASL819 `unused-private` | a variable, import or private member nothing uses |
| ASL804 `unreachable` | what follows a `return`, `throw`, `break` or `continue` |
| ASL814 `format-arguments` | `string.format` with a hole no argument fills (it throws), or an argument no hole uses |
| ASL815 `unused-result` | `name.toUpper();`, `int.parse(s);`: the result was the call's only work |
| ASL816 `not-awaited` | a promise in an async function neither awaited nor kept |
| ASL817 `self-assignment`, ASL818 `self-comparison` | `x = x`, `x == x` |
| ASL820 `integer-division` | `const half: double = count / 2`: the fraction is lost |

`// asl-ignore unused-result` on the line before quiets one; `// asl-disable unused-private` quiets it in the file.

## The tests

```sh
dotnet test Tests -c Release                                            # all of them
dotnet test Tests -c Release --filter FullyQualifiedName~Tests.Unit     # one layer: Unit, Language, Library, E2E
dotnet test Tests -c Release --filter FullyQualifiedName~ModuleTests    # one file
```

The tests are in four layers (`Tests/README.md`):

- **Unit** (`Tests/Unit/`): the compiler's and Forge's parts one by one: lexer, parser, every diagnostic, binding, the
  type system, bytecode, the runtime, the collector, the hosting API.
- **Language** (`Tests/Language/`): a feature a file, each a table of named cases with exact answers.
- **Library** (`Tests/Library/`): the standard library and React, the UI on a headless screen stack.
- **End to end** (`Tests/E2E/`): every example in `Tests/corpus/` against its golden in `Tests/golden/`, programs of
  several files loaded as a host loads them, whole apps mounted and driven by typing and pressing, and `asl-run` as a
  process.

Every language case runs again with the garbage collector running every 512 bytes (`GcStressTests`).
`corpus/everything.asl` checks every piece of the language against the answer written beside it.

The Rust twin (`rust/`) runs the same cases: `cargo test --release`, then `python3 tools/parity.py` says which of the
C# tests have no Rust counterpart yet.

## These docs

```sh
dotnet build -c Release csharp/Tools/asl-run   # build the runner before checking examples
node csharp/Docs/build.mjs            # writes docs/index.html, one page that opens from the disk
node csharp/Docs/build.mjs --watch    # and again on every change
node csharp/Docs/check.mjs            # runs every example, and checks it prints what its comments say
node csharp/Docs/check.mjs 17-        # one chapter's
```

One chapter is one file in `csharp/Docs/docs/`, numbered by its name. Its sections are `##` and `###` headings,
numbered by where they stand. A line `<!-- keywords: ref, out -->` under a heading makes that section the one a word
leads to: `#ref` opens it, a search for `ref` puts it first, and the [keyword index](#keyword-index) lists it.

An example's fence says how `check.mjs` takes it:

| Fence | Checked |
|---|---|
| ` ```asl ` | run; each `Debug.log(...);   // text` prints that text, in order |
| ` ```asl files ` | files after `// file: Name.asl` lines, run as a folder from `Main.asl` |
| ` ```asl error ` | must not compile, with the error its `// error ASLnnn` comment names |
| ` ```asl ui ` | a UI folder's `App.asl` (or its files), compiled |
| ` ```asl compiles ` | compiled, not run: it needs a device, the network or the disk |
