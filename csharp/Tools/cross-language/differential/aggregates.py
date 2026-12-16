"""Generate small objects whose field values and identity affect the result."""

import random


def generate(rng: random.Random, name: str) -> str:
    """Exercise scalar replacement, delayed allocation and observable aliases."""
    shape = rng.choice(("array", "array", "record", "class"))
    scenario = rng.choice(("local", "loop", "escape", "alias", "replace", "capture", "index"))
    # Include both sides of the eight-member scalar replacement limit.
    size = rng.choice((2, 2, 3, 4, 8, 9))
    left, right = rng.sample(range(size), 2)
    fields = [f"v{i}" for i in range(size)]
    typ = "int[]" if shape == "array" else f"Pair{name}"
    declarations = []
    if shape == "record":
        members = ", ".join(f"{f}: int" for f in fields)
        declarations.append(f"type {typ} = {{ {members} }};")
    elif shape == "class":
        members = " ".join(f"public {f}: int;" for f in fields)
        declarations.append(f"class {typ} {{ {members} }}")

    def member(i):
        return f"[{i}]" if shape == "array" else f".{fields[i]}"

    a, b = member(left), member(right)
    op = rng.choice(("+", "-", "^", "*"))
    factor = rng.choice((3, 5, 17, 31))
    test = rng.choice(("x < y", "x == y", "(y & 1) == 0", "(x & 3) != 1"))
    body = [f"let acc = x {op} y;"]
    if scenario == "loop":
        body += [f"for (let i = 0; i < {rng.randint(2, 7)}; i++)", "{"]
    values = [rng.choice(("x", "y", "acc", "x - y", f"acc + {i}")) for i in range(size)]
    if scenario != "escape" and rng.randrange(2):
        values[left], values[right] = "acc++", "++acc"
    binding = "let" if scenario == "replace" else "const"
    if shape == "class" or (shape == "array" and rng.randrange(3) == 0):
        blank = f"new {typ}()" if shape == "class" else f"new int[{size}]"
        body += [f"{binding} p = {blank};", f"p{a} = {values[left]};"]
        # Leaving a field unwritten exposes stale scalar slots across iterations.
        if rng.randrange(2):
            body.append(f"p{b} = {values[right]};")
    elif shape == "array":
        body.append(f"{binding} p = [{', '.join(values)}];")
    else:
        values_text = ", ".join(f"{f}: {v}" for f, v in zip(fields, values))
        body.append(f"{binding} p: {typ} = {{ {values_text} }};")

    if scenario == "escape":
        declarations.append(f"""function {name}Consume(q: {typ}): int
{{
    q{a} += q{b};
    return q{a} * {factor} - q{b};
}}""")
        body += [f"if ({test}) return p{a} {op} p{b};", f"acc += {name}Consume(p);"]
    elif scenario in ("alias", "replace"):
        body.append("const saved = p;")
        if scenario == "replace":
            new = {"class": f"new {typ}()", "array": f"new int[{size}]",
                   "record": "{ " + ", ".join(f"{f}: y" for f in fields) + " }"}
            body.append(f"if ({test}) p = {new[shape]};")
        body += [f"saved{a} += y;", f"p{b} = saved{a} {op} x;", f"acc += saved{b};"]
    elif scenario == "capture":
        body += [f"const read: () => int = () => p{a} - p{b};",
                 f"if ({test}) p{a} += acc;", f"else p{b}++;", "acc += read();"]
    elif scenario == "index" and shape == "array":
        body += [f"const index = (x & 255) % {size};", f"p[index] += ++p{b};",
                 f"acc += p[(y & 255) % {size}];"]
    else:
        for _ in range(rng.randint(2, 5)):
            dst = rng.choice((f"p{a}", f"p{b}", "acc"))
            src = rng.choice((f"p{a}++", f"++p{b}", "acc", "y", "x"))
            body.append(f"{dst} += {src};")
    mix = f"acc * {factor} + p{a} {op} p{b}"
    if scenario == "loop":
        body += [f"acc = {mix};", "}", "return acc;"]
    else:
        body.append(f"return {mix};")
    lines = [*declarations, f"function {name}(x: int, y: int): int", "{"]
    indent = 1
    for line in body:
        if line == "}":
            indent -= 1
        lines.append("    " * indent + line)
        if line == "{":
            indent += 1
    return "\n".join([*lines, "}"]) + "\n"
