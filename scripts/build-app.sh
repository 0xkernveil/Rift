#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
if ! command -v cargo >/dev/null && command -v brew >/dev/null; then
    export PATH="$(brew --prefix rustup)/bin:$PATH"
fi
export MACOSX_DEPLOYMENT_TARGET=14.0
# Keep local account and source paths out of distributed binaries.
export RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=$HOME=/build --remap-path-prefix=$PWD=/rift"
export CFLAGS="${CFLAGS:-} -ffile-prefix-map=$HOME=/build"
cargo build --release --locked
out=dist/Rift.app/Contents
icons=dist/Rift.iconset
mkdir -p "$out/MacOS" "$out/Resources" "$icons"
clang -fobjc-arc -framework AppKit scripts/icon.m -o dist/icon
dist/icon "$icons"
iconutil -c icns "$icons" -o "$out/Resources/Rift.icns"
cp resources/Info.plist "$out/"
install -m 644 resources/*.jpg "$out/Resources/"
cp "${CARGO_TARGET_DIR:-target}/release/rift" "$out/MacOS/Rift"
strip -x "$out/MacOS/Rift"
codesign --force --sign - dist/Rift.app
codesign --verify --strict dist/Rift.app
echo "Built dist/Rift.app"
