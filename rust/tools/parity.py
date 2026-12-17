"""How much of the C# ASL suite the Rust suite passes, by C# test method and case.

The Rust tests record, per C# test method they cover, how many of its cases ran and passed
(tests/support/mod.rs: run_table / fact / record_parity). The C# list is tests/csharp-tests.txt,
`dotnet test Tests/ASL.Tests.csproj --list-tests` in csharp, one line a case.

Usage: python tools/parity.py [--clear]   (--clear empties the record before a fresh `cargo test`)
"""
import collections
import os
import pathlib
import sys
import tempfile

here = pathlib.Path(__file__).resolve().parent.parent
record = pathlib.Path(os.environ.get('ASL_PARITY_DIR', pathlib.Path(tempfile.gettempdir()) / 'asl-parity'))
if '--clear' in sys.argv:
    for f in record.glob('*.txt'):
        f.unlink()
    sys.exit(0)

# What is about .NET itself, with nothing in Rust to test
only_csharp = {
    'ASL.Tests.Unit.LimitTests.TheGarbageCollectorsPausesAreNotTheScriptsTime': ".NET's garbage collector; Rust has none",
}

wanted = collections.Counter()
for line in (here / 'tests' / 'csharp-tests.txt').read_text(encoding='utf-8').splitlines():
    line = line.strip()
    if line:
        wanted[line.split('(')[0]] += 1

got = {}
for f in record.glob('*.txt'):
    passed, ran = (int(x) for x in f.read_text().split())
    got[f.stem] = (passed, ran)

total = sum(wanted.values())
passing = 0
missing, short, failing = [], [], []
for method, n in sorted(wanted.items()):
    if method in only_csharp:
        continue
    if method not in got:
        missing.append((method, n))
        continue
    passed, ran = got[method]
    passing += min(passed, n)
    if ran < n:
        short.append((method, ran, n))
    if passed < ran:
        failing.append((method, ran - passed, ran))

by_class = collections.Counter()
for method, n in missing:
    by_class[method.rsplit('.', 1)[0]] += n
print(f'Rust passes {passing} of the {total} C# cases ({len(wanted)} methods)')
print(f'  not covered: {sum(n for _, n in missing)} cases in {len(missing)} methods')
for cls, n in by_class.most_common():
    print(f'    {n:4}  {cls}')
for method, ran, n in short:
    print(f'  fewer cases than C#: {method}: {ran} of {n}')
for method, bad, ran in failing:
    print(f'  failing: {method}: {bad} of {ran}')
for method, why in only_csharp.items():
    print(f'  only C#: {method} ({why})')
extra = sorted(set(got) - set(wanted))
for method in extra:
    print(f'  recorded but not in the C# list: {method}')
