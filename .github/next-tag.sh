#!/bin/bash
# Works out the tag of the next release: next-tag.sh beta|stable < existing tags, one per line.
# The version comes from Cargo.toml. Betas are counted: v0.1.0-beta.1, v0.1.0-beta.2 and so on.
set -euo pipefail
version=$(grep -m1 -oP '^version = "\K[0-9]+\.[0-9]+\.[0-9]+(?=")' Cargo.toml)
tags=$(cat)
if grep -qxF "v$version" <<< "$tags"; then
  echo "Version $version is already released. Raise the version in Cargo.toml first." >&2
  exit 1
fi
if [ "$1" = stable ]; then
  echo "v$version"
else
  last=$(sed -n "s/^v${version//./\\.}-beta\.\([0-9]\+\)$/\1/p" <<< "$tags" | sort -n | tail -1)
  echo "v$version-beta.$((${last:-0} + 1))"
fi
