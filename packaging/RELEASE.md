## ClipForge for Linux

Save the last 60 seconds of gameplay with **F8**, or start and stop a longer recording with **Ctrl+F8**. Long recording includes microphone and system audio. Instant Replay starts automatically for detected games and can be disabled in Settings.

### Linux x86-64

Download **ClipForge-0.2.0-linux-x86_64.tar.gz** from Assets, extract it, and run `./install.sh` from the extracted directory without sudo. The binary requires glibc 2.43 or newer. The installer can build from source on older systems with a current Rust toolchain.

### Arch Linux

Download **clipforge-0.2.0-1-x86_64.pkg.tar.zst** from Assets and run:

```sh
sudo pacman -U ./clipforge-0.2.0-1-x86_64.pkg.tar.zst
```

Choose one installation method. Recording requires GPU Screen Recorder with replay IPC, a compatible hardware encoder and capture permissions. The library uses FFmpeg, SQLite and libmpv. Desktop integration varies by compositor. See the included README for requirements and settings.

To verify a package, download **SHA256SUMS** to the same folder and run `sha256sum --check --ignore-missing SHA256SUMS`.
