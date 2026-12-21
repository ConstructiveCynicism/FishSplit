#!/usr/bin/env bash
# Prints the CHANGELOG.md section for a release, up to the next release's heading.
#
#   scripts/release-notes.sh v0.2.0 [CHANGELOG.md]
#
# A release's heading is a version or "unreleased" after any number of #, with or without a
# space ("### v0.2.0", "#v0.2.0", "## 0.2.0"); other headings are part of the notes. The section
# is the tag's if there is one, else "unreleased", else the topmost - so the notes are the
# changelog's words whether or not the heading was renamed before the tag. Exits 1, printing
# nothing, only when the file has no release heading at all.
set -euo pipefail
tag=${1:?usage: release-notes.sh <tag> [changelog]}
file=${2:-"$(dirname "$0")/../CHANGELOG.md"}

section() { # $1 = heading text to match, case-insensitively; "" = the first heading
    awk -v want="$(printf %s "$1" | tr '[:upper:]' '[:lower:]')" '
        { sub(/\r$/, "") }
        /^#+[ \t]*([vV]?[0-9]+\.[0-9]|[uU][nN][rR][eE][lL][eE][aA][sS][eE][dD][ \t]*$)/ {
            if (printing) exit
            name = $0; sub(/^#+[ \t]*/, "", name); sub(/[ \t]+$/, "", name)
            if (want == "" || tolower(name) == want) { printing = 1; found = 1 }
            next
        }
        printing { print }
        END { exit found ? 0 : 1 }
    ' "$file"
}

for heading in "$tag" "${tag#v}" unreleased ""; do
    if body=$(section "$heading"); then
        # Trim leading and trailing blank lines.
        printf '%s\n' "$body" | sed -e '/./,$!d' | sed -e ':a' -e '/^\n*$/{$d;N;ba' -e '}'
        exit 0
    fi
done
exit 1
