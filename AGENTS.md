# Working with ASL

ASL is a statically typed game scripting language. The C# and Rust directories implement
the same language, standard library and bytecode format.

## Write a game script

Read [the language guide](csharp/ASL.md) first. The [dungeon game](csharp/Tests/corpus/game/)
shows how to split gameplay, combat, inventory and UI into modules.

- Declare functions with `function damage(armor: int): int`. Use `const` by default and `let` for reassignment.
- Use `self`, `extends` and `super` in classes. Name constructors after the class.
- Use camelCase for methods, functions, properties and variables. Use PascalCase for types,
  modules, enum members and UI components.
- Check the [standard library](csharp/Library/) for actual module exports. Ask the host for services it provides.
- Prefer a small runnable example with a predictable outcome before extending a larger script.

## Build an interface

Read the [UI guide](csharp/UI.md). Start with an `App.asl` component returning a `Tag`.
Import components from `React.Native` and hooks from `React.Hooks`. Pass explicit dependency
arrays to hooks that take them. Use named props, stable keys for list rows and event callbacks
for changes to state. Check the public [Frame bridge](https://github.com/SERRVIEX/frame/blob/main/BRIDGE.md)
when adding rendering or input to a Godot host.

## Verify the change

From the repository root, replace the example paths with the file or directory you edited.

```sh
dotnet run -c Release --project csharp/Tools/asl-run -- csharp/Tests/corpus/game --plain
dotnet run -c Release --project csharp/Tools/asl-run -- workshop --check
```

With Rust, build using `cargo build --release --manifest-path rust/Cargo.toml` and pass the
same arguments after `--` to `./rust/target/release/asl-run`. Type checking verifies the
script. Use a host to check layout, focus, scrolling and interaction.

For language changes, add a regression test and keep both implementations in step. Check the
[metadata build guide](csharp/Tools/library-metadata/README.md) before modifying library sources.
Run `dotnet test csharp/Tests -c Release` and `cargo test --release --manifest-path rust/Cargo.toml`.
Report actual commands, results and any tests you could not run.
