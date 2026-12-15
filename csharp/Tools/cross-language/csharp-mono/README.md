# C# under the Mono IL interpreter

This target compiles the unchanged fourteen workload files from `../csharp/` to IL using Roslyn, with references to the installed Mono runtime. Only the measurement/JSON harness differs from the .NET 8 target. Compilation happens before measurement; execute the result with Mono's interpreter switch:

```sh
python3 csharp/Tools/cross-language/csharp-mono/build.py
mono --interp csharp/Tools/cross-language/csharp-mono/bin/cross-language-mono.exe --check
mono --interp csharp/Tools/cross-language/csharp-mono/bin/cross-language-mono.exe --only nbody --warmups 1 --iterations 3
```

The installed Mono 6.14.1 arm64 runtime reports interpreter support. Its `mono(1)` manual documents `--interpreter` (also accepted as `--interp`) as executing the assembly through the interpreter. The comparison runner must include that switch: this specialized harness labels its output `mono-interpreter` and is not a general Mono JIT benchmark.

No algorithm, iteration count, numeric width, data type or checksum is changed. Mono's runtime `Array.Fill` and `Array.Copy` are called directly, so no manually substituted fill loop is used. Mono can implement runtime helpers, intrinsics, memory operations and mathematics natively, as the other compared interpreters also do. Dynamic access retains the C# DLR rather than replacing it with static dispatch. The CLR library/GC implementation differs from .NET 8 and ASL; this measures the full interpreter/runtime combination, not just dispatch overhead.

The harness follows the same JSON-lines and timing contract as `../csharp/`: work, allocations and output formatting are timed; startup, compilation, JSON and golden comparison are outside the interval. macOS CPU ticks are converted through `mach_timebase_info`. Resident memory is whole-process RSS, with endpoints emitted here and a 10 ms peak sampler in the parent runner. There are no forced garbage collections or child sampling threads.
