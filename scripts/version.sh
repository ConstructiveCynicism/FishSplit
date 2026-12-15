#!/usr/bin/env bash
# Prints the workspace version from Cargo.toml: the one place the version is written.
set -euo pipefail
cd "$(dirname "$0")/.."
version=$(sed -n '/^\[workspace\.package\]/,/^\[/s/^version *= *"\(.*\)"/\1/p' Cargo.toml)
[ -n "$version" ] || { echo "Cargo.toml has no [workspace.package] version" >&2; exit 1; }
echo "$version"
