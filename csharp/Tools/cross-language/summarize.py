#!/usr/bin/env python3
"""Validate and summarize run.py's raw samples as CSV, JSON and a standalone table."""
import argparse
import csv
import html
import json
import math
from pathlib import Path
import statistics

LABELS = {"asl": "ASL", "javascript": "JavaScript", "typescript": "TypeScript", "python": "Python", "csharp": "C#"}

IDENTITY_KEYS = (
    "runtime", "runtimeVersion", "v8Version", "compilerVersion", "pythonCompiler",
    "architecture", "os", "platform", "executable", "logicalProcessors",
    "implementationSha256", "assemblySha256", "workloadsSha256",
    "jitEnabled", "jitAvailable", "gilEnabled", "jitless", "execArgv",
    "monoVersion", "runtimeFlavor", "executionMode",
)
IMPLEMENTATIONS = {
    "javascript": ("implementationSha256", "javascript/workloads.js"),
    "typescript": ("implementationSha256", "typescript/dist/workloads.js"),
    "python": ("workloadsSha256", "python/workloads.py"),
}


def require(condition, path, message):
    # These checks must also run when Python is invoked with -O.
    if not condition:
        raise ValueError(f"{path}: {message}")


def canonical_mode(language, mode):
    aliases = {"bytecode-interpreter": "interpreter", "cpython-interpreter": "interpreter",
               "v8-jitless": "jitless", "normal-jit": "jit", "mono-interp": "mono-interpreter"}
    mode = aliases.get(mode, mode)
    return "jitless" if mode == "interpreter" and language in {"javascript", "typescript"} else mode


def execution_mode(env, metadata, language, path):
    expected = metadata.get("executionModes", {}).get(language)
    if expected is not None:
        expected = canonical_mode(language, expected)
    reported = canonical_mode(language, env.get("executionMode"))
    if language in {"javascript", "typescript"}:
        flags = env.get("execArgv")
        if expected is not None:
            require(expected in {"jitless", "jit"}, path, "unsupported V8 execution mode")
            require(isinstance(flags, list) and type(env.get("jitless")) is bool,
                    path, "Node runtime flags were not recorded")
            require(env["jitless"] is ("--jitless" in flags), path, "Node jitless flag evidence disagrees")
            require(env["jitless"] is (expected == "jitless") and reported == expected,
                    path, "loaded V8 execution mode differs from methodology")
        observed = "jitless" if env.get("jitless") is True or (flags and "--jitless" in flags) else reported
    elif language == "python":
        observed = "interpreter" if env.get("jitEnabled") is False else "jit" if env.get("jitEnabled") is True else reported
        if expected is not None:
            require(expected in {"interpreter", "jit"} and observed == expected,
                    path, "loaded Python JIT mode differs from methodology")
    elif language == "asl":
        # ASL executes its own bytecode even when its .NET host uses native JIT code.
        observed = reported or "interpreter"
        if expected is not None:
            require(expected == "interpreter" and observed == expected,
                    path, "ASL execution mode differs from methodology")
    else:
        observed = reported
        if expected is not None:
            require(expected in {"mono-interpreter", "jit"} and observed == expected,
                    path, "loaded C# execution mode differs from methodology")
            if expected == "mono-interpreter":
                runtime = str(env.get("runtime", "")) + " " + str(env.get("runtimeVersion", ""))
                require("mono" in runtime.lower() or env.get("runtimeFlavor") == "mono"
                        or bool(env.get("monoVersion")), path, "Mono interpreter mode lacks Mono runtime evidence")
                require(env.get("jitEnabled") is False and any(flag in {"--interp", "--interpreter"}
                        for flag in env.get("runtimeArguments", [])),
                        path, "Mono interpreter mode lacks disabled-JIT/interpreter argument evidence")
    return expected or observed or "legacy-default"


def language_label(language, mode):
    suffix = {
        ("asl", "interpreter"): "bytecode interpreter",
        ("javascript", "jitless"): "V8 jitless", ("typescript", "jitless"): "V8 jitless",
        ("javascript", "jit"): "V8 JIT", ("typescript", "jit"): "V8 JIT",
        ("python", "interpreter"): "CPython interpreter", ("python", "jit"): "CPython JIT",
        ("csharp", "mono-interpreter"): "Mono interpreter", ("csharp", "jit"): ".NET JIT",
        (language, "legacy-default"): "legacy default mode",
    }.get((language, mode), mode)
    return f"{LABELS[language]} ({suffix})"


def validate_process(items, path, metadata, name, language, versions):
    warmups = metadata.get("warmupsByLanguage", {}).get(
        language, metadata["pythonWarmups"] if language == "python" else metadata["warmups"])
    iterations = metadata["iterations"]
    require(bool(items), path, "empty process log")
    complete = [item for item in items if item.get("kind") == "complete"]
    require(len(complete) == 1 and items[-1] is complete[0], path, "expected one final complete record")
    require(complete[0].get("failed") == 0 and complete[0].get("passed") == 1,
            path, "process did not report exactly one passing workload")
    require(not any(item.get("kind") == "failure" for item in items), path, "process contains a failure")
    require(all(item.get("language") == language for item in items), path, "language differs from filename")
    environments = [item for item in items if item.get("kind") == "environment"]
    require(len(environments) == 1, path, "expected one environment record")
    env = environments[0]
    require(env.get("warmups") == warmups and env.get("iterations") == iterations,
            path, "environment warmups/iterations differ from methodology")
    mode = execution_mode(env, metadata, language, path)

    records = [item for item in items if item.get("kind") == "sample"]
    expected_ids = list(range(-warmups, iterations))
    require([item["sample"].get("iteration") for item in records] == expected_ids,
            path, "warmup/timed iteration IDs or counts differ from methodology")
    active = None
    for item in items:
        kind = item.get("kind")
        if kind not in {"begin", "sample"}:
            continue
        require(item.get("benchmark") == name, path, "sample benchmark differs from filename")
        sample = item["sample"] if kind == "sample" else item
        iteration = sample.get("iteration")
        require(type(iteration) is int and sample.get("warmup") is (iteration < 0),
                path, "invalid iteration ID or warmup flag")
        if kind == "begin":
            require(active is None, path, "nested begin records")
            active = iteration
            continue
        require(active == iteration, path, "sample lacks a matching begin record")
        active = None
        require(sample.get("goldenMatches") is True, path, "warmup or timed golden did not match")
        for key in ("wallMs", "cpuMs", "cpuPercent", "rssStartBytes", "rssEndBytes", "sampledPeakRssBytes"):
            value = sample.get(key)
            require(type(value) in {int, float} and math.isfinite(value) and value >= 0,
                    path, f"invalid {key}")
        require(sample["wallMs"] > 0, path, "wall time must be positive")
        require(sample["sampledPeakRssBytes"] >= max(sample["rssStartBytes"], sample["rssEndBytes"]),
                path, "sampled RSS peak is below an endpoint")
    require(active is None, path, "unfinished begin record")

    benchmarks = [item for item in items if item.get("kind") == "benchmark"]
    require(len(benchmarks) == 1 and benchmarks[0].get("benchmark") == name,
            path, "expected one benchmark summary for the requested workload")
    benchmark = benchmarks[0]
    require(benchmark.get("goldenSha256") == metadata["goldensSha256"][name], path, "golden hash changed")
    if "sourceSha256" in benchmark:
        require(benchmark["sourceSha256"] == metadata["aslCorpusSha256"][name], path, "ASL corpus hash changed")

    identity = {key: env[key] for key in IDENTITY_KEYS if key in env}
    identity["executionMode"] = mode
    require("runtime" in identity or "runtimeVersion" in identity, path, "missing runtime version")
    prefixes = (language + "/", "javascript/") if language == "typescript" else (language + "/",)
    identity["sourceHashes"] = {key: value for key, value in metadata["sourceHashes"].items()
                                if key.startswith(prefixes)}
    require(bool(identity["sourceHashes"]), path, "missing language source hashes in methodology")
    if language in IMPLEMENTATIONS:
        field, source = IMPLEMENTATIONS[language]
        require(source in metadata["sourceHashes"] and field in env
                and env[field] == metadata["sourceHashes"][source],
                path, "loaded workload hash differs from methodology")
    else:
        require(isinstance(env.get("assemblySha256"), str), path, "missing loaded assembly hash")
    if language in versions:
        require(identity == versions[language], path, "runtime or implementation identity changed between processes")
    else:
        versions[language] = identity
    return [item["sample"] for item in records if not item["sample"]["warmup"]]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("input", type=Path)
    parser.add_argument("--output", type=Path)
    args = parser.parse_args()
    root = args.input.resolve()
    output = (args.output or root).resolve()
    output.mkdir(parents=True, exist_ok=True)
    metadata = json.loads((root / "methodology.json").read_text())
    if metadata["mode"] != "measurement":
        parser.error("validation runs are not comparison measurements")
    rows, raw, details, versions = [], [], {}, {}
    for name in metadata["workloads"]:
        details[name] = {}
        for language in metadata["languages"]:
            samples, processes = [], []
            for index in range(1, metadata["rounds"] + 1):
                path = root / f"{name}-{language}-{index}.jsonl"
                items = [json.loads(line) for line in path.read_text().splitlines()]
                timed = validate_process(items, path, metadata, name, language, versions)
                samples.extend(timed)
                processes.append(statistics.median(s["wallMs"] for s in timed))
                raw.extend(items)
            median = lambda key: statistics.median(s[key] for s in samples)
            row = {
                "benchmark": name, "language": language_label(language, versions[language]["executionMode"]),
                "execution_mode": versions[language]["executionMode"], "wall_ms": median("wallMs"),
                "cpu_ms": median("cpuMs"), "cpu_percent_one_core": median("cpuPercent"),
                "sampled_peak_rss_mib": median("sampledPeakRssBytes") / 1048576,
                "min_wall_ms": min(s["wallMs"] for s in samples), "max_wall_ms": max(s["wallMs"] for s in samples),
                "timed_samples": len(samples), "processes": len(processes),
            }
            rows.append(row)
            details[name][language] = {**row, "process_medians_ms": processes}
    for row in rows:
        row["asl_time_divided_by_language_time"] = details[row["benchmark"]]["asl"]["wall_ms"] / row["wall_ms"] if "asl" in metadata["languages"] else None
    if "javascript" in versions and "typescript" in versions:
        for key in ("implementationSha256", "runtimeVersion", "v8Version", "executionMode"):
            require(versions["javascript"].get(key) == versions["typescript"].get(key), root,
                    f"JavaScript and TypeScript must use the same executable JavaScript and runtime ({key})")
    with (output / "comparison.csv").open("w", newline="") as stream:
        writer = csv.DictWriter(stream, fieldnames=list(rows[0]))
        writer.writeheader()
        writer.writerows(rows)
    identity = {key: metadata[key] for key in ("sourceHashes", "aslCorpusSha256", "goldensSha256")}
    identity["executionModes"] = {language: version["executionMode"] for language, version in versions.items()}
    (output / "details.json").write_text(json.dumps({"identity": identity, "versions": versions, "benchmarks": details}, indent=2) + "\n")
    (output / "samples.jsonl").write_text("".join(json.dumps(row, separators=(",", ":")) + "\n" for row in raw))
    (output / "methodology.json").write_text(json.dumps(metadata, indent=2) + "\n")
    headings = ["Workload", "Language", "Execution ms", "CPU ms", "CPU %", "RAM MiB"]
    body = []
    for row in rows:
        values = [html.escape(row["benchmark"]), html.escape(row["language"]), f'{row["wall_ms"]:.3f}',
                  f'{row["cpu_ms"]:.3f}', f'{row["cpu_percent_one_core"]:.1f}', f'{row["sampled_peak_rss_mib"]:.2f}']
        body.append('<tr data-workload="' + html.escape(row["benchmark"]) + '">' + ''.join('<td>'+v+'</td>' for v in values) + '</tr>')
    options = '<option value="">All workloads</option>' + ''.join('<option>'+html.escape(n)+'</option>' for n in metadata["workloads"])
    modes = {language: version["executionMode"] for language, version in versions.items()}
    title = "Interpreter performance comparison" if all(mode in {"interpreter", "jitless", "mono-interpreter"}
                                                       for mode in modes.values()) else "Language performance comparison"
    mode_note = "Execution modes: " + "; ".join(language_label(language, modes[language])
                                                for language in metadata["languages"]) + "."
    if "asl" in modes:
        mode_note += " ASL interprets its bytecode; its .NET host runtime can still compile host code."
    if "javascript" in modes and "typescript" in modes:
        mode_note += " TypeScript compiles to the same executable JavaScript as the JS port and uses the same V8 mode; small differences between them are measurement noise."
    if "legacy-default" in modes.values():
        mode_note += " Legacy default-mode logs did not record enough runtime flags to verify interpreter-only execution."
    page = '''<!doctype html><html lang="en"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>''' + html.escape(title) + '''</title><style>
body{font:15px/1.5 system-ui,sans-serif;max-width:1100px;margin:40px auto;padding:0 22px;color:#172033;background:#f7f9fc}
h1{font-size:28px;margin-bottom:8px}p{max-width:1000px}table{border-collapse:collapse;width:100%;background:white;font-variant-numeric:tabular-nums}
th,td{padding:10px 14px;border-bottom:1px solid #dce3ed;text-align:right}th{background:#172b4d;color:white;position:sticky;top:0}
th:first-child,th:nth-child(2),td:first-child,td:nth-child(2){text-align:left}tbody tr:hover{background:#edf4ff}
select{font:inherit;padding:7px 12px;margin:12px 0 20px}a{color:#1259a7}.note{color:#4b596b}
</style><h1>''' + html.escape(title) + '''</h1>
<p>Full-size equivalent workloads; every result matches the ASL golden. Values are medians of ''' + str(metadata["rounds"] * metadata["iterations"]) + ''' timed samples across ''' + str(metadata["rounds"]) + ''' fresh processes per workload and language.</p>
<p>Execution excludes process startup and source compilation. CPU is whole-process CPU time; 100% means one logical core. RAM is whole-process resident memory, sampled externally every 10 ms plus endpoints; it includes runtime/compiler memory and is not allocation traffic.</p>
<p class="note">''' + html.escape(mode_note) + ''' Object layouts and native library implementations differ across languages. Small timing differences on this active desktop are inconclusive.</p>
<p><a href="comparison.csv">CSV</a> · <a href="details.json">Runtime versions, ranges and process medians</a> · <a href="methodology.json">Methodology and source hashes</a> · <a href="samples.jsonl">Raw samples</a></p>
<label>Workload <select id="filter">''' + options + '''</select></label>
<table><thead><tr>''' + ''.join('<th>'+h+'</th>' for h in headings) + '''</tr></thead><tbody>''' + ''.join(body) + '''</tbody></table>
<script>document.querySelector('#filter').addEventListener('change',event=>{for(const row of document.querySelectorAll('tbody tr'))row.hidden=event.target.value!==''&&row.dataset.workload!==event.target.value;});</script></html>'''
    (output / "comparison.html").write_text(page)
    for name, data in details.items():
        print(f'{name:14} ' + ' | '.join(f'{v["language"]} {v["wall_ms"]:.2f}ms / {v["cpu_ms"]:.2f}CPUms / {v["sampled_peak_rss_mib"]:.1f}MiB' for v in data.values()))
    print(output / "comparison.html")

if __name__ == "__main__":
    main()
