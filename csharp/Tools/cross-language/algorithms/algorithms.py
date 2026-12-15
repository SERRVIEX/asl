"""Run one algorithm per process under the shared measurement protocol."""

import json
import math
import sys


def mandelbrot():
    size = 320
    total = 0
    for py in range(size):
        y0 = py * 2.0 / size - 1.0
        for px in range(size):
            x0 = px * 3.0 / size - 2.0
            x = y = 0.0
            step = 0
            while step < 50:
                xx, yy = x * x, y * y
                if xx + yy > 4.0:
                    break
                y = 2.0 * x * y + y0
                x = xx - yy + x0
                step += 1
            total += step
    return total


def loop():
    a, f = 1, 0.0
    for _ in range(1_000_000):
        a = (a * 1664525 + 1013904223) & 0x7fffffff
        f = f + (a & 1023) * 0.5 - f * 0.001
    return a + math.floor(f * 1000.0 + 0.5)


def loop50m():
    a, f = 1, 0.0
    for _ in range(50_000_000):
        a = (a * 1103515245 + 12345) & 0x7fffffff
        f = f + (a & 1023) * 0.5 - f * 0.001
    return a + math.floor(f * 1000.0 + 0.5)


def fibonacci(n):
    if n <= 1:
        return n
    return fibonacci(n - 1) + fibonacci(n - 2)


def sieve():
    limit = 200_000
    composite = bytearray(limit + 1)
    i = 2
    while i * i <= limit:
        if not composite[i]:
            for j in range(i * i, limit + 1, i):
                composite[j] = 1
        i += 1
    count = 0
    for i in range(2, limit + 1):
        if not composite[i]:
            count += 1
    return count


def json_roundtrip():
    mob = {
        "name": "zombie", "hp": 100, "speed": 3.5, "damage": 7.5, "hostile": True,
        "drops": ["bone", "flesh", "coin"], "spawn": {"minY": 0, "maxY": 64, "light": 7},
    }
    total = 0
    for _ in range(100_000):
        text = json.dumps(mob, separators=(",", ":"))
        back = json.loads(text)
        total += len(text) + back["hp"] + back["spawn"]["maxY"]
    return total


def strings():
    total = 0
    for i in range(100_000):
        a = "mob" + str(i) + ":" + str(i * 3) + "/" + "hp"
        b = f"mob {i} hp {i % 100} at {i * 2},{i * 7}"
        total += len(a) + len(b)
    return total


def sort_list():
    values = []
    s = 12345
    for _ in range(1_000_000):
        s = (s * 1103515245 + 12345) & 0x7fffffff
        values.append(s % 1_000_000)
    values.sort()
    total, previous = 0, -1
    for value in values:
        if value < previous:
            raise ValueError("list out of order")
        total += value
        previous = value
    return total


def main():
    workloads = {
        "mandelbrot": mandelbrot, "loop": loop, "loop50m": loop50m, "fib": lambda: fibonacci(27),
        "sieve": sieve, "json": json_roundtrip, "strings": strings, "list": sort_list,
    }
    if len(sys.argv) != 2 or sys.argv[1] not in workloads:
        raise SystemExit("expected workload: " + ", ".join(workloads))
    run = workloads[sys.argv[1]]
    loaded = False
    print("READY", flush=True)
    for line in sys.stdin:
        command = line.rstrip("\r\n")
        if command == "load":
            if loaded:
                raise RuntimeError("already loaded")
            loaded = True
            print("LOADED", flush=True)
        elif command == "run":
            if not loaded:
                raise RuntimeError("not loaded")
            print(f"RESULT\n{run()}\nEND", flush=True)
        elif command == "dispose":
            loaded = False
            print("DISPOSED", flush=True)
        elif command == "exit":
            break
        else:
            raise ValueError(f"unknown command: {command}")


if __name__ == "__main__":
    main()
