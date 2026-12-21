#!/usr/bin/env bash
# Builds the release executable for one platform and puts the file people download in dist/.
# CI and the release workflow both run this, so a test build and a release are made the same
# way.
#
#   scripts/package.sh windows-x64 | linux-x64 | macos-universal
#
# FISHSPLIT_VERSION, when set, is the version the build reports instead of Build.props'
# (CI sets it to "<version>-ci.<run>+<sha>").
set -euo pipefail
platform=${1:?usage: package.sh windows-x64|linux-x64|macos-universal}
cd "$(dirname "$0")/.."
bin=FishSplit
rm -rf dist && mkdir dist

case "$platform" in
    windows-x64)
        cargo build --release --locked
        cp "target/release/$bin.exe" "dist/$bin-$platform.exe"
        ;;
    linux-x64)
        cargo build --release --locked
        # tar keeps the executable bit; a bare download would lose it.
        tar -C target/release -czf "dist/$bin-$platform.tar.gz" "$bin"
        ;;
    macos-universal)
        for target in aarch64-apple-darwin x86_64-apple-darwin; do
            rustup target add "$target"
            cargo build --release --locked --target "$target"
        done
        mkdir -p target/universal
        lipo -create -output "target/universal/$bin" \
            "target/aarch64-apple-darwin/release/$bin" "target/x86_64-apple-darwin/release/$bin"
        tar -C target/universal -czf "dist/$bin-$platform.tar.gz" "$bin"
        ;;
    *)
        echo "unknown platform $platform" >&2
        exit 1
        ;;
esac

ls -l dist
