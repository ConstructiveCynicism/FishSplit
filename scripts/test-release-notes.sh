#!/usr/bin/env bash
# Checks release-notes.sh against a made-up changelog. CI runs this.
set -euo pipefail
here=$(dirname "$0")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

cat > "$tmp/full.md" <<'EOF'
### unreleased
- not out yet

### v0.2.0
- second
- still second

### 0.1.0
- first
EOF
printf '### Unreleased\n\n- only this\n\n' > "$tmp/unreleased.md"
printf 'no headings here\n' > "$tmp/none.md"
printf '#v0.3.0\n\nHello\n\n## Features\n- one\n\n### Notes\nlast\n\n#v0.2.0\nold\n' > "$tmp/loose.md"

fail=0
expect() { # description, expected, actual
    if [ "$2" != "$3" ]; then
        printf 'FAIL %s\n  expected: %q\n  actual:   %q\n' "$1" "$2" "$3"
        fail=1
    fi
}
expect "v-heading"            $'- second\n- still second' "$("$here/release-notes.sh" v0.2.0 "$tmp/full.md")"
expect "heading without v"    "- first"                   "$("$here/release-notes.sh" v0.1.0 "$tmp/full.md")"
expect "falls back to unreleased" "- not out yet"         "$("$here/release-notes.sh" v9.9.9 "$tmp/full.md")"
expect "unreleased, any case" "- only this"               "$("$here/release-notes.sh" v1.0.0 "$tmp/unreleased.md")"
expect "headings inside the notes" $'Hello\n\n## Features\n- one\n\n### Notes\nlast' "$("$here/release-notes.sh" v0.3.0 "$tmp/loose.md")"
expect "no space after the #" "old"                       "$("$here/release-notes.sh" v0.2.0 "$tmp/loose.md")"
if "$here/release-notes.sh" v1.0.0 "$tmp/none.md" > /dev/null; then
    echo "FAIL a changelog with no sections should exit 1"; fail=1
fi
[ "$fail" = 0 ] && echo "release-notes.sh: ok"
exit "$fail"
