#!/usr/bin/env sh

# Prints a hash of everything pkg/ is built from. build-pkg.sh stores it in pkg/source-hash, and
# CI compares it to notice when the committed pkg/ is out of date. (The .wasm files themselves
# can't be compared: their bytes depend on the platform they are built on.)

set -eu

cd "$(dirname "$0")/.."
{
  find src npm/cli npm/integrations -type f
  printf '%s\n' Cargo.toml Cargo.lock LICENSE README.md scripts/build-pkg.sh
} | LC_ALL=C sort | xargs shasum -a 256 | shasum -a 256 | cut -d ' ' -f 1
