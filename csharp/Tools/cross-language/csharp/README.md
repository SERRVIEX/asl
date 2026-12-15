# C# corpus comparison

This executable ports all fourteen selected `Tests/corpus/*.asl` benchmarks directly to C# targeting .NET 8. It does not reference the ASL engine. Each entry executes the same algorithm, iteration counts and input generation, returns the same normalized output, and checks the existing ASL golden file after every warmup and measured invocation.

```sh
dotnet build csharp/Tools/cross-language/csharp/CrossLanguage.csproj -c Release
dotnet csharp/Tools/cross-language/csharp/bin/Release/net8.0/cross-language-csharp.dll --check
dotnet csharp/Tools/cross-language/csharp/bin/Release/net8.0/cross-language-csharp.dll --only nbody --warmups 8 --iterations 9
```

Use a fresh process for each workload when comparing resident memory. `--only` also accepts a comma-separated list; `--goldens` overrides the golden directory. `--list` prints the workload names.

The CLI emits newline-delimited JSON. Wall time covers the workload, including allocations and result formatting. Process startup, JSON output and golden comparison are outside that interval. CPU time measures total process user+system CPU; 100% means one occupied logical CPU. macOS memory endpoints and CPU counters come from `proc_pidinfo`, rather than .NET's sometimes-zero working-set property. The coordinator samples resident memory externally every 10 ms, using the emitted `begin` event to delimit runs. Without that coordinator, `sampledPeakRssBytes` is only the maximum of the start/end endpoints. The executable does not create a sampling thread or force garbage collections.

Semantic mappings and boundaries:

- Arithmetic uses unchecked C# `int` and `long`, matching ASL's signed 32/64-bit wraparound. Splitmix input generation deliberately uses arithmetic signed right shifts, exactly as the corpus does. Floating-point expression order is preserved; no explicit SIMD, parallelism or approximate math was added.
- Classes, inheritance, interfaces, properties, generic containers and delegates use the corresponding CLR constructs. Structs and struct arrays use CLR value types and contiguous arrays. Normal .NET JIT, inlining, bounds-check elimination, object allocation and GC policies remain enabled.
- `dynamiclookup` uses C# `dynamic` named-field access and method calls over two public classes; it includes the DLR's normal dynamic binding and caches. It is not rewritten as a type switch or static dispatch.
- `bulkfill` uses `Array.Fill`; `bulkcopy` allocates both arrays and uses `Array.Copy` for the same slice and concatenation. `wordcount` uses `Dictionary<string,int>` with ordinal string keys and `StringBuilder`; it keeps the original separate existence check, read and write operations. These compare each language's standard-library implementations, not an identical hash-table implementation.
- `benchmark` keeps its captured delegate as a real closure and maps destructured named/default arguments to C# named/default arguments. `stress` intentionally does not call its `structs` helper because the ASL entry point does not call it either. `sort` uses the same custom quicksort/insertion-sort algorithm, not `Array.Sort`.
- Static arrays in `sort` and `nbody` are reconstructed on every invocation, matching the ASL entry points. No checksum or result is precomputed. Golden equality validates output, while source review establishes equal work counts.
