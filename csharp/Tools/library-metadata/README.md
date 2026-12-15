# Standard-library runtime metadata

Compiled ASLX programs resolve their standard-library imports against a generated symbol catalog.
Loading that catalog does not parse or bind the library's source. It contains signatures, layouts,
defaults and generated nested types, including closures and state machines; it contains no bytecode.
Source compilation continues to use the full source library. If source is compiled before the first
image load, the runtime reuses that existing library. Otherwise its metadata catalog remains stable
even if source compilation is subsequently used.

Image-first runtimes verify all catalog records, then keep the packed bytes, shared strings and integer record
offsets. Types are materialized on demand, including the dependency closure required for their layouts,
signatures and members. Existing materialized symbols are reused by later images. Core runtime exception
types are initialized eagerly because faults can create them without a direct bytecode reference. This changes
runtime storage only; the generated catalog and ordinary program images keep the existing ASLX format.

From `csharp`, regenerate the checked-in catalog after changing its inputs:

```sh
dotnet run --project Tools/library-metadata/ASL.LibraryMetadata.csproj -c Release -- --root .
```

The generator writes four files under `Library/Runtime`:

- `standard-library.aslx`: the catalog embedded as `lib-runtime.aslx`.
- `standard-library.fingerprint`: the source fingerprint used by cache keys, without loading source texts.
- `standard-library.manifest.json`: input and artifact hashes, schema versions and library fingerprint.
- `standard-library.sha256`: the hash inventory checked by ordinary ASL builds.

The generator project disables only the catalog freshness check when building its ASL dependency,
so a missing or outdated catalog can be regenerated. Ordinary builds reject changed, added or
removed inputs until regeneration. Inputs cover the library, builtin declarations, semantic and
bytecode models, ASLX schema/loader, generator and build configuration.

Check the artifact without parsing or binding sources:

```sh
dotnet run --project Tools/library-metadata/ASL.LibraryMetadata.csproj -c Release -- --check --root .
```

Generation sorts source paths exactly as the embedded source loader does. This preserves generated
type names used by existing ASLX imports. Two fresh generator processes produce identical bytes
when their inputs match.

Exercise the whole test suite with metadata loaded before any test compiles source:

```sh
ASL_TEST_RUNTIME_CATALOG=1 dotnet test Tests/ASL.Tests.csproj -c Release
```

Without that variable, a source-first process reuses the compiler library. The isolated
`RuntimeLibraryTests` filters cover both initialization orders and an older cached image.
