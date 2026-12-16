# ASLX: compiled ASL

An `.aslx` file is a compiled ASL program: the Forge bytecode of every function it runs, the types those functions use,
and the names of everything it needs from the host that loads it. A runtime loads programs only from `.aslx`. Source is
compiled to `.aslx` first, either ahead of time (`aslc`) or as it is loaded (in memory, or through a disk cache keyed by
the hash of everything the output depends on).

Both the C# implementation in `csharp/` and the Rust implementation in `rust/` read and write this format.
The [determinism](#determinism) section describes how source positions are recorded in debug builds.

## Model

A compiled program is a **module** of functions in Forge's bytecode, already monomorphised: a generic body appears once
for each set of type arguments it was used with. The program is **statically linked** against the ASL parts of the
standard library: the library functions written in ASL that the program reaches are compiled into the file. What stays
outside is named, never copied:

* **imports**: symbols the host's standard library declares (a module, a type, a field, a method, a parameter, a type
  parameter), found by name and signature when the file is linked;
* **natives**: every `extern` method the code can call: built into the runtime (an intrinsic), the library's native
  work (Math, text, dates...), or a function the host provides (a game's natives). Each is listed with its signature.

Everything else is **defined** by the file: the program's own modules, types, fields, methods and parameters, the
shapes of its object literals, its closures, and every generic instantiation the bytecode names.

Symbols are numbered in one space: imports first (`0 .. importCount-1`), then definitions. Types (`int`, `List<Point>`,
`string | null`...) are a second table, each entry built from earlier entries and symbols.

### C# runtime library loading

`ASLScript.Load(bytes)` resolves imports against a small, embedded standard-library symbol catalog. It does not
load the library's source texts or run its parser and binder. The catalog contains signatures, layouts, defaults,
and generated nested types; the program's `.aslx` still supplies every ASL function body that it executes.

The runtime verifies the complete catalog, then retains its packed ASLX records with integer offsets. It
materializes a library type when an image import or a host type lookup requires it, together with its members
and signature/layout dependencies. Module scopes and the core runtime exception types are available up front.
Materialized symbols are shared across images and retain their identities as later images request more types.
Enumerating a runtime module lists its materialized types; `Compilation.FindType` also resolves catalog types
that have not yet been materialized. This reduces the fixed footprint of image-only processes without changing
the portable ASLX format or removing metadata needed by dynamic calls, generics or host bindings.

`ASLScript.Forge(source)` and `ASLX.Compile(source)` additionally initialize the source compiler's bound library,
which remains available for later compilations in that process. A valid `ASLXCache` hit uses the generated library
fingerprint and runtime catalog, so it avoids this source initialization too. If source compilation happens first,
the runtime reuses that existing library instead of loading a second catalog. If an image is loaded first, its
catalog keeps its own stable symbol identities even if source compilation is used later.

For runtime-only memory measurements, compile the source in a separate process and measure `ASLScript.Load` in a
fresh process. Compiling source first in that same process measures the compiler's retained memory as well.
Both paths execute interpreted bytecode. Regenerating the checked-in metadata after library or compiler changes
is described in [the metadata generator instructions](../Tools/library-metadata/README.md).

## Encoding

* Little-endian throughout.
* `u8`, `u16`, `u32`: fixed-width unsigned integers.
* `uvar`: unsigned LEB128. At most 10 bytes; a value that does not fit 64 bits, or a 32-bit field over 2^31-1, is an
  error. Overlong encodings (a trailing `0x80`-continued zero group) are errors.
* `svar`: a signed integer, zigzag-encoded then written as a `uvar`.
* `f64`: the IEEE 754 bits as `u64`.
* `str`: a `uvar` index into the string table.
* `type`: a `uvar` index into the type table. `type?`: `0` for none, else index + 1.
* `sym`: a `uvar` index into the symbol space. `sym?`: `0` for none, else index + 1.
* `list<T>`: a `uvar` count, then that many `T`.
* A count is checked against the bytes left before anything is allocated for it: a count larger than the remaining
  bytes (every element takes at least one) is an error.

## Layout

```
header        80 bytes
directory     sectionCount × { u32 id, u32 offset, u32 length }
sections      in the order of the directory
```

### Header

| offset | size | field |
|---|---|---|
| 0 | 8 | magic `41 53 4C 58 0D 0A 1A 0A` (`ASLX\r\n\x1a\n`: a text-mode copy or a truncated transfer breaks it) |
| 8 | 2 | format version, `2` |
| 10 | 2 | flags: bit 0 `DEBUG` (a DEBUG section is present), bit 1 `STRIPPED` (names only a debugger reads are gone), bit 2 `NO_STDLIB` (compiled without the standard library). Other bits are 0 |
| 12 | 4 | section count |
| 16 | 32 | source hash: SHA-256 of the source set (below) |
| 48 | 32 | content hash: SHA-256 of bytes 0..47 followed by every byte from offset 80 to the end (everything but the hash itself) |

The content hash makes any accidental change (a flipped byte, a cut-off copy) a load error before anything is read.
It is not a signature: a file edited on purpose can carry a correct hash, which is what the verifier is for.

### Source hash

SHA-256 over, in order, each item written as its UTF-8 bytes followed by one `0` byte:

1. the compiler version (`ASLX.CompilerVersion`, the same text in every implementation: `asl 1`);
2. the standard library fingerprint: SHA-256 (lowercase hex) over each library file, sorted by name, as `name 0 text 0`;
   the text `none` when compiled without the library;
3. the module name;
4. each source file in compile order (the entry first, then the others): `name`, `text`;
5. each host API file, in order: `name`, `text`;
6. `strip` or `full`.

A cache keys a compiled file by this hash and, beside it, by the build of the runtime that compiled it: a new build of
the same compiler version compiles again. A host that adds source of its own before compiling (call glue, say) keys
by a hash of its own that covers that too; the header still records the source hash of what was compiled. Whatever a
cache returns is read, verified and linked like any file before it runs: a damaged or stale entry is compiled again.

### Sections

Ids, in the order they appear. Each required section appears exactly once; an unknown id is an error in version 1.
Sections are contiguous, start right after the directory, and end at the end of the file.

| id | name | required |
|---|---|---|
| 1 | META | yes |
| 2 | STRINGS | yes |
| 3 | TYPEREFS | yes |
| 4 | IMPORTS | yes |
| 5 | TYPES | yes |
| 6 | CODE | yes |
| 7 | EXPORTS | yes |
| 8 | DYNAMIC | yes |
| 9 | BUDGET | yes |
| 10 | DEBUG | when flag `DEBUG` |

Every section is read to its exact end: bytes left over are an error.

#### 1 META

```
str        compiler version          ("asl 1")
str        module name
list<str>  files                     the program's own source files, entry first (names, no folders)
list<str>  host API files            the host declaration files compiled with it
list<str>  library files             the standard library files definitions and positions name (sorted)
```

#### 2 STRINGS

```
list<{ uvar length, length bytes of WTF-8 }>
```

Strings are **WTF-8**: UTF-8, except that a lone surrogate (an ASL string is UTF-16 and may hold one, `"\uD800"`) is
written as the three bytes of its code point. A surrogate pair is always the one four-byte sequence of its code point.
Anything else is an error: invalid UTF-8, overlong forms, a pair written as two surrogates. Strings are in the order of
first use while the file was written, each once.

#### 3 TYPEREFS

A list of types. Each refers only to types before it and to symbols:

| tag | type | payload |
|---|---|---|
| 0..11 | error, void, bool, byte, int, long, float, double, char, string, any, null | none |
| 12 | object | none |
| 13 | aggregate (`Point`, `List<int>`) | `sym definition`, `list<type> arguments` |
| 14 | type parameter (`T`) | `sym parameter` |
| 15 | array (`int[]`, `int[,]`) | `type element`, `uvar rank` (1..32) |
| 16 | tuple (`[int, string]`) | `list<type> items` |
| 17 | nullable (`int?`) | `type element` |
| 18 | literal (`"row"`, `12`) | `type base`, `u8 kind` (0 text, 1 integer, 2 real, 3 bool), value (`str` / `svar` / `f64` / `u8`), `str text` |
| 19 | union (`"row" \| "column"`) | `list<type> members` |
| 20 | record (`Record<string, int>`) | `type key`, `type value` |

#### 4 IMPORTS

```
list<import>
list<native>
```

An import names a symbol of the standard library (or, with `NO_STDLIB`, of the language's built-in types). A parent is
always an earlier import.

| kind | import | payload |
|---|---|---|
| 1 | module | `str name` |
| 2 | type of a module | `str module`, `str name`, `uvar arity` (its own type parameters) |
| 3 | nested type | `sym parent`, `str name`, `uvar arity` |
| 4 | field | `sym parent`, `str name` |
| 5 | method | `sym parent`, `u8 symbolKind`, `str name`, `str signature`, `u8 flags` (bit 0 a property's set, bit 1 an indexer's set), `uvar nth` (which of the members alike, 0 first) |
| 6 | enum member | `sym parent`, `str name` |
| 7 | parameter | `sym method`, `uvar ordinal` |
| 8 | type parameter | `sym owner` (a type or a method), `uvar ordinal` |

`signature` is the method's name and parameter types, as `add(T)` or `range(int, int)`.

A native is every `extern` method the symbol space holds (imported or defined), in symbol order:

```
sym   method
str   qualified name        Game.Players.setGlow
str   signature             Game.Players.setGlow(int, int): void
```

The loader works the list out from the symbols itself and refuses a file whose list differs.

#### 5 TYPES

The definitions: the program's own symbols and the instantiations its bytecode names. Each starts with:

```
u8     kind      1 module, 2 type, 3 type parameter, 4 field, 5 enum member, 6 parameter, 7 method
str    name
sym?   container
uvar   modifiers           public 1, private 2, protected 4, internal 8, static 16, abstract 32, virtual 64,
                           override 128, final 256, const 512, extern 2048, async 4096
uvar   file                0 none, else 1 + index into META's files, or 1 + files + index into the host API files,
                           or 1 + files + API files + index into META's library files
```

then by kind:

| kind | payload |
|---|---|
| module | none (a module named as one of the library's starts with the library's types, and the program's are added) |
| type | `u8 aggregateKind` (class, struct, interface, enum, delegate), `uvar ownArity`, `uvar inheritedTypeParameters`, `u8 flags` (bit 0 shape, bit 1 flags enum), `sym? instantiatedFrom`, `list<type> typeArguments`, `list<sym> typeParameters`, `type? constructedSelf`, `type? baseType`, `list<type> interfaces`, `type? backingType`, `list<sym> members`, `list<str> attributes` |
| type parameter | `uvar ordinal`, `type? baseConstraint`, `list<type> interfaceConstraints` |
| field | `type type`, `u8 flags` (bit 0 optional, bit 1 an instantiated static: one closed generic's storage), `svar slotIndex` |
| enum member | `svar value` |
| parameter | `type type`, `uvar ordinal`, `u8 mode` (value, ref, out), `u8 flags` (bit 0 rest, bit 1 named, bit 2 props rest), `u8 group`, `str groupLabel`, `str localName`, `type? groupProps`, `u8 default` (0 none, 1 literal, 2 negated literal, 3 not a constant), and for 1 and 2: `u8 literal` (1 integer, 2 float, 3 double, 4 text, 5 char, 6 true, 7 false, 8 null), `str text` |
| method | `u8 symbolKind`, `uvar intrinsic`, `u16 flags` (bit 0 script body, 1 instantiation, 2 indexer, 3 indexer set, 4 compound operator, 5 implicit conversion, 6 property get, 7 property set), `sym? instantiatedFrom`, `list<type> typeArguments`, `uvar operator`, `list<sym> typeParameters`, `list<sym> parameters`, `type returnType`, `svar methodIndex` |

`symbolKind` numbers: module 0, type 1, type parameter 2, field 3, method 4, constructor 5, operator 6, conversion 7,
enum member 9 (8 was a signal's, which the language no longer has), parameter 10, local 11. `intrinsic` and `operator` are the numbers of the language's
`Intrinsic` and token kinds, which both implementations declare in the same order.

An **instantiation** (a type with `instantiatedFrom`, a method with the instantiation flag, a field with the
instantiated-static flag) whose generic is an import and whose arguments name no definition of the file is the
library's: the loader takes the one the process already made for those arguments, and makes it once when there is none.
Every other definition is made new for the program.

#### 6 CODE

```
list<function>
function:
  sym?          symbol (a method)
  str           qualified name
  bctype        return type
  list<bctype>  parameter types (the receiver first on an instance method)
  uvar          register count
  list<block>
block:
  list<instruction>
bctype:
  u8 kind       void, i1, i8, i32, i64, f32, f64, ptr, struct
  sym?          the aggregate (ptr and struct only)
instruction:
  u8            op (Forge's opcode number)
  u8            flags: 0 result, 1 result is a slot, 2 result slot holds a float, 3 dispatches,
                       4 has unwind block, 5 has declared type, 6 has symbol, 7 has extras
  [uvar]        result                 (flag 0)
  [uvar]        result slot width      (flag 1)
  bctype        type
  [type]        declared type          (flag 5)
  [sym]         symbol                 (flag 6)
  [uvar]        unwind block           (flag 4)
  list<operand>
  [u8 extras, then each present]       (flag 7): bit 0 svar integer, bit 1 f64 real, bit 2 str text,
                                       bit 3 bctype second type, bit 4 list<{ svar value, uvar block }> cases,
                                       bit 5 str member (the name a dynamic get, set, call or invoke asks an `any` for)
operand:
  u8 kind: 0 none (a place an instruction leaves empty) | 1 register uvar | 2 parameter uvar | 3 block uvar |
           4 symbol sym | 5 slot uvar index, u8 width, u8 float | 6 integer svar | 7 real f64
```

#### 7 EXPORTS

```
list<{ uvar function, u8 kind, str name }>     kind 1 script body, 2 public function of the program's own files
list<sym>                                      static initialisers, in the order they run
list<sym>                                      generic static initialisers (one closed generic's), after those
```

A host calls a program by an export's name. The static initialisers run when the program is loaded.

#### 8 DYNAMIC

What calls through `any` find by name when the program runs:

```
list<sym>                              types made as a base of what is made
list<sym>                              methods called as delegates through any
list<{ sym method, list<sym> parameters }>
list<{ sym method, list<sym> overloads }>
list<{ sym type, str name, list<sym> overloads }>
list<{ str name, list<sym> overloads }>   array methods by name
uvar                                   static access sites
```

Each list is sorted: by the first symbol's number, then by name (ordinal).

#### 9 BUDGET

What the program will need, for a host to refuse it before it runs and to size what it gives it:

```
uvar functions
uvar instructions        all functions together
uvar most registers      one function's
uvar most slots          one function's
uvar static words        every static field
uvar string bytes        the string table's UTF-8
```

The loader works these out and refuses a file whose numbers differ, and a host may refuse one over its limits.

#### 10 DEBUG

Only what a person reads: positions for errors and traces, and names.

```
for each function, in CODE's order:
  uvar        file (as a definition's file, 0 none)
  list<{ uvar instruction delta, uvar line, uvar column }>   positions where they change, the instruction counted
                                                            across the function's blocks
  list<str>   parameter names
  list<str>   block names
```

`--strip` leaves the section out: no positions, parameter and block names, which a closed distribution has no use for.
The names a host calls by (functions, types, fields) stay.

## Loading

1. **Read.** The header (magic, version, flags), the content hash, the directory (sections in order, inside the file,
   none twice, none unknown), then each section to its exact end. Every index read is checked against its table.
2. **Verify** (below). A file that fails is never run.
3. **Link.** Imports are found in the host's standard library by name and signature; a missing one is an error naming
   it (`needs System.Collections.List.add(T) — not in this runtime's library`). Natives are matched: an intrinsic or a
   library native the runtime has, or a function the host provides. A host that describes itself (a profile: the
   natives it provides, with signatures, and the names it refuses) turns a missing one into
   `needs Game.Players.setGlow(int, int): void — not provided by this host`, and a refused one used by the program's own
   code (a type, a function, a field it names: not what the library's own functions use inside) into
   `uses System.IO.File.readText(string): string — refused by this host: why`.
4. **Run** the static initialisers in order; then the host calls exports.

## Hosting mods

Compile mod source with your own compiler and keep the bytecode cache under host control.
The ASLX hash detects corruption. Anyone who edits a file can also recompute its hash.
Use `ASLX.Check` in C# or `ASLX::check` in Rust to verify and link without executing
static initializers. Loading the image can run those initializers.

Supply the host profile yourself. This C# example compiles a mod with no application
natives and refuses the file I/O module.

```csharp
using ASL;
using ASL.Image;

var host = new ASLXHost
{
    Natives = [],
    Refused = [("System.IO", "File access is disabled for mods")],
};
using var script = ASLScript.Forge(source, new ASLOptions { Host = host });
```

| Host setting | Effect |
| --- | --- |
| C# `Natives = []`, Rust `natives: Some(vec![])` | Deny all application-defined native declarations. |
| A list of name and signature pairs | Grant only matching application natives. List each overload separately. |
| No list, C# `null` or Rust `None` | The host imposes no native allowlist. This is the default for trusted integrations. |
| `Refused` | Deny a qualified name and its descendants. This applies to native references and the program’s own direct references. |

The allowlist covers application natives. Standard-library imports are resolved separately.
Bind only the operations a mod needs. Set network access, time limits and memory limits
through the [hosting options](docs/22-hosting.md). A malformed native or refusal list in
a host profile is a configuration error. An empty native list and a missing list have
different meanings.

When linking on a worker, pass the host profile to `Link`. Loading the result once
inherits that policy. An explicitly supplied profile must have the same native grants
and refused names. If permissions change, link the original image again before loading.

## Verifier

The verifier checks the following properties before linking.

* **Sections**: the content hash; sections inside the file, in order, each to its end; counts no larger than the
  bytes left; strings valid WTF-8.
* **Tables**: every type, symbol, string, file, block, function and parameter index in range; types refer only to
  earlier types; import parents are earlier imports; a definition's kind fits where it is used (a field where a field is
  named, a method where a call names one, a type where a type is).
* **Graph**: containers, base types and `instantiatedFrom` chains have no cycles; a type's members are definitions or
  imports of the right kinds; a parameter's ordinal is its position.
* **Code**, per function: at least one block; every block ends in exactly one terminator and has none before it; branch,
  case and unwind targets are blocks of the function; opcodes exist; each instruction's operands match its opcode's
  shape (count, kinds, symbol kind, whether it has a result); registers below the register count, each defined once and
  defined on every path before it is read (in a resumable function, an iterator's or async function's step whose entry
  block ends in a `switch` on its state, defined somewhere in the function: a frame's reference words start null, so a
  read of what an earlier step wrote sees null); parameters below the parameter count; slots inside what the entry block's
  allocations reserve, with widths of 1, 2, 4 or 8; a call to a function of the file passes as many values as it
  takes, and no number becomes a reference through it: a parameter holding a reference (or a struct, passed by one) is
  given a register, parameter or slot that holds one, never a number or a constant.
* **Value classes**, per function: every value has a class, set by what wrote it. A register's class comes from the
  instruction that defines it: an address (`alloca`, `field.addr`, `array.addr`, `static.addr`), a number (a
  comparison's bool, whatever its type says), a reference (`str.of`), or else what the instruction's type says
  (pointer: a reference; struct: a struct; void: nothing; any other: a number). A parameter's class comes from its
  type. A slot's class is the type of the one-slot local reserved there. A constant is its own class. The verifier
  then checks three things:
  * **What each opcode makes.** An opcode makes only the classes the compiler makes with it. An `add` typed as a
    pointer is refused, because no addition makes a reference.
  * **What each operand is given.** Each operand of each opcode is given only the classes the compiler gives it there.
    A field is never read from a number, and nothing is stored through a comparison's result.
  * **Where values are written.** A reference is written only from a reference, `null` (the constant 0) or a word
    never written. A struct is written only from a struct. This covers stores into a local, a field, a static or an
    element, a result written into a slot, and a return.

  A load from a local reads the local's class. Both tables (operand classes per opcode, result classes per opcode)
  are part of a runtime: they come from the compiler's own output, recorded over its whole test suite. A runtime
  that runs instructions differently ships its own tables.
* **Addresses** (checked by the linker, which knows each function's parameter modes): what a function reads or writes
  through is a local's, field's, element's or static's address, a slot, or a parameter it takes by address (a `ref` or
  `out` parameter, or a struct method's receiver). For such a parameter, a call to a function of the file passes one of
  those addresses. A struct method's receiver may also be a struct value or a box.
* **Caps**: at most 65,536 functions, 1,000,000 instructions in one function, 65,536 registers and 65,536 slots in one
  function and 255 operands in one instruction. Each of the symbol, type, string and native tables
  is limited to 2,000,000 entries. String data is limited to 16 MiB in total. The register analysis
  allows up to 64 MiB of bitset data per function, separate from the script's runtime memory limit.
* **Budget and natives**: the BUDGET numbers and the natives list are what the code and symbols say.

Each method symbol can have only one body. For calls with a known body and a result,
the call and callee must agree on the result class (integer, floating point, reference,
struct or void). This complements the parameter checks above.

The verifier checks **value classes**. It cannot prove the exact type of every object,
array element or call result. A successful check alone does not establish that arbitrary
third-party bytecode is safe to execute.

### Validation tests

Both runtimes use the same valid fixture, deterministic container mutations and seeded
bytecode checks. The randomized tests recalculate the image hash and stop after linking.
A mutation may leave a valid program, for example by changing a constant. The structural
tests require rejection for every deliberately invalid case.

From the repository root, run the checks with the default 1,500 mutations per seed.
Set `ASLX_FUZZ_ROUNDS` to increase the number per seed in both commands.

```sh
dotnet test csharp/Tests -c Release --filter 'FullyQualifiedName~ASLX|FullyQualifiedName~HostBindingTests'
cargo test --manifest-path rust/Cargo.toml --release --test aslx --test aslx_container --test host_bindings
```

## Determinism

The same source set, compiled by the same compiler version, gives the same bytes: the symbol and type tables are
numbered in the order the code first names them (functions in generation order, then each definition's own
references, then the dynamic tables, sorted), strings in order of first use, and nothing depends on a hash table's
order, a clock or the machine. Nor on what else the process compiled or still runs: a compile over a shared library
takes only the generic instantiations its own program makes or reuses, and none of another script's static storage.

The C# and Rust compilers give the same bytes, but for one difference in the debug section: a column counts UTF-16
units in C# and UTF-8 bytes in Rust. It shows only where non-ASCII text comes before the position on its line. A
stripped file is the same from both.

## Compiling

From the repository root, use either compiler to build a file.

```sh
dotnet run --project csharp/Tools/aslc -- plugin.asl -o plugin.aslx
cargo run --release --manifest-path rust/Cargo.toml --bin aslc -- plugin.asl -o plugin.aslx
```

To supply host declarations and inspect the compiled program, use the same commands with these options.

```sh
dotnet run --project csharp/Tools/aslc -- plugin.asl -I include --host-api api.json --strip -o plugin.aslx
dotnet run --project csharp/Tools/aslc -- --dump plugin.aslx
dotnet run --project csharp/Tools/aslc -- --run plugin.aslx --host-api api.json
```

Errors are printed as `file(line,col): error CODE: message`, and the exit code is not 0.
