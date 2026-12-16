"""Generate branching ASL functions with observable edge and loop mutations."""

import random
from textwrap import indent


def generate(rng: random.Random, name: str) -> str:
    """Exercise the same decisions with constant and runtime arguments."""
    a, b, c, gap = rng.sample(range(-16, 17, 2), 4)
    mode = rng.choice((a, b, c))
    factor = rng.choice((3, 7, 31, 65537))
    helper = f"{name}Select"
    comparison = rng.choice(("==", "!=", "<", "<=", ">", ">="))
    test = rng.choice((f"x {comparison} y", f"x {comparison} 0", "(x & 1) == 0"))
    # The increment reveals an incorrect shortcut even when both branches
    # eventually select the same key.
    op = rng.choice(("&&", "||"))
    guard = rng.choice(("++count", "count++"))
    check = f"({test}) {op} (({guard} & 3) {comparison} (y & 3))"
    initial = rng.choice(("x", "y", "0", "x ^ y"))
    update = rng.choice(("key++;", f"key = {c};", "total += key;", "count += key;"))
    if rng.getrandbits(1):
        # Distinct labels share an edge. Keep the inner test dependent on
        # the chosen label and let the default see a missing value.
        join = f"""switch (key)
{{
    case {a}: case {b}:
        if (key == {a}) total += x;
        else total -= y;
        break;
    case {gap}: total ^= {factor}; break;
    default: total += key; break;
}}"""
    else:
        join = f"""if (key == {a}) total += x;
if ({test}) {{ {update} }}
if (key {comparison} {b}) total -= y;
else total ^= key;"""

    body = f"""if ({check}) key = {b};
else key = {a};
if ((y & 2) != 0) key = {c};
{join}
total += {helper}({mode}, key + count);
total ^= {helper}(key, x + count);"""
    if rng.getrandbits(1):
        # The induction variable is never modified by the generated body.
        limit = rng.randint(2, 7)
        step = rng.choice(("continue", "break"))
        body = f"""for (let i = 0; i < {limit}; i++)
{{
    if (((i + count) & 7) == (x & 7)) {step};
{indent(body, '    ')}
    x += key;
}}"""

    return f"""function {helper}(mode: int, value: int): int
{{
    switch (mode)
    {{
        case {a}: return value * {factor};
        case {b}: return value + {c};
        default: return value ^ {a};
    }}
    return 0;
}}
function {name}(x: int, y: int): int
{{
    let key = {c};
    let count = {initial};
    let total = {helper}({a}, y);
{indent(body, '    ')}
    return ((total * 31 + key) * 31 + count) ^ x;
}}
"""
