#!/bin/sh
# Build the workloads and both ASL hosts outside the checkout.
set -eu
cd "$(dirname "$0")"
if [ "${1:-}" = "--help" ]; then exec python3 -B run.py --help; fi

work=$(mktemp -d "${TMPDIR:-/tmp}/asl-algorithms.XXXXXXXX")
echo "Builds in $work"
dotnet build ../asl/ASL.Bench.csproj -c Release --artifacts-path "$work/build" -o "$work/compiler"
for name in mandelbrot loop fib sieve json strings list loop50m; do
    dotnet "$work/compiler/asl-run.dll" --emit-image "$work/$name.aslx" --only "$name" --corpus .
done
python3 -B ../minimal-host/build.py --only-asl --asl-runtime "$work/compiler/ASL.dll" --output "$work"

dotnet build Algorithms.csproj -c Release --artifacts-path "$work/build" -o "$work/dotnet"
# Mono and CSI need the .NET Framework assembly from the same NuGet restore.
cp "${NUGET_PACKAGES:-$HOME/.nuget/packages}/newtonsoft.json/13.0.3/lib/net45/Newtonsoft.Json.dll" "$work/"
csc -nologo -optimize+ -nullable:enable -reference:"$work/Newtonsoft.Json.dll" \
    -out:"$work/algorithms.exe" ../minimal-host/Protocol.cs Algorithms.cs

target="${CARGO_TARGET_DIR:-$work/target}"
cargo build --release --locked --manifest-path Cargo.toml --target-dir "$target" --bin algorithms
cp "$target/release/algorithms" "$work/native"
cargo build --release --locked --manifest-path ../chunk-generation/rust/Cargo.toml \
    --target-dir "$target" --bin chunks-asl
cp "$target/release/chunks-asl" "$work/asl-rust"

exec python3 -B run.py --build "$work" "$@"
