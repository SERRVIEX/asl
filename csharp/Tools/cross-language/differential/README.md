# ASL differential tests

Run from the ASL repository root with Python 3.9+, .NET 8 and Cargo.

```sh
python3 -B csharp/Tools/cross-language/differential/run.py --seed 20261216 --cases 4096 --inputs 48
python3 -B csharp/Tools/cross-language/differential/run.py --family repeated --seed 45201 --cases 2048
```

The default run generates 1,024 functions in 64-function programs. Each function receives 32 signed integer pairs including matching values, boundaries, small integers and random bit patterns. Use `--jobs` to control parallelism. The default builds both release CLIs. Use `--no-build` only when both binaries are already current.

## What is compared

1. A temporary copy of the C# compiler emits reference bytecode. It skips the per-function optimization pipeline and the module passes for inlining, return values and script locals. It retains the real-number opcode selection required by Forge, block numbering and freezing. Source binding, the standard library and the runtime remain shared.
2. The two release compilers independently emit optimized images for the same source. A byte difference fails the test even if the outputs agree.
3. Both Forge hosts run every distinct image. The test compares each returned integer in order. A missing result, uncaught exception, compiler failure or timeout also fails the run.
4. The arithmetic probes and all `repeated` probes also have an independent Python model with signed 32-bit wrapping. Other probes rely on differential agreement and can miss bugs shared by all paths.

The mixed generator covers arrays, records, aliases, escaping values, closures, loops, switches, short-circuit side effects, helper calls, ref writes, typed catches, rethrows, finally blocks and arithmetic. The repeated generator checks a comparison used again after conditional work, including comparisons of negative doubles.

## Investigating failures

The runner prints its output directory and exits nonzero on failure. Pass a new path with `--output` to choose where results go. The default directory is under the ignored `cross-language/results` tree.

- `settings.json` records the seed, generator family, number of cases, batch size, input count and Python version. Keep those values and the generator revision fixed to replay.
- `batches.jsonl` records the starting case index, results and image sizes.
- A failed batch retains its source, available images, outputs and diagnosis. For semantic differences, the runner tries the failing function on just the mismatching pair. If other functions are required, it tries progressively smaller groups. The original source stays alongside `reduced.asl`. Timeouts are saved without replay.

To separate compilation from execution, run a saved image with both `aslc --run` commands. If the same saved bytes change behavior between two builds of a host, inspect Forge's lowering and execution before changing the source optimizer.
