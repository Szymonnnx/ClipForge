#!/usr/bin/env bash
# Publish the successful manually built assets, without rebuilding or moving tags.
set -euo pipefail
repo=Szymonnnx/ClipForge
cd "$(dirname "$0")/.."
version=$(awk -F'"' '/^version = /{print $2;exit}' Cargo.toml)
tag=v$version
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
cd "$tmp"
read -r id sha < <(gh run list -R "$repo" -w linux.yml -b main -e workflow_dispatch -s success -L 1 --json databaseId,headSha --jq '.[] | [.databaseId,.headSha] | @tsv') || {
    echo 'No successful manual build found on main.' >&2; exit 1
}
[[ $id =~ ^[0-9]+$ && $sha =~ ^[0-9a-f]{40}$ ]]
echo "Build: https://github.com/$repo/actions/runs/$id"
if url=$(gh release view "$tag" -R "$repo" --json url --jq .url 2>/dev/null); then
    echo "Release already exists: $url"; exit 0
fi
tags=$(gh api "repos/$repo/git/matching-refs/tags/$tag" --jq '.[] | .ref')
args=(--target "$sha")
if grep -Fxq "refs/tags/$tag" <<< "$tags"; then
    old=$(gh api "repos/$repo/commits/$tag" --jq .sha)
    if [[ $old != "$sha" ]]; then
        diff=$(gh api "repos/$repo/compare/$old...$sha" --jq 'select(.status=="ahead") | [.files[].filename] | join(",")')
        [[ $diff == .github/workflows/linux.yml ]] || { echo "Tag $tag points to different sources. Stopping."; exit 1; }
    fi
    args=(--verify-tag)
fi
gh run download "$id" -R "$repo" -n linux-x86_64
test -s packaging/RELEASE.md
cd dist
base=MangoClips-$version
assets=("$base-linux-x86_64" "$base-linux-x86_64.tar.gz" "$base-x86_64.AppImage" "$base-x86_64.flatpak" "mangoclips-$version-1-x86_64.pkg.tar.zst")
for file in "${assets[@]}"; do test -s "$file"; done
sha256sum "${assets[@]/#/.\/}" | LC_ALL=C sort > ../expected
LC_ALL=C sort SHA256SUMS | diff -u ../expected -
echo 'All five files verified.'
gh release create "$tag" -R "$repo" "${args[@]}" --title "MangoClips $version for Linux" --notes-file ../packaging/RELEASE.md "${assets[@]}" SHA256SUMS
