#!/usr/bin/env bash
# Apply only the reviewed workflow fix and request a test build on main.
set -euo pipefail
cd "$(dirname "$0")/.."
repo=Szymonnnx/ClipForge
file=.github/workflows/linux.yml
endpoint="repos/$repo/contents/$file"
previous=a4dea4dea57b3d2091c0ae3beecc718974bc64f7df906ad005a687034a28287e
tmp=$(mktemp)
trap 'rm -f "$tmp"' EXIT
gh api "$endpoint?ref=main" --jq .content | base64 -d > "$tmp"
if ! cmp -s "$file" "$tmp"; then
    echo "$previous  $tmp" | sha256sum --check --status || {
        echo "Remote workflow has other edits. No changes made." >&2
        exit 1
    }
    gh api --method PUT "$endpoint" -f branch=main -f sha="$(git hash-object "$tmp")" \
      -f message="Preserve hard links when unpacking the Arch package" \
      -f content="$(base64 -w0 "$file")" --jq .commit.html_url
fi
gh workflow run linux.yml --repo "$repo" --ref main
echo "https://github.com/$repo/actions/workflows/linux.yml"
