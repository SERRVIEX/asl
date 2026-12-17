# ASL 1.0 in Rust

The Rust compiler and Forge runtime use the same [ASLX format](../csharp/Docs/ASLX.md) as
the [C# implementation](../csharp/). The two implementations share test cases and follow
the same source layout. For example, `src/parsing/parser.rs` corresponds to `Parsing/Parser.cs`.

| What | Where |
|---|---|
| The compiler and Forge | `src/` |
| The standard library's sources, as `../csharp/Library` has them, and its catalog | `library/` |
| Scripts written out as Rust and compiled into the program | `src/aot/` |
| The runner and the compiler's command line | `src/bin/asl-run.rs`, `src/bin/aslc.rs` |
| The tests: they read the C# tests (`../csharp/Tests`) and run the same cases | `tests/` |
| Which C# tests have a Rust twin | `tools/parity.py` |

Run these commands from `rust/`.

```sh
cargo build --release
cargo test --release
./target/release/aslc --library-metadata   # after changing the compiler or the library
```

The catalog in `library/Runtime/standard-library.aslx` must match the C# catalog in
`../csharp/Library/Runtime/` after the header. Set `ASL_CSHARP_TESTS` to run the shared cases from
a different test directory.

## Compiling scripts into the program

Scripts a program ships can be compiled with it; scripts it loads at run time stay bytecode, and the two call each
other. Add `asl` to both `dependencies` and `build-dependencies`, then list the scripts in `build.rs`:

```rust
ForgeAOT::build("scripts", &files, |aot| {
    for file in &files {
        aot.add(&*<dyn ASLScript>::forge(&std::fs::read_to_string(file).unwrap(), None)?);
    }
    Ok::<(), ASLScriptError>(())
});
```

and in the program:

```rust
include!(concat!(env!("OUT_DIR"), "/scripts.rs"));

fn main() {
    scripts::register(); // before any script is made
}
```

Compile each script with the same options in both places: a function runs compiled when it is lowered to the same
instructions, and as bytecode otherwise.

`ASL_SHIPPED_CODE=bytecode` ships bytecode instead. `ASL_SHIPPED_CODE_WINDOWS`, `_LINUX`, `_MACOS`, `_ANDROID` and
`_IOS` set it for one platform.

To measure the benchmarks compiled:

```sh
./target/release/asl-run --bench --aot /tmp/compiled.rs
ASL_AOT=/tmp/compiled.rs cargo run --release --features aot --target-dir target/aot --bin asl-run -- --bench
```
