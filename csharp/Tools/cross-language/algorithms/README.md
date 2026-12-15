# Algorithm benchmarks

This suite measures eight programs across eleven runtime configurations. Each implementation
returns a number that the parent checks after stopping the timer. A mismatch stops the run.

| Program | Work per run | Expected result |
| --- | --- | ---: |
| [Mandelbrot](mandelbrot.asl) | Sample a 320 × 320 grid, up to 50 iterations per point. Sum all iteration counts. | 1,772,798 |
| [For loop](loop.asl) | Run one million updates to a masked 31-bit integer and a double accumulator. Combine their final values. | 622,577,937 |
| [Fibonacci](fib.asl) | Compute Fib(27) by naive recursion without memoization. | 196,418 |
| [Prime sieve](sieve.asl) | Allocate flags, mark composites and count primes through 200,000 inclusive. | 17,984 |
| [JSON](json.asl) | Serialize and parse a nested object 100,000 times. Add the encoded length, `hp` and `spawn.maxY` each time. | 30,100,000 |
| [Strings](strings.asl) | Build 100,000 strings by concatenation and 100,000 by interpolation or formatting. Sum their lengths. | 4,859,310 |
| [List](list.asl) | Generate one million integers, sort them, then check ascending order while summing. | 500,059,146,848 |
| [Long loop](loop50m.asl) | Run the original 50 million integer and floating-point updates. Add the final integer to the rounded accumulator scaled by 1,000. | 1,868,758,799 |

The [C#](Algorithms.cs), [Rust](native.rs), [JavaScript](algorithms.js), [Python](algorithms.py),
[Lua](algorithms.lua) and [GDScript](gdscript/algorithms.gd) implementations follow the same loops.
Lua uses a table for the sieve. The other implementations use byte storage.

The last four programs come from the [ASL benchmark suite](../../../../rust/bench/).
The long loop uses the original multiplier and increment. Its time cannot be inferred by
multiplying the short loop time by 50. The list starts at seed 12,345 and each runtime uses
its own numeric sort. A sum alone cannot detect a skipped sort, so each implementation
also rejects any value smaller than its predecessor.

JSON measures the library as well as the runtime. Every round trip uses the same 137-byte
compact object with an array and a nested object. ASL, JavaScript, Python and GDScript use
their built-in JSON APIs. Native Rust uses `serde_json::Value`, the three C# configurations use
Json.NET `JObject` 13.0.3, and Lua uses the pure Lua [json.lua 0.1.2](https://github.com/rxi/json.lua/tree/dbf4b2dd2eb7c23be2773c89eb059dadd6436f94).

## Reproduce the comparison

Run from this directory on macOS. The runner uses the [minimal host](../minimal-host/) for external
timing and memory measurements. Install the .NET 8 SDK and runtime, Rust with Cargo, Mono with
`csc` and `csi`, Node, Lua, Python 3 and Godot with the matching macOS release export templates.
Cargo and NuGet restore the Rust and C# dependencies. When JSON is selected, the runner downloads
the pinned Lua module into the build directory with `curl` and verifies its SHA-256 before use.

To reproduce the tables, run the two groups with their respective sample counts.

```sh
./compare.sh --workloads mandelbrot loop fib sieve --rounds 3 --warmups 8 --iterations 3
./compare.sh --workloads json strings list loop50m --rounds 1 --warmups 1 --iterations 3
```

Omit `--workloads` to run all eight cases. For a single correctness check of all cases,
run `./compare.sh --rounds 1 --warmups 0 --iterations 1`.
The script prints the temporary build and results directories. To repeat the timed runs without
rebuilding, substitute those paths and choose a new output directory.

```sh
python3 -B run.py --build /path/to/build --output /path/to/new-results \
    --workloads json --rounds 1 --warmups 1 --iterations 3
```

Set `GODOT_EDITOR` to the editor executable and `GODOT_TEMPLATE_ZIP` to the release template
archive if they are installed elsewhere. You can also pass `--godot /path/to/godot-release` for
an existing headless release executable with the benchmark pack beside it. Use `--python` to
select the measured Python interpreter.

## Measurement

- Apple M5 Pro, macOS 26.4.1, ARM64, December 15, 2026. Rust 1.99.1, .NET 8.0.29, Mono 6.14.1,
  Roslyn CSI 3.9, Node 24.14.0, Lua 5.5.1, CPython 3.14.4 and Godot 4.7.1.
- Mandelbrot, the short loop, Fibonacci and the sieve each ran in three fresh processes per
  runtime with eight warmups and three timed runs per process. All 1,452 checks passed.
- JSON, strings, the list and the long loop each ran in one fresh process per runtime with
  one warmup and three timed runs. All 176 checks passed. These smaller samples give less
  information about variation between processes.
- Processes ran one at a time, rotating runtime order each round. Startup, loading and compilation
  before the run command are excluded.
- Each ASL program was compiled once. Both interpreters loaded the same image. Node ran the same
  file with its normal JIT settings and with `--jitless`. CSI compiled the script at load time.
  The separate Mono run used `--interp`. GDScript ran in a headless release export.
- Wall time includes the command and result round trip. For sub-millisecond cases this overhead
  can be significant. CPU time covers all threads. CPU use is the median of each run's CPU time
  divided by its elapsed time, with one fully occupied core at 100%. The timer and CPU sampling
  boundaries differ slightly, which can affect percentages on very short runs.
- Peak RAM is process RSS, including host memory, sampled at endpoints and every 10 ms. Short
  peaks may be missed. Each metric is a median over timed runs. The range gives the minimum
  and maximum elapsed time.
- The runner saves the commands and input hashes in `methodology.json`, samples in per-process
  JSONL files and all phase summaries in `summary.csv`. Different workloads and machines can
  produce different rankings.

## Mandelbrot

| Runtime | Time (ms) | Range (ms) | CPU time (ms) | CPU use | Peak RAM (MiB) |
| --- | ---: | ---: | ---: | ---: | ---: |
| JavaScript · Node JIT | 2.157 | 2.050–2.296 | 2.164 | 99.1% | 49.94 |
| Rust · native Release | 2.192 | 2.160–2.437 | 2.181 | 99.4% | 1.58 |
| C# · .NET JIT | 2.364 | 2.322–2.479 | 2.348 | 98.9% | 33.62 |
| C# script · Roslyn CSI | 10.889 | 10.788–11.044 | 10.762 | 99.0% | 110.23 |
| **ASL · C# host** | 19.629 | 19.515–19.936 | 19.692 | 100.4% | 58.05 |
| **ASL · Rust host** | 21.815 | 21.359–22.736 | 21.612 | 99.0% | 19.02 |
| C# · Mono interpreter | 23.507 | 23.289–23.742 | 23.312 | 99.2% | 17.89 |
| Lua 5.5 | 24.385 | 23.699–26.363 | 24.155 | 99.0% | 1.75 |
| JavaScript · Node JIT off | 56.337 | 56.001–56.734 | 55.862 | 99.2% | 44.62 |
| Typed GDScript · release | 67.027 | 66.649–69.468 | 66.491 | 99.1% | 80.23 |
| Python · CPython | 90.963 | 90.595–92.678 | 90.118 | 99.1% | 15.06 |

## For loop

| Runtime | Time (ms) | Range (ms) | CPU time (ms) | CPU use | Peak RAM (MiB) |
| --- | ---: | ---: | ---: | ---: | ---: |
| Rust · native Release | 1.362 | 1.348–1.499 | 1.357 | 99.6% | 1.58 |
| JavaScript · Node JIT | 1.421 | 1.390–1.558 | 1.457 | 99.1% | 50.08 |
| C# · .NET JIT | 1.451 | 1.418–1.483 | 1.425 | 99.0% | 33.69 |
| C# script · Roslyn CSI | 4.001 | 3.636–4.115 | 3.936 | 98.4% | 110.27 |
| **ASL · Rust host** | 7.115 | 6.819–7.516 | 6.984 | 98.7% | 19.12 |
| C# · Mono interpreter | 8.643 | 8.364–9.794 | 8.563 | 98.9% | 17.94 |
| Lua 5.5 | 8.990 | 7.334–9.995 | 8.871 | 99.0% | 1.75 |
| **ASL · C# host** | 12.948 | 12.431–13.251 | 13.236 | 101.0% | 58.17 |
| Typed GDScript · release | 17.165 | 17.031–19.856 | 17.032 | 99.1% | 80.02 |
| JavaScript · Node JIT off | 26.626 | 26.285–26.900 | 26.422 | 99.2% | 44.55 |
| Python · CPython | 74.254 | 72.901–74.911 | 73.662 | 99.2% | 15.06 |

## Fibonacci

| Runtime | Time (ms) | Range (ms) | CPU time (ms) | CPU use | Peak RAM (MiB) |
| --- | ---: | ---: | ---: | ---: | ---: |
| Rust · native Release | 0.301 | 0.288–0.412 | 0.296 | 98.2% | 1.58 |
| C# · .NET JIT | 0.489 | 0.479–0.536 | 0.481 | 98.9% | 33.53 |
| C# script · Roslyn CSI | 0.571 | 0.562–0.583 | 0.565 | 99.0% | 110.30 |
| JavaScript · Node JIT | 1.094 | 1.010–1.240 | 1.105 | 98.7% | 47.94 |
| C# · Mono interpreter | 3.088 | 2.934–3.320 | 3.057 | 99.6% | 17.84 |
| **ASL · Rust host** | 3.562 | 3.371–3.697 | 3.546 | 98.7% | 18.88 |
| Lua 5.5 | 5.028 | 4.448–5.660 | 4.947 | 99.1% | 1.75 |
| **ASL · C# host** | 8.580 | 8.381–10.084 | 8.489 | 98.9% | 57.20 |
| JavaScript · Node JIT off | 8.946 | 8.546–9.105 | 8.841 | 98.9% | 42.41 |
| Python · CPython | 11.166 | 10.952–11.379 | 11.047 | 98.9% | 15.06 |
| Typed GDScript · release | 23.300 | 22.829–25.297 | 23.115 | 99.2% | 80.09 |

## Prime sieve

| Runtime | Time (ms) | Range (ms) | CPU time (ms) | CPU use | Peak RAM (MiB) |
| --- | ---: | ---: | ---: | ---: | ---: |
| Rust · native Release | 0.133 | 0.129–0.142 | 0.128 | 96.8% | 1.81 |
| C# · .NET JIT | 0.315 | 0.307–0.386 | 0.310 | 98.5% | 35.52 |
| JavaScript · Node JIT | 0.414 | 0.359–0.572 | 0.478 | 99.8% | 50.72 |
| C# script · Roslyn CSI | 0.442 | 0.426–0.631 | 0.434 | 98.5% | 112.17 |
| C# · Mono interpreter | 2.085 | 2.017–2.210 | 2.063 | 99.4% | 19.88 |
| Lua 5.5 | 3.023 | 2.126–3.150 | 3.012 | 99.0% | 5.98 |
| **ASL · Rust host** | 3.476 | 3.386–3.713 | 3.425 | 98.6% | 21.05 |
| Typed GDScript · release | 3.527 | 3.313–3.594 | 3.441 | 98.2% | 80.47 |
| JavaScript · Node JIT off | 5.286 | 5.122–5.490 | 5.201 | 98.7% | 44.14 |
| Python · CPython | 7.187 | 6.789–7.298 | 7.070 | 98.6% | 15.06 |
| **ASL · C# host** | 8.742 | 8.528–8.939 | 8.687 | 98.9% | 59.50 |

## JSON round trips

| Runtime | Time (ms) | Range (ms) | CPU time (ms) | CPU use | Peak RAM (MiB) |
| --- | ---: | ---: | ---: | ---: | ---: |
| JavaScript · Node JIT | 62.859 | 62.559–65.230 | 62.529 | 99.3% | 50.69 |
| JavaScript · Node JIT off | 67.875 | 67.838–68.207 | 67.420 | 99.3% | 44.48 |
| Rust · native Release | 76.771 | 76.197–79.425 | 76.255 | 99.2% | 1.73 |
| **ASL · C# host** | 129.700 | 128.665–129.760 | 128.826 | 100.0% | 77.75 |
| **ASL · Rust host** | 165.602 | 165.503–165.633 | 164.547 | 99.4% | 28.61 |
| C# · .NET JIT | 197.025 | 195.783–197.184 | 195.847 | 99.5% | 56.06 |
| Python · CPython | 279.695 | 275.604–282.567 | 276.943 | 99.0% | 15.25 |
| Typed GDScript · release | 481.205 | 479.373–487.957 | 477.646 | 99.2% | 80.53 |
| C# script · Roslyn CSI | 647.426 | 646.640–651.469 | 642.356 | 99.2% | 177.66 |
| Lua 5.5 | 1,627.273 | 1,626.705–1,630.227 | 1,615.760 | 99.2% | 1.97 |
| C# · Mono interpreter | 9,695.004 | 9,667.145–9,808.636 | 9,640.217 | 99.3% | 29.92 |

## String building

The two ASL rows were remeasured after optimizing concatenation. Each host loaded the
same precompiled image as before. Other runtimes retain their original measurements.
The program adds up lengths, so runtimes that defer copying characters can benefit.

| Runtime | Time (ms) | Range (ms) | CPU time (ms) | CPU use | Peak RAM (MiB) |
| --- | ---: | ---: | ---: | ---: | ---: |
| JavaScript · Node JIT | 3.662 | 3.657–4.073 | 3.838 | 102.1% | 57.14 |
| **ASL · Rust host** | 6.669 | 6.459–6.803 | 6.609 | 99.2% | 27.95 |
| C# · .NET JIT | 7.018 | 6.941–7.357 | 6.915 | 99.0% | 44.81 |
| JavaScript · Node JIT off | 13.059 | 12.581–14.007 | 13.051 | 100.0% | 60.00 |
| **ASL · C# host** | 16.636 | 16.387–16.836 | 16.565 | 99.8% | 66.75 |
| Rust · native Release | 19.753 | 19.737–19.774 | 19.679 | 99.5% | 1.69 |
| C# script · Roslyn CSI | 25.685 | 24.857–29.303 | 25.463 | 99.3% | 174.86 |
| Python · CPython | 32.604 | 32.413–32.614 | 32.325 | 99.1% | 15.23 |
| Lua 5.5 | 46.802 | 46.687–46.919 | 46.455 | 99.3% | 1.78 |
| Typed GDScript · release | 67.992 | 67.876–68.308 | 67.563 | 99.3% | 80.34 |
| C# · Mono interpreter | 266.235 | 266.196–268.213 | 263.863 | 99.1% | 22.58 |

In a paired check using the same image, the C# median fell from 33.61 to 16.64 ms and
the Rust median from 58.35 to 6.67 ms. The C# Forge heap recorded 200,001 allocations
instead of 1,800,001, including the final checksum string. The result was `4859310` in
every case. Allocation counts measure cumulative work. Peak RAM measures resident memory.

## Fill, sort and sum

| Runtime | Time (ms) | Range (ms) | CPU time (ms) | CPU use | Peak RAM (MiB) |
| --- | ---: | ---: | ---: | ---: | ---: |
| Rust · native Release | 10.364 | 10.290–10.510 | 10.238 | 98.8% | 7.64 |
| **ASL · Rust host** | 32.149 | 32.128–32.854 | 31.929 | 99.4% | 25.20 |
| C# · .NET JIT | 49.562 | 49.434–49.730 | 49.415 | 99.7% | 48.20 |
| **ASL · C# host** | 93.114 | 90.386–152.912 | 96.425 | 101.5% | 69.78 |
| C# script · Roslyn CSI | 95.776 | 95.314–97.331 | 95.223 | 99.4% | 137.83 |
| Typed GDScript · release | 161.056 | 159.982–162.451 | 159.772 | 99.2% | 149.33 |
| JavaScript · Node JIT | 166.800 | 165.849–167.295 | 168.908 | 101.8% | 133.59 |
| Lua 5.5 | 230.549 | 228.766–231.801 | 228.511 | 99.1% | 19.69 |
| JavaScript · Node JIT off | 257.912 | 255.685–259.328 | 257.226 | 100.2% | 126.00 |
| Python · CPython | 269.963 | 269.365–271.901 | 268.400 | 99.3% | 75.55 |
| C# · Mono interpreter | 721.960 | 712.015–723.461 | 716.181 | 99.3% | 37.34 |

## Long loop

| Runtime | Time (ms) | Range (ms) | CPU time (ms) | CPU use | Peak RAM (MiB) |
| --- | ---: | ---: | ---: | ---: | ---: |
| JavaScript · Node JIT | 70.332 | 70.118–70.380 | 69.910 | 99.5% | 50.38 |
| C# · .NET JIT | 71.202 | 71.048–71.203 | 70.645 | 99.3% | 33.92 |
| Rust · native Release | 72.443 | 72.061–74.378 | 71.079 | 98.1% | 1.61 |
| C# script · Roslyn CSI | 195.315 | 194.863–196.266 | 193.954 | 99.3% | 114.02 |
| **ASL · Rust host** | 340.523 | 336.784–348.657 | 333.020 | 97.8% | 11.17 |
| Lua 5.5 | 449.888 | 436.601–481.263 | 447.438 | 99.2% | 1.77 |
| C# · Mono interpreter | 451.613 | 443.397–453.621 | 446.806 | 99.0% | 17.89 |
| **ASL · C# host** | 637.608 | 636.474–645.604 | 629.268 | 97.8% | 58.25 |
| Typed GDScript · release | 867.879 | 865.953–870.338 | 862.209 | 99.4% | 80.59 |
| JavaScript · Node JIT off | 1,218.945 | 1,218.417–1,237.549 | 1,210.419 | 99.3% | 44.75 |
| Python · CPython | 4,008.016 | 3,988.153–4,015.543 | 3,978.287 | 99.3% | 15.25 |

## Loop variable scope

The [original loop](../../../../rust/bench/loop.asl) declares its accumulators inside a
method. The [cross-language script](loop50m.asl) declares them at file scope. To isolate
scope, we kept the same arithmetic and checksum and wrapped the code after the import
in `function compute(): string { ... }`, followed by `return compute();`. The local version
avoids three static loads and two static stores per iteration.

This separate M5 Pro check used one warmup and three timed runs per row. All returned
`1868758799`. The sample ranges show how much the timings varied. The results describe
this build and machine. They cannot explain a historical run on different hardware.

| Host and scope | Time (ms) | Range (ms) | CPU time (ms) | CPU use | Peak RAM (MiB) |
| --- | ---: | ---: | ---: | ---: | ---: |
| Rust · function locals | 228.144 | 224.624–231.923 | 225.253 | 98.7% | 18.94 |
| Rust · top-level variables | 335.503 | 321.717–337.377 | 328.682 | 98.1% | 19.06 |
| C# · function locals | 385.963 | 383.914–404.050 | 383.239 | 99.3% | 58.30 |
| C# · top-level variables | 597.997 | 589.015–611.360 | 591.447 | 98.9% | 58.14 |
