<p align="center">
  <img src="csharp/Docs/icon.svg" width="96" height="96" alt="ASL logo">
</p>

<h1 align="center">ASL · Advanced Scripting Language</h1>

<p align="center">
  <strong>A modern, statically typed scripting language built for games, mods, and in-game UI.</strong><br>
  Built by <a href="https://github.com/SERRVIEX">SERRVIEX</a> with AI assistance · <a href="LICENSE.md">MIT licensed</a>
</p>

<p align="center">
  <a href="#quick-start">Quick start</a> ·
  <a href="#write-a-script">Language tour</a> ·
  <a href="#embed-asl">Hosting</a> ·
  <a href="#build-a-ui">UI</a> ·
  <a href="#benchmarks">Benchmarks</a> ·
  <a href="csharp/Tools/vscode/README.md">VS&nbsp;Code</a> ·
  <a href="#work-with-an-ai-assistant">AI assistants</a> ·
  <a href="#documentation">Docs</a> ·
  <a href="#license-and-credits">Credits</a>
</p>

ASL was created for game scripting. Write [combat rules](csharp/Tests/corpus/game/Combat.asl),
generate a [dungeon](csharp/Tests/corpus/game/Dungeon.asl), and build the
[interface](csharp/Tests/corpus/game/Ui.asl) in the same language.

- **Fast game loops.** Compile scripts once and reuse them. For a calculation that runs every frame,
  such as an animation curve, the host can [compile just the expression](csharp/Docs/docs/22-hosting.md#expressions)
  and pass in fresh numbers each tick.
- **Flexible hosting.** Expose game functions to mods, set time and memory limits, and choose which
  services each script can access. The **C# and Rust** compilers share one [bytecode format](csharp/Docs/ASLX.md).
  **Forge**, ASL’s virtual machine, runs the resulting files and manages memory.
- **Modern language tools.** Use type inference, generics, pattern matching and `async` functions.
  The [VS Code extension](csharp/Tools/vscode/README.md) checks your code as you type.
- **UI in ASL.** Combine typed components, hooks and styles to build menus, inventories and heads-up
  displays. The host draws the controls and handles input.

## Quick start

Run the [dungeon simulation](csharp/Tests/corpus/game/) straight from the repository. It generates a
floor, plays through 400 turns, and reads back the saved game state. A fixed seed makes the run reproducible.

```sh
git clone https://github.com/SERRVIEX/asl.git
cd asl
```

Choose either toolchain to run the same ASL source.

**C#** · .NET 8 SDK

```sh
dotnet run -c Release --project csharp/Tools/asl-run -- csharp/Tests/corpus/game --plain
```

**Rust** · Stable toolchain with Cargo

```sh
cargo build --release --manifest-path rust/Cargo.toml
./rust/target/release/asl-run csharp/Tests/corpus/game --plain
```

After the build messages, look for the first three lines of the [expected output](csharp/Tests/golden/programs/game.txt).

```text
rooms 12, reachable 425
monsters 11, killed 3, turns 400
player hp 14/30 gold 17 potions 1 armour 1
```

## Write a script

What can you make with four pieces of wood? Save this as `craft.asl` in the repository root.

```asl
type Recipe = { name: string, wood: int };

function craftable(wood: int): string
{
    const recipes: Recipe[] = [
        { name: "Torch", wood: 1 },
        { name: "Workbench", wood: 4 },
        { name: "Chest", wood: 8 }
    ];

    return recipes.filter(r => r.wood <= wood).map(r => r.name).join(", ");
}

return craftable(4);
```

Run the script with your chosen toolchain. Both print `Torch, Workbench`.

```sh
# C#
dotnet run -c Release --project csharp/Tools/asl-run -- craft.asl --plain

# Rust, after the build above
./rust/target/release/asl-run craft.asl --plain
```

- **Types follow names.** `Recipe[]` checks every entry, and ASL infers the type of `r` in both callbacks.
- **Bindings are explicit.** Use `const` for a name you assign once and `let` when you need to reassign it.
- **Scripts can return values.** A host receives the top-level result and can call the script’s functions again.

## Embed ASL

Use `asl-run` to run source directly. Use `aslc` to compile once and ship the resulting `.aslx` file.
With both toolchains installed, try compiling with C# and running with Rust.

```sh
dotnet run -c Release --project csharp/Tools/aslc -- craft.asl -o craft.aslx
cargo run --release --manifest-path rust/Cargo.toml --bin aslc -- --run craft.aslx
```

A .NET host can load the same file and call `craftable` again with eight pieces of wood. Reference
[ASL.csproj](csharp/ASL.csproj) and run the host from the directory containing `craft.aslx`.

```csharp
using System;
using System.IO;
using ASL;

using var script = ASLScript.Load(File.ReadAllBytes("craft.aslx"));
Console.WriteLine(script.Run());                        // Torch, Workbench
Console.WriteLine(script.Call<string>("craftable", 8)); // Torch, Workbench, Chest
```

The [hosting guide](csharp/Docs/docs/22-hosting.md) covers native functions, promises, and execution
limits. For Rust, see the [runner’s implementation](rust/src/bin/asl-run.rs).

## Build a UI

ASL’s UI library follows React and React Native. [Frame](https://github.com/SERRVIEX/frame) connects these components to Godot. Components return markup, hooks hold state, and
the host provides rendering and input.

Save this component as `workshop/App.asl`. Pressing **Gather wood** four times reveals the workbench.

```asl
import { Tag } from React;
import { useCallback, useState } from React.Hooks;
import { Button, Text, View } from React.Native;

function App(): Tag
{
    const wood = useState(0);
    const gather = useCallback(() => wood.set(n => n + 1), []);

    return <View>
        <Text>Wood: {wood.value}</Text>
        <Button title="Gather wood" onPress={gather} />
        {wood.value >= 4 ? <Text>Workbench available</Text> : null}
    </View>;
}
```

The command line can type-check the whole folder. To display it, a UI host mounts `App()`.

```sh
# C#
dotnet run -c Release --project csharp/Tools/asl-run -- workshop --check

# Rust
./rust/target/release/asl-run workshop --check
```

## Benchmarks

### Algorithms on Apple M5 Pro

[Mandelbrot](#mandelbrot) · [1M loop](#arithmetic-loop) · [Fibonacci](#fibonacci) · [Prime sieve](#prime-sieve) ·
[JSON](#json-round-trips) · [Strings](#string-building) · [List sorting](#list-sorting) · [50M loop](#long-loop) ·
[World generation](#world-generation-on-apple-m5-pro)

Each table ranks eleven configurations by **median elapsed time**. Both ASL hosts ran the same
bytecode. The C# host was faster on Mandelbrot and JSON. The Rust host was faster on the
other six algorithms. It built 200,000 strings in **6.67 ms** and processed the million-item
list in **32.15 ms**.

- **CPU time** sums time across all threads. **CPU use** is the median of each run's CPU time
  divided by elapsed time. It can differ from the ratio of the displayed medians. One busy
  core is 100%. Percentages are less reliable on very short runs.
- **Peak RAM** is the median sampled peak resident memory (RSS) for the whole process,
  including the host. Sampling every 10 ms and at the endpoints can miss brief peaks.
- **Samples** cover nine timed runs per configuration for the first four algorithms and three
  for the next four. All 1,628 checks passed, including warmups.

[View timing ranges, runtime versions and reproduction steps](csharp/Tools/cross-language/algorithms/)

#### Mandelbrot

Sample a 320 × 320 grid with up to 50 iterations per point. [Source](csharp/Tools/cross-language/algorithms/mandelbrot.asl)

| Runtime | Time (ms) | CPU time (ms) | CPU use | Peak RAM (MiB) |
| --- | ---: | ---: | ---: | ---: |
| JavaScript · Node JIT | 2.16 | 2.16 | 99.1% | 49.94 |
| Rust · native Release | 2.19 | 2.18 | 99.4% | 1.58 |
| C# · .NET JIT | 2.36 | 2.35 | 98.9% | 33.62 |
| C# script · Roslyn CSI | 10.89 | 10.76 | 99.0% | 110.23 |
| **ASL · C# host** | 19.63 | 19.69 | 100.4% | 58.05 |
| **ASL · Rust host** | 21.81 | 21.61 | 99.0% | 19.02 |
| C# · Mono interpreter | 23.51 | 23.31 | 99.2% | 17.89 |
| Lua 5.5 | 24.39 | 24.15 | 99.0% | 1.75 |
| JavaScript · Node JIT off | 56.34 | 55.86 | 99.2% | 44.62 |
| Typed GDScript · release | 67.03 | 66.49 | 99.1% | 80.23 |
| Python · CPython | 90.96 | 90.12 | 99.1% | 15.06 |

#### Arithmetic loop

Run one million updates to an integer and a floating-point accumulator. [Source](csharp/Tools/cross-language/algorithms/loop.asl)

| Runtime | Time (ms) | CPU time (ms) | CPU use | Peak RAM (MiB) |
| --- | ---: | ---: | ---: | ---: |
| Rust · native Release | 1.36 | 1.36 | 99.6% | 1.58 |
| JavaScript · Node JIT | 1.42 | 1.46 | 99.1% | 50.08 |
| C# · .NET JIT | 1.45 | 1.42 | 99.0% | 33.69 |
| C# script · Roslyn CSI | 4.00 | 3.94 | 98.4% | 110.27 |
| **ASL · Rust host** | 7.12 | 6.98 | 98.7% | 19.12 |
| C# · Mono interpreter | 8.64 | 8.56 | 98.9% | 17.94 |
| Lua 5.5 | 8.99 | 8.87 | 99.0% | 1.75 |
| **ASL · C# host** | 12.95 | 13.24 | 101.0% | 58.17 |
| Typed GDScript · release | 17.16 | 17.03 | 99.1% | 80.02 |
| JavaScript · Node JIT off | 26.63 | 26.42 | 99.2% | 44.55 |
| Python · CPython | 74.25 | 73.66 | 99.2% | 15.06 |

#### Fibonacci

Compute Fib(27) recursively without caching earlier results. [Source](csharp/Tools/cross-language/algorithms/fib.asl)

| Runtime | Time (ms) | CPU time (ms) | CPU use | Peak RAM (MiB) |
| --- | ---: | ---: | ---: | ---: |
| Rust · native Release | 0.30 | 0.30 | 98.2% | 1.58 |
| C# · .NET JIT | 0.49 | 0.48 | 98.9% | 33.53 |
| C# script · Roslyn CSI | 0.57 | 0.57 | 99.0% | 110.30 |
| JavaScript · Node JIT | 1.09 | 1.11 | 98.7% | 47.94 |
| C# · Mono interpreter | 3.09 | 3.06 | 99.6% | 17.84 |
| **ASL · Rust host** | 3.56 | 3.55 | 98.7% | 18.88 |
| Lua 5.5 | 5.03 | 4.95 | 99.1% | 1.75 |
| **ASL · C# host** | 8.58 | 8.49 | 98.9% | 57.20 |
| JavaScript · Node JIT off | 8.95 | 8.84 | 98.9% | 42.41 |
| Python · CPython | 11.17 | 11.05 | 98.9% | 15.06 |
| Typed GDScript · release | 23.30 | 23.11 | 99.2% | 80.09 |

#### Prime sieve

Allocate flags, mark composite numbers and count primes up to 200,000. [Source](csharp/Tools/cross-language/algorithms/sieve.asl)

| Runtime | Time (ms) | CPU time (ms) | CPU use | Peak RAM (MiB) |
| --- | ---: | ---: | ---: | ---: |
| Rust · native Release | 0.13 | 0.13 | 96.8% | 1.81 |
| C# · .NET JIT | 0.32 | 0.31 | 98.5% | 35.52 |
| JavaScript · Node JIT | 0.41 | 0.48 | 99.8% | 50.72 |
| C# script · Roslyn CSI | 0.44 | 0.43 | 98.5% | 112.17 |
| C# · Mono interpreter | 2.09 | 2.06 | 99.4% | 19.88 |
| Lua 5.5 | 3.02 | 3.01 | 99.0% | 5.98 |
| **ASL · Rust host** | 3.48 | 3.42 | 98.6% | 21.05 |
| Typed GDScript · release | 3.53 | 3.44 | 98.2% | 80.47 |
| JavaScript · Node JIT off | 5.29 | 5.20 | 98.7% | 44.14 |
| Python · CPython | 7.19 | 7.07 | 98.6% | 15.06 |
| **ASL · C# host** | 8.74 | 8.69 | 98.9% | 59.50 |

#### JSON round trips

Serialize and parse a 137-byte nested object 100,000 times.
These timings include the JSON library. ASL uses Forge, C# uses Json.NET, native Rust uses
`serde_json` and Lua uses pure Lua `json.lua`. [Source](csharp/Tools/cross-language/algorithms/json.asl)

| Runtime | Time (ms) | CPU time (ms) | CPU use | Peak RAM (MiB) |
| --- | ---: | ---: | ---: | ---: |
| JavaScript · Node JIT | 62.86 | 62.53 | 99.3% | 50.69 |
| JavaScript · Node JIT off | 67.88 | 67.42 | 99.3% | 44.48 |
| Rust · native Release | 76.77 | 76.25 | 99.2% | 1.73 |
| **ASL · C# host** | 129.70 | 128.83 | 100.0% | 77.75 |
| **ASL · Rust host** | 165.60 | 164.55 | 99.4% | 28.61 |
| C# · .NET JIT | 197.03 | 195.85 | 99.5% | 56.06 |
| Python · CPython | 279.69 | 276.94 | 99.0% | 15.25 |
| Typed GDScript · release | 481.20 | 477.65 | 99.2% | 80.53 |
| C# script · Roslyn CSI | 647.43 | 642.36 | 99.2% | 177.66 |
| Lua 5.5 | 1,627.27 | 1,615.76 | 99.2% | 1.97 |
| C# · Mono interpreter | 9,695.00 | 9,640.22 | 99.3% | 29.92 |

#### String building

Build 100,000 strings by concatenation and 100,000 by interpolation or formatting.
The test reads each result's length. Both ASL rows were remeasured after Forge began joining
compatible expressions in a single allocation. [Source](csharp/Tools/cross-language/algorithms/strings.asl)

| Runtime | Time (ms) | CPU time (ms) | CPU use | Peak RAM (MiB) |
| --- | ---: | ---: | ---: | ---: |
| JavaScript · Node JIT | 3.66 | 3.84 | 102.1% | 57.14 |
| **ASL · Rust host** | 6.67 | 6.61 | 99.2% | 27.95 |
| C# · .NET JIT | 7.02 | 6.91 | 99.0% | 44.81 |
| JavaScript · Node JIT off | 13.06 | 13.05 | 100.0% | 60.00 |
| **ASL · C# host** | 16.64 | 16.57 | 99.8% | 66.75 |
| Rust · native Release | 19.75 | 19.68 | 99.5% | 1.69 |
| C# script · Roslyn CSI | 25.68 | 25.46 | 99.3% | 174.86 |
| Python · CPython | 32.60 | 32.33 | 99.1% | 15.23 |
| Lua 5.5 | 46.80 | 46.46 | 99.3% | 1.78 |
| Typed GDScript · release | 67.99 | 67.56 | 99.3% | 80.34 |
| C# · Mono interpreter | 266.23 | 263.86 | 99.1% | 22.58 |

#### List sorting

Generate one million integers, sort them, then verify the order while summing the values. [Source](csharp/Tools/cross-language/algorithms/list.asl)

| Runtime | Time (ms) | CPU time (ms) | CPU use | Peak RAM (MiB) |
| --- | ---: | ---: | ---: | ---: |
| Rust · native Release | 10.36 | 10.24 | 98.8% | 7.64 |
| **ASL · Rust host** | 32.15 | 31.93 | 99.4% | 25.20 |
| C# · .NET JIT | 49.56 | 49.42 | 99.7% | 48.20 |
| **ASL · C# host** | 93.11 | 96.43 | 101.5% | 69.78 |
| C# script · Roslyn CSI | 95.78 | 95.22 | 99.4% | 137.83 |
| Typed GDScript · release | 161.06 | 159.77 | 99.2% | 149.33 |
| JavaScript · Node JIT | 166.80 | 168.91 | 101.8% | 133.59 |
| Lua 5.5 | 230.55 | 228.51 | 99.1% | 19.69 |
| JavaScript · Node JIT off | 257.91 | 257.23 | 100.2% | 126.00 |
| Python · CPython | 269.96 | 268.40 | 99.3% | 75.55 |
| C# · Mono interpreter | 721.96 | 716.18 | 99.3% | 37.34 |

#### Long loop

Run 50 million iterations of the original ASL arithmetic benchmark. Its integer sequence
differs from the one in the shorter loop. [Source](csharp/Tools/cross-language/algorithms/loop50m.asl)

| Runtime | Time (ms) | CPU time (ms) | CPU use | Peak RAM (MiB) |
| --- | ---: | ---: | ---: | ---: |
| JavaScript · Node JIT | 70.33 | 69.91 | 99.5% | 50.38 |
| C# · .NET JIT | 71.20 | 70.64 | 99.3% | 33.92 |
| Rust · native Release | 72.44 | 71.08 | 98.1% | 1.61 |
| C# script · Roslyn CSI | 195.31 | 193.95 | 99.3% | 114.02 |
| **ASL · Rust host** | 340.52 | 333.02 | 97.8% | 11.17 |
| Lua 5.5 | 449.89 | 447.44 | 99.2% | 1.77 |
| C# · Mono interpreter | 451.61 | 446.81 | 99.0% | 17.89 |
| **ASL · C# host** | 637.61 | 629.27 | 97.8% | 58.25 |
| Typed GDScript · release | 867.88 | 862.21 | 99.4% | 80.59 |
| JavaScript · Node JIT off | 1,218.94 | 1,210.42 | 99.3% | 44.75 |
| Python · CPython | 4,008.02 | 3,978.29 | 99.3% | 15.25 |

### World generation on Apple M5 Pro

**One million cells, eleven configurations, 363 matching checksums.** In this
[benchmark](csharp/Tools/cross-language/chunk-generation/), each implementation allocates 16 chunks,
computes two layers of terrain noise, fills 1,048,576 cells and reads every cell back to verify the result.

Both ASL hosts interpreted the **same bytecode file**. The Rust host took **20.98 ms** at the median,
close to Lua at **20.85 ms**. The C# host took **33.12 ms**. Both finished ahead of typed GDScript
on this workload. Native Rust and the JIT-enabled runtimes were faster.

| Runtime | Time (ms) | Range (ms) | CPU time (ms) | CPU use | Peak RAM (MiB) |
| --- | ---: | ---: | ---: | ---: | ---: |
| Rust · native Release | 0.98 | 0.96–1.37 | 0.97 | 99.2% | 2.66 |
| C# · .NET JIT | 1.61 | 1.51–1.74 | 1.58 | 98.9% | 42.23 |
| JavaScript · Node JIT | 1.79 | 1.75–1.87 | 1.82 | 99.7% | 62.02 |
| C# script · Roslyn CSI | 4.11 | 4.08–4.18 | 4.10 | 99.6% | 119.97 |
| Lua 5.5 | 20.85 | 20.23–23.02 | 20.78 | 99.5% | 58.84 |
| **ASL · Rust host** | 20.98 | 20.45–30.28 | 20.72 | 98.9% | 29.31 |
| C# · Mono interpreter | 25.52 | 24.91–25.85 | 25.44 | 99.7% | 28.62 |
| **ASL · C# host** | 33.12 | 31.92–33.55 | 33.07 | 99.8% | 68.53 |
| JavaScript · Node JIT off | 50.51 | 50.08–51.89 | 50.38 | 99.8% | 54.52 |
| Typed GDScript · release | 60.38 | 58.77–62.20 | 60.05 | 99.3% | 80.41 |
| Python · CPython | 67.87 | 67.41–69.98 | 67.76 | 99.7% | 16.17 |

<details>
<summary>How to read and reproduce the world generation results</summary>

- **Setup.** Apple M5 Pro, macOS 26.4.1, ARM64, December 15, 2026. Each runtime used three
  fresh processes, eight warmups and three timed runs per process. Runtime order rotated.
  Medians and elapsed ranges in milliseconds cover nine timed runs per row.
- **Timing.** The timer includes allocation, generation, checksum and the command round trip.
  It excludes process startup, loading, ahead-of-time compilation, rendering and meshing.
  Every warmup and measured run returned the expected checksum `204870769876`.
- **Memory.** Peak RSS is the median of sampled process peaks. It includes the host, the entire
  Godot engine for GDScript and any unreclaimed memory. Sampling every 10 ms and at endpoints
  can miss brief peaks. Lua uses tables for cells. The other implementations use byte buffers.
- **Execution.** The ASL virtual machine interprets scripts on either host. .NET can JIT-compile
  the host itself. Roslyn CSI compiles the C# script on load. The Mono interpreter is a separate
  run. Node runs the same source twice, with default JIT settings and with `--jitless`.
- **Toolchains.** Rust 1.99.1, .NET 8.0.29, Mono 6.14.1, Roslyn CSI 3.9, Node 24.14.0,
  Lua 5.5.1, CPython 3.14.4 and Godot 4.7.1 in a headless release export.

[Run this comparison](csharp/Tools/cross-language/chunk-generation/README.md#full-comparison)
on your own machine. Performance depends on the script, runtime, host and hardware.

</details>

### One language, two runtimes

Variable scope matters in tight loops. On the M5 Pro, the same 50 million updates took
**228 ms** with function locals and **336 ms** with top-level variables on the Rust host.
The C# host took **386 ms** and **598 ms**, respectively. Both versions returned the same
checksum. See the [controlled comparison](csharp/Tools/cross-language/algorithms/#loop-variable-scope).

<details>
<summary>Earlier measurements on AMD Ryzen 5 7500F · November 25, 2026</summary>

Each [script](rust/bench/) timed its own work. Both implementations produced the same checksums.
These are median milliseconds across three Release runs on a Ryzen 5 7500F on November 25, 2026.
Compilation is excluded. The shortest case is sensitive to the millisecond timer.

| ASL workload | C# host | Rust host |
| --- | ---: | ---: |
| [recursive fib(27)](rust/bench/fib.asl) | 15 ms | 8 ms |
| [for loop, 50M iterations, integer and float math](rust/bench/loop.asl) | 928 ms | 1,530 ms |
| [JSON.stringify + JSON.parse of an object, 100k times](rust/bench/json.asl) | 889 ms | 872 ms |
| [100k concatenations + 100k interpolations](rust/bench/strings.asl) | 279 ms | 107 ms |
| [`List<int>` of 1M: fill, sort, sum](rust/bench/list.asl) | 1,370 ms | 1,163 ms |

</details>

<details>
<summary><strong>14 more workloads</strong> · Warm execution time, CPU and memory</summary>

These historical .NET-hosted Forge results use the optimized build from November 30, 2026.
Each row summarizes nine timed runs across three processes, after eight warmups per process.
The range shows the fastest and slowest samples. CPU time measures the entire process.
Peak resident memory includes the runtime and allocations from earlier runs.

| Script | Median | Range | CPU | Peak RSS |
| --- | ---: | ---: | ---: | ---: |
| [`benchmark`](csharp/Tests/corpus/benchmark.asl) | 51.93 ms | 51.25–52.98 ms | 53.69 ms | 112.59 MiB |
| [`binarytrees`](csharp/Tests/corpus/binarytrees.asl) | 430.93 ms | 428.44–435.04 ms | 433.78 ms | 147.50 MiB |
| [`bulkcopy`](csharp/Tests/corpus/bulkcopy.asl) | 1.16 ms | 1.12–1.23 ms | 1.29 ms | 109.89 MiB |
| [`bulkfill`](csharp/Tests/corpus/bulkfill.asl) | 0.84 ms | 0.80–0.89 ms | 0.98 ms | 101.89 MiB |
| [`dispatch`](csharp/Tests/corpus/dispatch.asl) | 550.28 ms | 542.92–556.77 ms | 553.25 ms | 115.44 MiB |
| [`dynamiclookup`](csharp/Tests/corpus/dynamiclookup.asl) | 9.22 ms | 9.11–14.35 ms | 9.36 ms | 112.62 MiB |
| [`mandelbrot`](csharp/Tests/corpus/mandelbrot.asl) | 475.06 ms | 446.78–567.09 ms | 485.03 ms | 101.95 MiB |
| [`nbody`](csharp/Tests/corpus/nbody.asl) | 729.11 ms | 709.70–771.82 ms | 731.29 ms | 102.72 MiB |
| [`nqueens`](csharp/Tests/corpus/nqueens.asl) | 842.34 ms | 823.17–861.40 ms | 849.21 ms | 101.88 MiB |
| [`properties`](csharp/Tests/corpus/properties.asl) | 26.65 ms | 25.93–27.34 ms | 26.80 ms | 100.53 MiB |
| [`sort`](csharp/Tests/corpus/sort.asl) | 745.86 ms | 737.19–760.37 ms | 749.66 ms | 134.86 MiB |
| [`stress`](csharp/Tests/corpus/stress.asl) | 42.60 ms | 41.47–44.98 ms | 42.74 ms | 110.98 MiB |
| [`structstorage`](csharp/Tests/corpus/structstorage.asl) | 7.28 ms | 7.14–7.51 ms | 7.45 ms | 109.47 MiB |
| [`wordcount`](csharp/Tests/corpus/wordcount.asl) | 255.85 ms | 249.98–268.57 ms | 265.32 ms | 120.61 MiB |

</details>

<details>
<summary><strong>First execution</strong> · ASL, JavaScript, TypeScript, Python and C#</summary>

These are **single samples** in milliseconds from a separate November 30, 2026 capture on
an Apple M5 Pro. Each case ran once in a fresh process, without warmup. The timer covers
workload execution, excluding startup and compilation. Treat these as examples of first-run
costs. For stable comparisons, repeat the [harness](csharp/Tools/cross-language/run.py) on your hardware.

Node ran JavaScript and the JavaScript emitted by TypeScript with `--jitless`. Small differences
between those two columns are noise. The other hosts were Forge on .NET, CPython and Mono
with `--interp`. These results do not measure the default JIT-enabled performance of Node or .NET C#.

| Script | ASL | JS | TS | Python | C# |
| --- | ---: | ---: | ---: | ---: | ---: |
| [`benchmark`](csharp/Tests/corpus/benchmark.asl) | 157.43 | 194.47 | 193.69 | 358.96 | 63.71 |
| [`binarytrees`](csharp/Tests/corpus/binarytrees.asl) | 631.17 | 1,212.57 | 1,127.78 | 1,471.83 | 400.25 |
| [`bulkcopy`](csharp/Tests/corpus/bulkcopy.asl) | 4.66 | 2.10 | 2.00 | 11.22 | 3.46 |
| [`bulkfill`](csharp/Tests/corpus/bulkfill.asl) | 1.71 | 0.54 | 0.53 | 29.94 | 45.44 |
| [`dispatch`](csharp/Tests/corpus/dispatch.asl) | 755.50 | 1,413.74 | 1,310.33 | 2,013.21 | 447.60 |
| [`dynamiclookup`](csharp/Tests/corpus/dynamiclookup.asl) | 86.38 | 3.92 | 3.40 | 6.02 | 71.18 |
| [`mandelbrot`](csharp/Tests/corpus/mandelbrot.asl) | 729.88 | 1,488.46 | 1,468.20 | 2,676.75 | 590.93 |
| [`nbody`](csharp/Tests/corpus/nbody.asl) | 974.18 | 2,601.75 | 2,614.95 | 2,720.48 | 741.17 |
| [`nqueens`](csharp/Tests/corpus/nqueens.asl) | 1,158.21 | 1,687.17 | 1,623.32 | 4,130.18 | 730.65 |
| [`properties`](csharp/Tests/corpus/properties.asl) | 69.44 | 131.46 | 131.21 | 220.28 | 25.89 |
| [`sort`](csharp/Tests/corpus/sort.asl) | 1,006.56 | 2,125.22 | 2,132.06 | 3,943.63 | 781.99 |
| [`stress`](csharp/Tests/corpus/stress.asl) | 118.59 | 181.16 | 181.32 | 182.56 | 37.53 |
| [`structstorage`](csharp/Tests/corpus/structstorage.asl) | 12.06 | 33.30 | 33.09 | 43.87 | 0.42 |
| [`wordcount`](csharp/Tests/corpus/wordcount.asl) | 458.67 | 339.27 | 340.52 | 504.64 | 1,097.53 |

</details>

<details>
<summary><strong>Loading compiled scripts</strong> · Time and memory</summary>

A separate experiment on November 30, 2026 used the same precompiled N-body image before
and after switching to a [standard library metadata catalog](csharp/Tools/library-metadata/).
Medians cover three fresh processes per build. Only the last row uses an explicit garbage collection.

| Measurement | Before | With catalog |
| --- | ---: | ---: |
| Prepare the first image | 377.967 ms | 96.929 ms |
| RSS after preparation | 96.766 MiB | 72.141 MiB |
| RSS after one execution | 97.875 MiB | 72.844 MiB |
| Retained managed memory after preparation | 22.700 MiB | 7.839 MiB |

</details>

These are saved measurements from development builds. Results vary with the host, hardware
and workload. The [build commands](#documentation) include the local benchmark runner.

## Work with an AI assistant

Give ChatGPT or another coding assistant the [project guide](AGENTS.md) and the relevant source files.
The guide points to ASL syntax, library modules and commands the assistant can use to check its work.
Try this follow-up to the crafting example.

> Read `AGENTS.md`, `csharp/ASL.md` and `csharp/UI.md`. Update `workshop/App.asl` to list the
> recipes the player can afford using the rules in `craft.asl`. Show the list after each press.
> Use the existing ASL libraries. Run the UI check above and report any warnings or errors.

## Documentation

| Start here | What you’ll find |
| --- | --- |
| [Language guide](csharp/ASL.md) | [Object types and JSON](csharp/Docs/docs/05-object-types-and-json.md), [unions](csharp/Docs/docs/06-unions-and-narrowing.md), [generics](csharp/Docs/docs/13-generics.md), [async and promises](csharp/Docs/docs/17-async-and-promises.md) |
| [UI guide](csharp/UI.md) | [Components and hooks](csharp/Docs/docs/21b-react-and-react-native.md), [Expo](csharp/Docs/docs/21c-expo.md), [Tailwind](csharp/Docs/docs/21d-tailwind.md), [animation](csharp/Docs/docs/21e-reanimated.md) |
| [VS Code extension](csharp/Tools/vscode/README.md) | Installation, diagnostics, completion, hover, and go to definition |
| [Examples](csharp/Tests/corpus/) | Runnable programs covering [collections](csharp/Tests/corpus/collections.asl), [closures](csharp/Tests/corpus/closures.asl), and [pathfinding](csharp/Tests/corpus/astar.asl) |
| [C# implementation](csharp/README.md) · [Rust implementation](rust/README.md) | Compiler, Forge, standard library, and test suites |

After cloning, open `docs/index.html` for a searchable offline manual.
Press `/` to search, or browse the [individual chapters](csharp/Docs/docs/) on GitHub.

<details>
<summary><strong>Build, test, and regenerate the docs</strong></summary>

Run the commands for your toolchain from the repository root.

```sh
# C#
dotnet build csharp/ASL.csproj -c Release
dotnet test csharp/Tests -c Release
dotnet run -c Release --project csharp/Tools/asl-run -- --bench

# Rust
cargo build --release --manifest-path rust/Cargo.toml
cargo test --release --manifest-path rust/Cargo.toml

# Documentation (Node.js)
node csharp/Docs/build.mjs
node csharp/Docs/check.mjs
```

After changing compiler or library inputs, follow the [catalog regeneration instructions](csharp/Tools/library-metadata/README.md)
and the [Rust build notes](rust/README.md).

</details>

## License and credits

**ASL is released under the [MIT License](LICENSE.md).** Copyright © 2026 SERRVIEX.

AI assisted with implementation, debugging and test development. The C# and Rust suites run
[shared test cases](csharp/Tests/README.md) to check that scripts behave consistently.

ASL’s UI and device libraries adapt APIs from these projects. The original notices apply to both the C# and Rust distributions. If you redistribute ASL, include the applicable licenses and notices listed below.

| Project | License and notices |
| --- | --- |
| React and React Native | [MIT · Meta Platforms, Inc. and affiliates](csharp/Library/React/LICENSE.md) |
| Expo | [MIT · 650 Industries, Inc.](csharp/Library/Expo/LICENSE.md) |
| Tailwind CSS | [MIT · Tailwind Labs, Inc.](csharp/Library/Tailwind/LICENSE.md) |
| react-native-ble-plx | [Apache 2.0 · Polidea and intent sp. z o.o.](csharp/Library/Expo/LICENSE.md#react-native-ble-plx) |
