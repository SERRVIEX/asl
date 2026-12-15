# ASL: C# vs Rust (2026-11-25)

Scripts are in `bench/`. Each one times itself with `Platform.unixMilliseconds()`, so compile time is not counted.
C# was run with `Tools/asl-run --plain` (Release, net8.0). Rust was run with `cargo test --release --test bench_run`, a throwaway test that calls the existing `forge` + `run` API.
Each side ran 3 times on a Ryzen 5 7500F and the table shows the median. Other work was using 16-30% of the CPU at the time.
Both sides returned the same checksums.

| script | work | C# ms | Rust ms | C# / Rust |
|---|---|---|---|---|
| fib.asl | recursive fib(27) | 15 | 8 | 1.9x (Rust faster; too short for a ms clock) |
| loop.asl | for loop, 50M iterations, int + float math | 928 | 1530 | 0.61x (C# faster) |
| json.asl | JSON.stringify + JSON.parse of an object, 100k times | 889 | 872 | 1.0x |
| strings.asl | 100k concatenations + 100k interpolations | 279 | 107 | 2.6x (Rust faster) |
| list.asl | List<int> of 1M: fill, sort, sum | 1370 | 1163 | 1.2x (Rust faster) |

Verdict: neither is clearly faster. Rust wins on strings and calls, C# wins on the tight arithmetic loop, and JSON and lists are about equal. There is no large across-the-board win like 3x.

Caveats: each C# run is a fresh process, so .NET's tiered JIT is still warming up Forge's own dispatch loop during the run. No NativeAOT build was made. The Rust host call looks up the function by a `String` key on every call, and C# does the same with a dictionary.
