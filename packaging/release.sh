#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
# Keep local account and source paths out of public release binaries.
export RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=$HOME=/build --remap-path-prefix=$PWD=/src/clipforge"
cargo build --release --locked --target-dir target
version=$(target/release/clipforge --version | cut -d' ' -f2)
name="ClipForge-$version-linux-$(uname -m)"
mkdir -p dist
stage=$(mktemp -d)
trap 'rm -rf -- "$stage"' EXIT
dir="$stage/$name"
mkdir -p "$dir/packaging"
cp -R Cargo.toml Cargo.lock src assets LICENSE README.md ROADMAP.md install.sh "$dir"
cp packaging/*.desktop packaging/PKGBUILD.in packaging/release.sh packaging/portable.sh "$dir/packaging/"
cp target/release/clipforge "$dir/"
if [ "$(uname -m)" = x86_64 ]; then
    mkdir "$dir/arch"
    cp packaging/*.desktop assets/clipforge-icon.png LICENSE "$dir/arch/"
    ln "$dir/clipforge" "$dir/arch/clipforge"
    (cd "$dir/arch"
     hashes=$(sha256sum clipforge io.clipforge.ClipForge.desktop clipforge-icon.png LICENSE | cut -d' ' -f1 | tr '\n' ' ')
     sed "s/@HASHES@/$hashes/" ../packaging/PKGBUILD.in > PKGBUILD)
fi
tar --owner=0 --group=0 --numeric-owner -C "$stage" -czf "dist/$name.tar.gz" "$name"
if command -v makepkg >/dev/null && [ -f "$dir/arch/PKGBUILD" ]; then
    export PKGDEST="$PWD/dist"
    (cd "$dir/arch" && makepkg --force --clean --noconfirm)
fi
install -m755 target/release/clipforge "dist/$name"
set -- "./$name" "./$name.tar.gz"
if command -v makepkg >/dev/null && [ -f "$dir/arch/PKGBUILD" ]; then
    set -- "$@" "./clipforge-$version-1-x86_64.pkg.tar.zst"
fi
if command -v flatpak >/dev/null && command -v ostree >/dev/null && [ "$(uname -m)" = x86_64 ]; then
    ./packaging/portable.sh flatpak
    set -- "$@" "./ClipForge-$version-x86_64.flatpak"
fi
(cd dist && sha256sum "$@" > SHA256SUMS)
