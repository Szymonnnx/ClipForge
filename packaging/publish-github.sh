#!/usr/bin/env bash
# Publish the reviewed source snapshot and trigger the Linux packaging workflow.
set -euo pipefail
cd "$(dirname "$0")/.."
case ${1:-} in
    ""|--check|--preview) ;;
    *) echo "Usage: $0 [--check | --preview]" >&2; exit 2 ;;
esac
[[ $# -le 1 ]] || exit 2
repo=Szymonnnx/ClipForge
remote="https://github.com/$repo.git"
version=$(awk -F'"' '/^version = /{print $2;exit}' Cargo.toml)
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || exit 1
tag=v$version
archive="MangoClips-$version-linux-x86_64.tar.gz"
pkg="mangoclips-$version-1-x86_64.pkg.tar.zst"
workflow=.github/workflows/linux.yml
files=(Cargo.toml Cargo.lock README.md LICENSE ROADMAP.md install.sh src assets packaging .gitignore "$workflow")
stage=$(mktemp -d)
trap 'rm -rf -- "$stage"' EXIT
(cd dist && sha256sum --check SHA256SUMS && grep -Fq "  ./$archive" SHA256SUMS && grep -Fq "  ./$pkg" SHA256SUMS)
tar -xzf "dist/$archive" -C "$stage"
unpacked="$stage/${archive%.tar.gz}"
for file in Cargo.toml Cargo.lock README.md ROADMAP.md LICENSE src assets install.sh \
    packaging/{PKGBUILD.in,io.clipforge.ClipForge.desktop,portable.sh,release.sh}; do
    diff -qr "$unpacked/$file" "$file"
done
bsdtar -xOf "dist/$pkg" usr/bin/mangoclips > "$stage/arch-bin"
cmp "$stage/arch-bin" "$unpacked/mangoclips"
if [[ $("$unpacked/mangoclips" --version) != "MangoClips $version" ]]; then exit 1; fi
if [[ -n $(find src assets packaging .github -type l -print -quit) ]]; then echo "Refusing symbolic links."; exit 1; fi
if grep -aFq "$HOME/" "$unpacked/mangoclips"; then echo "Rebuild with packaging/release.sh to remove home paths."; exit 1; fi
mkdir "$stage/source"
cp --parents -R "${files[@]}" "$stage/source/"
# Git stores files, not empty directories.
find "$stage/source" -depth -type d -empty -delete
if [[ ${1:-} == --check ]]; then
    echo "Verified $repo $tag locally. No upload."
    exit 0
fi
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
work="$stage/repo"
if git -C "$work" show-ref --verify --quiet "refs/tags/$tag"; then
    echo "Tag $tag already exists. No release will be replaced."; exit 1
fi
if git -C "$work" rev-parse --verify HEAD >/dev/null 2>&1; then
    [[ $(git -C "$work" branch --show-current) == "$branch" ]] || exit 1
    # Match the checked-out project to a released baseline. Allow the known
    # workflow-only hard-link fix after that release, but no other source edits.
    previous=$(git -C "$work" tag --merged HEAD --sort=-version:refname |
        awk '/^v[0-9]+[.][0-9]+[.][0-9]+$/ {print; exit}')
    if [[ -n $previous ]]; then
        latest=$(printf '%s\n' "$previous" "$tag" | sort -V | tail -1)
        [[ $latest == "$tag" ]] || { echo "A newer release already exists."; exit 1; }
        manifest=$(git -C "$work" show "refs/tags/$previous:Cargo.toml")
        baseline=$(awk -F'"' '/^version = /{print $2;exit}' <<< "$manifest")
        [[ v$baseline == "$previous" ]] || { echo "Tag does not match Cargo.toml."; exit 1; }
        git -C "$work" diff --quiet "refs/tags/$previous" HEAD -- "${files[@]}" ":(exclude)$workflow" ||
            { echo "Source changes after $previous. Review before publishing."; exit 1; }
    fi
    for dir in .github src assets packaging; do
        if [[ -L "$work/$dir" ]] || { [[ -d "$work/$dir" ]] && [[ -n $(find "$work/$dir" -type l -print -quit) ]]; }; then
            echo "Unexpected symbolic link in $dir on $branch."; exit 1
        fi
    done
    for file in "${files[@]}"; do
        [[ ! -L "$work/$file" ]] || exit 1
        [[ -e "$work/$file" ]] || continue
        if [[ $file == "$workflow" ]]; then
            # Only replace the two known ClipForge workflows or an identical one.
            hash=$(sha256sum "$work/$file" | cut -d' ' -f1)
            case "$hash" in
                9f76eaf4967479928818d31c888ce37878e452f427a850e885aa5eb92f1fdc0b|a4dea4dea57b3d2091c0ae3beecc718974bc64f7df906ad005a687034a28287e) continue ;;
            esac
        elif [[ -n $previous && $file != .gitignore ]]; then
            continue
        elif [[ $file == README.md ]] && [[ $(wc -l < "$work/$file") -le 2 ]] && grep -iqEx '# (MangoClips|ClipForge)' "$work/$file"; then
            continue
        fi
        diff -qr "$work/$file" "$stage/source/$file" || { echo "Existing $file differs. Review before publishing."; exit 1; }
    done
fi
# Only the disposable clone is edited. Keep unrelated workflows and root files.
cp -R "$stage/source/." "$work/"
for icon in clipforge-icon.png clipforge-icon.rgba clipforge-profile.png; do
    if [[ -n ${previous:-} && -f "$work/assets/$icon" && ! -e "$stage/source/assets/$icon" ]]; then
        git -C "$work" rm --quiet -- "assets/$icon"
    fi
done
git -C "$work" add -- "${files[@]}"
git -C "$work" diff --cached --stat
if [[ ${1:-} == --preview ]]; then
    echo "Preview complete. No upload."
    exit 0
fi
if ! git -C "$work" diff --cached --quiet; then
    git -C "$work" -c user.name=Szymonnnx -c user.email=Szymonnnx@users.noreply.github.com commit -m "Release MangoClips $version for Linux"
fi
git -C "$work" tag "$tag"
git_gh -C "$work" push --atomic origin "HEAD:refs/heads/$branch" "refs/tags/$tag"
echo "Build and publication status: https://github.com/$repo/actions"
