#!/usr/bin/env bash
# Prints the version from Build.props: the one place the version is written.
set -euo pipefail
cd "$(dirname "$0")/.."
version=$(sed -n 's:.*<Version>[ \t]*\(.*[^ \t]\)[ \t]*</Version>.*:\1:p' Build.props | tr -d '\r')
[ -n "$version" ] || { echo "Build.props has no <Version>" >&2; exit 1; }
echo "$version"
