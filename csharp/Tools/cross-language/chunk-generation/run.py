#!/usr/bin/env python3
"""Externally measure identical 4x4 chunk generation across scripting and native runtimes.

Children use READY/load/LOADED/run/RESULT/payload/END/dispose/DISPOSED/exit.
Wall/CPU/RSS are observed by the parent; no child instrumentation is needed.
"""
import argparse
import hashlib
import importlib.util
import json
from pathlib import Path
import platform
import statistics
import subprocess
import time
import shutil

ROOT = Path(__file__).resolve().parent
SPEC = importlib.util.spec_from_file_location("minimal_host_runner", ROOT.parent / "minimal-host/run.py")
MINIMAL = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(MINIMAL)


def sha(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def summarize(output, manifest):
    groups = {}
    complete = []
    for path in sorted(output.glob("*.jsonl")):
        rows = [json.loads(line) for line in path.read_text().splitlines()]
        if not rows or rows[-1].get("kind") != "complete":
            raise RuntimeError(f"incomplete process: {path}")
        complete.append(rows[-1])
        for row in rows:
            if row.get("kind") == "phase" and not row.get("warmup"):
                groups.setdefault((row["host"], row["phase"]), []).append(row)
    summary = []
    keys = ("wallMs", "cpuMs", "cpuPercent", "rssStartBytes", "rssEndBytes", "sampledPeakRssBytes")
    for (host, phase), rows in sorted(groups.items()):
        summary.append({"language": host, "phase": phase, "samples": len(rows),
            "metrics": {key: {"median": statistics.median(row[key] for row in rows),
                "min": min(row[key] for row in rows), "max": max(row[key] for row in rows)} for key in keys}})
    result = {"kind": "summary", "processes": len(complete),
        "goldenChecksPassed": sum(row["passed"] for row in complete),
        "goldenChecksFailed": sum(row["failed"] for row in complete), "results": summary}
    (output / "summary.json").write_text(json.dumps(result, indent=2) + "\n")
    by_key = {(row["language"], row["phase"]): row for row in summary}
    labels = {
        "asl": "ASL · C# host", "asl_rust": "ASL · Rust host", "native": "Rust · native",
        "mono": "C# · Mono interpreter", "dotnet": "C# · .NET JIT", "csi": "C# script · Roslyn CSI on Mono",
        "javascript": "JavaScript · Node --jitless", "node": "JavaScript · Node JIT",
        "python": "Python · CPython", "lua": "Lua", "gdscript": "Typed GDScript · headless release",
    }
    lines = ["# 4×4 chunk generation across runtimes", "",
        "Each run generates 16 chunks of 16×256×16 cells: **1,048,576 cells total**. The measured `run` includes generation, its allocations, and checksum/result construction. The parent checks the result against the shared golden after the measured interval.", "",
        f"Each runtime used **{manifest['rounds']} fresh processes**, **{manifest['warmups']} warmups** and **{manifest['iterations']} measured runs per process**. Runtime order rotates each round. The table reports medians and measured minimum–maximum ranges, not confidence intervals.", "",
        "| Runtime | Wall ms (range) | CPU ms (range) | CPU % of one core | Peak RSS MiB (range) |",
        "|---|---:|---:|---:|---:|"]
    for host in manifest["commands"]:
        m = by_key[host, "run"]["metrics"]
        def span(key, scale=1):
            x = m[key]
            return f"{x['median']/scale:.3f} ({x['min']/scale:.3f}–{x['max']/scale:.3f})"
        lines.append(f"| {labels[host]} | {span('wallMs')} | {span('cpuMs')} | {m['cpuPercent']['median']:.2f} | {span('sampledPeakRssBytes', 1048576)} |")
    lines += ["", "| Runtime | Host-ready RSS MiB | Loaded/prepared RSS MiB | Load/prepare ms |",
        "|---|---:|---:|---:|"]
    for host in manifest["commands"]:
        ready = by_key[host, "host-ready"]["metrics"]
        loaded = by_key[host, "loaded-and-prepared"]["metrics"]
        lines.append(f"| {labels[host]} | {ready['rssEndBytes']['median']/1048576:.3f} | {loaded['rssEndBytes']['median']/1048576:.3f} | {loaded['wallMs']['median']:.3f} |")
    lines += ["", f"**{result['goldenChecksPassed']} golden checks passed; {result['goldenChecksFailed']} failed**, across {result['processes']} fresh processes.", "",
        "CPU is whole-process user+system time from macOS `libproc`, with Mach ticks converted using `mach_timebase_info`; 100% means one logical core. RSS is sampled externally every 10 ms plus endpoints and measures resident process pages, not cumulative allocation bytes. Very brief peaks between samples can be missed. No collection is forced.", "",
        "Wall time spans the parent's command write through the final response marker, including pipe scheduling and plain output transport. Source compilation, process startup and image loading are separate. ASL interprets the same bytecode in both hosts. CoreCLR can JIT-compile the C# host itself. The C# script uses CSI, which compiles on load. The Mono interpreter runs the separately compiled executable with `--interp`. The JavaScript modes use identical source.", "",
        "Exact commands, source/image/golden hashes and protocol are in [methodology.json](methodology.json). All phase medians and ranges are in [summary.json](summary.json); per-process JSONL files retain every warmup and measured sample.", ""]
    if "gdscript" in manifest["commands"]:
        lines += ["GDScript uses typed locals/loops, `PackedByteArray` blocks and `PackedInt32Array` heights. Its 64-bit integers explicitly emulate the same signed 32-bit hash wrapping. It runs an exported bytecode pack in a headless release template, with no frame processing during the command loop. Its RSS includes the Godot engine; this is not standalone GDScript VM memory.", "",
            f"Godot binary version: `{manifest['godotVersion']}`. The `.pck` is loaded automatically from beside the executable, before READY; the load/prepare phase only changes the protocol state, as in JS/Mono.", ""]
    (output / "README.md").write_text("\n".join(lines))
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--asl-host", type=Path, required=True)
    parser.add_argument("--image", type=Path, required=True)
    parser.add_argument("--mono-host", type=Path, required=True)
    parser.add_argument("--javascript", type=Path, required=True)
    parser.add_argument("--godot", type=Path, help="optional release template executable with its same-name .pck beside it")
    parser.add_argument("--extended", action="store_true", help="include native Rust, Rust-hosted ASL, C# JIT, C# script, Node JIT, Python and Lua")
    parser.add_argument("--python", default="python3")
    parser.add_argument("--lua", default="lua")
    parser.add_argument("--csi", default="csi")
    parser.add_argument("--golden", type=Path, default=ROOT / "golden.txt")
    parser.add_argument("--dotnet", default="dotnet")
    parser.add_argument("--mono", default="mono")
    parser.add_argument("--node", default="node")
    parser.add_argument("--rounds", type=int, default=3)
    parser.add_argument("--warmups", type=int, default=2)
    parser.add_argument("--iterations", type=int, default=3)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    if platform.system() != "Darwin":
        parser.error("external libproc measurement requires macOS")
    if args.rounds < 1 or args.iterations < 1 or args.warmups < 0:
        parser.error("rounds and iterations must be positive; warmups nonnegative")
    inputs = {key: getattr(args, key).resolve() for key in ("asl_host", "image", "mono_host", "javascript", "golden")}
    if args.godot:
        inputs["godot"] = args.godot.resolve()
        inputs["godot_pack"] = inputs["godot"].with_suffix(".pck")
    if args.extended:
        for command in (args.lua, args.csi, args.python):
            if not shutil.which(command):
                parser.error(f"missing runtime: {command}")
        inputs.update(
            native=ROOT / "rust/target/release/chunks-native",
            asl_rust=ROOT / "rust/target/release/chunks-asl",
            dotnet=ROOT / "bin/Release/net8.0/Chunks.dll",
            csi=ROOT / "chunks.csx", python=ROOT / "chunks.py", lua=ROOT / "chunks.lua",
        )
    for key, path in inputs.items():
        if not path.is_file(): parser.error(f"missing {key}: {path}")
    output = args.output.resolve()
    if output.exists() and any(output.iterdir()): parser.error("output must be empty")
    output.mkdir(parents=True, exist_ok=True)
    commands = {
        "asl": [args.dotnet, str(inputs["asl_host"]), str(inputs["image"])],
        "mono": [args.mono, "--interp", str(inputs["mono_host"]), "chunks"],
        "javascript": [args.node, "--jitless", str(inputs["javascript"])],
    }
    if args.godot:
        commands["gdscript"] = [str(inputs["godot"]), "--headless", "--no-header"]
    if args.extended:
        commands.update({
            "asl_rust": [str(inputs["asl_rust"]), str(inputs["image"])],
            "native": [str(inputs["native"])],
            "dotnet": [args.dotnet, str(inputs["dotnet"]), "chunks"],
            "csi": [args.csi, str(inputs["csi"])],
            "node": [args.node, str(inputs["javascript"])],
            "python": [args.python, str(inputs["python"])],
            "lua": [args.lua, str(inputs["lua"])],
        })
    sources = [ROOT / "run.py", ROOT.parent / "minimal-host/run.py", ROOT.parent / "run.py"]
    sources += [p for p in ROOT.rglob("*") if p.is_file() and p.suffix in {".cs", ".js", ".asl", ".gd", ".godot", ".tscn", ".cfg", ".csx", ".rs", ".toml", ".lock", ".lua", ".py", ".csproj"}
        and not any(part in {"obj", "results", ".godot", "target"} for part in p.relative_to(ROOT).parts)]
    runtime = inputs["asl_host"].parent / "ASL.dll"
    manifest = {"timestampUtc": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
        "platform": platform.platform(), "commands": commands,
        "rounds": args.rounds, "warmups": args.warmups, "iterations": args.iterations,
        "chunks": 16, "chunkDimensions": [16, 256, 16], "cells": 1048576,
        "inputSha256": {key: {"path": str(path), "sha256": sha(path)} for key, path in inputs.items()},
        "aslRuntimeSha256": sha(runtime) if runtime.is_file() else None,
        "sourceSha256": {str(p.relative_to(ROOT.parent)): sha(p) for p in sorted(set(sources))},
        "protocol": {
            "timing": "parent command write through final response; generation/allocations/checksum and output transport included; golden comparison excluded",
            "cpu": "external libproc process user+system Mach ticks scaled with mach_timebase_info; 100% is one logical core",
            "rss": "external libproc resident bytes every10ms plus endpoints; host-ready is an endpoint, not startup peak",
            "execution": "ASL bytecode interpreted in normal CoreCLR host; Mono --interp; Node --jitless",
            "collection": "no forced GC; allocation traffic is not RSS",
        }}
    if args.godot:
        manifest["godotVersion"] = subprocess.check_output([str(inputs["godot"]), "--version"], text=True).strip()
        manifest["protocol"]["execution"] += "; typed GDScript in headless Godot release template with adjacent bytecode pack"
    if args.extended:
        manifest["protocol"]["execution"] += (
            ", default Node JIT, native Rust, Rust-hosted ASL, C# CoreCLR JIT, "
            "C# script via CSI, Lua and Python"
        )
    (output / "methodology.json").write_text(json.dumps(manifest, indent=2) + "\n")
    expected = MINIMAL.normalize(inputs["golden"].read_text())
    hosts = list(commands)
    for round_index in range(1, args.rounds + 1):
        shift = (round_index - 1) % len(hosts)
        for host in hosts[shift:] + hosts[:shift]:
            rows = MINIMAL.run_child(commands[host], output / f"chunks-{host}-{round_index}.jsonl",
                host, "chunks", expected, args.warmups, args.iterations)
            samples = [row for row in rows if row.get("phase") == "run" and not row["warmup"]]
            print(f"{round_index}/{args.rounds} {host}: {statistics.median(row['wallMs'] for row in samples):.3f} ms; "
                f"peak RSS {statistics.median(row['sampledPeakRssBytes'] for row in samples)/1048576:.3f} MiB", flush=True)
    result = summarize(output, manifest)
    print(f"Complete: {result['goldenChecksPassed']} golden checks passed in {result['processes']} processes.", flush=True)


if __name__ == "__main__":
    main()
