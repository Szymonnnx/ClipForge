# MangoClips

Native Linux gaming clip recorder built with Rust and Iced. MangoClips is a local-first, open-source project with an English interface.

[Download MangoClips for Linux](https://github.com/Szymonnnx/ClipForge/releases/latest) · [Report an issue](https://github.com/Szymonnnx/ClipForge/issues)

![MangoClips Home with a game session and three recent clips](assets/screenshots/Home.png)

## MangoClips 0.5.0

This Linux build adds a zoomable timeline, a waveform, local two-track mixing, portrait export, adjustable voice recognition and configurable notifications. MangoClips is the new name for ClipForge. The executable is now `mangoclips`. Quit the old app completely before switching. Change manually assigned compositor shortcuts from `clipforge save` to `mangoclips save`.

For an existing ClipForge installation, the app continues using the original XDG folders and configured video location. It leaves files in place. New installations use the MangoClips folders listed below. The private control socket, desktop and Flatpak ID, portal identity, GitHub repository and Discord application ID stay compatible. The Discord developer dashboard controls the external application name and icon. Use [the square avatar](assets/mangoclips-profile.png) for that profile. Upgrade the previous executable manually for the rename.

### “Mango, clip that”

1. Choose a mic in **Recording → Microphone device**. The default system input works too. Voice detection is independent of the microphone track in recorded clips.
2. Open **Settings → Voice control → Train with mic**. Wait for the prompt. Say **Mango, clip that** three times in your usual gaming voice, pausing about one second between takes. No wake word before Mango is needed.
3. Choose **Test with mic** and say it once more. The live bars show recent microphone levels during training and testing. A test never saves a clip. Start with **Balanced**, use **Strict** for false triggers or try **Relaxed** for missed commands.
4. Enable **Listen while Instant Replay is active in a game** and choose **Save changes**. Start a detected game and wait for replay to be active. A green microphone indicator means the voice stream is open. A match requests the same save as F8. It never starts a recording.
5. Turn the switch off and save to disable listening. **Forget → Save changes** also removes the stored examples from the settings file.

![Example voice training session with simulated levels](assets/screenshots/Voice.png)

Voice control is opt-in. Training and testing are temporary microphone sessions and stop on leaving Settings, losing focus or timing out. Automatic listening pauses while Settings has focus and ends with the game or replay. It can run with the app in the background if background mode is enabled. The native voice worker uses [parec](https://man.archlinux.org/man/pacat.1) through PipeWire-Pulse or PulseAudio at 16 kHz mono. On Arch, `parec` is part of libpulse. If the device is unavailable, check the selected input and try **Test with mic**. F8 works independently.

The detector compares the sound of the phrase with three personal examples using cepstral features and dynamic time warping. It does not check the spelling of words. Train on the exact command in a quiet room. Speak it on its own with a brief pause afterwards. Background noise, another speaker, a different accent or similar phrases can cause misses or false saves. Matches have a three-second cooldown. No cloud speech service, extra model or saved audio samples are needed. Treat the derived voice patterns in your private JSON settings as sensitive. The normal recorder can independently include your microphone if you select that option or start a long recording.

### Other features

- **Library** supports selection across pages. Tick a checkbox or choose **Select page**, then copy files or change favorites together. Changing the search, filters or page in the sidebar clears selection. Choose **By game** or **By day** in the sort menu to group results within each page. Dates use local time.
- Use the copy icon for one file. File managers that support URI lists can paste videos using wl-copy on Wayland or xclip on X11. MangoClips copies text paths if the helper is unavailable.
- Drop local videos on **Library** on supported desktops. File drops depend on Iced window events and may be unavailable on Wayland. **Import** works independently. Files are staged in the destination directory and existing clips are never overwritten.
- **Settings → Reduce motion** disables entry transitions, hover playback and animated notices. Gaming mode pauses in-app motion during games and full recording. It keeps the short save overlay available and defers Home rescans until gameplay ends. Open Library to view new clips immediately.
- **Settings → Last recording session** shows average CPU, sampled peak RAM and available NVIDIA framebuffer snapshots from the last completed recording. Missing measurements appear as a dash.

![Library with selected clips and bulk actions](assets/screenshots/Library.png)

Both screenshots were rendered by the native UI with simulated game and clip data. The desktop layout test can reproduce them by setting `CLIPFORGE_TEST_RENDER_DIR` to an existing temporary directory before running `cargo test desktop_layouts_render_offscreen`. It writes raw RGBA frames with sizes in their filenames.

### Mango Overlay

![MangoClips save overlay with a sample game and a one-minute clip](assets/screenshots/Overlay.png)

Under **Settings → Mango Overlay**, choose a corner or system notifications. Use the main switch to silence all visual notices. You can also disable game detection and replay readiness alerts independently. Native panels come in three sizes and last 2, 3.2 or 5 seconds. Desktop notification servers may override the duration and layout. **Test overlay** uses the current selections with sample data, without starting capture. Choose **Save changes** to apply them to future clips.

- While MangoClips has focus, a save appears inside the window. While playing or running in the background, a small panel slides in and the mango icon pops into place. It shows the game or desktop, with the actual duration and a cached thumbnail when available. A newer save replaces the panel. **Reduce motion** keeps the panel still.
- The panel uses [Wayland layer shell](https://wayland.app/protocols/wlr-layer-shell-unstable-v1) or X11 with RandR and Shape. It requests no keyboard focus and sets an empty input area. It targets the selected monitor when it can match its name. Otherwise, Wayland chooses an output or X11 uses the primary or first monitor.
- If the native overlay is unavailable, MangoClips tries `notify-send`. A desktop may hide notifications over full-screen games. The native panel can appear in screen recordings and does not consult the desktop's Do Not Disturb setting. Select system notifications only to use desktop notification policies.
- Text and artwork are rendered once per panel. On Wayland, a stationary panel updates only the timer rows once both buffers have settled. On X11 the image stays on the server. No overlay connection or animation loop stays open between saves.

**Settings → Sounds** lets you preview, replace and reset four cues. Choose a mono or stereo PCM WAV file up to 2.5 seconds and 2 MiB. Keep it at the selected location. Missing or invalid files fall back to the original sound. Playback uses pw-play or paplay. Save changes to apply your selections.

### Replay profiles and updates

- **Settings → Check now** checks the latest stable GitHub release. Enable automatic checks to check at startup once per day after a successful response. Automatic checks are off by default. A newer release adds an **Update available** shortcut. The check requests public release metadata and sends no local clip or game data.
- **Install update** requires a click and a supported user-owned x86-64 executable (the per-user install, original portable filename or type 2 AppImage). MangoClips downloads over HTTPS, checks the file size and GitHub asset SHA-256 digest, and replaces the executable atomically. The digest relies on GitHub and the release publisher. No independent code-signing key is used. Quit and reopen to use the new build. Settings and videos stay in place. Packaged, source and unsupported installs link to the release. Use the same package format for upgrades. Existing 0.2.1 installations need one manual upgrade.
- **Games → Replay** sets duration and FPS by game. **Use defaults** removes the override. Save changes to apply them on the next replay session. Switching between games with different profiles restarts the replay buffer. Long recordings keep global settings. Proton detection can also match installed manifests from the Steam compatibility data directory.
- **Settings → Fetch missing Steam covers** is off by default. When enabled it requests missing header images for the active game from Steam using the numeric Steam app ID. Cached covers remain available offline. GitHub and Steam see normal connection information when contacted. Both optional features use curl. Direct updates also require sha256sum.
- **Watch** opens a newly saved clip from the in-app notice when it has been indexed. Gaming mode keeps hover previews off during play.

## First launch

Choose whether MangoClips starts at login, stays running when closed and buffers gameplay automatically. Pick a display, replay duration and audio sources. **Save & continue** writes the settings before game detection, global shortcuts or recording start. Closing the initial screen without saving leaves the previous configuration untouched. Existing profiles skip setup. Quit MangoClips completely, then launch it with `--setup` to review your settings.

The default replay holds 60 seconds. Press **F8** to save. The replay microphone defaults to off. **Ctrl+F8** starts or stops a separate full recording that includes the microphone and system audio.

## Linux packages · 0.5.0

Once 0.5.0 is published, choose one x86-64 asset from [GitHub Releases](https://github.com/Szymonnnx/ClipForge/releases). The source archives generated by GitHub require compilation. The release workflow targets Ubuntu 24.04 (glibc 2.39). Local builds on CachyOS require glibc 2.43. See the runtime requirements below, including native GPU Screen Recorder for capture.

| Asset | How to use it |
| --- | --- |
| `MangoClips-0.5.0-x86_64.AppImage` | Move to a permanent folder, allow execution in file properties and double-click. Use `--appimage-extract-and-run` if FUSE is unavailable. |
| `MangoClips-0.5.0-linux-x86_64` | Single executable. Allow execution, then run directly. |
| `mangoclips-0.5.0-1-x86_64.pkg.tar.zst` | Arch Linux package with dependency metadata. |
| `MangoClips-0.5.0-linux-x86_64.tar.gz` | Per-user installer with a source fallback. |
| `MangoClips-0.5.0-x86_64.flatpak` | Experimental host launcher. Read the permission details below. |
| `SHA256SUMS` | Verify with `sha256sum --check --ignore-missing SHA256SUMS` in the download folder. |

**Flatpak permission notice.** This launcher requests access to `org.freedesktop.Flatpak` and runs the bundled executable on the host using `flatpak-spawn --host`. It has the full privileges of your user account, including access to files and processes. It shares native configuration, capture tools and library paths. Install only if you trust the release and accept this access. It requires the GNOME 51 runtime on any desktop and the same host libraries as the native build. Install with `flatpak install --user ./MangoClips-0.5.0-x86_64.flatpak` and start with `flatpak run io.clipforge.ClipForge`. Disable login startup before uninstalling. User settings, clips and generated desktop entries can persist.

### Release builds

Run `./packaging/release.sh` for native assets. With Flatpak and OSTree available it also builds a bundle and verifies its binary through a temporary import. Use `CLIPFORGE_GENERIC_ICON=1` when sandboxed icon validation is unavailable. For AppImage install squashfs-tools on the build machine and run `./packaging/portable.sh appimage /path/to/verified/runtime-x86_64` with the official AppImage type 2 runtime. GitHub Actions verifies the runtime digest, tests the packaged executable and generates checksums. Manual workflow runs produce test artifacts. Pushing a matching version tag triggers publication. The local `./packaging/publish-github.sh --check` validates the native release without uploading. Use `./packaging/publish-github.sh --preview` to compare with the default branch in a temporary clone. Review the change summary. Running the script without arguments pushes the snapshot and tag together to Szymonnnx/ClipForge and requires GitHub permission to update workflows. It stops on an existing tag, newer release, unrecognized workflow or changes to the managed source since the last release. Other workflows stay in place. Check the [Linux release run](https://github.com/Szymonnnx/ClipForge/actions/workflows/linux.yml) for the AppImage and final release status.

### Install for your account

Extract the release archive and run `./install.sh` inside the extracted folder without sudo. The installer uses `~/.local/bin/mangoclips`, registers a menu entry and icon in your XDG data directory and preserves the existing configuration. Quit an older instance with **Settings → Quit MangoClips** before launching the new one. Check the version with `~/.local/bin/mangoclips --version`.

When it cannot run, the installer tries a local build from the included source with Cargo.lock. Use `./install.sh --source` to force a rebuild, including on other architectures. This needs a recent Rust toolchain, linker, development headers and either a populated Cargo cache or access to the crate registry. No system packages are installed by this script. Older distributions may also require a newer GPU Screen Recorder than their default repositories provide.

For Arch and compatible distributions, the separate `.pkg.tar.zst` can be installed with `sudo pacman -U ./mangoclips-0.5.0-1-x86_64.pkg.tar.zst`. Use one installation method. If an old per-user menu entry still points to a development build, run `/usr/bin/mangoclips register` as your normal user. The generated PKGBUILD and hashed local input files live in the archive's `arch/` directory. Run `./packaging/release.sh` from the source checkout to rebuild the archive and, where makepkg is present, the Arch package.

### Runtime requirements

| Feature | Programs and libraries |
| --- | --- |
| Desktop | Wayland or X11, libxkbcommon, XDG desktop utilities |
| Recording | Native `gpu-screen-recorder` on PATH with replay IPC, graphics drivers, hardware encoder and desktop capture permission. Developed against 6.2.3 |
| Library and playback | sqlite3, FFmpeg, ffprobe, GNU coreutils (timeout) and libmpv.so.2 |
| File dialogs | Zenity or KDialog. The picker follows the desktop, then tries the other installed tool |
| Shortcuts and tray | Python 3, dbus-python, PyGObject, session bus and a compatible XDG portal or StatusNotifier host |
| Sound and notifications | PipeWire-Pulse or PulseAudio, pactl, pw-play or paplay, notify-send and a notification daemon |
| Optional tools | GIO for Trash, qdbus6 on Plasma Wayland, swaymsg on Sway, hyprctl on Hyprland, curl and openssl for Discord |

### New controls

- **Compact** switches to a small status panel, requests always-on-top and releases library previews. The compositor controls placement and stacking. **Expand** restores the previous window size. Long recording shows a running timer and microphone indicator.
- **Recording → Display** offers an active-display option. It samples focus when starting capture on Plasma Wayland, Sway, Hyprland or X11. Keep the game focused. Focus is a proxy for the game window and can point to another app while a launcher is loading. Capture stays fixed during the session. On desktops without a supported lookup, including GNOME Wayland with multiple monitors, use the manual monitor list or portal. An unresolved automatic choice stops startup with an error.
- **Recording → Audio** adjusts the recorder's own microphone and system capture streams on startup through pactl. The controls do not change desktop device volume. The first samples may precede the adjustment. Use the recording switches to exclude a source. Long recording explicitly includes both. If the audio server does not expose matching streams, custom levels may not apply.
- Save confirmation appears in the active app or as the [Mango Overlay](#mango-overlay) outside it.
- Hover over a clip for a silent loop of ten sampled frames. The editor reuses the same cache. Leaving the card cancels pending frame extraction between samples. **Gaming mode** suppresses hover animations during games and long recordings and requests low-power capture on AMD. The timer only subscribes while the window is open and there is activity.
- **Settings → Clip folder** shows local video size. Zero disables the storage target. Automatic cleanup is separately opt-in and off by default. After a successful capture, MangoClips can move older recordings to Trash, oldest first. Only captures tracked since this update and unchanged at their original path are eligible. Favorites, imports, edited exports and the latest capture stay. The limit is a soft target. Protected files count toward it and files in Trash keep using disk space until you empty it. Changing folders turns cleanup off.
- Session reports in the cache use NVIDIA process framebuffer snapshots when available. Missing readings are unknown, not zero. To compare gameplay performance, repeat the same game benchmark with automatic replay off and on, using identical game settings. Record frame times alongside performance.json after exiting the game.

### Verification

Local release CLI measurements on a warm cache, alternating 0.2.1 and 0.3.0. Times include process startup and use the median of 31 launches after warmup. Peak RSS uses the median of nine Linux wait4 samples. The library held 11 clips and the Heroic store cache contained 149 entries.

| Command | Earlier wall time | New wall time | Earlier peak RSS | New peak RSS |
| --- | ---: | ---: | ---: | ---: |
| home-check | 6.69 ms | 3.95 ms | 6704 KiB | 6812 KiB |
| library-check | 6.67 ms | 3.99 ms | 6644 KiB | 6768 KiB |
| games-check | 31.20 ms | 10.33 ms | 27144 KiB | 9528 KiB |

These figures cover CLI work only. The game test includes catalog loading and eleven process scans with no active games. They do not measure recording performance or frame rate. The update tests use local fixtures. End-to-end downloads and GPU recording still require a connected desktop.

The 0.3.0 build passed formatting, compilation, Clippy with warnings denied and 52 automated tests. The Unix socket binding test could not run successfully in the restricted build environment. The offscreen tests cover first launch, compact mode and save notices using simulated data. The installer was exercised in a temporary home. Multi-monitor capture, volume routing, notifications over full-screen games, actual FPS and GPU memory still need live desktop tests.

## Recording and library overview

This version contains the native application shell, editable local preferences and the first GPU Screen Recorder integration. MangoClips can detect capture sources and hardware encoders, automatically start and stop Instant Replay around detected games, record long sessions on request, and report completed files. The local library indexes clips into SQLite, caches thumbnails, supports embedded playback, import, favorites, rename and confirmed deletion. Global shortcuts use the desktop portal with a command fallback. Game detection, local play time, Discord profile linking, game filters and optional background operation are now implemented.

The standard Recording view offers detected monitors with their resolutions, clip length and selectable system/microphone audio devices. Video format, frame rate, quality and separate tracks are available under Advanced, while desktop integration preferences are grouped under Advanced settings. Preference forms have a fixed save bar, and the main pages have a compact layout.

Default recording preferences are 1080p, 60 FPS, H.264, 60-second replay, system audio on and microphone off. MangoClips prefers the hardware H.264 encoder reported by the backend and selects its Vulkan Video variant when that is the supported hardware option. Automatic game-only Instant Replay is enabled by default for this requested workflow and can be disabled in Settings. Long recording and its microphone capture require an explicit start command.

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
./target/release/mangoclips
```

For development, `cargo run` starts the debug build. The software renderer performs more work at lower compiler optimization levels, so use the release build to assess scrolling and responsiveness.

## Instant Replay and long recording

Home shows the detected game's local artwork (when available), its name and elapsed session time. The tracker checks processes every three seconds. When a game is detected, Instant Replay starts automatically on the selected display. When the game closes, Home shows **Nothing playing** and Instant Replay stops. There is no manual replay start outside a detected game. Automatic replay may be disabled in Settings. Choose the display and save recording preferences before launching a game. The desktop portal can require consent; MangoClips uses the documented session restoration option where supported.

- **F8** saves the configured rolling clip while a game is playing. The saved duration is limited by the actual buffer and current game session. Consecutive saves preserve the rolling buffer (`-restart-replay-on-save no` and the IPC override `restart-replay: false`).
- **Ctrl+F8** starts a long recording of the selected display, with the selected system audio and microphone mixed into one track. It continues when leaving a game and works on the desktop. Press the shortcut again to finalize and save it to the Library. The Home and sidebar show when the microphone is active.
- Short locally generated WAV sounds distinguish automatic replay, saved clips, long recording start and long recording completion. They can be disabled in Settings. Playback uses `pw-play` or `paplay` if available.

Long recording runs the same hardware encoder in GPU Screen Recorder replay mode with `-ro` and the documented `start-replay-recording` / `stop-replay-recording` IPC requests. This preserves the ability to save F8 clips during a long session without starting a second encoder. The long session explicitly captures both audio sources, so clips taken during it also include the microphone. F8 remains disabled when no game is detected, and clip duration is limited to the currently detected game. Switching into or out of long recording briefly restarts the encoder to apply the appropriate audio configuration. The backend confirms the output file before MangoClips reports it as saved. The default H.264 high-quality preset uses a target bitrate of 16 Mbps at 1080p/60 FPS. The replay stays in RAM with hardware encoding.

### Keyboard shortcuts

MangoClips requests global shortcut permission through the XDG GlobalShortcuts desktop portal. Accept F8 and Ctrl+F8 in the desktop dialog. Settings displays the resulting status and provides a button to retry. Local bindings work when MangoClips is focused if global registration is unavailable. The portal adapter uses the system Python D-Bus and GLib bindings. If the portal is unavailable, assign commands in your desktop keyboard shortcut settings. The **Copy save command** and **Copy long recording command** buttons in Settings copy commands using the running executable's absolute path. Assign F8 and Ctrl+F8 respectively. MangoClips can keep running in the background to receive them. Old F9 / `toggle` bindings do not start a microphone recording.

```bash
./target/release/mangoclips doctor
./target/release/mangoclips status
./target/release/mangoclips save
./target/release/mangoclips long-toggle
./target/release/mangoclips stop
```

`doctor` reports the backend hardware devices and encoding options. `save` queues a game-only clip. `long-toggle` starts or stops the full recording; `stop` ends active capture and suppresses automatic replay until the next game. Recording diagnostics are written to `~/.cache/mangoclips/recorder.log`. See the [GPU Screen Recorder manual](https://man.archlinux.org/man/gpu-screen-recorder/gpu-screen-recorder.1) for the documented recording and IPC options.

## Library and playback

Home shows up to three recent captures. Click a preview to open the editor. Closing the editor returns to the page you opened it from. Home checks file modification times and retains just three candidates for SQLite lookup, media probing and preview loading. A damaged or unfinished video among them can leave fewer than three cards. Opening the application in background mode skips this work until a window opens.

Open Library to index the configured clip folder. The first scan uses FFprobe for duration and FFmpeg for thumbnails, writes metadata and favorites to SQLite and caches thumbnail data on disk. Subsequent scans reuse the cache. Use search, sort, the game filter or Favorites only to locate clips. The library displays twelve clips per page and loads thumbnails only for the current page; thumbnails are released when leaving the library or opening the editor. Clicking the thumbnail or Edit opens an embedded libmpv preview with sound, pause, five-second seek, a timeline and trim controls. Expand video enlarges the video within the existing window. X returns to the editor from the large preview, or to the previous page from the editor. Open file launches the system media player. Manage allows rename and confirmed deletion. Import opens the desktop file chooser and copies the selected clip into the configured folder without overwriting an existing file.

A diagnostic scan can be run with:

    ./target/release/mangoclips library-check

Ten existing clips were indexed with ten thumbnails in 1.80 seconds; the cached repeat completed in less than 0.01 seconds. A later scan detected twelve clips and twelve cached thumbnails. Embedded playback was tested by rendering a real FFmpeg-generated video frame through libmpv. Playback uses a software preview surface to remain compatible with Wayland and X11. Game metadata and filtering are now available.

## Clip editor

Select Edit or Open editor from the Library. The film opens in a dedicated view within the application. **Expand** makes the video use the editing area while keeping playback controls available. X or Escape returns to the editor from the large preview, and closes the editor from its normal view. The window size stays the same.

![Editor showing a trim selection, waveform and zoom controls](assets/screenshots/Editor.png)

The timeline shows ten frames across the visible interval. Use **+** and **−** to zoom around the playhead from 1× to 16×. The arrows move through the clip. Click the zoom value to see the entire clip again. An audio waveform appears below the frames when audio is available. The analysis reads mono samples in the background, stores 4,096 peaks and a track count in the local cache, and stops when the editor closes. Click or drag the filmstrip to seek, drag the large amber grips in the separate trim lane to select the range, or use Set start / Set end. Reset restores the full clip. Volume affects preview and exports that re-encode audio.

Timeline frames are generated with FFmpeg using individual seeks and cached in the XDG cache directory. Each filmstrip occupies about 563 KiB on disk. Subsequent openings reuse the cached frames while playback and editing remain available during generation.

- Fast export: copies the original streams, aligning the start to a preceding video keyframe. The resulting range may start earlier than selected. Original audio volume and original quality are preserved.
- Exact export: decodes to the requested start and re-encodes to H.264/AAC with a choice of high, balanced or smaller-file quality. Volume changes apply to the exported audio.

**Mix & export** switches between the timeline and export settings. **9:16 · Center crop** previews the middle of the shot and exports a 1080 × 1920 MP4. **Mix both tracks** is available for clips with exactly two audio streams. The sliders assume system sound on track 1 and microphone on track 2, which is the order used in separate-track replays. Imported files can use another order. Release a slider to hear the new mix. Mixing exports one limited audio track. Leave mixing off to preserve separate tracks. The waveform represents the original sound. A combined recording only has master volume. A crop, mix or volume change selects Exact mode.

![Two-track export and vertical preview](assets/screenshots/Portrait.png)

Use **Undo** or **Ctrl+Z** to step back through up to 64 adjustments during editing. Each slider drag is one step. **Save edits** stores the trim range, volume, mix, framing, output name and encoding settings in SQLite. Reopen the original clip to continue editing. Ctrl+S is a shortcut for this action. Saved edits follow library renames and are removed with the clip.

Save clip renders a new MP4 in the original clip's folder and adds it to the Library. Export MP4 opens a folder picker to choose another output location. Both run FFmpeg asynchronously, publish a new, non-overwriting filename after encoding succeeds, and retain the original. Exact mode is the default for accurate cuts.

Tests use real synthetic video/audio to confirm keyframe selection, exact duration, applied audio volume, duplicate filename handling and preservation of the original. The embedded player test also verifies an absolute seek and the resulting position update. Filmstrip tests verify decoding distinct frames, cache reuse, timeline hit detection and time mapping. Saved edit tests verify reopening, rename and deletion.

## Games and profile

The game tracker monitors same-user processes every three seconds. Steam and Proton use local Steam app manifests (including secondary libraries) and process environment IDs. Lutris uses its per-game launch environment, while Heroic uses its launcher IDs and local library cache. Linux game desktop entries and explicitly registered executables provide additional detection. The tracker caches process identities, counts a game once regardless of its child processes, and flushes accumulated time to SQLite every minute, when detected games change, and on clean exit. These are local tracked hours from when MangoClips is running. Steam's historical play time is not imported. Unrecognized games can be added manually in Games to enable automatic replay; long recording remains available on the desktop. When several games are detected, the most recently detected one is assigned at replay-save time; Library → Manage allows correcting the assignment. Saved edited copies retain the original game association. Game filters and profile statistics use stored metadata.

Click the circular profile button in the upper-right corner to see statistics and optionally **Connect Discord**. The project uses public application ID `1584556406818869330`, OAuth2 authorization code with S256 PKCE, and the loopback redirect `http://127.0.0.1:43891/callback` registered in Discord Developer Portal. MangoClips requests the `identify` scope, receives the callback locally, and keeps only the returned profile metadata and cached avatar. No access tokens, refresh tokens, passwords or client secret are stored. Refresh profile reauthorizes to fetch current information. Disconnect clears the cached profile. The optional Rich Presence control communicates with the running Discord desktop client using its local IPC protocol and shares the detected game only while enabled. All game statistics remain local. The OAuth flow needs `curl`, `openssl` and a browser; no hosted server is required. See [Discord OAuth2](https://docs.discord.com/developers/topics/oauth2) and [Discord RPC](https://docs.discord.com/developers/topics/rpc).

The original profile artwork is `assets/mangoclips-profile.png` and the smaller icon is used for desktop integration.

## Background and desktop integration

In Settings → Advanced settings, enable **Keep running in background** to close the window while retaining Instant Replay and game tracking. **Close to system tray** additionally registers a tray icon on compatible StatusNotifier desktops such as KDE; the icon opens the window. **Start at login** creates a per-user XDG autostart entry. These options are disabled by default. Launch MangoClips again to reopen the existing instance, or use `./target/release/mangoclips open`. The **Quit MangoClips** button or `./target/release/mangoclips quit` exits and shuts down active capture. On closing the window, the Iced daemon releases library thumbnails and the embedded player. The existing per-user desktop entry is installed with the MangoClips icon. The tray uses the existing Python D-Bus/GLib system bindings; unsupported desktops can use the command or application launcher.

## Performance

The release build now loads libmpv only while playback is open instead of linking it into every process. Playback uses mpv wakeup notifications rather than continuously polling a paused player, and software preview frames are limited to approximately 30 FPS. The Iced task executor uses four worker threads. The game detector caches process identities, refreshes launcher metadata every two minutes, and emits state changes instead of polling the GUI. Only twelve visible clip thumbnails are allocated at once.

Measured on the available execution environment with the existing eight cached clips: before this milestone, `library-check` had peak child RSS of 55.12 MiB and 0.094 s elapsed; after, 11.31 MiB and 0.026 s. This is a CLI indexing measurement, not GUI, desktop idle or recorder RAM. The linked shared library count reported by `ldd` fell from 208 to 5. The detector's initial process scan took 0.17 ms and ten cached scans averaged 0.05 ms each in the restricted execution environment. Real game FPS, GPU memory, background idle RSS and live Discord and tray behavior still need measurement in the normal desktop session.


Stopping a replay session writes the last session's sampled MangoClips and recorder RSS, MangoClips and recorder CPU usage in percent of one CPU core, and an NVIDIA total GPU memory snapshot if available to ~/.cache/mangoclips/performance.json. The GPU figure covers the entire GPU, including the desktop and games. A real 11.65-second GTX 1060 replay session measured approximately 70.0 MiB peak sampled RSS for MangoClips, 210.7 MiB for GPU Screen Recorder, 12.6% average recorder CPU usage relative to one core, and 843 MiB total GPU VRAM in a snapshot. These are measurements of one session, excluding a controlled game FPS comparison.

### Embedded playback memory

A local release benchmark played a three-second 1920 × 1080 H.264 file at 60 FPS. The software preview produced 90 frames at 960 × 540 in every trial. Each figure is the median of three fresh test processes on Linux. Peak RSS uses VmHWM. The second sample uses VmRSS after dropping the frame, receiver and player. This isolated test excludes the GUI, game, recorder, desktop compositor and VRAM.

| Playback process | Earlier baseline | Prior optimized build |
| --- | ---: | ---: |
| Peak RSS | 192.6 MiB | 124.5 MiB |
| RSS after closing playback | 140.8 MiB | 33.2 MiB |

For **0.5.0**, the same three-run test produced 90 frames per run, median peak RSS of **125.4 MiB** and median after-close RSS of **48.8 MiB** (range 48.8–49.1 MiB). The earlier optimized build varied from 28.9 to 46.9 MiB after closing. These samples show no reduction in playback RSS in this release. The preview uses two decoder threads, bounded local read-ahead and a pool of up to two spare frame buffers. A frame returns to the pool only after the last Iced reference is gone. Filmstrip frames share one allocation. Closing the editor cancels pending frame extraction between samples. On glibc the app requests unused pages back after playback and when closing the window to the background.

To reproduce the current measurement, run this from the source directory with FFmpeg and libmpv installed.

```bash
fixture=$(mktemp --suffix=.mp4)
ffmpeg -v error -y -f lavfi -i testsrc2=size=1920x1080:rate=60 -t 3 -c:v libx264 -preset veryfast -threads 4 -pix_fmt yuv420p "$fixture"
for n in 1 2 3; do
    CLIPFORGE_BENCH_VIDEO="$fixture" cargo test --release --locked playback_resources -- --ignored --nocapture
done
rm -- "$fixture"
```

### Voice verification

The automated suite exercises training, command testing, cooldown, cancellation, source filtering and replay eligibility without opening a microphone. The optional speech test uses external test data. Point `MANGOCLIPS_VOICE_FIXTURES` at a directory of numbered mono signed 16-bit little-endian 16 kHz PCM files, each including 0.5 seconds of leading silence and 0.75 seconds of trailing silence. Run `cargo test speech_fixtures -- --ignored --nocapture`. The reference run used synthetic eSpeak NG speech in US English.

| Files | Content |
| --- | --- |
| 0–2 | Training phrase at 170, 165 and 156 words per minute |
| 3–5, 14, 17 | Same phrase at 179, 142, 198, 155 and 175 words per minute. File 14 uses pitch 60 |
| 6–12 | Mango / Clip that / Mango play that / I got the point / Turn off the light / Oh my god / Hello everyone |
| 13 | Same phrase in a different English accent, diagnostic only |
| 15–16 | Mango stop recording / Hey where are you |

On the synthetic tuning set, all three sensitivity levels matched five same-voice commands and rejected nine negative phrases, including “Mango play that”. All missed the alternate accent. These controlled checks do not predict real microphone accuracy in a game.

### Development checks

```bash
cargo fmt --check
cargo check
cargo clippy --all-targets -- -D warnings
cargo test
```

The Unix socket binding test requires a session with permission to bind a local Unix socket.

```bash
cargo test cannot_remove_an_active_socket -- --ignored
```

The project includes the generated Cargo.lock for reproducible dependency resolution.

### Current verification status

Historical test on an earlier build. The installed GPU Screen Recorder 6.2.3 and its IPC command support were verified on CachyOS. The initial GUI was opened successfully by the user. The recording integration's optimized release build, `cargo fmt --check`, `cargo check`, `cargo clippy --all-targets -- -D warnings` and fifteen unit tests passed. One socket binding integration test requires a regular desktop session. KDE registered MangoClips’s global F8 and F9 bindings, and the user saved two more clips in the updated build. Individual audio device choices and interactive playback still require desktop verification.

The user started replay and saved multiple real MP4 files on the GTX 1060. The backend log confirms hardware H.264 Vulkan Video and approximately 60 FPS capture. FFprobe verified a complete replay as 60.52 seconds, 1728 × 1080 (the source aspect ratio is preserved), approximately 60 FPS, with an AAC audio stream and a size of 59.25 MB. This verifies replay capture and file creation. After the user stopped replay, the backend removed its IPC socket and finalized its audio encoder. Audio audibility, desktop shortcut behavior, cleanup when closing the entire GUI and game performance still need end-to-end testing.

The revised monitor selector was tested on a second display: the backend confirmed capture on the selected HDMI-A-1 output. Subsequent replay files saved three seconds apart during buffer fill were 39.45 and 42.30 seconds long, confirming that the buffer remains populated across saves.

The automatic replay and long recording milestone ran formatting, Cargo check, Clippy with warnings denied and 26 passing tests, covering mode selection, audio configuration and long recording IPC commands; one Unix-socket test is ignored in the sandbox. A GUI launch attempt could not connect to the desktop Wayland compositor, so live OAuth, tray, background capture and GUI visual verification remain pending.

## Configuration

Click **Save changes** in Recording or Settings to write preferences. The settings file is JSON and is replaced atomically. Invalid files produce a visible error; saving afterward explicitly replaces them with the current settings.

| Purpose | Location by default |
| --- | --- |
| Configuration | `~/.config/mangoclips/config.json` |
| Library data | `~/.local/share/mangoclips/` |
| Cache and recording log | `~/.cache/mangoclips/` |
| Clip destination preference | `~/Videos/MangoClips/` |
| Private live control socket | `$XDG_RUNTIME_DIR/clipforge/` |

The first three paths honor absolute XDG base directory overrides. The clip destination is editable and must be an absolute path. Cache and clip directories are created when capture starts. The library stores clips.sqlite3 in the application data directory and thumbnails in the cache. When the runtime directory variable is missing, private control files use the application data directory.

## Architecture

- `src/main.rs` — desktop entry point.
- `src/app.rs`, `src/message.rs` — Iced application state and message-based navigation.
- `src/config.rs` — typed preferences, XDG paths, validation and atomic JSON persistence.
- `src/theme.rs`, `src/ui/` — theme, reusable UI components and individual pages.
- `src/recorder/` — capability detection, GPU Screen Recorder process lifecycle and Unix-socket IPC.
- `src/voice/` — optional microphone worker, local phrase training, matching and cancellation.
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

No account is required for recording, editing or game tracking. Optional Discord integration uses the official Discord API and local client. MangoClips has no own external server or telemetry.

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

Run each command with `./target/release/mangoclips` as the executable. The cached process scan averaged 0.04 ms in this environment. GUI frame time, recording overhead and GPU memory require a desktop test with hardware access.
