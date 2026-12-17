<p align="center">
  <img src="csharp/Docs/icon.svg" width="96" height="96" alt="ASL logo">
</p>

<h1 align="center">ASL 1.0 · Advanced Scripting Language</h1>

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

For community mods, compile the source yourself and [set a host policy](csharp/Docs/ASLX.md#hosting-mods).
An empty native list denies application natives. Omitting the list leaves them unrestricted.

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

**Apple M5 Pro** · macOS 26.4.1 (ARM64) · **December 16, 2026**
The ASL results use [Forge `d869eba`](https://github.com/SERRVIEX/asl/commit/d869eba616449d63c2332240ec1cf0992d1e3cfe).
Both hosts interpret ASL bytecode. Benchmarks ran one at a time during normal desktop use.

### Algorithms on Apple M5 Pro

[Mandelbrot](#mandelbrot) · [1M loop](#arithmetic-loop) · [Fibonacci](#fibonacci) · [Prime sieve](#prime-sieve) ·
[JSON](#json-round-trips) · [Strings](#string-building) · [List sorting](#list-sorting) · [50M loop](#long-loop) ·
[World generation](#world-generation-on-apple-m5-pro) · [Host and startup tests](#one-language-two-runtimes)

Each table ranks eleven configurations by **median elapsed time**. The two ASL hosts
loaded the same bytecode for each algorithm. The C# host had the lower median on
Mandelbrot. The Rust host had the lower median on the other seven, including JSON and both loops.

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
| JavaScript · Node JIT | 2.19 | 2.16 | 99.3% | 49.94 |
| Rust · native Release | 2.20 | 2.19 | 99.7% | 1.61 |
| C# · .NET JIT | 2.31 | 2.28 | 99.5% | 33.73 |
| C# script · Roslyn CSI | 10.78 | 10.73 | 99.3% | 114.16 |
| **ASL · C# host** | 18.73 | 18.88 | 100.7% | 58.16 |
| **ASL · Rust host** | 19.57 | 19.52 | 99.7% | 18.89 |
| C# · Mono interpreter | 23.31 | 23.13 | 99.6% | 17.88 |
| Lua 5.5 | 24.92 | 24.73 | 99.5% | 1.77 |
| JavaScript · Node JIT off | 56.83 | 56.77 | 99.7% | 44.44 |
| Typed GDScript · release | 65.80 | 65.58 | 99.8% | 80.38 |
| Python · CPython | 89.08 | 88.99 | 99.8% | 15.30 |

#### Arithmetic loop

Run one million updates to an integer and a floating-point accumulator. [Source](csharp/Tools/cross-language/algorithms/loop.asl)

| Runtime | Time (ms) | CPU time (ms) | CPU use | Peak RAM (MiB) |
| --- | ---: | ---: | ---: | ---: |
| Rust · native Release | 1.34 | 1.33 | 99.5% | 1.61 |
| JavaScript · Node JIT | 1.43 | 1.44 | 99.4% | 50.06 |
| C# · .NET JIT | 1.44 | 1.43 | 99.4% | 33.73 |
| C# script · Roslyn CSI | 3.91 | 3.90 | 99.5% | 114.19 |
| **ASL · Rust host** | 5.63 | 5.62 | 99.8% | 19.03 |
| C# · Mono interpreter | 8.38 | 8.35 | 99.7% | 17.91 |
| **ASL · C# host** | 8.60 | 8.66 | 101.0% | 58.31 |
| Lua 5.5 | 8.68 | 8.61 | 99.6% | 1.78 |
| Typed GDScript · release | 17.07 | 17.00 | 99.3% | 80.33 |
| JavaScript · Node JIT off | 25.65 | 25.60 | 99.8% | 44.62 |
| Python · CPython | 74.66 | 74.46 | 99.4% | 15.36 |

#### Fibonacci

Compute Fib(27) recursively without caching earlier results. [Source](csharp/Tools/cross-language/algorithms/fib.asl)

| Runtime | Time (ms) | CPU time (ms) | CPU use | Peak RAM (MiB) |
| --- | ---: | ---: | ---: | ---: |
| Rust · native Release | 0.30 | 0.29 | 98.2% | 1.61 |
| C# · .NET JIT | 0.49 | 0.48 | 99.0% | 33.62 |
| C# script · Roslyn CSI | 0.59 | 0.58 | 98.6% | 114.08 |
| JavaScript · Node JIT | 1.03 | 1.02 | 100.0% | 48.02 |
| C# · Mono interpreter | 3.00 | 2.99 | 99.8% | 17.88 |
| **ASL · Rust host** | 3.42 | 3.37 | 99.5% | 18.80 |
| Lua 5.5 | 4.74 | 4.70 | 99.6% | 1.77 |
| JavaScript · Node JIT off | 8.45 | 8.44 | 99.5% | 42.34 |
| **ASL · C# host** | 8.77 | 8.73 | 99.5% | 57.44 |
| Python · CPython | 11.01 | 10.96 | 99.6% | 15.36 |
| Typed GDScript · release | 23.05 | 22.96 | 99.6% | 80.38 |

#### Prime sieve

Allocate flags, mark composite numbers and count primes up to 200,000. [Source](csharp/Tools/cross-language/algorithms/sieve.asl)

| Runtime | Time (ms) | CPU time (ms) | CPU use | Peak RAM (MiB) |
| --- | ---: | ---: | ---: | ---: |
| Rust · native Release | 0.18 | 0.17 | 97.1% | 1.84 |
| C# · .NET JIT | 0.32 | 0.31 | 98.5% | 35.69 |
| JavaScript · Node JIT | 0.38 | 0.38 | 99.9% | 50.69 |
| C# script · Roslyn CSI | 0.44 | 0.43 | 98.8% | 116.08 |
| C# · Mono interpreter | 2.05 | 2.04 | 99.6% | 19.83 |
| Lua 5.5 | 3.08 | 3.06 | 99.5% | 6.05 |
| **ASL · Rust host** | 3.19 | 3.18 | 99.6% | 20.91 |
| Typed GDScript · release | 3.38 | 3.36 | 99.5% | 80.42 |
| JavaScript · Node JIT off | 5.23 | 5.18 | 99.4% | 44.11 |
| Python · CPython | 6.91 | 6.87 | 99.4% | 15.38 |
| **ASL · C# host** | 7.88 | 7.84 | 99.3% | 59.67 |

#### JSON round trips

Serialize and parse a 137-byte nested object 100,000 times.
These timings include the JSON library. ASL uses Forge, C# uses Json.NET, native Rust uses
`serde_json` and Lua uses pure Lua `json.lua`. [Source](csharp/Tools/cross-language/algorithms/json.asl)

| Runtime | Time (ms) | CPU time (ms) | CPU use | Peak RAM (MiB) |
| --- | ---: | ---: | ---: | ---: |
| JavaScript · Node JIT | 60.20 | 60.07 | 99.8% | 50.59 |
| JavaScript · Node JIT off | 64.47 | 64.31 | 99.8% | 44.58 |
| Rust · native Release | 75.85 | 75.71 | 99.8% | 1.77 |
| **ASL · Rust host** | 117.58 | 117.33 | 99.8% | 28.56 |
| **ASL · C# host** | 123.12 | 134.32 | 99.9% | 77.89 |
| C# · .NET JIT | 198.61 | 198.07 | 99.7% | 56.28 |
| Python · CPython | 266.78 | 265.56 | 99.5% | 15.31 |
| Typed GDScript · release | 471.53 | 470.62 | 99.9% | 80.50 |
| C# script · Roslyn CSI | 638.14 | 635.21 | 99.5% | 178.05 |
| Lua 5.5 | 1,583.51 | 1,579.05 | 99.7% | 1.92 |
| C# · Mono interpreter | 9,440.66 | 9,409.02 | 99.7% | 21.05 |

#### String building

Build 100,000 strings by concatenation and 100,000 by interpolation or formatting.
The test sums the lengths, so runtimes that defer copying characters can benefit.
[Source](csharp/Tools/cross-language/algorithms/strings.asl)

| Runtime | Time (ms) | CPU time (ms) | CPU use | Peak RAM (MiB) |
| --- | ---: | ---: | ---: | ---: |
| JavaScript · Node JIT | 3.59 | 3.64 | 101.3% | 57.27 |
| **ASL · Rust host** | 6.47 | 6.43 | 99.4% | 28.08 |
| C# · .NET JIT | 6.61 | 6.59 | 99.8% | 44.91 |
| JavaScript · Node JIT off | 11.90 | 11.96 | 100.2% | 60.03 |
| **ASL · C# host** | 16.39 | 16.35 | 99.7% | 66.88 |
| Rust · native Release | 19.96 | 19.91 | 99.7% | 1.70 |
| C# script · Roslyn CSI | 26.36 | 26.31 | 99.8% | 174.84 |
| Python · CPython | 32.39 | 32.35 | 99.8% | 15.30 |
| Lua 5.5 | 46.06 | 45.83 | 99.7% | 1.84 |
| Typed GDScript · release | 65.47 | 65.35 | 99.8% | 80.53 |
| C# · Mono interpreter | 263.01 | 262.13 | 99.7% | 22.55 |

#### List sorting

Generate one million integers, sort them, then verify the order while summing the values. [Source](csharp/Tools/cross-language/algorithms/list.asl)

| Runtime | Time (ms) | CPU time (ms) | CPU use | Peak RAM (MiB) |
| --- | ---: | ---: | ---: | ---: |
| Rust · native Release | 10.12 | 10.08 | 99.6% | 7.62 |
| **ASL · Rust host** | 31.18 | 31.12 | 99.8% | 25.03 |
| C# · .NET JIT | 48.26 | 48.17 | 100.1% | 48.47 |
| C# script · Roslyn CSI | 94.11 | 93.86 | 99.8% | 137.98 |
| **ASL · C# host** | 98.58 | 103.85 | 100.0% | 69.73 |
| Typed GDScript · release | 159.50 | 158.43 | 99.4% | 149.30 |
| JavaScript · Node JIT | 166.23 | 168.46 | 101.9% | 132.33 |
| Lua 5.5 | 222.29 | 221.95 | 99.8% | 19.70 |
| Python · CPython | 253.61 | 252.71 | 99.6% | 75.48 |
| JavaScript · Node JIT off | 256.48 | 257.85 | 100.4% | 125.19 |
| C# · Mono interpreter | 708.23 | 705.77 | 99.7% | 34.39 |

#### Long loop

Run 50 million iterations of the original ASL arithmetic benchmark. Its integer sequence
differs from the one in the shorter loop. [Source](csharp/Tools/cross-language/algorithms/loop50m.asl)

| Runtime | Time (ms) | CPU time (ms) | CPU use | Peak RAM (MiB) |
| --- | ---: | ---: | ---: | ---: |
| Rust · native Release | 69.93 | 69.72 | 99.7% | 1.61 |
| JavaScript · Node JIT | 70.28 | 70.09 | 99.7% | 49.83 |
| C# · .NET JIT | 70.60 | 70.43 | 99.8% | 33.86 |
| C# script · Roslyn CSI | 191.43 | 190.75 | 99.7% | 114.17 |
| **ASL · Rust host** | 226.06 | 224.95 | 99.6% | 18.98 |
| **ASL · C# host** | 400.86 | 397.94 | 99.3% | 58.38 |
| C# · Mono interpreter | 424.33 | 423.37 | 99.7% | 17.92 |
| Lua 5.5 | 561.74 | 560.24 | 99.6% | 1.77 |
| Typed GDScript · release | 965.94 | 939.31 | 95.6% | 82.69 |
| JavaScript · Node JIT off | 1,227.73 | 1,214.28 | 98.8% | 44.80 |
| Python · CPython | 4,117.58 | 3,997.67 | 97.5% | 15.38 |

### World generation on Apple M5 Pro

**One million cells, eleven configurations, 363 matching checksums.** In this
[benchmark](csharp/Tools/cross-language/chunk-generation/), each implementation allocates 16 chunks,
computes two layers of terrain noise, fills 1,048,576 cells and reads every cell back to verify the result.

The Rust host took **18.57 ms** at the median and the C# host took **24.80 ms**.
Both ran the same bytecode. Every implementation produced the checksum `204870769876`.

| Runtime | Time (ms) | Range (ms) | CPU time (ms) | CPU use | Peak RAM (MiB) |
| --- | ---: | ---: | ---: | ---: | ---: |
| Rust · native Release | 1.01 | 0.98–1.44 | 0.99 | 99.0% | 3.55 |
| C# · .NET JIT | 1.76 | 1.52–2.46 | 1.68 | 97.3% | 42.17 |
| JavaScript · Node JIT | 1.91 | 1.80–2.51 | 1.92 | 99.1% | 61.81 |
| C# script · Roslyn CSI | 4.57 | 4.16–5.17 | 4.36 | 97.2% | 119.97 |
| **ASL · Rust host** | 18.57 | 17.89–18.86 | 18.18 | 98.2% | 29.23 |
| **ASL · C# host** | 24.80 | 23.72–25.67 | 24.59 | 99.2% | 68.69 |
| Lua 5.5 | 25.64 | 21.71–26.43 | 25.12 | 98.1% | 58.86 |
| C# · Mono interpreter | 26.72 | 25.21–30.59 | 26.12 | 97.8% | 28.67 |
| JavaScript · Node JIT off | 58.47 | 52.79–67.62 | 57.13 | 97.3% | 54.61 |
| Typed GDScript · release | 65.53 | 60.66–72.89 | 64.01 | 97.5% | 82.12 |
| Python · CPython | 76.68 | 73.86–81.20 | 75.88 | 98.9% | 16.53 |

<details>
<summary>How to read and reproduce the world generation results</summary>

- **Setup.** Each runtime used three fresh processes, eight warmups and three timed runs
  per process. Runtime order rotated.
  Medians and elapsed ranges in milliseconds cover nine timed runs per row.
- **Timing.** The timer includes allocation, generation, checksum and the command round trip.
  It excludes process startup, loading, ahead-of-time compilation, rendering and meshing.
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

The 50-million-iteration loop took **225.37 ms** with function locals and **226.06 ms**
with top-level variables on the Rust host. On the C# host the medians were **410.03 ms**
and **400.86 ms**, respectively. Both variants returned the same checksum.
[Compare the timing ranges](csharp/Tools/cross-language/algorithms/#loop-variable-scope).

<details>
<summary><strong>Five self-timed scripts</strong> · C# and Rust hosts on Apple M5 Pro</summary>

Each [script](rust/bench/) measures its first execution with a millisecond clock.
Both Release runners used `--plain` and returned the same checksums. The table shows the
median of three fresh processes per host, excluding compilation. The clock has limited
precision on short runs. The algorithm tables above use a higher-resolution timer and warmups.

| ASL workload | C# host | Rust host |
| --- | ---: | ---: |
| [Recursive Fibonacci(27)](rust/bench/fib.asl) | 10 ms | 4 ms |
| [50M integer and floating-point updates](rust/bench/loop.asl) | 564 ms | 227 ms |
| [100k JSON round trips](rust/bench/json.asl) | 556 ms | 121 ms |
| [100k concatenations and 100k interpolations](rust/bench/strings.asl) | 20 ms | 7 ms |
| [Fill, sort and sum 1M integers](rust/bench/list.asl) | 144 ms | 31 ms |

[Historical results on AMD Ryzen 5 7500F](rust/BENCH_CS_VS_RUST.md) used different hardware and builds.

</details>

<details>
<summary><strong>14 more workloads</strong> · Warm execution time, CPU and memory</summary>

The ASL C# host ran each [script](csharp/Tests/corpus/) in three fresh processes.
Each process warmed up eight times, then ran the script three more times. Medians and
ranges cover those nine timed runs. The CPU and memory columns include the .NET host.
Peak RSS can include allocations from earlier runs in the same process.

| Script | Median | Range | CPU time | Peak RSS |
| --- | ---: | ---: | ---: | ---: |
| [`benchmark`](csharp/Tests/corpus/benchmark.asl) | 52.88 ms | 51.30–54.79 ms | 53.83 ms | 109.80 MiB |
| [`binarytrees`](csharp/Tests/corpus/binarytrees.asl) | 458.73 ms | 437.08–501.17 ms | 454.66 ms | 146.67 MiB |
| [`bulkcopy`](csharp/Tests/corpus/bulkcopy.asl) | 1.18 ms | 1.06–1.75 ms | 1.31 ms | 110.38 MiB |
| [`bulkfill`](csharp/Tests/corpus/bulkfill.asl) | 0.89 ms | 0.86–0.92 ms | 1.02 ms | 102.47 MiB |
| [`dispatch`](csharp/Tests/corpus/dispatch.asl) | 568.93 ms | 543.55–590.67 ms | 566.07 ms | 114.41 MiB |
| [`dynamiclookup`](csharp/Tests/corpus/dynamiclookup.asl) | 11.46 ms | 9.28–13.40 ms | 10.72 ms | 111.84 MiB |
| [`mandelbrot`](csharp/Tests/corpus/mandelbrot.asl) | 486.16 ms | 474.74–494.67 ms | 485.40 ms | 101.48 MiB |
| [`nbody`](csharp/Tests/corpus/nbody.asl) | 739.70 ms | 732.97–744.18 ms | 734.26 ms | 103.16 MiB |
| [`nqueens`](csharp/Tests/corpus/nqueens.asl) | 860.51 ms | 834.31–1,092.41 ms | 861.11 ms | 103.08 MiB |
| [`properties`](csharp/Tests/corpus/properties.asl) | 27.20 ms | 26.45–27.89 ms | 29.83 ms | 101.02 MiB |
| [`sort`](csharp/Tests/corpus/sort.asl) | 776.22 ms | 772.62–780.40 ms | 776.97 ms | 126.59 MiB |
| [`stress`](csharp/Tests/corpus/stress.asl) | 42.77 ms | 41.33–44.01 ms | 44.00 ms | 111.06 MiB |
| [`structstorage`](csharp/Tests/corpus/structstorage.asl) | 5.12 ms | 4.99–5.35 ms | 5.29 ms | 109.31 MiB |
| [`wordcount`](csharp/Tests/corpus/wordcount.asl) | 283.08 ms | 278.15–286.32 ms | 285.22 ms | 117.00 MiB |

</details>

<details>
<summary><strong>First execution</strong> · ASL, JavaScript, TypeScript, Python and C#</summary>

Each cell is **one execution in milliseconds** in a fresh process, with no workload warmup.
The [runner](csharp/Tools/cross-language/run.py) excludes startup, compilation, script preparation
and the ASL host’s empty bootstrap script. A single run can vary substantially.

ASL runs on the C# host. Node runs both JavaScript and the compiled TypeScript with
`--jitless`. Those files are byte-for-byte identical, so differences between the JS and TS
columns show run-to-run variation. For instance, the two N-body samples differed by
**1,897 ms**. Python uses CPython and C# uses Mono with `--interp`.

| Script | ASL | JS | TS | Python | C# |
| --- | ---: | ---: | ---: | ---: | ---: |
| [`benchmark`](csharp/Tests/corpus/benchmark.asl) | 136.62 | 189.71 | 175.01 | 303.34 | 64.86 |
| [`binarytrees`](csharp/Tests/corpus/binarytrees.asl) | 665.84 | 1,078.41 | 1,181.76 | 1,642.51 | 410.33 |
| [`bulkcopy`](csharp/Tests/corpus/bulkcopy.asl) | 4.48 | 2.30 | 2.11 | 11.79 | 3.26 |
| [`bulkfill`](csharp/Tests/corpus/bulkfill.asl) | 2.07 | 0.59 | 0.55 | 30.38 | 44.86 |
| [`dispatch`](csharp/Tests/corpus/dispatch.asl) | 723.58 | 1,433.04 | 1,472.07 | 2,199.88 | 488.45 |
| [`dynamiclookup`](csharp/Tests/corpus/dynamiclookup.asl) | 92.88 | 3.87 | 3.91 | 5.93 | 77.95 |
| [`mandelbrot`](csharp/Tests/corpus/mandelbrot.asl) | 694.79 | 1,622.34 | 1,549.62 | 2,779.32 | 627.13 |
| [`nbody`](csharp/Tests/corpus/nbody.asl) | 948.21 | 4,943.90 | 3,046.81 | 3,190.40 | 896.92 |
| [`nqueens`](csharp/Tests/corpus/nqueens.asl) | 1,036.04 | 2,003.36 | 1,814.69 | 5,021.45 | 817.32 |
| [`properties`](csharp/Tests/corpus/properties.asl) | 75.30 | 147.94 | 147.69 | 234.67 | 27.14 |
| [`sort`](csharp/Tests/corpus/sort.asl) | 1,115.62 | 2,404.32 | 2,384.17 | 4,641.70 | 797.78 |
| [`stress`](csharp/Tests/corpus/stress.asl) | 133.18 | 208.85 | 220.24 | 199.15 | 29.94 |
| [`structstorage`](csharp/Tests/corpus/structstorage.asl) | 13.88 | 37.87 | 37.00 | 47.73 | 0.71 |
| [`wordcount`](csharp/Tests/corpus/wordcount.asl) | 514.20 | 415.67 | 429.28 | 613.32 | 1,213.15 |

</details>

<details>
<summary><strong>Loading compiled scripts</strong> · Time and memory</summary>

The C# host loaded the same precompiled [N-body](csharp/Tests/corpus/nbody.asl) image
using the [standard library metadata catalog](csharp/Tools/library-metadata/).
Three fresh processes read, loaded and prepared the image without compiling ASL source.
The timer excludes process startup. Three separate [diagnostic runs](csharp/Tools/cross-language/asl/DIAGNOSTICS.md)
forced garbage collection after preparation to estimate retained managed memory.
Only the last row uses those diagnostic runs.

| Measurement | Median | Range |
| --- | ---: | ---: |
| Read, load and prepare the image | 83.441 ms | 83.099–84.895 ms |
| Process RSS after preparation | 63.938 MiB | 63.922–64.078 MiB |
| Process RSS after one execution | 64.781 MiB | 64.766–64.938 MiB |
| Managed heap after collection with the image prepared | 2.488 MiB | 2.488–2.495 MiB |

</details>

<details>
<summary>Reproduce the two 14-script tables</summary>

Run these commands from the repository root on macOS with the
[benchmark toolchains](csharp/Tools/cross-language/algorithms/#reproduce-the-comparison).
The harness checks each result against the [expected output](csharp/Tests/golden/bench/).
Use a fresh output folder for each run.

```sh
cd csharp/Tools/cross-language
python3.14 run.py --build --languages asl --rounds 3 --warmups 8 --iterations 3 \
  --output results/warm
python3.14 summarize.py results/warm

python3.14 csharp-mono/build.py
python3.14 run.py --rounds 1 --iterations 1 --warmups 0 --python-warmups 0 \
  --interpreter-warmups 0 --node-mode jitless --csharp-mode mono-interpreter \
  --output results/first
python3.14 summarize.py results/first
```

</details>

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
