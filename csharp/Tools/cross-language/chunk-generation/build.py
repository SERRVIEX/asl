#!/usr/bin/env python3
"""Build the isolated chunk workload for Mono; does not build ASL."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess

ROOT = Path(__file__).resolve().parent


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=Path("/tmp/asl-chunks-bench/mono/chunks.exe"))
    args = parser.parse_args()
    mono = shutil.which("mono")
    if not mono:
        parser.error("Mono is required for the interpreter workload")
    rows = [re.fullmatch(r"(\S+) \[(.*)\]", line) for line in
            subprocess.check_output(["dotnet", "--list-sdks"], text=True).splitlines()]
    sdk = next((row for row in rows if row and row[1].startswith("8.")), None)
    if sdk is None:
        parser.error("the .NET 8 SDK is required for Roslyn")
    compiler = Path(sdk[2]) / sdk[1] / "Roslyn/bincore/csc.dll"
    prefix = Path(mono).resolve().parent.parent
    refs = Path(os.environ.get("MONO_REFERENCE_DIR", str(prefix / "lib/mono/4.5")))
    output = args.output.resolve()
    output.parent.mkdir(parents=True, exist_ok=True)
    sources = [ROOT.parent / "minimal-host/Protocol.cs", ROOT / "Chunks.cs"]
    command = ["dotnet", str(compiler), "/nologo", "/target:exe", "/optimize+", "/checked-",
               "/nullable:enable", "/langversion:12", "/nostdlib+", "/deterministic+", "/out:" + str(output)]
    command += ["/reference:" + str(refs / (name + ".dll"))
                for name in ("mscorlib", "System", "System.Core")]
    command += [str(path) for path in sources]
    subprocess.run(command, check=True)
    sha = lambda path: hashlib.sha256(path.read_bytes()).hexdigest()
    provenance = {"command": command, "mono": mono,
                  "monoVersion": subprocess.check_output([mono, "--version"], text=True),
                  "sourcesSha256": {str(path.relative_to(ROOT.parent)): sha(path) for path in sources},
                  "buildScriptSha256": sha(Path(__file__)),
                  "output": str(output), "outputSha256": sha(output),
                  "execution": [mono, "--interp", str(output), "chunks"]}
    output.with_suffix(".build.json").write_text(json.dumps(provenance, indent=2) + "\n")
    print(output)


if __name__ == "__main__":
    main()
