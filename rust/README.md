# ASL in Rust

The Rust compiler and Forge runtime use the same [ASLX format](../csharp/Docs/ASLX.md) as
the [C# implementation](../csharp/). The two implementations share test cases and follow
the same source layout. For example, `src/parsing/parser.rs` corresponds to `Parsing/Parser.cs`.

| What | Where |
|---|---|
| The compiler and Forge | `src/` |
| The standard library's sources, as `../csharp/Library` has them, and its catalog | `library/` |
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
