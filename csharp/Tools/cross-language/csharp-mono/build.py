#!/usr/bin/env python3
"""Compile the unchanged C# workloads to IL against the installed Mono runtime."""
from pathlib import Path
import os
import re
import shutil
import subprocess

root = Path(__file__).resolve().parent
dotnet = shutil.which("dotnet")
mono = shutil.which("mono")
if not dotnet or not mono:
    raise SystemExit("dotnet SDK and Mono must both be installed")
sdks = subprocess.check_output([dotnet, "--list-sdks"], text=True)
sdk_rows = [re.fullmatch(r"(\S+) \[(.*)\]", line) for line in sdks.splitlines()]
sdk_rows = [row for row in sdk_rows if row]
sdk = next((row for row in sdk_rows if row[1].startswith("8.")), sdk_rows[-1])
compiler = Path(sdk[2]) / sdk[1] / "Roslyn/bincore/csc.dll"
prefix = Path(mono).resolve().parent.parent
references = Path(os.environ.get("MONO_REFERENCE_DIR", str(prefix / "lib/mono/4.5")))
out = root / "bin/cross-language-mono.exe"
out.parent.mkdir(exist_ok=True)
sources = sorted(path for path in (root.parent / "csharp").glob("*.cs") if path.name != "Program.cs")
sources += [root / "GlobalUsings.cs", root / "Program.cs"]
command = [dotnet, str(compiler), "/nologo", "/target:exe", "/optimize+", "/unsafe+",
           "/checked-", "/nullable:enable", "/langversion:12", "/nostdlib+", "/deterministic+",
           "/out:" + str(out)]
command += ["/reference:" + str(references / (name + ".dll")) for name in
            ["mscorlib", "System", "System.Core", "Microsoft.CSharp", "System.Web.Extensions"]]
command += [str(path) for path in sources]
subprocess.run(command, check=True)
print(out)
