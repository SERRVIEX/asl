# Introduction

ASL 1.0, the **Advanced Scripting Language**, is a statically typed language for scripting applications.
The C# and Rust compilers produce bytecode for **Forge**, a virtual machine with its own garbage collector.

Run a script from the command line or embed ASL in a host. The host can expose native functions and
set time and memory limits. Scripts run on one thread and use promises to coordinate asynchronous work.

## A first program

```asl
import { Debug } from System.Diagnostics;

function greet(name: string, mark = "!"): string
{
    return "Hello, " + name + mark;
}

const names = ["Ada", "Linus"];
foreach (const name in names)
{
    Debug.log(greet(name));
}
```

It prints:

```text
Hello, Ada!
Hello, Linus!
```

`Debug.log` writes any value as text. Every example in these docs is a whole program: copy it into a file, run it, and it
prints what its comments say. A program of several files shows each after a `// file: Name.asl` line, and starts at
`Main.asl`. The UI examples are UI folders, seen through a host; the few that need a device or the network are only
compiled.

## What ASL has

- Types written after names: `name: string`, `function add(a: int, b: int): int`.
- Numbers of every width (`byte`, `int`, `long`, `float`, `double`), `bool`, `char`, `string`.
- Classes with fields, properties, indexers, operators and conversions; structs that are values; interfaces; abstract
  and static classes; enums, flags and enums of texts.
- Generics with constraints.
- Object types, unions, literal types, tuples, `any` and `object`, with narrowing by `is` and by null checks.
- Functions as values, arrows, closures, events.
- `ref`, `out` and `in` parameters, and ref locals.
- `switch` as a statement and as a value, with patterns.
- Exceptions, `try`, `catch`, `finally` and `using`.
- Generators with `yield`.
- `async`, `await` and promises.
- Modules and imports.
- Attributes and reflection.
- A standard library: collections and queries, text, numbers, dates, JSON, TOML, XML, files, the network.
- UI written as components, with markup, hooks and styles.

## Scripts and modules

A file is a **script** or a **module**. A script has statements at its top, which run once, in order:

```asl
import { Debug } from System.Diagnostics;

const width = 4;
const height = 3;
Debug.log(width * height);   // 12
```

A module holds types, functions and fields under a name, for other files to import:

```asl
module Game.Shop
{
    public tax = 5;

    public function price(item: int): int
    {
        return item * 10 + tax;
    }
}
```

A program of several files imports one from another: see [Modules and imports](#modules-and-imports).

## Running a program

`asl-run` runs a file, or a folder of files, and prints what it logs:

```sh
dotnet run --project csharp/Tools/asl-run -- hello.asl        # runs it
dotnet run --project csharp/Tools/asl-run -- game/            # runs the folder's Main.asl, with its other files
dotnet run --project csharp/Tools/asl-run -- hello.asl --check   # only compiles it
```

The Rust implementation also has an `asl-run` command. Run it from the repository root.

```sh
cargo run --release --manifest-path rust/Cargo.toml --bin asl-run -- hello.asl
```

See [Hosting](#hosting) to embed ASL in a .NET program with `ASLScript`.

## Editor support

The VS Code extension in `csharp/Tools/vscode` includes syntax highlighting, diagnostics, hover,
go to definition, references, rename and completion. Follow the extension’s README to build and install it.

## About these docs

Every chapter is numbered, and so is every section in it (1.1, 1.1.1). Press `/` or ⌘K to search, by words or by a
keyword (`ref`, `final`, `??`). A keyword is also an address: `#ref` opens the section that explains it, and the
[keyword index](#keyword-index) lists them all.

`node csharp/Docs/check.mjs` checks the ASL examples and compares output from runnable scripts with their comments. The docs are built from `csharp/Docs/docs/*.md` by `node csharp/Docs/build.mjs`.
