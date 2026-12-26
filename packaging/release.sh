#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
# Keep local account and source paths out of public release binaries.
export RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=$HOME=/build --remap-path-prefix=$PWD=/src/clipforge"
cargo build --release --locked --target-dir target
version=$(target/release/mangoclips --version | cut -d' ' -f2)
name="MangoClips-$version-linux-$(uname -m)"
mkdir -p dist
stage=$(mktemp -d)
trap 'rm -rf -- "$stage"' EXIT
dir="$stage/$name"
mkdir -p "$dir/packaging"
cp -R Cargo.toml Cargo.lock src assets LICENSE README.md ROADMAP.md install.sh "$dir"
cp packaging/*.desktop packaging/PKGBUILD.in packaging/release.sh packaging/portable.sh "$dir/packaging/"
cp target/release/mangoclips "$dir/"
if [ "$(uname -m)" = x86_64 ]; then
    mkdir "$dir/arch"
    cp packaging/*.desktop assets/mangoclips-icon.png LICENSE "$dir/arch/"
    ln "$dir/mangoclips" "$dir/arch/mangoclips"
    (cd "$dir/arch"
     hashes=$(sha256sum mangoclips io.clipforge.ClipForge.desktop mangoclips-icon.png LICENSE | cut -d' ' -f1 | tr '\n' ' ')
     sed "s/@HASHES@/$hashes/" ../packaging/PKGBUILD.in > PKGBUILD)
fi
tar --owner=0 --group=0 --numeric-owner -C "$stage" -czf "dist/$name.tar.gz" "$name"
if command -v makepkg >/dev/null && [ -f "$dir/arch/PKGBUILD" ]; then
    export PKGDEST="$PWD/dist"
    (cd "$dir/arch" && makepkg --force --clean --noconfirm)
fi
install -m755 target/release/mangoclips "dist/$name"
set -- "./$name" "./$name.tar.gz"
if command -v makepkg >/dev/null && [ -f "$dir/arch/PKGBUILD" ]; then
    set -- "$@" "./mangoclips-$version-1-x86_64.pkg.tar.zst"
fi
if command -v flatpak >/dev/null && command -v ostree >/dev/null && [ "$(uname -m)" = x86_64 ]; then
    ./packaging/portable.sh flatpak
    set -- "$@" "./MangoClips-$version-x86_64.flatpak"
fi
(cd dist && sha256sum "$@" > SHA256SUMS)
