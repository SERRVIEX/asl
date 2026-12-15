#!/usr/bin/env python3
"""Measure minimal child hosts from the parent; macOS RSS/CPU via libproc.

Child timings include stdin command/response and plain output transport. No child
measurement code, JSON, hashing, reflection or forced GC is used.
"""
import argparse
import csv
import ctypes
import hashlib
import importlib.util
import json
from pathlib import Path
import platform
import statistics
import subprocess
import time

ROOT = Path(__file__).resolve().parent
ASL = ROOT.parent.parent.parent
SPEC = importlib.util.spec_from_file_location("cross_language_runner", ROOT.parent / "run.py")
COMMON = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(COMMON)


class Timebase(ctypes.Structure):
    _fields_ = [("numerator", ctypes.c_uint32), ("denominator", ctypes.c_uint32)]


class Observer(COMMON.ResidentSampler):
    timebase = Timebase()
    if ctypes.CDLL("/usr/lib/libSystem.B.dylib").mach_timebase_info(ctypes.byref(timebase)) != 0 or not timebase.denominator:
        raise RuntimeError("mach_timebase_info failed")
    tick_ms = timebase.numerator / timebase.denominator / 1_000_000

    def measure(self):
        info = COMMON.TaskInfo()
        count = self.lib.proc_pidinfo(self.pid, 4, 0, ctypes.byref(info), ctypes.sizeof(info))
        if count != ctypes.sizeof(info):
            raise RuntimeError(f"proc_pidinfo({self.pid}) returned {count}")
        return {"rssBytes": info.resident_size, "cpuMs": (info.total_user + info.total_system) * self.tick_ms}


def sha(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def normalize(value):
    return value.replace("\r\n", "\n").rstrip("\r\n")


def run_child(command, path, host, workload, expected, warmups, iterations):
    rows = []
    with path.open("w") as output, path.with_suffix(".stderr.txt").open("w") as errors:
        def emit(row):
            row.update(host=host, workload=workload)
            output.write(json.dumps(row, separators=(",", ":")) + "\n")
            output.flush()
            rows.append(row)

        start = time.perf_counter_ns()
        child = subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
            stderr=errors, text=True, bufsize=1)
        observer = Observer(child.pid)

        def line():
            value = child.stdout.readline()
            if not value:
                raise RuntimeError(f"child ended before a marker; see {path.with_suffix('.stderr.txt')}")
            return value.rstrip("\r\n")

        def phase(command, marker, name, iteration=None, warmup=False):
            before = observer.measure()
            observer.begin()
            started = time.perf_counter_ns()
            child.stdin.write(command + "\n")
            child.stdin.flush()
            actual = line()
            if actual != marker:
                raise RuntimeError(f"expected {marker}, got {actual}")
            result = None
            if marker == "RESULT":
                result_lines = []
                while (value := line()) != "END":
                    result_lines.append(value)
                result = "\n".join(result_lines)
            wall_ms = (time.perf_counter_ns() - started) / 1_000_000
            after = observer.measure()
            peak = max(observer.end(), before["rssBytes"], after["rssBytes"])
            cpu_ms = after["cpuMs"] - before["cpuMs"]
            matches = None if result is None else normalize(result) == expected
            emit({"kind": "phase", "phase": name, "iteration": iteration, "warmup": warmup,
                "wallMs": wall_ms, "cpuMs": cpu_ms, "cpuPercent": cpu_ms / wall_ms * 100,
                "rssStartBytes": before["rssBytes"], "rssEndBytes": after["rssBytes"],
                "sampledPeakRssBytes": peak, "goldenMatches": matches})
            if matches is False:
                raise RuntimeError(f"{host}/{workload}: expected {expected!r}, got {result!r}")

        try:
            if line() != "READY":
                raise RuntimeError("missing READY marker")
            startup_ms = (time.perf_counter_ns() - start) / 1_000_000
            ready = observer.measure()
            emit({"kind": "environment", "command": command, "processId": child.pid,
                "warmups": warmups, "iterations": iterations, "timestampUtc": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())})
            emit({"kind": "phase", "phase": "host-ready", "wallMs": startup_ms,
                "cpuMs": ready["cpuMs"], "cpuPercent": ready["cpuMs"] / startup_ms * 100,
                "rssStartBytes": ready["rssBytes"], "rssEndBytes": ready["rssBytes"],
                "sampledPeakRssBytes": ready["rssBytes"], "warmup": False})
            phase("load", "LOADED", "loaded-and-prepared")
            for iteration in range(-warmups, iterations):
                phase("run", "RESULT", "run", iteration, iteration < 0)
            phase("dispose", "DISPOSED", "disposed")
            child.stdin.write("exit\n")
            child.stdin.flush()
            if child.wait(timeout=30):
                raise RuntimeError("child returned a nonzero exit code")
            emit({"kind": "complete", "passed": warmups + iterations, "failed": 0})
        except BaseException as error:
            emit({"kind": "failure", "error": str(error)})
            if child.poll() is None:
                child.terminate()
                child.wait(timeout=30)
            raise
        finally:
            observer.close()
    return rows


def summarize(output):
    groups = {}
    for path in output.glob("*.jsonl"):
        rows = [json.loads(line) for line in path.read_text().splitlines()]
        if not rows or rows[-1].get("kind") != "complete":
            raise RuntimeError(f"incomplete process: {path}")
        for row in rows:
            if row.get("kind") == "phase" and not row.get("warmup"):
                groups.setdefault((row["host"], row["workload"], row["phase"]), []).append(row)
    summary = []
    for (host, workload, phase), rows in sorted(groups.items()):
        row = {"host": host, "workload": workload, "phase": phase, "samples": len(rows)}
        for key in ("wallMs", "cpuMs", "cpuPercent", "rssStartBytes", "rssEndBytes", "sampledPeakRssBytes"):
            row[key] = statistics.median(r[key] for r in rows)
        row["minWallMs"], row["maxWallMs"] = min(r["wallMs"] for r in rows), max(r["wallMs"] for r in rows)
        summary.append(row)
    with (output / "summary.csv").open("w") as file:
        writer = csv.DictWriter(file, summary[0].keys())
        writer.writeheader()
        writer.writerows(summary)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--coreclr", type=Path)
    parser.add_argument("--mono", type=Path)
    parser.add_argument("--asl-before", type=Path)
    parser.add_argument("--asl-after", type=Path)
    parser.add_argument("--image", type=Path, required=True)
    parser.add_argument("--workloads", nargs="+", choices=("trivial", "nbody"), default=["trivial", "nbody"])
    parser.add_argument("--rounds", type=int, default=3)
    parser.add_argument("--warmups", type=int, default=8)
    parser.add_argument("--iterations", type=int, default=3)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    if args.rounds < 1 or args.iterations < 1 or args.warmups < 0:
        parser.error("rounds and iterations must be positive; warmups nonnegative")
    if platform.system() != "Darwin": parser.error("external measurement currently requires macOS")
    commands = {}
    for host, value in (("coreclr", args.coreclr), ("mono", args.mono), ("asl-before", args.asl_before), ("asl-after", args.asl_after)):
        if value:
            commands[host] = (["mono", "--interp"] if host == "mono" else ["dotnet"]) + [str(value.resolve())]
    if not commands: parser.error("provide at least one host")
    output = args.output.resolve()
    if output.exists() and any(output.iterdir()): parser.error("output must be empty")
    output.mkdir(parents=True, exist_ok=True)
    nbody_golden = ASL / "Tests/golden/bench/nbody.txt"
    expected = {"trivial": "sum=499999500000", "nbody": normalize(nbody_golden.read_text())}
    metadata = {"timestampUtc": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
        "platform": platform.platform(), "commands": commands, "image": str(args.image.resolve()),
        "imageSha256": sha(args.image), "nbodyGoldenSha256": sha(nbody_golden),
        "rounds": args.rounds, "warmups": args.warmups, "iterations": args.iterations,
        "hostSha256": {host: sha(Path(command[-1])) for host, command in commands.items()},
        "aslRuntimeSha256": {host: sha(Path(command[-1]).parent / "ASL.dll") for host, command in commands.items() if host.startswith("asl-")},
        "sourceSha256": {str(p.relative_to(ROOT.parent)): sha(p) for p in sorted(ROOT.glob("*")) if p.is_file()},
        "nbodyCsharpSha256": sha(ROOT.parent / "csharp/NBody.cs"),
        "protocol": {
            "child": "plain protocol and workloads only; no JSON/hash/reflection/timers/memory instrumentation/forced GC",
            "timing": "parent command write through final response marker; includes pipe scheduling and plain result formatting/transport; load/prepare separate",
            "cpu": "external libproc total user+system ticks scaled by mach_timebase_info; 100% is one logical core",
            "rss": "external libproc resident bytes; sampled every10ms plus endpoints; host-ready is an endpoint, not a startup peak",
            "execution": "CoreCLR control uses normal C# JIT; Mono control --interp; ASL bytecode interpreted within normal CoreCLR host",
            "comparison": "same Protocol/NativeWorkload/NBody C# sources for CoreCLR and Mono; existing frozen nbody ASLX for ASL; fresh serial processes with rotating host order",
        }}
    (output / "methodology.json").write_text(json.dumps(metadata, indent=2) + "\n")
    for round_index in range(1, args.rounds + 1):
        for workload in args.workloads:
            hosts = [h for h in commands if workload == "nbody" or not h.startswith("asl-")]
            shift = (round_index - 1) % len(hosts) if hosts else 0
            for host in hosts[shift:] + hosts[:shift]:
                argument = str(args.image.resolve()) if host.startswith("asl-") else workload
                rows = run_child(commands[host] + [argument], output / f"{workload}-{host}-{round_index}.jsonl",
                    host, workload, expected[workload], args.warmups, args.iterations)
                measured = [r for r in rows if r.get("phase") == "run" and not r["warmup"]]
                print(f"{round_index}/{args.rounds} {workload} {host}: {statistics.median(r['wallMs'] for r in measured):.3f} ms, "
                      f"RSS {statistics.median(r['sampledPeakRssBytes'] for r in measured)/1048576:.3f} MiB", flush=True)
    summarize(output)


if __name__ == "__main__":
    main()
