#!/usr/bin/env python3
"""Compare algorithms and data processing in serial processes using macOS libproc."""
import argparse
import importlib.util
import json
import os
from pathlib import Path
import platform
import shutil
import statistics
import subprocess
import sys
import zipfile

ROOT = Path(__file__).resolve().parent
EXPECTED = {
    "mandelbrot": "1772798", "loop": "622577937", "fib": "196418", "sieve": "17984",
    "json": "30100000", "strings": "4859310", "list": "500059146848", "loop50m": "1868758799",
}
LUA_JSON_REV = "dbf4b2dd2eb7c23be2773c89eb059dadd6436f94"
LUA_JSON_SHA256 = "0eaccda57fabc0330736de25f45cf589821a42b5e0fe02e4e3125f7dc0bf2b7e"


def godot_release(build):
    """Export an isolated copy. The release template loads its adjacent pack before READY."""
    release = build / "godot-release"
    pack = release.with_suffix(".pck")
    if release.is_file() and pack.is_file():
        return release

    editor = os.environ.get("GODOT_EDITOR", "/Applications/Godot_mono.app/Contents/MacOS/Godot")
    version = subprocess.check_output([editor, "--version"], text=True).strip().split(".official")[0]
    templates = Path.home() / "Library/Application Support/Godot/export_templates"
    archive = os.environ.get("GODOT_TEMPLATE_ZIP", templates / version / "macos.zip")
    with zipfile.ZipFile(archive) as template:
        with template.open("macos_template.app/Contents/MacOS/godot_macos_release.universal") as binary:
            with release.open("wb") as output:
                shutil.copyfileobj(binary, output)
    release.chmod(0o755)
    project = build / "gdscript"
    shutil.copytree(ROOT / "gdscript", project, ignore=shutil.ignore_patterns(".godot"), dirs_exist_ok=True)
    subprocess.run([editor, "--headless", "--path", project, "--export-pack", "Benchmark", pack], check=True)
    return release


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--build", required=True, type=Path, help="build directory from compare.sh")
    parser.add_argument("--output", type=Path, help="empty directory (defaults to BUILD/results)")
    parser.add_argument("--godot", type=Path, help="prebuilt release executable with adjacent algorithms .pck")
    parser.add_argument("--python", default=shutil.which("python3.14") or sys.executable)
    parser.add_argument("--rounds", type=int, default=3)
    parser.add_argument("--warmups", type=int, default=8)
    parser.add_argument("--iterations", type=int, default=3)
    parser.add_argument("--workloads", nargs="+", choices=EXPECTED, default=list(EXPECTED),
                        help="run only the named workloads (default: all)")
    args = parser.parse_args()
    if platform.system() != "Darwin":
        parser.error("external libproc measurement requires macOS")
    if args.rounds < 1 or args.warmups < 0 or args.iterations < 1:
        parser.error("rounds and iterations must be positive, warmups nonnegative")
    if len(set(args.workloads)) != len(args.workloads):
        parser.error("each workload can only be selected once")

    spec = importlib.util.spec_from_file_location("minimal_host", ROOT.parent / "minimal-host/run.py")
    host = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(host)

    build = args.build.resolve()
    output = (args.output or build / "results").resolve()
    if output.exists() and any(output.iterdir()):
        parser.error("output directory must be empty")
    godot = args.godot.resolve() if args.godot else godot_release(build)
    commands = {
        "asl": ["dotnet", build / "asl/bin/minimal-asl.dll"],
        "asl_rust": [build / "asl-rust"],
        "native": [build / "native"],
        "mono": ["mono", "--interp", build / "algorithms.exe"],
        "dotnet": ["dotnet", build / "dotnet/Algorithms.dll"],
        # Roslyn treats absolute paths beginning with '/' as options until '--'.
        "csi": ["csi", f"/r:{build / 'Newtonsoft.Json.dll'}", "--", ROOT / "algorithms.csx"],
        "javascript": ["node", "--jitless", ROOT / "algorithms.js"],
        "node": ["node", ROOT / "algorithms.js"],
        "lua": ["lua", ROOT / "algorithms.lua"],
        "python": [args.python, "-B", ROOT / "algorithms.py"],
        "gdscript": [godot, "--headless", "--no-header", "--"],
    }
    selected = {name: EXPECTED[name] for name in args.workloads}
    images = {name: build / (name + ".aslx") for name in selected}
    for command in commands.values():
        if not shutil.which(str(command[0])):
            parser.error(f"missing executable: {command[0]}")
    inputs = [path for command in commands.values() for path in command if isinstance(path, Path)]
    inputs.extend([*images.values(), godot.with_suffix(".pck"), build / "asl/bin/ASL.dll",
                   build / "Newtonsoft.Json.dll", build / "dotnet/Newtonsoft.Json.dll",
                   ROOT / "Algorithms.cs", ROOT.parent / "minimal-host/Protocol.cs"])
    if "json" in selected:
        # Lua has no built-in JSON library. Pin and verify the module before any child runs.
        lua_json = build / "json.lua"
        if not lua_json.exists():
            url = f"https://raw.githubusercontent.com/rxi/json.lua/{LUA_JSON_REV}/json.lua"
            subprocess.run(["curl", "-fsSL", url, "-o", lua_json], check=True)
        if host.sha(lua_json) != LUA_JSON_SHA256:
            parser.error(f"unexpected SHA-256 for {lua_json}")
        inputs.append(lua_json)
    for path in inputs:
        if not path.is_file():
            parser.error(f"missing input: {path}")

    output.mkdir(parents=True, exist_ok=True)
    print(f"Results in {output}", flush=True)
    manifest = {
        "platform": platform.platform(),
        "rounds": args.rounds, "warmups": args.warmups, "iterations": args.iterations,
        "expected": selected, "commands": commands,
        "inputSha256": {str(path): host.sha(path) for path in inputs},
        "timing": "run command through END, including output transport, excluding checksum validation",
        "order": "one fresh process per workload and runtime each round, rotating runtime order",
    }
    (output / "methodology.json").write_text(json.dumps(manifest, indent=2, default=str) + "\n")
    runtimes = list(commands)
    for round_index in range(args.rounds):
        start = round_index % len(runtimes)
        for name, expected in selected.items():
            for runtime in runtimes[start:] + runtimes[:start]:
                argument = images[name] if runtime in ("asl", "asl_rust") else name
                command = [str(arg) for arg in [*commands[runtime], argument]]
                if runtime == "lua" and name == "json":
                    command.append(str(lua_json))
                path = output / f"{name}-{runtime}-{round_index + 1}.jsonl"
                rows = host.run_child(command, path, runtime, name, expected, args.warmups, args.iterations)
                elapsed = statistics.median(row["wallMs"] for row in rows
                    if row.get("phase") == "run" and not row["warmup"])
                print(f"{round_index + 1}/{args.rounds} {name} {runtime} {elapsed:.3f} ms", flush=True)
    host.summarize(output)
    count = args.rounds * len(selected) * len(runtimes)
    print(f"{count * (args.warmups + args.iterations)} checks passed in {count} processes.")


if __name__ == "__main__":
    main()
