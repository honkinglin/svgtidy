#!/usr/bin/env bash
# Builds the command line program for a target and packs it into dist/, for the GitHub releases:
#
#     ./scripts/package-binary.sh x86_64-unknown-linux-musl
#
# The names have no version, so that links to the latest release stay the same. `cargo binstall`
# finds them, too.
set -euo pipefail
cd "$(dirname "$0")/.."

target="$1"
name="svgtidy-$target"

# Smaller files; cargo install and the WASM build don't need this.
export CARGO_PROFILE_RELEASE_LTO=true CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1 CARGO_PROFILE_RELEASE_STRIP=true
cargo build --locked --release --target "$target" --bin svgtidy

mkdir -p dist
staging="$(mktemp -d)"
trap 'rm -rf "$staging"' EXIT
mkdir "$staging/$name"
cp README.md LICENSE CHANGELOG.md "$staging/$name/"

case "$target" in
*windows*)
    cp "target/$target/release/svgtidy.exe" "$staging/$name/"
    # GitHub's Windows runners have 7-Zip, but not zip.
    (cd "$staging" && 7z a -bso0 "$name.zip" "$name")
    mv "$staging/$name.zip" dist/
    ;;
*)
    cp "target/$target/release/svgtidy" "$staging/$name/"
    tar -czf "dist/$name.tar.gz" -C "$staging" "$name"
    ;;
esac
ls -l dist
