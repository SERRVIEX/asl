"""Generate bounded ASL loops that observe state across exception edges."""

import random
from textwrap import indent


def generate(rng: random.Random, name: str) -> str:
    """An exception may leave a partial write behind, but never leaves the probe."""
    mask = rng.choice((1, 3, 7))
    op = rng.choice(("+", "-", "^"))
    fault, kind = rng.choice((
        ("state += value / (key & 1);", "DivideByZeroException"),
        ("state -= value % (key & 3);", "DivideByZeroException"),
        ("const data = [state, value];\nstate += data[key - 1];", "OutOfRangeException"),
        ("const data = [state, value];\ndata[key] = ++state;\nstate ^= data[0];", "OutOfRangeException"),
        ('if ((key & 1) == 0) throw new InvalidOperationException("stop");', "InvalidOperationException"),
    ))

    # Sometimes unwind across a call, so both the pending return value and
    # the writes through the reference are observable by the caller.
    work = f"state += {rng.randint(1, 29)};\n{fault}\nstate ^= value;"
    helper = ""
    if rng.getrandbits(1):
        helper = f"""function {name}Step(ref state: int, value: int, key: int): int
{{
    try
    {{
{indent(work, '        ')}
        return state {op} key;
    }}
    finally {{ state += {rng.randint(1, 31)}; }}
}}
"""
        work = f"const result = {name}Step(ref state, value, key);\nstate += result;"

    # A typed inner catch may resume, rethrow or leave the current iteration.
    leave = rng.choice(("throw;", "continue;", "break;", "state ^= key;"))
    if rng.getrandbits(1):
        work = f"""try
{{
{indent(work, '    ')}
}}
catch ({kind} inner) {{ state += {rng.randint(1, 99)}; {leave} }}
finally {{ state ^= {rng.randint(1, 255)}; }}"""

    early = rng.choice(("continue;", "break;", "return state - value;", "state += value;"))
    before = f"if (key == {rng.randint(0, mask)}) {{ {early} }}"
    steps = [before, work] if rng.getrandbits(1) else [work, before]
    body = indent("\n".join(steps), "            ")
    # Some probes enter the protected region with a disjoint set of values.
    # A call or handler can subsequently write a value inside the gap.
    initial = f"let state = x {op} y;"
    if rng.getrandbits(1):
        gap = rng.randint(1, 15)
        initial = f"""let state = {gap - 1};
    if (x < y) state = {gap + 1};
    if (state == {gap}) return x;"""
        body += f"\n            if (state == {gap}) throw new Exception(\"changed\");"
    return f"""{helper}function {name}(x: int, y: int): int
{{
    {initial}
    for (let i = 0; i < {rng.randint(2, 8)}; i++)
    {{
        const key = (i {op} y) & {mask};
        const value = (x + i) ^ state;
        try
        {{
{body}
            state += {rng.randint(1, 25)};
        }}
        catch (Exception error) {{ state = state * {rng.choice((3, 7, 31))} + key; }}
        finally {{ state = state {op} {rng.randint(1, 127)}; }}
    }}
    return state;
}}
"""
