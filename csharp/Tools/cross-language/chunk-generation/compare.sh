#!/bin/sh
# Run from any directory on macOS. Results stay outside the repository by default.
set -eu
cd "$(dirname "$0")"
work=$(mktemp -d "${TMPDIR:-/tmp}/asl-comparison.XXXXXXXX")
echo "Builds and results in $work"
dotnet build ../asl/ASL.Bench.csproj -c Release
dotnet ../asl/bin/Release/net8.0/asl-run.dll --emit-image "$work/chunks.aslx" --only chunks --corpus .
python3 -B ../minimal-host/build.py --only-asl --asl-runtime "$PWD/../asl/bin/Release/net8.0/ASL.dll" --output "$work"
python3 -B build.py --output "$work/chunks.exe"
dotnet build Chunks.csproj -c Release
cargo build --release --locked --manifest-path rust/Cargo.toml --target-dir rust/target
python3 -B run.py --extended --warmups 8 --asl-host "$work/asl/bin/minimal-asl.dll" \
    --image "$work/chunks.aslx" --mono-host "$work/chunks.exe" --javascript chunks.js \
    --output "$work/results" "$@"
