#!/usr/bin/env python3
"""JSON-lines benchmark runner. Run each language serially for useful timings."""

import argparse
import ctypes
import datetime
import hashlib
import json
import os
from pathlib import Path
import platform
import statistics
import sys
import time
import traceback

from workloads import WORKLOADS


class TaskInfo(ctypes.Structure):
    # macOS sys/proc_info.h, PROC_PIDTASKINFO: six uint64 followed by twelve int32.
    _fields_ = [(name, ctypes.c_uint64) for name in (
        "virtual_size", "resident_size", "total_user", "total_system", "threads_user", "threads_system"
    )] + [(name, ctypes.c_int32) for name in (
        "policy", "faults", "pageins", "cow_faults", "messages_sent", "messages_received",
        "syscalls_mach", "syscalls_unix", "csw", "threadnum", "numrunning", "priority"
    )]


class Resident:
    def __init__(self):
        if sys.platform == "darwin":
            self.library = ctypes.CDLL("/usr/lib/libproc.dylib")
            self.pidinfo = self.library.proc_pidinfo
            self.pidinfo.argtypes = [ctypes.c_int, ctypes.c_int, ctypes.c_uint64,
                                     ctypes.c_void_p, ctypes.c_int]
            self.pidinfo.restype = ctypes.c_int
            self.source = "macOS proc_pidinfo(PROC_PIDTASKINFO).pti_resident_size"
        elif sys.platform.startswith("linux"):
            self.source = "Linux /proc/self/statm resident pages"
            self.page_size = os.sysconf("SC_PAGE_SIZE")
        else:
            raise RuntimeError("Current RSS measurement supports macOS and Linux")

    def read(self):
        if sys.platform == "darwin":
            info = TaskInfo()
            size = ctypes.sizeof(info)
            count = self.pidinfo(os.getpid(), 4, 0, ctypes.byref(info), size)
            if count != size:
                raise RuntimeError(f"proc_pidinfo returned {count}, expected {size}")
            return info.resident_size
        with open("/proc/self/statm", encoding="ascii") as stream:
            return int(stream.read().split()[1]) * self.page_size


def normalize(value):
    return str(value).replace("\r\n", "\n").rstrip("\r\n")


def emit(value):
    print(json.dumps(value, separators=(",", ":")), flush=True)


def sha256(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--only", default="", help="Comma-separated workload names; default all fourteen")
    parser.add_argument("--warmups", type=int, default=1)
    parser.add_argument("--iterations", type=int, default=3)
    parser.add_argument("--label", default="python")
    parser.add_argument("--goldens", type=Path,
                        default=Path(__file__).resolve().parents[3] / "Tests/golden/bench")
    parser.add_argument("--probe", action="store_true", help="Print memory/runtime information without workloads")
    args = parser.parse_args()
    if args.warmups < 0 or args.iterations < 1:
        parser.error("warmups must be nonnegative and iterations must be positive")
    names = args.only.split(",") if args.only else list(WORKLOADS)
    unknown = [name for name in names if name not in WORKLOADS]
    if unknown:
        parser.error("Unknown workload(s): " + ", ".join(unknown))
    resident = Resident()
    if args.probe:
        emit({"kind": "probe", "language": "Python", "runtime": platform.python_version(),
              "processId": os.getpid(), "rssBytes": resident.read(), "rssSource": resident.source,
              "taskInfoBytes": ctypes.sizeof(TaskInfo)})
        return 0
    emit({"kind": "environment", "language": "Python", "label": args.label,
          "timestampUtc": datetime.datetime.now(datetime.timezone.utc).isoformat(),
          "processId": os.getpid(), "runtime": platform.python_implementation() + " " + platform.python_version(),
          "runtimeVersion": platform.python_version(), "executable": sys.executable,
          "pythonCompiler": platform.python_compiler(),
          "jitAvailable": sys._jit.is_available() if hasattr(sys, "_jit") else False,
          "jitEnabled": sys._jit.is_enabled() if hasattr(sys, "_jit") else False,
          "gilEnabled": sys._is_gil_enabled() if hasattr(sys, "_is_gil_enabled") else True,
          "os": platform.platform(), "architecture": platform.machine(), "logicalProcessors": os.cpu_count(),
          "warmups": args.warmups, "iterations": args.iterations,
          "rssSource": resident.source,
          "cpuPercentMeaning": "100% is one fully occupied logical core; process CPU excludes parent sampler",
          "memoryMeaning": "RSS endpoints are whole-process resident RAM; parent runner supplies external sampled peak",
          "goldens": str(args.goldens), "workloadsSha256": sha256(Path(__file__).with_name("workloads.py"))})
    failed = 0
    for name in names:
        try:
            expected_path = args.goldens / (name + ".txt")
            expected = normalize(expected_path.read_text())
            samples = []
            for iteration in range(-args.warmups, args.iterations):
                emit({"kind": "begin", "label": args.label, "benchmark": name,
                      "iteration": iteration, "warmup": iteration < 0})
                rss_start = resident.read()
                cpu_start = time.process_time_ns()
                wall_start = time.perf_counter_ns()
                result = WORKLOADS[name]()
                wall_ms = (time.perf_counter_ns() - wall_start) / 1_000_000
                cpu_ms = (time.process_time_ns() - cpu_start) / 1_000_000
                rss_end = resident.read()
                peak = max(rss_start, rss_end)
                actual = normalize(result)
                if actual != expected:
                    raise AssertionError(f"{name} run {iteration}: expected {expected!r}, got {actual!r}")
                sample = {"iteration": iteration, "warmup": iteration < 0,
                          "wallMs": wall_ms, "cpuMs": cpu_ms, "cpuPercent": cpu_ms / wall_ms * 100,
                          "rssStartBytes": rss_start, "rssEndBytes": rss_end,
                          "sampledPeakRssBytes": peak, "goldenMatches": True}
                samples.append(sample)
                emit({"kind": "sample", "label": args.label, "benchmark": name, "sample": sample})
            timed = [sample for sample in samples if not sample["warmup"]]
            emit({"kind": "benchmark", "label": args.label, "benchmark": name, "passed": True,
                  "goldenSha256": sha256(expected_path),
                  "medianWallMs": statistics.median(sample["wallMs"] for sample in timed),
                  "minWallMs": min(sample["wallMs"] for sample in timed),
                  "maxWallMs": max(sample["wallMs"] for sample in timed),
                  "medianCpuMs": statistics.median(sample["cpuMs"] for sample in timed),
                  "medianCpuPercent": statistics.median(sample["cpuPercent"] for sample in timed),
                  "medianPeakRssBytes": statistics.median(sample["sampledPeakRssBytes"] for sample in timed),
                  "peakRssBytes": max(sample["sampledPeakRssBytes"] for sample in timed)})
        except Exception:
            failed += 1
            emit({"kind": "failure", "label": args.label, "benchmark": name, "error": traceback.format_exc()})
    emit({"kind": "complete", "label": args.label, "total": len(names),
          "passed": len(names) - failed, "failed": failed})
    return 0 if failed == 0 else 1


if __name__ == "__main__":
    raise SystemExit(main())
