#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
clang -fobjc-arc -Wall -Wextra -Werror -Wno-unused-function \
    -framework AppKit -framework Security -framework QuartzCore tests/native.m -o "$work/native-test"
"$work/native-test" "$@"
