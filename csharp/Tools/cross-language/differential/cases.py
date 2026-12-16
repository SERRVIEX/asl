"""Seeded probes and a driver that returns every answer in probe-major order."""
import random
from dataclasses import dataclass
from typing import Callable, Optional

import aggregates
import control
import exceptions
import numeric


@dataclass(frozen=True)
class Case:
    index: int
    family: str
    code: str
    oracle: Optional[Callable[[int, int], int]] = None

    @property
    def name(self):
        return f"probe{self.index}"


def generate(seed, index, family="mixed"):
    rng = random.Random(f"case-{seed}-{index}")
    if family == "repeated":
        code, oracle = numeric.repeated(rng, f"probe{index}")
        return Case(index, "repeated", code, oracle)
    if index % 4 == 3:
        code, oracle = numeric.generate(rng, f"probe{index}")
        return Case(index, "numeric", code, oracle)
    family = (aggregates, control, exceptions)[index % 4]
    return Case(index, family.__name__, family.generate(rng, f"probe{index}"))


def inputs(seed, batch, count):
    rng = random.Random(f"inputs-{seed}-{batch}")
    low, high = -(1 << 31), (1 << 31) - 1
    pairs = [(0, 0), (1, -1), (-1, 1), (low, high), (high, low), (low, 0),
             (high, 1), (low, low), (high, high), (7, 7), (-8, 8), (255, 256)]
    while len(pairs) < count:
        bounds = (-16, 16) if len(pairs) % 2 else (low, high)
        pairs.append((rng.randint(*bounds), rng.randint(*bounds)))
    return pairs[:count]


def source(cases, pairs):
    def vector(values):
        return ", ".join("(-2147483647 - 1)" if x == -(1 << 31) else str(x) for x in values)

    chunks = [case.code for case in cases]
    xs, ys = zip(*pairs)
    chunks.append(f"""function exercise(): string
{{
    const xs = [{vector(xs)}];
    const ys = [{vector(ys)}];
    let output = "";""")
    for case in cases:
        chunks.append(f"""    for (let i = 0; i < xs.length; i++)
        output += {case.name}(xs[i], ys[i]).toString() + ",";""")
    chunks.append("    return output;\n}\nreturn exercise();\n")
    return "\n".join(chunks)
