# ClipForge

Native Linux gaming clip recorder built with Rust and Iced. ClipForge is a local-first, open-source project with an English interface.

[Download ClipForge for Linux](https://github.com/Szymonnnx/ClipForge/releases/latest) · [Report an issue](https://github.com/Szymonnnx/ClipForge/issues)

## Linux release 0.2.0

| Download | Intended for |
| --- | --- |
| [Linux archive with installer](https://github.com/Szymonnnx/ClipForge/releases/download/v0.2.0/ClipForge-0.2.0-linux-x86_64.tar.gz) | Linux x86-64, with a Rust source fallback |
| [Arch Linux package](https://github.com/Szymonnnx/ClipForge/releases/download/v0.2.0/clipforge-0.2.0-1-x86_64.pkg.tar.zst) | Arch Linux and compatible systems |
| [SHA-256 checksums](https://github.com/Szymonnnx/ClipForge/releases/download/v0.2.0/SHA256SUMS) | Verify a downloaded file with `sha256sum --check --ignore-missing SHA256SUMS` |

The GitHub-generated source archives do not include a prebuilt executable. Choose a package from the release assets for a prebuilt version.

### Install for your account

Extract the release archive and run `./install.sh` inside the extracted folder without sudo. The installer uses `~/.local/bin/clipforge`, registers a menu entry and icon in your XDG data directory and preserves the existing configuration. Quit an older instance with **Settings → Quit ClipForge** before launching the new one. Check the version with `~/.local/bin/clipforge --version`.

The included binary targets x86-64 Linux with glibc 2.43 or newer. When it cannot run, the installer tries a local build from the included source with Cargo.lock. Use `./install.sh --source` to force a rebuild, including on other architectures. This needs a recent Rust toolchain, linker, development headers and either a populated Cargo cache or access to the crate registry. No system packages are installed by this script. Older distributions may also require a newer GPU Screen Recorder than their default repositories provide.

For Arch and compatible distributions, the separate `.pkg.tar.zst` can be installed with `sudo pacman -U ./clipforge-0.2.0-1-x86_64.pkg.tar.zst`. Use one installation method. If an old per-user menu entry still points to a development build, run `/usr/bin/clipforge register` as your normal user. The generated PKGBUILD and hashed local input files live in the archive's `arch/` directory. Run `./packaging/release.sh` from the source checkout to rebuild the archive and, where makepkg is present, the Arch package.

### Runtime requirements

| Feature | Programs and libraries |
| --- | --- |
| Desktop | Wayland or X11, libxkbcommon, XDG desktop utilities |
| Recording | Native `gpu-screen-recorder` on PATH with replay IPC, graphics drivers, hardware encoder and desktop capture permission. Developed against 6.2.3 |
| Library and playback | sqlite3, FFmpeg, ffprobe and libmpv.so.2 |
| File dialogs | Zenity or KDialog. The picker follows the desktop, then tries the other installed tool |
| Shortcuts and tray | Python 3, dbus-python, PyGObject, session bus and a compatible XDG portal or StatusNotifier host |
| Sound and notifications | PipeWire-Pulse or PulseAudio, pactl, pw-play or paplay, notify-send and a notification daemon |
| Optional tools | GIO for Trash, qdbus6 on Plasma Wayland, swaymsg on Sway, hyprctl on Hyprland, curl and openssl for Discord |

### New controls

- **Compact** switches to a small status panel, requests always-on-top and releases library previews. The compositor controls placement and stacking. **Expand** restores the previous window size. Long recording shows a running timer and microphone indicator.
- **Recording → Display** offers an active-display option. It samples focus when starting capture on Plasma Wayland, Sway, Hyprland or X11. Keep the game focused. Focus is a proxy for the game window and can point to another app while a launcher is loading. Capture stays fixed during the session. On desktops without a supported lookup, including GNOME Wayland with multiple monitors, use the manual monitor list or portal. An unresolved automatic choice stops startup with an error.
- **Recording → Audio** adjusts the recorder's own microphone and system capture streams on startup through pactl. The controls do not change desktop device volume. The first samples may precede the adjustment. Use the recording switches to exclude a source. Long recording explicitly includes both. If the audio server does not expose matching streams, custom levels may not apply.
- Save confirmation appears as an animated in-app card and a transient desktop notification with a video thumbnail when available. External notifications follow the desktop's styling, focus policies and Do Not Disturb settings. They may be hidden over full-screen games. Disable notifications in Settings to prevent previews appearing on the desktop.
- Hover over a clip for a silent loop of ten sampled frames. The editor reuses the same cache. Leaving the card cancels pending frame extraction between samples. **Gaming mode** suppresses hover animations during games and long recordings and requests low-power capture on AMD. The timer only subscribes while the window is open and there is activity.
- **Settings → Clip folder** shows local video size. Zero disables the storage target. Automatic cleanup is separately opt-in and off by default. After a successful capture, ClipForge can move older recordings to Trash, oldest first. Only captures tracked since this update and unchanged at their original path are eligible. Favorites, imports, edited exports and the latest capture stay. The limit is a soft target. Protected files count toward it and files in Trash keep using disk space until you empty it. Changing folders turns cleanup off.
- Session reports in the cache use NVIDIA process framebuffer snapshots when available. Missing readings are unknown, not zero. To compare gameplay performance, repeat the same game benchmark with automatic replay off and on, using identical game settings. Record frame times alongside performance.json after exiting the game.

### Verification

The 0.2.0 build passed formatting, compilation, Clippy with warnings denied and 38 automated tests. The Unix socket binding test could not run successfully in the restricted build environment. The offscreen tests cover compact mode and save notices using simulated data. The installer was exercised in a temporary home. Multi-monitor capture, volume routing, notifications over full-screen games, actual FPS and GPU memory still need live desktop tests.

## Recording and library overview

This version contains the native application shell, editable local preferences and the first GPU Screen Recorder integration. ClipForge can detect capture sources and hardware encoders, automatically start and stop Instant Replay around detected games, record long sessions on request, and report completed files. The local library indexes clips into SQLite, caches thumbnails, supports embedded playback, import, favorites, rename and confirmed deletion. Global shortcuts use the desktop portal with a command fallback. Game detection, local play time, Discord profile linking, game filters and optional background operation are now implemented.

The standard Recording view offers detected monitors with their resolutions, clip length and selectable system/microphone audio devices. Video format, frame rate, quality and separate tracks are available under Advanced, while desktop integration preferences are grouped under Advanced settings. Preference forms have a fixed save bar, and the main pages have a compact layout.

Default recording preferences are 1080p, 60 FPS, H.264, 60-second replay, system audio on and microphone off. ClipForge prefers the hardware H.264 encoder reported by the backend and selects its Vulkan Video variant when that is the supported hardware option. Automatic game-only Instant Replay is enabled by default for this requested workflow and can be disabled in Settings. Long recording and its microphone capture require an explicit start command.

## Build and run

On Linux, install a current stable Rust toolchain (Rust 1.88 or newer is required by Iced 0.14), a C linker and the development dependencies needed by Iced for the local display system. A Wayland or X11 desktop session is required to open the GUI.

If Rust is missing, install the distribution's Rust package yourself or use the official [Rust installation instructions](https://www.rust-lang.org/tools/install). Installation and the initial Cargo dependency download require network access.

On Arch Linux or CachyOS, the capture backend is available from the distribution repository:

```bash
sudo pacman -S --needed gpu-screen-recorder mpv ffmpeg sqlite
```

From the project directory, build and run the recommended optimized version:

```bash
cargo run --release
```

After it has been built, the executable can also be started directly:

```bash
./target/release/clipforge
```

For development, `cargo run` starts the debug build. The software renderer performs more work at lower compiler optimization levels, so use the release build to assess scrolling and responsiveness.

## Instant Replay and long recording

Home shows the detected game's local artwork (when available), its name and elapsed session time. The tracker checks processes every three seconds. When a game is detected, Instant Replay starts automatically on the selected display. When the game closes, Home shows **Nothing playing** and Instant Replay stops. There is no manual replay start outside a detected game. Automatic replay may be disabled in Settings. Choose the display and save recording preferences before launching a game. The desktop portal can require consent; ClipForge uses the documented session restoration option where supported.

- **F8** saves the configured rolling clip while a game is playing. The saved duration is limited by the actual buffer and current game session. Consecutive saves preserve the rolling buffer (`-restart-replay-on-save no` and the IPC override `restart-replay: false`).
- **Ctrl+F8** starts a long recording of the selected display, with the selected system audio and microphone mixed into one track. It continues when leaving a game and works on the desktop. Press the shortcut again to finalize and save it to the Library. The Home and sidebar show when the microphone is active.
- Short locally generated WAV sounds distinguish automatic replay, saved clips, long recording start and long recording completion. They can be disabled in Settings. Playback uses `pw-play` or `paplay` if available.

Long recording runs the same hardware encoder in GPU Screen Recorder replay mode with `-ro` and the documented `start-replay-recording` / `stop-replay-recording` IPC requests. This preserves the ability to save F8 clips during a long session without starting a second encoder. The long session explicitly captures both audio sources, so clips taken during it also include the microphone. F8 remains disabled when no game is detected, and clip duration is limited to the currently detected game. Switching into or out of long recording briefly restarts the encoder to apply the appropriate audio configuration. The backend confirms the output file before ClipForge reports it as saved. The default H.264 high-quality preset uses a target bitrate of 16 Mbps at 1080p/60 FPS. The replay stays in RAM with hardware encoding.

### Keyboard shortcuts

ClipForge requests global shortcut permission through the XDG GlobalShortcuts desktop portal. Accept F8 and Ctrl+F8 in the desktop dialog. Settings displays the resulting status and provides a button to retry. Local bindings work when ClipForge is focused if global registration is unavailable. The portal adapter uses the system Python D-Bus and GLib bindings. If the portal is unavailable, assign commands in your desktop keyboard shortcut settings. The **Copy save command** and **Copy long recording command** buttons in Settings copy commands using the running executable's absolute path. Assign F8 and Ctrl+F8 respectively. ClipForge can keep running in the background to receive them. Old F9 / `toggle` bindings do not start a microphone recording.

```bash
./target/release/clipforge doctor
./target/release/clipforge status
./target/release/clipforge save
./target/release/clipforge long-toggle
./target/release/clipforge stop
```

`doctor` reports the backend hardware devices and encoding options. `save` queues a game-only clip. `long-toggle` starts or stops the full recording; `stop` ends active capture and suppresses automatic replay until the next game. Recording diagnostics are written to `~/.cache/clipforge/recorder.log`. See the [GPU Screen Recorder manual](https://man.archlinux.org/man/gpu-screen-recorder/gpu-screen-recorder.1) for the documented recording and IPC options.

## Library and playback

Home shows up to three recent captures. Click a preview to open the editor. Closing the editor returns to the page you opened it from. Home checks file modification times and retains just three candidates for SQLite lookup, media probing and preview loading. A damaged or unfinished video among them can leave fewer than three cards. Opening the application in background mode skips this work until a window opens.

Open Library to index the configured clip folder. The first scan uses FFprobe for duration and FFmpeg for thumbnails, writes metadata and favorites to SQLite and caches thumbnail data on disk. Subsequent scans reuse the cache. Use search, sort, the game filter or Favorites only to locate clips. The library displays twelve clips per page and loads thumbnails only for the current page; thumbnails are released when leaving the library or opening the editor. Clicking the thumbnail or Edit opens an embedded libmpv preview with sound, pause, five-second seek, a timeline and trim controls. Expand video enlarges the video within the existing window. X returns to the editor from the large preview, or to the previous page from the editor. Open file launches the system media player. Manage allows rename and confirmed deletion. Import opens the desktop file chooser and copies the selected clip into the configured folder without overwriting an existing file.

A diagnostic scan can be run with:

    ./target/release/clipforge library-check

Ten existing clips were indexed with ten thumbnails in 1.80 seconds; the cached repeat completed in less than 0.01 seconds. A later scan detected twelve clips and twelve cached thumbnails. Embedded playback was tested by rendering a real FFmpeg-generated video frame through libmpv. Playback uses a software preview surface to remain compatible with Wayland and X11. Game metadata and filtering are now available.

## Clip editor

Select Edit or Open editor from the Library. The film opens in a dedicated view within the application. Expand video makes the video use the editing area while keeping playback controls available. X or Escape returns to the editor from the large preview, and closes the editor from its normal view. The window size stays the same.

The timeline shows ten frames distributed over the clip. Click or drag the filmstrip to seek, drag the large purple grips in the separate trim lane to select the range, or use Set start / Set end. Reset restores the full clip. Volume affects preview and exports that re-encode audio.

Timeline frames are generated with FFmpeg using individual seeks and cached in the XDG cache directory. Each filmstrip occupies about 563 KiB on disk. Subsequent openings reuse the cached frames while playback and editing remain available during generation.

- Fast export: copies the original streams, aligning the start to a preceding video keyframe. The resulting range may start earlier than selected. Original audio volume and original quality are preserved.
- Exact export: decodes to the requested start and re-encodes to H.264/AAC with a choice of high, balanced or smaller-file quality. Volume changes apply to the exported audio.

Save edits stores the trim range, volume, output name and encoding settings in SQLite. Reopen the original clip to continue editing. Ctrl+S is a shortcut for this action. Saved edits follow library renames and are removed with the clip.

Save clip renders a new MP4 in the original clip's folder and adds it to the Library. Export MP4 opens a folder picker to choose another output location. Both run FFmpeg asynchronously, publish a new, non-overwriting filename after encoding succeeds, and retain the original. Exact mode is the default for accurate cuts.

Tests use real synthetic video/audio to confirm keyframe selection, exact duration, applied audio volume, duplicate filename handling and preservation of the original. The embedded player test also verifies an absolute seek and the resulting position update. Filmstrip tests verify decoding distinct frames, cache reuse, timeline hit detection and time mapping. Saved edit tests verify reopening, rename and deletion.

## Games and profile

The game tracker monitors same-user processes every three seconds. Steam and Proton use local Steam app manifests (including secondary libraries) and process environment IDs. Lutris uses its per-game launch environment, while Heroic uses its launcher IDs and local library cache. Linux game desktop entries and explicitly registered executables provide additional detection. The tracker caches process identities, counts a game once regardless of its child processes, and flushes accumulated time to SQLite every minute, when detected games change, and on clean exit. These are local tracked hours from when ClipForge is running. Steam's historical play time is not imported. Unrecognized games can be added manually in Games to enable automatic replay; long recording remains available on the desktop. When several games are detected, the most recently detected one is assigned at replay-save time; Library → Manage allows correcting the assignment. Saved edited copies retain the original game association. Game filters and profile statistics use stored metadata.

Click the circular profile button in the upper-right corner to see statistics and optionally **Connect Discord**. The project uses public application ID `1584556406818869330`, OAuth2 authorization code with S256 PKCE, and the loopback redirect `http://127.0.0.1:43891/callback` registered in Discord Developer Portal. ClipForge requests the `identify` scope, receives the callback locally, and keeps only the returned profile metadata and cached avatar. No access tokens, refresh tokens, passwords or client secret are stored. Refresh profile reauthorizes to fetch current information. Disconnect clears the cached profile. The optional Rich Presence control communicates with the running Discord desktop client using its local IPC protocol and shares the detected game only while enabled. All game statistics remain local. The OAuth flow needs `curl`, `openssl` and a browser; no hosted server is required. See [Discord OAuth2](https://docs.discord.com/developers/topics/oauth2) and [Discord RPC](https://docs.discord.com/developers/topics/rpc).

The original profile artwork is `assets/clipforge-profile.png` and the smaller icon is used for desktop integration.

## Background and desktop integration

In Settings → Advanced settings, enable **Keep running in background** to close the window while retaining Instant Replay and game tracking. **Close to system tray** additionally registers a tray icon on compatible StatusNotifier desktops such as KDE; the icon opens the window. **Start at login** creates a per-user XDG autostart entry. These options are disabled by default. Launch ClipForge again to reopen the existing instance, or use `./target/release/clipforge open`. The **Quit ClipForge** button or `./target/release/clipforge quit` exits and shuts down active capture. On closing the window, the Iced daemon releases library thumbnails and the embedded player. The existing per-user desktop entry is installed with the ClipForge icon. The tray uses the existing Python D-Bus/GLib system bindings; unsupported desktops can use the command or application launcher.

## Performance

The release build now loads libmpv only while playback is open instead of linking it into every process. Playback uses mpv wakeup notifications rather than continuously polling a paused player, and software preview frames are limited to approximately 30 FPS. The Iced task executor uses four worker threads. The game detector caches process identities, refreshes launcher metadata every two minutes, and emits state changes instead of polling the GUI. Only twelve visible clip thumbnails are allocated at once.

Measured on the available execution environment with the existing eight cached clips: before this milestone, `library-check` had peak child RSS of 55.12 MiB and 0.094 s elapsed; after, 11.31 MiB and 0.026 s. This is a CLI indexing measurement, not GUI, desktop idle or recorder RAM. The linked shared library count reported by `ldd` fell from 208 to 5. The detector's initial process scan took 0.17 ms and ten cached scans averaged 0.05 ms each in the restricted execution environment. Real game FPS, GPU memory, background idle RSS and live Discord and tray behavior still need measurement in the normal desktop session.


Stopping a replay session writes the last session's sampled ClipForge and recorder RSS, ClipForge and recorder CPU usage in percent of one CPU core, and an NVIDIA total GPU memory snapshot if available to ~/.cache/clipforge/performance.json. The GPU figure covers the entire GPU, including the desktop and games. A real 11.65-second GTX 1060 replay session measured approximately 70.0 MiB peak sampled RSS for ClipForge, 210.7 MiB for GPU Screen Recorder, 12.6% average recorder CPU usage relative to one core, and 843 MiB total GPU VRAM in a snapshot. These are measurements of one session, excluding a controlled game FPS comparison.

Development checks:

```bash
cargo fmt --check
cargo check
cargo clippy --all-targets -- -D warnings
cargo test
```

The Unix socket binding test requires an ordinary user session with permission to bind a local Unix socket:

```bash
cargo test -- --ignored
```

The project includes the generated Cargo.lock for reproducible dependency resolution.

### Current verification status

Historical test on an earlier build. The installed GPU Screen Recorder 6.2.3 and its IPC command support were verified on CachyOS. The initial GUI was opened successfully by the user. The recording integration's optimized release build, `cargo fmt --check`, `cargo check`, `cargo clippy --all-targets -- -D warnings` and fifteen unit tests passed. One socket binding integration test requires a regular desktop session. KDE registered ClipForge’s global F8 and F9 bindings, and the user saved two more clips in the updated build. Individual audio device choices and interactive playback still require desktop verification.

The user started replay and saved multiple real MP4 files on the GTX 1060. The backend log confirms hardware H.264 Vulkan Video and approximately 60 FPS capture. FFprobe verified a complete replay as 60.52 seconds, 1728 × 1080 (the source aspect ratio is preserved), approximately 60 FPS, with an AAC audio stream and a size of 59.25 MB. This verifies replay capture and file creation. After the user stopped replay, the backend removed its IPC socket and finalized its audio encoder. Audio audibility, desktop shortcut behavior, cleanup when closing the entire GUI and game performance still need end-to-end testing.

The revised monitor selector was tested on a second display: the backend confirmed capture on the selected HDMI-A-1 output. Subsequent replay files saved three seconds apart during buffer fill were 39.45 and 42.30 seconds long, confirming that the buffer remains populated across saves.

The automatic replay and long recording milestone ran formatting, Cargo check, Clippy with warnings denied and 26 passing tests, covering mode selection, audio configuration and long recording IPC commands; one Unix-socket test is ignored in the sandbox. A GUI launch attempt could not connect to the desktop Wayland compositor, so live OAuth, tray, background capture and GUI visual verification remain pending.

## Configuration

Click **Save changes** in Recording or Settings to write preferences. The settings file is JSON and is replaced atomically. Invalid files produce a visible error; saving afterward explicitly replaces them with the current settings.

| Purpose | Location by default |
| --- | --- |
| Configuration | `~/.config/clipforge/config.json` |
| Library data | `~/.local/share/clipforge/` |
| Cache and recording log | `~/.cache/clipforge/` |
| Clip destination preference | `~/Videos/ClipForge/` |
| Private live control socket | `$XDG_RUNTIME_DIR/clipforge/` |

The first three paths honor absolute XDG base directory overrides. The clip destination is editable and must be an absolute path. Cache and clip directories are created when capture starts. The library stores clips.sqlite3 in the application data directory and thumbnails in the cache. When the runtime directory variable is missing, private control files use the application data directory.

## Architecture

- `src/main.rs` — desktop entry point.
- `src/app.rs`, `src/message.rs` — Iced application state and message-based navigation.
- `src/config.rs` — typed preferences, XDG paths, validation and atomic JSON persistence.
- `src/theme.rs`, `src/ui/` — theme, reusable UI components and individual pages.
- `src/recorder/` — capability detection, GPU Screen Recorder process lifecycle and Unix-socket IPC.
- `src/hotkeys.rs`, `src/global_shortcuts.py` — focused-window shortcuts and XDG desktop portal adapter.
- `src/library.rs` — indexed SQLite metadata, game assignments, play time and FFmpeg thumbnail cache.
- `src/games/` — cached process and launcher detection, local activity accounting.
- `src/discord/` — public-client OAuth2 PKCE profile and opt-in Discord IPC.
- `src/desktop.rs`, `src/tray.py` — desktop entry, autostart and tray integration.
- `src/player.rs` — native embedded libmpv video and audio playback and timeline position events.
- `src/editor.rs`, `src/ui/editor.rs` — expanded preview, trim controls and background MP4 export.
- `assets/icons/` — original vector icons embedded in the binary.

Iced 0.14 uses its native tiny-skia software renderer for the shell, with Wayland and X11 enabled. GPU Screen Recorder runs as an owned child process, with hardware encoding and its documented Unix-socket IPC. A separate controller thread polls process health only while a recording session exists and sends state changes to the GUI. Configuration writes and replay saving run away from the GUI thread. The private control directory is locked per running instance. On exit, the controller sends SIGINT to the owned recorder process and reaps it, with a bounded forced shutdown if required. The recorder also receives a parent-death signal on Linux.

Dependencies and API references:

- [Iced 0.14](https://docs.rs/iced/0.14.0/iced/) and [feature flags](https://docs.rs/crate/iced/0.14.0/features)
- [Serde](https://docs.rs/serde/latest/serde/) and [serde_json](https://docs.rs/serde_json/latest/serde_json/)
- [tempfile](https://docs.rs/tempfile/latest/tempfile/struct.NamedTempFile.html) for atomic config updates
- [tracing](https://docs.rs/tracing/latest/tracing/) and [tracing-subscriber](https://docs.rs/tracing-subscriber/latest/tracing_subscriber/fmt/)
- [GPU Screen Recorder documentation](https://git.dec05eba.com/gpu-screen-recorder/about/) and [Arch manual](https://man.archlinux.org/man/extra/gpu-screen-recorder/gpu-screen-recorder.1.en)

No account is required for recording, editing or game tracking. Optional Discord integration uses the official Discord API and local client. ClipForge has no own external server or telemetry.

Linux is the initial target. A Windows version is planned after the Linux workflow is complete. Its capture, audio, hotkey and background integration will need Windows-specific implementations.

See [ROADMAP.md](ROADMAP.md) for milestones.

## License

MIT. See [LICENSE](LICENSE).


### Library responsiveness

The library caches the filtered ordering and keeps preview handles for clips that remain visible across searches. Paging reuses the ordering. The preview loading status shares the favorites row to avoid shifting the list. Closing the window drops clip metadata and invalidates outstanding scans.

For desktop verification, test search and scrolling while previews load, then start a game and save twice five seconds apart after the buffer fills. Check both durations. Verify that exiting the game stops replay, and that Ctrl+F8 starts and stops long recording independently. The first second after game detection is excluded from save requests until a full second is available.

### Interface checks and measurements

Home and Library use a responsive grid. The game filter list is rebuilt when game statistics or library data change. Unchanged previews survive refreshes of the same page. The game tracker shares immutable statistics across ticks. Games displays play times with bars relative to the most played game.

Run `cargo test desktop_layouts_render_offscreen` to exercise the Iced software renderer with synthetic clips and no desktop session. Set `CLIPFORGE_TEST_RENDER_DIR` to an existing directory to save raw RGBA frames. The filenames include the dimensions. This checks layout and drawing, not compositor input or scroll latency.

A release build with eleven cached local clips produced these CLI results. Each median covers five process launches after one warm-up, including startup. RSS covers the command process, excluding separate SQLite and recorder processes.

| Command | Median elapsed | Median peak RSS |
| --- | ---: | ---: |
| `home-check` (3 previews) | 8.43 ms | 12.29 MiB |
| `library-check` (11 previews) | 8.97 ms | 12.29 MiB |
| `games-check` (no detected game) | 33.66 ms | 26.32 MiB |

Run each command with `./target/release/clipforge` as the executable. The cached process scan averaged 0.04 ms in this environment. GUI frame time, recording overhead and GPU memory require a desktop test with hardware access.
