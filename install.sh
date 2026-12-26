#!/bin/sh
# Per-user installer for both a release archive and the source tree.
set -eu
cd "$(dirname "$0")"
case "${1:-}" in
    --source) build=yes ;;
    "") build=no ;;
    *) echo 'Usage: ./install.sh [--source]' >&2; exit 2 ;;
esac
if [ "$(id -u)" = 0 ]; then
    echo 'Run as your desktop user without sudo.' >&2
    exit 1
fi
binary=./mangoclips
if [ "$build" = yes ] || [ ! -x "$binary" ] || ! "$binary" --version >/dev/null 2>&1; then
    echo 'Building for this Linux system using Cargo.lock.'
    command -v cargo >/dev/null || { echo 'A current Rust toolchain is required to build from source.' >&2; exit 1; }
    cargo build --locked --release --target-dir target
    binary=./target/release/mangoclips
fi
"$binary" --version
dest="$HOME/.local/bin"
mkdir -p "$dest"
temp=$(mktemp "$dest/.mangoclips.XXXXXXXX")
trap 'rm -f -- "$temp"' EXIT
install -m755 "$binary" "$temp"
mv -fT "$temp" "$dest/mangoclips"
"$dest/mangoclips" register
printf 'Installed %s\n' "$dest/mangoclips"
for program in gpu-screen-recorder ffmpeg ffprobe sqlite3 xdg-open pactl notify-send; do
    command -v "$program" >/dev/null || printf 'Missing runtime tool: %s\n' "$program"
done
command -v zenity >/dev/null || command -v kdialog >/dev/null || echo 'Install Zenity or KDialog for file dialogs.'
echo 'Quit any older instance, then open MangoClips from your applications menu.'
