#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
if ! command -v dmgbuild >/dev/null; then
    echo "Install dmgbuild 2.0.0 in a Python virtual environment first." >&2
    exit 1
fi
./scripts/build-app.sh
app=dist/Rift.app/Contents
version=$(plutil -extract CFBundleShortVersionString raw "$app/Info.plist")
arch=$(lipo -archs "$app/MacOS/Rift")
name="Rift-$version-macOS-$arch.dmg"
clang -fobjc-arc -framework AppKit -framework QuartzCore scripts/installer-art.m -o dist/installer-art
dist/installer-art
dmgbuild -s scripts/dmg-settings.py Rift "dist/$name"
hdiutil verify "dist/$name"
# Packaging can change Finder metadata and invalidate the app signature.
mount=$(mktemp -d)
trap 'rmdir "$mount"' EXIT
hdiutil attach -nobrowse -readonly -mountpoint "$mount" "dist/$name" >/dev/null
trap 'hdiutil detach "$mount" && rmdir "$mount"' EXIT
test "$(readlink "$mount/Applications")" = /Applications
codesign --verify --deep --strict "$mount/Rift.app"
diff -qr dist/Rift.app "$mount/Rift.app"
(cd dist && shasum -a 256 "$name" > "$name.sha256")
echo "Built dist/$name"
