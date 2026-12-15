#!/usr/bin/env python3
"""Build isolated minimal hosts; never builds ASL. Requires .NET8 SDK and Mono."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess

ROOT = Path(__file__).resolve().parent
parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("--output", type=Path, required=True)
parser.add_argument("--asl-runtime", type=Path, required=True)
parser.add_argument("--only-asl", action="store_true")
args = parser.parse_args()
output = args.output.resolve()
runtime = args.asl_runtime.resolve()
if not runtime.is_file(): parser.error("the frozen ASL DLL must already exist")
output.mkdir(parents=True, exist_ok=True)
commands = []

def build_dotnet(project, name, extra=()):
    destination = output / name
    command = ["dotnet", "build", str(ROOT / project), "-c", "Release", "--nologo",
        "-p:BaseIntermediateOutputPath=" + str(destination / "obj") + "/",
        "-o", str(destination / "bin")] + list(extra)
    commands.append(command)
    subprocess.run(command, check=True)

if not args.only_asl:
    build_dotnet("ControlHost.csproj", "coreclr")
    mono = shutil.which("mono")
    if not mono: raise SystemExit("Mono is required for the interpreter control")
    rows = [re.fullmatch(r"(\S+) \[(.*)\]", line) for line in subprocess.check_output(["dotnet", "--list-sdks"], text=True).splitlines()]
    sdk = next(row for row in rows if row and row[1].startswith("8."))
    compiler = Path(sdk[2]) / sdk[1] / "Roslyn/bincore/csc.dll"
    prefix = Path(mono).resolve().parent.parent
    refs = Path(os.environ.get("MONO_REFERENCE_DIR", str(prefix / "lib/mono/4.5")))
    mono_out = output / "mono/minimal-control.exe"
    mono_out.parent.mkdir(exist_ok=True)
    command = ["dotnet", str(compiler), "/nologo", "/target:exe", "/optimize+", "/checked-",
        "/nullable:enable", "/langversion:12", "/nostdlib+", "/deterministic+", "/out:" + str(mono_out)]
    command += ["/reference:" + str(refs / (name + ".dll")) for name in ["mscorlib", "System", "System.Core"]]
    command += [str(ROOT / name) for name in ["Protocol.cs", "NativeWorkload.cs", "GlobalUsings.cs", "../csharp/NBody.cs"]]
    commands.append(command)
    subprocess.run(command, check=True)
build_dotnet("ASLHost.csproj", "asl", ["-p:ASLRuntimePath=" + str(runtime)])
sha = lambda path: hashlib.sha256(path.read_bytes()).hexdigest()
(output / "build.json").write_text(json.dumps({"commands": commands, "runtimePath": str(runtime),
    "runtimeSha256": sha(runtime), "sourcesSha256": {str(p.relative_to(ROOT.parent)): sha(p)
        for p in sorted(ROOT.glob("*")) if p.is_file()},
    "nbodySourceSha256": sha(ROOT.parent / "csharp/NBody.cs"),
    "outputsSha256": {str(p.relative_to(output)): sha(p) for p in sorted(output.rglob("*"))
        if p.is_file() and p.suffix in {".dll", ".exe"} and "obj" not in p.parts}}, indent=2) + "\n")
print(output)
