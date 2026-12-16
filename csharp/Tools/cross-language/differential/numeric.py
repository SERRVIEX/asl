"""Evaluate the same random integer program independently, without either VM."""
import operator
import random

ARITHMETIC = {"+": operator.add, "-": operator.sub, "*": operator.mul,
              "^": operator.xor, "&": operator.and_, "|": operator.or_}
COMPARE = {"==": operator.eq, "!=": operator.ne, "<": operator.lt,
           "<=": operator.le, ">": operator.gt, ">=": operator.ge}


def wrap(value):
    return (value + 2**31) % 2**32 - 2**31


def generate(rng: random.Random, name: str):
    # A register may be its own source. Preserve the old value until the
    # entire right-hand side is evaluated in both the model and the program.
    registers = ("a", "b", "c")
    literals = (-2147483647, -65537, -127, -1, 0, 1, 3, 8, 255, 65537, 2147483647)
    rules = []
    code = [f"function {name}(x: int, y: int): int", "{",
            "    let a = x;", "    let b = y;", "    let c = x ^ y;"]
    for _ in range(rng.randint(5, 14)):
        dst, lhs, rhs = rng.choices(registers, k=3)
        op = rng.choice(tuple(ARITHMETIC))
        relation = rng.choice(tuple(COMPARE))
        guard = rng.choice(registers)
        k = rng.choice(literals)
        other = rng.choice(literals)
        code.append(f"    if ({guard} {relation} {k}) {dst} = {lhs} {op} {rhs};")
        code.append(f"    else {dst} = {other};")
        rules.append((dst, lhs, rhs, ARITHMETIC[op], COMPARE[relation], guard, k, other))
    code.extend(["    return (a * 31 + b) * 31 + c;", "}"])

    def evaluate(x, y):
        values = {"a": x, "b": y, "c": x ^ y}
        for dst, lhs, rhs, op, test, guard, k, other in rules:
            values[dst] = wrap(op(values[lhs], values[rhs])) if test(values[guard], k) else other
        return wrap((values["a"] * 31 + values["b"]) * 31 + values["c"])

    return "\n".join(code) + "\n", evaluate


def repeated(rng: random.Random, name: str):
    """A boolean is live at a join reached both directly and after another test."""
    limit = rng.randrange(-12, 13)
    threshold = rng.randrange(-8, 9)
    relation = rng.choice(tuple(COMPARE))
    op = rng.choice(tuple(ARITHMETIC))
    scale = rng.choice((3, 17, 65537))
    as_real = rng.choice((True, False))
    direct = rng.choice((True, False))
    negate = rng.choice((True, False))
    condition = f"(double)x {relation} {limit + 0.5}" if as_real else f"x {relation} {limit}"
    first = "!allowed" if negate else "allowed"
    second = condition if direct else "allowed"
    code = f"""function {name}(x: int, y: int): int
{{
    let value = y;
    const allowed = {condition};
    if ({first})
    {{
        if (y >= {threshold}) value = x {op} y;
    }}
    if ({second}) return value * {scale} + 1;
    return value - 1;
}}
"""

    def evaluate(x, y):
        allowed = COMPARE[relation](x, limit + 0.5 if as_real else limit)
        value = y
        if allowed != negate and y >= threshold:
            value = wrap(ARITHMETIC[op](x, y))
        return wrap(value * scale + 1 if allowed else value - 1)

    return code, evaluate
