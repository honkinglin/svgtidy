#!/usr/bin/env sh

# Prints the section of a version in CHANGELOG.md: ./scripts/release-notes.sh 0.1.6
# Fails if there is none, or if it is still marked as unreleased.

set -eu

cd "$(dirname "$0")/.."
awk -v version="$1" '
  $1 == "##" {
    found = ($2 == version && $0 !~ /unreleased/)
    if (found) any = 1
    next
  }
  found { print }
  END { exit !any }
' CHANGELOG.md || {
  echo "CHANGELOG.md has no released section for $1" >&2
  exit 1
}
