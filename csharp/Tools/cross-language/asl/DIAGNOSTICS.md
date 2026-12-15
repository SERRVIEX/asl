# ASL memory phases and sampling

The optional diagnostic path does not change ordinary benchmark execution. Build the host normally, then run one workload in a fresh process:

```sh
dotnet build csharp/Tools/cross-language/asl/ASL.Bench.csproj -c Release
dotnet csharp/Tools/cross-language/asl/bin/Release/net8.0/asl-run.dll --diagnostics --only nbody
```

## Separate compilation and image-only processes

To measure a precompiled deployment, compile the image in a separate process, then start a fresh host that loads it directly:

```sh
dotnet PATH/TO/asl-run.dll --emit-image /tmp/nbody.aslx --only nbody --corpus csharp/Tests/corpus
dotnet PATH/TO/asl-run.dll --image /tmp/nbody.aslx --only nbody --goldens csharp/Tests/golden/bench --warmups 8 --iterations 3
dotnet PATH/TO/asl-run.dll --image /tmp/nbody.aslx --only nbody --goldens csharp/Tests/golden/bench --diagnostics
```

`--image` skips the source-compiling bootstrap entirely and never calls `Forge` or `CompileImage` in that process. It does not assume that `Load` itself is compiler-free: runtime/library initialization performed internally is part of the load measurement. In ordinary mode it preserves the usual sample/CPU/RSS contract, labels `inputMode` as `image-without-bootstrap`, and records the image hash. The existing `compileAndPrepareMs` field then represents image reading/loading/preparation. The default source benchmark is unchanged.

In diagnostic image mode, `--copies 20` loads twenty independent instances of the same image, keeps all instances live, runs and checks each, and disposes them together. The image byte array is shared. Snapshots distinguish first load, first preparation, all instances prepared, execution and disposal; `liveModulesMallocUsableBytes` totals module-owned native allocation capacity across the live instances. The built-in `--only empty` emitter creates `return 0;` for a minimal image; its diagnostic golden is checked internally.

Adding `--diagnostics-collect` to image diagnostics explicitly collects the **host managed heap** once after all images are prepared and again after their scope is released. Those phases are labelled `diagnostic-host-gc-images-live` and `diagnostic-host-gc`. They diagnose retained storage; they are not ordinary benchmark results. Without the flag, neither image loading nor execution requests a collection. Use separate fresh processes for the natural and forced-collection diagnostic protocols.

For a fair comparison, retain both source-mode and image-mode results, use the same runtime DLL and workload/image hash, and compare Mono under the same execution warmup protocol. Report host-start, first loaded/prepared instance and additional live instances separately. Source-mode compilation and an external Roslyn compilation are different deployment paths; image-only ASL removes the explicit source-compilation process from ASL's measured RSS, while still revealing any initialization inside its loader.

Each diagnostic phase reports `sourceLibraryLoaded` and `compilerLibraryLoaded` when the runtime exposes those read-only flags. A value of `false` confirms that lazy source texts or the bound compiler library have not initialized; `null` means the frozen runtime lacks the diagnostic getter. Reading the flags does not load either library.

The JSON `memory-phase` records cover host startup, an empty ASL bootstrap, source loading, compilation to the portable image, image loading/lowering, preparation, execution, disposal and the end of the script's local scope. The workload still checks its existing golden output. Compilation and loading are split using the same `CompileImage` → `Load` sequence that `ASLScript.Forge` uses. The diagnostic host holds the image until the workload scope returns; its size is reported explicitly.

Counters mean different things:

- `rssBytes` is actual whole-process resident memory from macOS `proc_pidinfo`. It includes native runtime code, loaded assemblies, managed heaps, interpreter memory and allocator retention. Endpoint snapshots do not measure a transient peak.
- `managedEstimatedBytes` is `GC.GetTotalMemory(false)`, an estimate that can include unreachable objects awaiting collection. `managedAllocatedTotalBytes` is cumulative allocation traffic, not retained memory. Committed/heap/fragmentation counters describe the last host GC.
- Sweeper reserved bytes count its 16 KiB small-object pages, current large-block capacities and cached large blocks. They are allocator reservations, not RSS. Requested bytes and live bytes after the last Sweeper collection are reported separately.
- Module `nativeMallocUsableBytes` sums macOS `malloc_size` for the native blocks the module owns: instructions, descriptors, constants, tables and call sites. Lowered instruction bytes are payload only. Bytecode instruction counts describe what remains after the configured `KeepBytecode=false` release; they do not measure the compiler's managed metadata size.
- The current thread's Forge stack allocation is reported separately. Allocating an 8 MiB native stack does not imply that all 8 MiB are resident. These counters do not account for every unrelated native runtime/allocator structure.

The diagnostic implementation reads existing private structures with reflection, only in this tool. Snapshot formatting and reflection themselves allocate some managed memory. No hot-path engine counters were added. These results explain memory ownership; they are not timing samples for a performance comparison.

No collection is forced by default. To distinguish retained managed objects from uncollected compiler garbage, add `--diagnostics-collect`. This adds one explicitly labelled `diagnostic-host-gc` phase after the script's non-inlined scope has returned. It does not force a Sweeper collection. Never combine that optional retention diagnostic with ordinary benchmark timing claims.

## What the language comparison includes

The ASL benchmark compiles its source and initializes the standard library in the same process that later runs the script. Compilation is outside its timed execution interval, but compiler allocations, caches and code can remain in its RSS. The Mono benchmark receives IL compiled by a separate Roslyn process; Roslyn's memory is absent from Mono's RSS. It still loads and prepares IL and initializes the Mono runtime. Comparing their whole-process resident memory therefore compares these deployment paths, not just script heaps. A separate ASL precompiled-image deployment measurement is needed to isolate that difference; image loading can itself initialize library/compiler metadata.

## Sampling on this macOS machine

Installed `dotnet-trace` 10 uses `dotnet-sampled-thread-time` for EventPipe stack sampling. Its `cpu-sampling` profile applies to Linux kernel sampling, not this macOS `collect` command.

```sh
~/.dotnet/tools/dotnet-trace collect --profile dotnet-sampled-thread-time --buffersize 32 --output /tmp/nbody.nettrace --show-child-io -- dotnet PATH/TO/asl-run.dll --only nbody --warmups 8 --iterations 8
~/.dotnet/tools/dotnet-trace report /tmp/nbody.nettrace topN --number 25
~/.dotnet/tools/dotnet-trace convert --format Speedscope --output /tmp/nbody /tmp/nbody.nettrace
```

Use an isolated frozen ASL DLL and host for before/after attribution. Profiling perturbs timing and memory; none of those runs belongs in the ordinary benchmark table. EventPipe thread-time profiles include waiting worker threads and can be biased toward managed suspension points. In particular, samples attributed to `ForgeLimits.Look` do not establish that clock/budget checking consumes that fraction of CPU. Inspect the executing thread, distinguish inclusive and exclusive samples, and validate candidate changes with an unprofiled run.

`/usr/bin/sample PID 5 1 -file /tmp/native-sample.txt` samples native stacks independently, but the baseline run here lacked managed JIT symbol names (`<unknown binary>`), so it could not provide a reliable per-handler attribution. Both profiles remain useful evidence of the limitations rather than a reason to change instruction-budget semantics.
