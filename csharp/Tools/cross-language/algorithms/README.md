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

- Apple M5 Pro, macOS 26.4.1, ARM64, December 16, 2026.
  [ASL `d869eba`](https://github.com/SERRVIEX/asl/commit/d869eba616449d63c2332240ec1cf0992d1e3cfe), Rust 1.99.1, .NET 8.0.29, Mono 6.14.1,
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
| JavaScript · Node JIT | 2.190 | 2.052–2.265 | 2.161 | 99.3% | 49.94 |
| Rust · native Release | 2.204 | 2.176–2.324 | 2.194 | 99.7% | 1.61 |
| C# · .NET JIT | 2.306 | 2.259–2.380 | 2.282 | 99.5% | 33.73 |
| C# script · Roslyn CSI | 10.777 | 10.631–11.643 | 10.726 | 99.3% | 114.16 |
| **ASL · C# host** | 18.731 | 18.422–18.987 | 18.875 | 100.7% | 58.16 |
| **ASL · Rust host** | 19.573 | 19.230–20.189 | 19.518 | 99.7% | 18.89 |
| C# · Mono interpreter | 23.306 | 22.754–26.301 | 23.132 | 99.6% | 17.88 |
| Lua 5.5 | 24.923 | 23.482–27.838 | 24.734 | 99.5% | 1.77 |
| JavaScript · Node JIT off | 56.833 | 54.547–62.795 | 56.765 | 99.7% | 44.44 |
| Typed GDScript · release | 65.796 | 65.301–66.312 | 65.578 | 99.8% | 80.38 |
| Python · CPython | 89.078 | 88.649–90.132 | 88.992 | 99.8% | 15.30 |

## For loop

| Runtime | Time (ms) | Range (ms) | CPU time (ms) | CPU use | Peak RAM (MiB) |
| --- | ---: | ---: | ---: | ---: | ---: |
| Rust · native Release | 1.344 | 1.327–1.379 | 1.332 | 99.5% | 1.61 |
| JavaScript · Node JIT | 1.430 | 1.384–1.470 | 1.435 | 99.4% | 50.06 |
| C# · .NET JIT | 1.438 | 1.397–1.472 | 1.429 | 99.4% | 33.73 |
| C# script · Roslyn CSI | 3.913 | 3.797–4.013 | 3.895 | 99.5% | 114.19 |
| **ASL · Rust host** | 5.630 | 4.846–5.890 | 5.622 | 99.8% | 19.03 |
| C# · Mono interpreter | 8.383 | 8.222–8.790 | 8.350 | 99.7% | 17.91 |
| **ASL · C# host** | 8.599 | 8.416–9.316 | 8.661 | 101.0% | 58.31 |
| Lua 5.5 | 8.683 | 8.401–10.707 | 8.612 | 99.6% | 1.78 |
| Typed GDScript · release | 17.070 | 16.847–18.134 | 16.996 | 99.3% | 80.33 |
| JavaScript · Node JIT off | 25.645 | 25.393–25.878 | 25.601 | 99.8% | 44.62 |
| Python · CPython | 74.655 | 72.852–81.250 | 74.455 | 99.4% | 15.36 |

## Fibonacci

| Runtime | Time (ms) | Range (ms) | CPU time (ms) | CPU use | Peak RAM (MiB) |
| --- | ---: | ---: | ---: | ---: | ---: |
| Rust · native Release | 0.298 | 0.290–0.349 | 0.292 | 98.2% | 1.61 |
| C# · .NET JIT | 0.486 | 0.473–0.529 | 0.478 | 99.0% | 33.62 |
| C# script · Roslyn CSI | 0.588 | 0.570–0.619 | 0.575 | 98.6% | 114.08 |
| JavaScript · Node JIT | 1.030 | 1.012–1.040 | 1.023 | 100.0% | 48.02 |
| C# · Mono interpreter | 2.997 | 2.955–3.094 | 2.992 | 99.8% | 17.88 |
| **ASL · Rust host** | 3.418 | 3.268–3.613 | 3.372 | 99.5% | 18.80 |
| Lua 5.5 | 4.742 | 4.458–4.917 | 4.701 | 99.6% | 1.77 |
| JavaScript · Node JIT off | 8.453 | 8.108–8.869 | 8.435 | 99.5% | 42.34 |
| **ASL · C# host** | 8.771 | 8.469–8.989 | 8.727 | 99.5% | 57.44 |
| Python · CPython | 11.008 | 10.711–11.672 | 10.961 | 99.6% | 15.36 |
| Typed GDScript · release | 23.050 | 22.797–23.191 | 22.962 | 99.6% | 80.38 |

## Prime sieve

| Runtime | Time (ms) | Range (ms) | CPU time (ms) | CPU use | Peak RAM (MiB) |
| --- | ---: | ---: | ---: | ---: | ---: |
| Rust · native Release | 0.179 | 0.167–0.240 | 0.174 | 97.1% | 1.84 |
| C# · .NET JIT | 0.319 | 0.307–0.348 | 0.314 | 98.5% | 35.69 |
| JavaScript · Node JIT | 0.383 | 0.355–0.479 | 0.382 | 99.9% | 50.69 |
| C# script · Roslyn CSI | 0.441 | 0.432–0.533 | 0.434 | 98.8% | 116.08 |
| C# · Mono interpreter | 2.047 | 2.004–2.069 | 2.039 | 99.6% | 19.83 |
| Lua 5.5 | 3.078 | 2.984–3.552 | 3.062 | 99.5% | 6.05 |
| **ASL · Rust host** | 3.192 | 3.133–3.452 | 3.183 | 99.6% | 20.91 |
| Typed GDScript · release | 3.380 | 3.290–3.584 | 3.356 | 99.5% | 80.42 |
| JavaScript · Node JIT off | 5.230 | 5.077–5.360 | 5.179 | 99.4% | 44.11 |
| Python · CPython | 6.909 | 6.813–7.060 | 6.869 | 99.4% | 15.38 |
| **ASL · C# host** | 7.880 | 7.739–9.196 | 7.839 | 99.3% | 59.67 |

## JSON round trips

| Runtime | Time (ms) | Range (ms) | CPU time (ms) | CPU use | Peak RAM (MiB) |
| --- | ---: | ---: | ---: | ---: | ---: |
| JavaScript · Node JIT | 60.196 | 60.071–61.760 | 60.074 | 99.8% | 50.59 |
| JavaScript · Node JIT off | 64.473 | 64.082–64.898 | 64.308 | 99.8% | 44.58 |
| Rust · native Release | 75.853 | 75.463–76.180 | 75.710 | 99.8% | 1.77 |
| **ASL · Rust host** | 117.577 | 117.513–117.915 | 117.333 | 99.8% | 28.56 |
| **ASL · C# host** | 123.120 | 106.801–147.467 | 134.319 | 99.9% | 77.89 |
| C# · .NET JIT | 198.613 | 194.851–199.845 | 198.065 | 99.7% | 56.28 |
| Python · CPython | 266.776 | 263.099–267.507 | 265.556 | 99.5% | 15.31 |
| Typed GDScript · release | 471.527 | 470.376–471.569 | 470.616 | 99.9% | 80.50 |
| C# script · Roslyn CSI | 638.137 | 626.632–653.313 | 635.206 | 99.5% | 178.05 |
| Lua 5.5 | 1,583.514 | 1,578.181–1,594.006 | 1,579.048 | 99.7% | 1.92 |
| C# · Mono interpreter | 9,440.661 | 9,417.288–10,453.100 | 9,409.024 | 99.7% | 21.05 |

## String building

The program sums string lengths. Runtimes that defer copying characters can benefit.
Both ASL hosts returned the expected total of `4859310` on every run.

| Runtime | Time (ms) | Range (ms) | CPU time (ms) | CPU use | Peak RAM (MiB) |
| --- | ---: | ---: | ---: | ---: | ---: |
| JavaScript · Node JIT | 3.589 | 3.481–3.618 | 3.636 | 101.3% | 57.27 |
| **ASL · Rust host** | 6.470 | 6.432–6.526 | 6.434 | 99.4% | 28.08 |
| C# · .NET JIT | 6.606 | 6.587–6.631 | 6.590 | 99.8% | 44.91 |
| JavaScript · Node JIT off | 11.899 | 11.615–12.931 | 11.962 | 100.2% | 60.03 |
| **ASL · C# host** | 16.392 | 16.276–16.411 | 16.353 | 99.7% | 66.88 |
| Rust · native Release | 19.955 | 19.777–20.096 | 19.912 | 99.7% | 1.70 |
| C# script · Roslyn CSI | 26.356 | 24.344–30.228 | 26.309 | 99.8% | 174.84 |
| Python · CPython | 32.389 | 32.198–32.432 | 32.347 | 99.8% | 15.30 |
| Lua 5.5 | 46.062 | 45.836–46.220 | 45.825 | 99.7% | 1.84 |
| Typed GDScript · release | 65.466 | 65.375–66.134 | 65.347 | 99.8% | 80.53 |
| C# · Mono interpreter | 263.013 | 261.295–263.306 | 262.134 | 99.7% | 22.55 |

In a separate C# run of the same image, `ForgeStats.Allocations` increased by **200,001**
per execution after one warmup. This counts script heap allocations, including the final
checksum string. The RAM column measures the whole process’s resident memory.

## Fill, sort and sum

| Runtime | Time (ms) | Range (ms) | CPU time (ms) | CPU use | Peak RAM (MiB) |
| --- | ---: | ---: | ---: | ---: | ---: |
| Rust · native Release | 10.125 | 10.028–10.176 | 10.083 | 99.6% | 7.62 |
| **ASL · Rust host** | 31.179 | 30.357–31.528 | 31.119 | 99.8% | 25.03 |
| C# · .NET JIT | 48.264 | 48.084–48.733 | 48.172 | 100.1% | 48.47 |
| C# script · Roslyn CSI | 94.108 | 93.820–94.136 | 93.862 | 99.8% | 137.98 |
| **ASL · C# host** | 98.577 | 90.669–148.211 | 103.848 | 100.0% | 69.73 |
| Typed GDScript · release | 159.497 | 159.137–160.098 | 158.434 | 99.4% | 149.30 |
| JavaScript · Node JIT | 166.230 | 165.243–167.137 | 168.456 | 101.9% | 132.33 |
| Lua 5.5 | 222.293 | 221.523–222.885 | 221.954 | 99.8% | 19.70 |
| Python · CPython | 253.611 | 251.055–262.496 | 252.708 | 99.6% | 75.48 |
| JavaScript · Node JIT off | 256.484 | 255.822–263.497 | 257.853 | 100.4% | 125.19 |
| C# · Mono interpreter | 708.234 | 707.335–711.730 | 705.770 | 99.7% | 34.39 |

## Long loop

| Runtime | Time (ms) | Range (ms) | CPU time (ms) | CPU use | Peak RAM (MiB) |
| --- | ---: | ---: | ---: | ---: | ---: |
| Rust · native Release | 69.926 | 69.920–70.356 | 69.722 | 99.7% | 1.61 |
| JavaScript · Node JIT | 70.276 | 69.948–71.469 | 70.092 | 99.7% | 49.83 |
| C# · .NET JIT | 70.598 | 70.025–70.728 | 70.432 | 99.8% | 33.86 |
| C# script · Roslyn CSI | 191.430 | 189.927–193.249 | 190.748 | 99.7% | 114.17 |
| **ASL · Rust host** | 226.056 | 225.570–226.344 | 224.947 | 99.6% | 18.98 |
| **ASL · C# host** | 400.860 | 398.556–403.762 | 397.936 | 99.3% | 58.38 |
| C# · Mono interpreter | 424.328 | 421.363–431.663 | 423.370 | 99.7% | 17.92 |
| Lua 5.5 | 561.738 | 535.214–565.996 | 560.242 | 99.6% | 1.77 |
| Typed GDScript · release | 965.935 | 937.499–1,042.949 | 939.310 | 95.6% | 82.69 |
| JavaScript · Node JIT off | 1,227.726 | 1,226.798–1,255.744 | 1,214.277 | 98.8% | 44.80 |
| Python · CPython | 4,117.580 | 4,005.031–4,136.632 | 3,997.669 | 97.5% | 15.38 |

## Loop variable scope

The [original loop](../../../../rust/bench/loop.asl) declares its accumulators inside a
method. The [cross-language script](loop50m.asl) declares them at file scope. To isolate
scope, we kept the same arithmetic and checksum and wrapped the code after the import
in `function compute(): string { ... }`, followed by `return compute();`.

The top-level rows use the long-loop samples above. Both versions used the same hosts,
one warmup and three timed runs per row. Every run returned `1868758799`.

| Host and scope | Time (ms) | Range (ms) | CPU time (ms) | CPU use | Peak RAM (MiB) |
| --- | ---: | ---: | ---: | ---: | ---: |
| Rust · function locals | 225.369 | 224.957–227.126 | 223.987 | 99.4% | 19.00 |
| Rust · top-level variables | 226.056 | 225.570–226.344 | 224.947 | 99.6% | 18.98 |
| C# · function locals | 410.032 | 406.864–410.583 | 406.604 | 99.2% | 58.34 |
| C# · top-level variables | 400.860 | 398.556–403.762 | 397.936 | 99.3% | 58.38 |
