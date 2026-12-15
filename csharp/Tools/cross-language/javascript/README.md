These ports run the same fourteen workloads and compare every result to `Tests/golden/bench`.
All input generation, allocations, work and output formatting occur inside the measured function.
The runner excludes module loading, compilation, golden-file reading and output comparison.

Build both ports with `node ../typescript/build.mjs` from this directory. This uses the repository's
TypeScript 5.9.3 installation, with strict type checking. It produces the checked-in JavaScript port
and `typescript/dist/workloads.js` from the same typed source; their executable JavaScript is identical.
TypeScript has no separate runtime here. Both execute on Node, so timing differences between their
rows are measurement variation, not a type-system execution advantage.

Run `node run.mjs --only sort --warmups 3 --iterations 3`. The TypeScript entry point is
`node ../typescript/run.mjs` with the same arguments. Every measured and warmup result must match
the golden. JSON lines include run phase boundaries, wall time, process CPU time and RSS endpoints.
An external sampler may merge interval RSS samples; the process itself starts no sampler worker.

Representation choices:

- ASL `int[]` uses `Int32Array`; slice and concatenation allocate and copy the same numbers of elements.
- Wrapping int accumulators use `| 0` and `Math.imul`. Long accumulators whose complete range stays
  below 2^53 use exact JavaScript numbers. Signed 64-bit SplitMix operations use BigInt with explicit
  64-bit wrapping and arithmetic shifts. The stress benchmark's long XOR uses BigInt too; these
  operations carry JavaScript's BigInt cost, rather than silently changing the input arithmetic.
- Classes, virtual calls, properties, generic source abstractions and closures remain corresponding
  JavaScript objects and calls. TypeScript retains interfaces, generics and explicit numeric types;
  the one `any` call site mirrors the ASL dynamiclookup workload.
- JavaScript has no native inline value structs. The structstorage array therefore contains fresh
  Branch objects with independent nested Pair objects and the original `left.x` / `right.y` accesses,
  rather than a manually flattened numeric buffer. The nbody workload similarly uses five objects
  with double-valued fields and preserves operation order. C# native struct arrays, ASL's struct slabs,
  and Python/JavaScript nested objects have different layouts and allocation costs.
- The sort benchmark retains the source quicksort and insertion-sort threshold; it does not invoke
  the JavaScript sorting library. Native Map and an array of string fragments implement wordcount's
  map and StringBuilder operations.
- The latest sort and nbody arrays remain rooted in module variables between runs, matching the
  source's static fields and their effect on collection and resident memory.

RSS is the resident memory of the whole Node process, not just script objects. Process CPU includes
all runtime threads; 100% corresponds to one occupied logical core. Warmups are fixed, and do not
guarantee the host JIT has reached its final optimization tier.
