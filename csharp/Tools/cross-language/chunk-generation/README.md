# Chunk generation across runtimes

Generate a 4×4 region of chunks, each 16×256×16: 1,048,576 block cells.
There is no meshing, rendering, threading, disk I/O, or engine integration.

## Full comparison

On macOS install .NET 8, Mono with Roslyn CSI, Node, Lua 5.5, CPython and Rust with Cargo.
From this directory, run the following command. The Godot argument is optional and uses
the [release export described below](#include-gdscript).

```sh
./compare.sh --python python3.14 --godot /tmp/gdscript-chunks/godot-release
```

The script builds the ASL compiler, emits one bytecode image for both hosts and builds both
Rust programs in Release mode. It writes the raw local captures to a temporary directory and
prints its path. Keep these files local because they contain machine-specific paths.
Use `--rounds 1 --warmups 1 --iterations 1` for a quick checksum check.

| Program | Execution mode |
| --- | --- |
| [ASL](chunks.asl) | The same image in the [C# host](../minimal-host/ASLWorkload.cs) and [Rust host](rust/asl.rs) |
| [Rust](rust/native.rs) | Cargo Release, native executable |
| [C#](Chunks.cs) | .NET JIT, Mono interpreter and a [Roslyn script](chunks.csx) that loads the same source |
| [JavaScript](chunks.js) | Node with default settings and with `--jitless` |
| [Lua](chunks.lua) | Lua 5.5 with dense one-based tables for blocks and heights |
| [Python](chunks.py) | CPython with bytearray blocks and integer lists for heights |
| [GDScript](gdscript/chunks.gd) | Typed script in a headless release export |

## Workload

- Allocate sixteen blocks of 65,536 cells (1 MiB for byte buffers, larger for Lua tables) and 256 integer heights per chunk.
- Calculate heights from two bilinearly interpolated integer value-noise layers with grid sizes 16 and 8 and seed 1337. Hash arithmetic wraps to signed 32 bits and uses signed right shifts.
- Write every cell in Y/Z/X order: bedrock, stone, three dirt layers, grass, water below level 64, otherwise air. No native bulk-fill shortcut is used.
- After generating all chunks, read every cell and calculate a position-weighted checksum. The checksum fits exactly in JavaScript's 53-bit integer precision; C# and ASL accumulate into a 64-bit integer.

Storage is `Uint8Array` in JavaScript and `byte[]` in C# and ASL. Heights use
`Int32Array` / `int[]`. Noise interpolation uses integer division in C#/ASL
and explicit `Math.floor` in JavaScript. JavaScript uses `Math.imul` to match
32-bit overflowing hash multiplication.

The optional typed GDScript implementation in `gdscript/` uses `PackedByteArray`
and `PackedInt32Array`. GDScript integers are 64-bit, so its hash explicitly wraps
to signed 32 bits after the initial sum and multiplication. The same checksum
guards this translation.

Expected checksum: **204870769876**. An independent Python calculation also
verified this value. Heights range from 52 to 136. Block counts are 687,249 air,
340,608 stone, 12,288 dirt, 4,096 grass, 4,096 bedrock, and 239 water.

The measured interval includes allocation, height generation, all block writes,
checksum traversal and plain result output. Compilation and image loading are
outside the interval. RAM is whole-process resident memory, including the host,
runtime, and uncollected earlier allocations; it is not just the 1 MiB payload.
No forced garbage collection is used.

`run.py` uses the existing minimal-host protocol and external macOS observer.
It launches Node with `--jitless`, Mono with `--interp`, and the ASL bytecode
interpreter in the minimal CoreCLR host. The CoreCLR host itself uses its normal
JIT to execute the interpreter implementation; ASL guest code remains interpreted.
The recorded comparison uses three fresh processes with eight warmups and three
measured runs per process, serially, with runtime order rotated each round.
The runner's quick default is two warmups; eight are passed explicitly below
because the initial two-warmup pass still showed ASL host warmup effects.

Compile the Mono executable with `python3 -B build.py`. Compile `chunks.asl`
outside the measured process using the existing ASL benchmark host:

```sh
dotnet /path/to/asl-run.dll --emit-image /tmp/chunks.aslx --only chunks --corpus .
```

Build the minimal ASL host against the frozen runtime using
`../minimal-host/build.py --only-asl --asl-runtime /path/to/ASL.dll --output /tmp/chunk-host`.
Then run:

```sh
python3 -B run.py \
  --asl-host /path/to/minimal-asl.dll \
  --image /path/to/chunks.aslx \
  --mono-host /path/to/chunks.exe \
  --javascript chunks.js \
  --golden golden.txt \
  --warmups 8 \
  --output /path/to/empty/results
```

Results include raw samples, input hashes, execution commands, warmups, medians,
ranges, load/prepare measurements, and host-ready memory. CPU usage is expressed
relative to one logical core. RSS sampling occurs every 10 ms and at endpoints,
so very brief memory peaks can be missed.

## Include GDScript

Run the tiny project with a release export template, headless. The installed
macOS template ZIP contains `macos_template.app/Contents/MacOS/godot_macos_release.universal`.
Extract that entry to an executable named `/tmp/gdscript-chunks/godot-release`,
make it executable, then export this isolated project with the matching editor:

```sh
Godot --headless --path gdscript --export-pack Benchmark /tmp/gdscript-chunks/godot-release.pck
```

Pass `--godot /tmp/gdscript-chunks/godot-release` to `run.py` alongside the other
runtime arguments. The template automatically loads its same-name `.pck`;
official release templates can disable `--path` and `--main-pack` overrides.
The source project's stdout flushing setting makes the phase protocol work
with release builds, which otherwise buffer output. File logging is disabled.
Each child records its version and `debug=false editor=false` on stderr before
READY, outside the measured run.

RAM includes the full headless Godot engine. Its exported script is loaded before
READY, so the protocol's load phase cannot measure or compare that startup work.
The run phase includes exactly the same allocation, generation and checksum work.
