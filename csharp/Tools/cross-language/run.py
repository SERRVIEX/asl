#!/usr/bin/env python3
"""Run identical ASL corpus workloads serially, with external macOS RSS sampling.

Example: python3.14 run.py --build --output results/comparison
Use --check for a single untimed validation pass before collecting measurements.
The samples still contain times in check mode, but belong to validation only.
"""
import argparse
import ctypes
import hashlib
import json
import os
from pathlib import Path
import platform
import shutil
import statistics
import subprocess
import sys
import threading
import time

ROOT = Path(__file__).resolve().parent
ASL_ROOT = ROOT.parent.parent
LANGUAGES = ["asl", "javascript", "typescript", "python", "csharp"]

class TaskInfo(ctypes.Structure):
    _fields_ = [(name, ctypes.c_uint64) for name in (
        "virtual_size", "resident_size", "total_user", "total_system", "threads_user", "threads_system"
    )] + [(name, ctypes.c_int32) for name in (
        "policy", "faults", "pageins", "cow_faults", "messages_sent", "messages_received", "syscalls_mach",
        "syscalls_unix", "csw", "threadnum", "numrunning", "priority"
    )]

class ResidentSampler:
    def __init__(self, pid):
        self.pid = pid
        self.lib = ctypes.CDLL("/usr/lib/libproc.dylib")
        self.lib.proc_pidinfo.argtypes = [ctypes.c_int, ctypes.c_int, ctypes.c_uint64, ctypes.c_void_p, ctypes.c_int]
        self.lib.proc_pidinfo.restype = ctypes.c_int
        self.lock = threading.Lock()
        self.stopped = threading.Event()
        self.active = False
        self.peak = 0
        self.thread = threading.Thread(target=self.watch, daemon=True)
        self.thread.start()

    def read(self):
        info = TaskInfo()
        count = self.lib.proc_pidinfo(self.pid, 4, 0, ctypes.byref(info), ctypes.sizeof(info))
        return info.resident_size if count == ctypes.sizeof(info) else 0

    def watch(self):
        while not self.stopped.wait(0.01):
            with self.lock:
                if self.active:
                    self.peak = max(self.peak, self.read())

    def begin(self):
        with self.lock:
            self.peak = self.read()
            self.active = True

    def end(self):
        with self.lock:
            self.peak = max(self.peak, self.read())
            self.active = False
            return self.peak

    def close(self):
        self.stopped.set()
        self.thread.join()


def commands(python, node_mode="jit", csharp_mode="jit"):
    node = ["node", "--jitless"] if node_mode == "jitless" else ["node"]
    result = {
        "asl": ["dotnet", str(ROOT / "asl/bin/Release/net8.0/asl-run.dll")],
        "javascript": node + [str(ROOT / "javascript/run.mjs")],
        "typescript": node + [str(ROOT / "typescript/run.mjs")],
        "python": [python, "-B", str(ROOT / "python/run.py")],
        "csharp": ["dotnet", str(ROOT / "csharp/bin/Release/net8.0/cross-language-csharp.dll")],
    }
    if csharp_mode == "mono-interpreter":
        result["csharp"] = ["mono", "--interp", str(ROOT / "csharp-mono/bin/cross-language-mono.exe")]
    return result


def build(languages):
    for language, project in [("asl", "asl/ASL.Bench.csproj"), ("csharp", "csharp/CrossLanguage.csproj")]:
        if language in languages:
            subprocess.run(["dotnet", "build", str(ROOT / project), "-c", "Release"], check=True)
    if "javascript" in languages or "typescript" in languages:
        subprocess.run(["node", str(ROOT / "typescript/build.mjs")], check=True)


def run_process(command, destination, language, benchmark, warmups, iterations):
    command = command + ["--only", benchmark, "--warmups", str(warmups), "--iterations", str(iterations)]
    rows = []
    environment = dict(os.environ, PYTHONDONTWRITEBYTECODE="1")
    with destination.open("w") as output, destination.with_suffix(".stderr.txt").open("w") as errors:
        process = subprocess.Popen(command, stdout=subprocess.PIPE, stderr=errors, text=True, bufsize=1, env=environment)
        sampler = ResidentSampler(process.pid)
        try:
            for line in process.stdout:
                row = json.loads(line)
                row["language"] = language
                if row.get("kind") == "begin":
                    sampler.begin()
                elif row.get("kind") == "sample":
                    sample = row["sample"]
                    sample["endpointPeakRssBytes"] = sample.get("sampledPeakRssBytes", 0)
                    sample["sampledPeakRssBytes"] = max(sampler.end(), sample.get("rssStartBytes", 0), sample.get("rssEndBytes", 0))
                    sample["rssSampling"] = "external proc_pidinfo; 10ms plus endpoints"
                elif row.get("kind") == "benchmark":
                    prior = [r["sample"] for r in rows if r.get("kind") == "sample"
                             and r.get("benchmark") == row.get("benchmark") and not r["sample"]["warmup"]]
                    if prior:
                        row["medianPeakRssBytes"] = statistics.median(s["sampledPeakRssBytes"] for s in prior)
                        row["peakRssBytes"] = max(s["sampledPeakRssBytes"] for s in prior)
                output.write(json.dumps(row, separators=(",", ":")) + "\n")
                output.flush()
                rows.append(row)
            code = process.wait()
        except BaseException:
            process.terminate()
            process.wait()
            raise
        finally:
            sampler.close()
    complete = [row for row in rows if row.get("kind") == "complete"]
    if code or not complete or complete[-1].get("failed") != 0:
        failures = [row for row in rows if row.get("kind") == "failure"]
        raise RuntimeError(f"{language}/{benchmark} failed: {failures}; see {destination}")
    samples = [r["sample"] for r in rows if r.get("kind") == "sample" and not r["sample"]["warmup"]]
    if len(samples) != iterations or not all(s.get("goldenMatches") for s in samples):
        raise RuntimeError(f"Missing or unverified samples in {destination}")
    return samples


def source_hashes():
    paths = []
    for path in ROOT.rglob("*"):
        if path.is_file() and path.suffix in {".cs", ".csproj", ".py", ".ts", ".mjs", ".js"}:
            if not set(path.relative_to(ROOT).parts) & {"bin", "obj", "results", "__pycache__"}:
                paths.append(path)
    return {str(p.relative_to(ROOT)): hashlib.sha256(p.read_bytes()).hexdigest() for p in sorted(paths)}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--languages", nargs="+", choices=LANGUAGES, default=LANGUAGES)
    parser.add_argument("--only", default="", help="comma-separated corpus names")
    parser.add_argument("--rounds", type=int, default=3)
    parser.add_argument("--iterations", type=int, default=3)
    parser.add_argument("--warmups", type=int, default=8)
    parser.add_argument("--python-warmups", type=int, default=1)
    parser.add_argument("--interpreter-warmups", type=int, default=1)
    parser.add_argument("--node-mode", choices=["jit", "jitless"], default="jitless")
    parser.add_argument("--csharp-mode", choices=["jit", "mono-interpreter"], default="jit")
    parser.add_argument("--reuse-interpreters", type=Path,
                        help="reuse unchanged, complete ASL/Python process logs from a prior serial run")
    parser.add_argument("--python", default=shutil.which("python3.14") or sys.executable)
    parser.add_argument("--output", type=Path, default=ROOT / "results" / time.strftime("%Y%m%d-%H%M%S"))
    parser.add_argument("--build", action="store_true")
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    if platform.system() != "Darwin":
        parser.error("this RSS sampler currently requires macOS")
    if args.build:
        build(args.languages)
    names = args.only.split(",") if args.only else sorted(p.stem for p in (ASL_ROOT / "Tests/golden/bench").glob("*.txt"))
    if args.check:
        args.rounds, args.iterations, args.warmups, args.python_warmups = 1, 1, 0, 0
    if min(args.rounds, args.iterations) < 1 or min(args.warmups, args.python_warmups) < 0:
        parser.error("rounds and iterations must be positive; warmups nonnegative")
    output = args.output.resolve()
    if output.exists() and any(output.iterdir()):
        parser.error(f"output directory must be empty: {output}")
    output.mkdir(parents=True, exist_ok=True)
    config = commands(args.python, args.node_mode, args.csharp_mode)
    modes = {"asl": "interpreter", "python": "interpreter", "javascript": args.node_mode,
             "typescript": args.node_mode, "csharp": args.csharp_mode}
    warmups_by_language = {language: (args.python_warmups if language == "python" else
                          args.interpreter_warmups if modes[language] in {"jitless", "mono-interpreter"}
                          else args.warmups) for language in args.languages}
    if args.check:
        warmups_by_language = {language: 0 for language in args.languages}
    metadata = {
        "mode": "validation" if args.check else "measurement", "timestampUtc": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
        "platform": platform.platform(), "architecture": platform.machine(), "logicalCpus": os.cpu_count(),
        "languages": args.languages, "workloads": names, "rounds": args.rounds, "iterations": args.iterations,
        "warmups": args.warmups, "pythonWarmups": args.python_warmups, "commands": config,
        "warmupsByLanguage": warmups_by_language, "executionModes": modes,
        "sourceHashes": source_hashes(),
        "aslCorpusSha256": {name: hashlib.sha256((ASL_ROOT / "Tests/corpus" / (name + ".asl")).read_bytes()).hexdigest() for name in names},
        "goldensSha256": {name: hashlib.sha256((ASL_ROOT / "Tests/golden/bench" / (name + ".txt")).read_bytes()).hexdigest() for name in names},
        "protocol": {
            "execution": "serial fresh process per language/workload/round; rotating version and workload order",
            "timing": "workload Run only, including its own allocation and result formatting; excludes runtime startup, ASL source compilation, TS compilation and golden validation",
            "cpu": "whole-process CPU time divided by wall time; 100% is one logical core; includes runtime and collection threads",
            "memory": "whole-process resident RAM via macOS proc_pidinfo, externally sampled every10ms plus child endpoints; not allocation traffic or exact transient peak",
            "warmup": "Per-language counts recorded in warmupsByLanguage; all warmup and timed results validated. ASL warms its .NET-hosted VM handlers, while ASL bytecode remains interpreted.",
            "caveat": "same algorithms, input sizes and checked outputs; language data representations and standard libraries differ; normal desktop activity not suspended",
            "typescript": "compiled to the same JavaScript as the JS port; both run in Node; small differences are noise",
        },
    }
    if args.reuse_interpreters:
        prior = args.reuse_interpreters.resolve()
        previous = json.loads((prior / "methodology.json").read_text())
        if previous["iterations"] != args.iterations or previous["rounds"] < args.rounds:
            parser.error("reused run must have matching iteration counts and enough rounds")
        reused = []
        for language in ("asl", "python"):
            if language not in args.languages:
                continue
            old_warmups = previous.get("warmupsByLanguage", {}).get(language,
                previous["pythonWarmups"] if language == "python" else previous["warmups"])
            if old_warmups != warmups_by_language[language] or previous["commands"][language] != config[language]:
                parser.error(f"cannot reuse {language}: command or warmups changed")
            for path, digest in metadata["sourceHashes"].items():
                if path.startswith(language + "/") and previous["sourceHashes"].get(path) != digest:
                    parser.error(f"cannot reuse changed source: {path}")
            for name in names:
                for key in ("aslCorpusSha256", "goldensSha256"):
                    if previous[key].get(name) != metadata[key][name]:
                        parser.error(f"cannot reuse {name}: corpus/golden changed")
                for round_index in range(1, args.rounds + 1):
                    source = prior / f"{name}-{language}-{round_index}.jsonl"
                    items = [json.loads(line) for line in source.read_text().splitlines()]
                    if items[-1].get("kind") != "complete" or items[-1].get("failed") != 0:
                        parser.error(f"cannot reuse incomplete process: {source}")
                    timed = [r["sample"] for r in items if r.get("kind") == "sample" and not r["sample"]["warmup"]]
                    if len(timed) != args.iterations or not all(s["goldenMatches"] for s in timed):
                        parser.error(f"cannot reuse invalid samples: {source}")
                    if language == "asl":
                        environment = next(r for r in items if r.get("kind") == "environment")
                        assembly = ROOT / "asl/bin/Release/net8.0/ASL.dll"
                        if hashlib.sha256(assembly.read_bytes()).hexdigest() != environment["assemblySha256"]:
                            parser.error("cannot reuse changed ASL runtime assembly")
                    shutil.copy2(source, output / source.name)
                    reused.append(source.name)
        metadata["reusedMeasurements"] = {"sourceDirectory": str(prior),
            "timestampUtc": previous["timestampUtc"], "files": reused,
            "reason": "ASL and Python already used interpreters; unchanged sources, inputs, commands and ASL runtime binary"}
    (output / "methodology.json").write_text(json.dumps(metadata, indent=2) + "\n")
    for round_index in range(args.rounds):
        shifted_names = names[round_index % len(names):] + names[:round_index % len(names)]
        for name in shifted_names:
            shift = (round_index + names.index(name)) % len(args.languages)
            ordered = args.languages[shift:] + args.languages[:shift]
            for language in ordered:
                warmups = warmups_by_language[language]
                destination = output / f"{name}-{language}-{round_index+1}.jsonl"
                if destination.exists():
                    print(f"{round_index+1}/{args.rounds} {name:14} {language:10} reused verified interpreter samples", flush=True)
                    continue
                samples = run_process(config[language], destination, language, name, warmups, args.iterations)
                wall = statistics.median(s["wallMs"] for s in samples)
                cpu = statistics.median(s["cpuMs"] for s in samples)
                rss = statistics.median(s["sampledPeakRssBytes"] for s in samples) / 1048576
                print(f"{round_index+1}/{args.rounds} {name:14} {language:10} {wall:10.3f}ms CPU {cpu:10.3f}ms RSS {rss:7.2f}MiB", flush=True)
    print(output, flush=True)

if __name__ == "__main__":
    main()
