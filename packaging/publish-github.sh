#!/usr/bin/env bash
# Publish the reviewed source snapshot and trigger the Linux packaging workflow.
set -euo pipefail
cd "$(dirname "$0")/.."
repo=Szymonnnx/ClipForge
remote="https://github.com/$repo.git"
version=$(awk -F'"' '/^version = /{print $2;exit}' Cargo.toml)
tag=v$version
archive="ClipForge-$version-linux-x86_64.tar.gz"
pkg="clipforge-$version-1-x86_64.pkg.tar.zst"
files=(Cargo.toml Cargo.lock README.md LICENSE ROADMAP.md install.sh src assets packaging .gitignore .github)
stage=$(mktemp -d)
trap 'rm -rf -- "$stage"' EXIT
(cd dist && sha256sum --check SHA256SUMS && grep -Fq "  ./$archive" SHA256SUMS && grep -Fq "  ./$pkg" SHA256SUMS)
tar -xzf "dist/$archive" -C "$stage"
unpacked="$stage/${archive%.tar.gz}"
for file in Cargo.toml Cargo.lock README.md src assets install.sh; do
    diff -qr "$unpacked/$file" "$file"
done
bsdtar -xOf "dist/$pkg" usr/bin/clipforge > "$stage/arch-bin"
cmp "$stage/arch-bin" "$unpacked/clipforge"
if [[ $("$unpacked/clipforge" --version) != "ClipForge $version" ]]; then exit 1; fi
if [[ -n $(find src assets packaging .github -type l -print -quit) ]]; then echo "Refusing symbolic links."; exit 1; fi
if grep -aFq "$HOME/" "$unpacked/clipforge"; then echo "Rebuild with packaging/release.sh to remove home paths."; exit 1; fi
mkdir "$stage/source"
cp -R "${files[@]}" "$stage/source/"
# Git stores files, not empty directories.
find "$stage/source" -depth -type d -empty -delete
if [[ ${1:-} == --check ]]; then
    echo "Verified $repo $tag locally. No upload."
    exit 0
fi
[[ $# == 0 ]] || exit 2
if ! command -v gh >/dev/null; then echo 'GitHub CLI required. On Arch install github-cli or use the GitHub release form.'; exit 1; fi
export GH_HOST=github.com
gh auth status --hostname github.com >/dev/null 2>&1 || gh auth login --hostname github.com --web --git-protocol https
info=$(gh api "repos/$repo" --jq '[.visibility,.permissions.push,.default_branch] | @tsv')
IFS=$'\t' read -r visibility push branch <<< "$info"
if [[ $visibility != public || $push != true || -z $branch ]]; then echo "Expected a public repository with push access. No changes made."; exit 1; fi
git_gh() {
    git -c credential.helper= -c 'credential.https://github.com.helper=!gh auth git-credential' "$@"
}
git_gh clone "$remote" "$stage/repo"
if [[ -n $(git_gh ls-remote --tags "$remote" "refs/tags/$tag") ]]; then
    echo "Tag $tag already exists. No release will be replaced."; exit 1
fi
work="$stage/repo"
if git -C "$work" rev-parse --verify HEAD >/dev/null 2>&1; then
    [[ $(git -C "$work" branch --show-current) == "$branch" ]] || exit 1
    previous=$(git -C "$work" tag --points-at HEAD --list v0.2.0)
    for file in "${files[@]}"; do
        if [[ -e "$work/$file" || -L "$work/$file" ]]; then
            [[ ! -L "$work/$file" ]] || exit 1
            if [[ $file == README.md ]] && [[ $(wc -l < "$work/$file") -le 2 ]] && grep -iqx '# ClipForge' "$work/$file"; then continue; fi
            if [[ $previous == v0.2.0 && $file != .github && $file != .gitignore ]]; then
                continue
            fi
            diff -qr "$work/$file" "$stage/source/$file" || { echo "Existing $file differs. Review before publishing."; exit 1; }
        fi
    done
fi
cp -R "$stage/source/." "$work/"
git -C "$work" add -- "${files[@]}"
if ! git -C "$work" diff --cached --quiet; then
    git -C "$work" -c user.name=Szymonnnx -c user.email=Szymonnnx@users.noreply.github.com commit -m "Release ClipForge $version for Linux"
fi
git -C "$work" tag "$tag"
git_gh -C "$work" push --atomic origin "HEAD:refs/heads/$branch" "refs/tags/$tag"
echo "Build and publication status: https://github.com/$repo/actions"
