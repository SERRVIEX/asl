These are Python ports of the fourteen ASL benchmark entry points in
`Tests/corpus`, with the same input sizes, algorithms, checksums, and golden
outputs. They require only the Python standard library.

```sh
/opt/homebrew/bin/python3.14 csharp/Tools/cross-language/python/run.py --warmups 1 --iterations 3
/opt/homebrew/bin/python3.14 csharp/Tools/cross-language/python/run.py --only sort --warmups 1 --iterations 3
```

The runner emits JSON lines and checks every warmup and timed result. It measures
wall time, process CPU time, and current resident memory. On macOS RSS comes from
`proc_pidinfo`, not the process lifetime high-water mark. The common parent runner
uses the flushed `begin` and `sample` messages to sample peak RSS externally at
10 ms intervals. Standalone runs report the maximum of the two RSS endpoints in
the peak field, which can miss transient allocations. No garbage collection is
forced between runs. Run competing languages serially.

Port choices that affect interpretation:

- Ordinary Python classes retain inheritance, dynamic method calls, and property
  descriptors. Fixed-field ASL structs use slot classes. Python still allocates
  separate objects for nested structs; it has no native inline struct array.
- Lists provide native slice and concatenation operations. Python has no
  `list.fill`; `values[:] = [value] * len(values)` performs a native bulk fill
  while preserving the list's identity, with a temporary list allocation.
- Integers use Python arithmetic. Explicit signed 32-bit wrapping is applied to
  the overflowing accumulators in `benchmark`. Signed 64-bit wrapping and
  arithmetic right shifts preserve the source's SplitMix-style generator in
  `sort` and `wordcount`. Other arithmetic is left alone when it cannot overflow.
- The sort is the same median-of-three quicksort with insertion sort below 16
  elements and smaller-partition recursion. It does not use Python's sort.
- Maps use `dict`; the string builder uses appends followed by `str.join`.
  Workload sizes come from executable source, including 200 dispatch ticks and
  one million words, despite older comments in those files.
- `stress.run()` does not call its source's unused `structs()` function. The port
  therefore does not add that work. Read-only struct arguments in `benchmark`
  need no artificial copies to preserve the observed value semantics.
- Static arrays in `nbody` and `sort` remain module globals after each invocation,
  matching the lifetime of the corresponding ASL static fields.

The comparison includes each language's native object, integer, collection, and
memory-management costs. It is not a comparison of identical machine layouts.
