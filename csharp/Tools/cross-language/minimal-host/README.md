# Minimal runtime hosts

These hosts separate the runtime/ASL footprint from the larger benchmark harness. The child uses only plain console input/output and its workload: no JSON, hashing, reflection, timing, memory counters or forced GC. `Protocol.cs` is shared by all hosts. CoreCLR and Mono compile identical `NativeWorkload.cs` and the existing `csharp/NBody.cs`.

The CoreCLR control uses normal C# JIT compilation and is a **host-footprint control**, not an additional interpreted-language result. Mono runs with `--interp`. The ASL host loads a precompiled image, prepares it, and interprets its bytecode under the normal CoreCLR host. It never compiles ASL source or bootstraps the compiler with an empty script.

Build only these hosts against an already frozen ASL DLL:

```sh
python3 -B build.py --output /tmp/asl-minimal --asl-runtime /absolute/frozen/ASL.dll
```

Use `--only-asl` with another output directory for an updated runtime. The ASL host project uses a direct assembly reference; it never builds the engine. CoreCLR builds and intermediate files stay under the specified output. The Mono executable uses the installed .NET8 Roslyn compiler against installed Mono reference assemblies.

Measure the identical trivial CoreCLR/Mono workload:

```sh
python3 -B run.py --coreclr /tmp/asl-minimal/coreclr/bin/minimal-control.dll --mono /tmp/asl-minimal/mono/minimal-control.exe --image /absolute/nbody.aslx --workloads trivial --rounds 3 --warmups 1 --iterations 3 --output /tmp/minimal-controls
```

Compare old/new ASL runtimes loading exactly the same nbody image, alongside the equivalent Mono workload:

```sh
python3 -B run.py --mono /tmp/asl-minimal/mono/minimal-control.exe --asl-before /tmp/asl-before/asl/bin/minimal-asl.dll --asl-after /tmp/asl-after/asl/bin/minimal-asl.dll --image /absolute/nbody.aslx --workloads nbody --rounds 3 --warmups 8 --iterations 3 --output /tmp/minimal-nbody
```

The parent sends commands and waits for plain markers at host-ready, loaded/prepared, each run and disposal. It reads RSS and process CPU from macOS `libproc`; CPU ticks are converted with `mach_timebase_info`. RSS is sampled every 10 ms plus endpoints; the host-ready value is an endpoint rather than a startup peak. JSON and SHA256 metadata are computed solely in the parent.

Wall time is measured from sending the command until receiving the response, including pipe scheduling, result formatting and plain output transport. This small overhead matters for submillisecond operations; the trivial loop is primarily a memory control. CPU time is process user+system time, and 100% means one logical core. Every run is checked against the existing golden (or the known trivial sum), outside the recorded interval.

No host GC is requested. RSS measures resident process pages, not managed retention or native allocation traffic. Disposal may leave reusable host/runtime storage resident. Always compare the same workload when comparing total footprints; the trivial Mono control is not a substitute for Mono nbody.
