#!/usr/bin/env bash
# Package the release binary without changing the host or any Flatpak installation.
set -euo pipefail
cd "$(dirname "$0")/.."
[[ $(uname -m) == x86_64 ]]
bin=$PWD/target/release/clipforge
version=$("$bin" --version | cut -d' ' -f2)
name=ClipForge-$version-x86_64
mkdir -p dist
out=$PWD/dist/$name
stage=$(mktemp -d)
trap 'rm -rf -- "$stage"' EXIT
id=io.clipforge.ClipForge
case ${1:-} in
  appimage)
    runtime=${2:?Provide the verified AppImage type 2 runtime-x86_64}
    [[ $(od -An -tx1 -j8 -N3 "$runtime" | tr -d ' ') == 414902 ]]
    dir=$stage/AppDir
    install -Dm755 "$bin" "$dir/usr/bin/clipforge"
    install -Dm644 LICENSE "$dir/usr/share/licenses/clipforge/LICENSE"
    cp assets/clipforge-icon.png "$dir/clipforge.png"
    ln -s clipforge.png "$dir/.DirIcon"
    cp "packaging/$id.desktop" "$dir/"
    cat > "$dir/AppRun" <<'RUN'
#!/bin/sh
set -eu
export CLIPFORGE_APPIMAGE="${APPIMAGE:-}"
exec "$(dirname "$0")/usr/bin/clipforge" "$@"
RUN
    chmod +x "$dir/AppRun"
    mksquashfs "$dir" "$stage/image" -noappend -all-root -comp gzip -no-progress
    cat "$runtime" "$stage/image" > "$stage/$name.AppImage"
    chmod +x "$stage/$name.AppImage"
    [[ $("$stage/$name.AppImage" --appimage-extract-and-run --version) == "ClipForge $version" ]]
    mv "$stage/$name.AppImage" "$out.AppImage"
    ;;
  flatpak)
    dir=$stage/build
    install -Dm755 "$bin" "$dir/files/libexec/clipforge"
    install -Dm644 LICENSE "$dir/files/share/licenses/$id/LICENSE"
    icon=$id
    if [[ ${CLIPFORGE_GENERIC_ICON:-0} == 1 ]]; then
        icon=video-x-generic
    else
        install -Dm644 assets/clipforge-icon.png "$dir/files/share/icons/hicolor/256x256/apps/$id.png"
    fi
    mkdir -p "$dir/files/bin" "$dir/files/share/applications" "$dir/var"
    sed "s/^Icon=clipforge$/Icon=$icon/" "packaging/$id.desktop" > "$dir/files/share/applications/$id.desktop"
    cat > "$dir/metadata" <<META
[Application]
name=$id
runtime=org.gnome.Platform/x86_64/51
sdk=org.gnome.Sdk/x86_64/51
META
    # Export an explicit host launcher. Native process visibility and GPU
    # Screen Recorder must use the same host session and user as the game.
    cat > "$dir/files/bin/clipforge" <<'RUN'
#!/bin/sh
exec flatpak-spawn --host --env=CLIPFORGE_FLATPAK=1 --forward-fd=3 /proc/self/fd/3 "$@" 3</app/libexec/clipforge
RUN
    chmod +x "$dir/files/bin/clipforge"
    flatpak build-finish --command=clipforge --talk-name=org.freedesktop.Flatpak "$dir"
    flatpak build-export "$stage/repo" "$dir" stable
    flatpak build-bundle --runtime-repo=https://flathub.org/repo/flathub.flatpakrepo "$stage/repo" "$stage/$name.flatpak" "$id" stable
    ostree --repo="$stage/check" init --mode=archive-z2
    export TMPDIR="$stage"
    flatpak build-import-bundle "$stage/check" "$stage/$name.flatpak"
    ostree --repo="$stage/check" cat "app/$id/x86_64/stable" /files/libexec/clipforge | cmp "$bin" -
    mv "$stage/$name.flatpak" "$out.flatpak"
    ;;
  *) echo "Use portable.sh flatpak or portable.sh appimage /path/to/runtime-x86_64" >&2; exit 2 ;;
esac
