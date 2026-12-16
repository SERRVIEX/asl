"""Compare unoptimized ASL and both optimizing compilers on both Forge hosts."""
import argparse
import concurrent.futures
import json
import shutil
import subprocess
import sys
import tempfile
import time
from collections import Counter
from pathlib import Path

from cases import generate, inputs, source
from reference import ROOT, build_reference

CS = ["dotnet", ROOT / "csharp/Tools/aslc/bin/Release/net8.0/aslc.dll"]
RS = [ROOT / "rust/target/release/aslc"]
HOSTS = {"rust": RS, "csharp": CS}


class Failure(Exception):
    def __init__(self, stage, message, position=None):
        super().__init__(message)
        self.stage = stage
        self.position = position


def invoke(stage, command):
    try:
        process = subprocess.run(command, capture_output=True, timeout=30)
    except subprocess.TimeoutExpired as error:
        raise Failure(stage + " timeout", str(error)) from error
    if process.returncode:
        detail = (process.stderr or process.stdout).decode(errors="replace")
        raise Failure(stage + f" exit {process.returncode}", detail[:4000])
    return process.stdout


def compare(folder, compilers, cases, pairs):
    program = folder / "probes.asl"
    program.write_text(source(cases, pairs))
    images = {}
    for label, command in compilers.items():
        path = folder / (label + ".aslx")
        invoke("compile " + label, [*command, program, "--no-project", "--strip", "-o", path])
        images[label] = path

    outputs = {}
    for label, path in images.items():
        # Run identical optimized bytes once per host. If serialization differs,
        # execute both images so a semantic difference takes precedence.
        if label == "csharp" and path.read_bytes() == images["rust"].read_bytes():
            continue
        for host, command in HOSTS.items():
            stage = f"{label} on {host}"
            raw = invoke(stage, [*command, "--run", path])
            (folder / f"{label}-{host}.txt").write_bytes(raw)
            fields = raw.strip().split(b",")
            if len(fields) != len(cases) * len(pairs) + 1 or fields[-1] != b"":
                raise Failure(stage + " length", f"Unexpected result length {len(fields)}")
            try:
                outputs[stage] = list(map(int, fields[:-1]))
            except ValueError as error:
                raise Failure(stage + " output", str(error)) from error

    for position, values in enumerate(zip(*outputs.values())):
        i, j = divmod(position, len(pairs))
        case, xy = cases[i], pairs[j]
        expected = case.oracle(*xy) if case.oracle else values[0]
        if any(value != expected for value in values):
            answers = dict(zip(outputs, values))
            if case.oracle:
                answers["Python"] = expected
            raise Failure("different answers", f"{case.name}{xy} {answers}", (i, j))
    if images["rust"].read_bytes() != images["csharp"].read_bytes():
        raise Failure("image parity", "Outputs match but the optimized ASLX bytes differ")
    return {k: v.stat().st_size for k, v in images.items()}


def reduce_failure(folder, compilers, cases, pairs, failure):
    """Keep the original batch and try a single probe, then smaller subsets."""
    with tempfile.TemporaryDirectory() as trial:
        def reproduces(group, args):
            try:
                compare(Path(trial), compilers, group, args)
            except Failure as error:
                return error.stage == failure.stage
            return False

        if failure.position is not None:
            i, j = failure.position
            if reproduces([cases[i]], [pairs[j]]):
                cases, pairs = [cases[i]], [pairs[j]]
        # A failure may require other definitions, or several calls in order.
        for _ in range(8):
            if len(cases) == 1:
                break
            mid = len(cases) // 2
            if reproduces(cases[:mid], pairs):
                cases = cases[:mid]
            elif reproduces(cases[mid:], pairs):
                cases = cases[mid:]
            else:
                break
    (folder / "reduced.asl").write_text(source(cases, pairs))


def batch(args, start, compilers, work):
    cases = [generate(args.seed, i, args.family) for i in range(start, min(start + args.batch, args.cases))]
    pairs = inputs(args.seed, start, args.inputs)
    with tempfile.TemporaryDirectory(dir=work) as temp:
        folder = Path(temp)
        try:
            sizes = compare(folder, compilers, cases, pairs)
        except Failure as error:
            saved = args.output / f"failure-{start}"
            shutil.copytree(folder, saved)
            (saved / "failure.txt").write_text(f"{error.stage}\n{error}\n")
            print(f"FAIL {start} {error.stage} {error} — {saved}", file=sys.stderr, flush=True)
            if "timeout" not in error.stage:
                reduce_failure(saved, compilers, cases, pairs, error)
            return {"start": start, "failure": error.stage}
        return {"start": start, "cases": len(cases), "bytes": sizes,
                "families": dict(Counter(c.family for c in cases))}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--family", choices=("mixed", "repeated"), default="mixed")
    parser.add_argument("--seed", type=int, default=1729)
    parser.add_argument("--cases", type=int, default=1024)
    parser.add_argument("--batch", type=int, default=64)
    parser.add_argument("--inputs", type=int, default=32)
    parser.add_argument("--jobs", type=int, default=4)
    parser.add_argument("--output", type=Path)
    parser.add_argument("--no-build", action="store_true", help="reuse the two release CLIs")
    args = parser.parse_args()
    if min(args.cases, args.batch, args.inputs, args.jobs) < 1:
        parser.error("counts must be positive")
    if not args.output:
        args.output = Path(__file__).resolve().parents[1] / "results" / f"fuzz-{args.seed}-{time.time_ns()}"
    args.output.mkdir(parents=True, exist_ok=False)
    print(f"Results in {args.output}", flush=True)
    settings = {"seed": args.seed, "family": args.family, "cases": args.cases, "batch": args.batch, "inputs": args.inputs,
                "python": sys.version.split()[0]}
    (args.output / "settings.json").write_text(json.dumps(settings, indent=2) + "\n")
    if not args.no_build:
        subprocess.run(["dotnet", "build", ROOT / "csharp/Tools/aslc", "-c", "Release"], check=True)
        subprocess.run(["cargo", "build", "--release", "--manifest-path", ROOT / "rust/Cargo.toml",
                        "--bin", "aslc"], check=True)

    with tempfile.TemporaryDirectory() as temp:
        work = Path(temp)
        compilers = {"reference": ["dotnet", build_reference(work)], **HOSTS}
        starts = range(0, args.cases, args.batch)
        families = Counter()
        failed = 0
        with concurrent.futures.ThreadPoolExecutor(args.jobs) as pool, (args.output / "batches.jsonl").open("w") as log:
            results = pool.map(lambda start: batch(args, start, compilers, work), starts)
            for n, result in enumerate(results, 1):
                print(json.dumps(result), file=log, flush=True)
                failed += int("failure" in result)
                families.update(result.get("families", {}))
                if n % 10 == 0 or n == len(starts):
                    print(f"{n}/{len(starts)} batches, {failed} failed", flush=True)
        print(f"{sum(families.values()) * args.inputs} matching answers, cases by family {dict(families)}")
        return int(failed != 0)


if __name__ == "__main__":
    sys.exit(main())
