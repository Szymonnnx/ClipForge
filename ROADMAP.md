# ClipForge roadmap

Work proceeds one milestone at a time.

## Phase 1 — Foundation

- [x] Modular Rust project and Iced desktop shell.
- [x] Navigation and original dark theme with SVG icons.
- [x] Home, Library, Recording, Games and Settings pages.
- [x] Compact basic recording controls, advanced options on demand and a fixed save bar.
- [x] Local XDG configuration with safe defaults, validation, atomic writes and reset.
- [x] Config test cases for defaults, round-trip saves and invalid files.
- [x] Run Cargo formatting, checking, Clippy and tests.
- [ ] Verify the actual GUI on Wayland and X11.

The optimized release build, formatting, checking, Clippy and all four configuration tests pass. The user opened the initial GUI successfully. Verification of the revised layout and scrolling remains pending in the desktop session.

## Phase 2 — Recording

- [x] Detect the installed GPU Screen Recorder and query capabilities.
- [x] Manage the child process and replay state, using documented CLI options and IPC for saving.
- [x] Use reported hardware encoders (including Vulkan Video when supported), monitor/portal selection and default audio sources.
- [x] Show detected monitor names and resolutions in the main Recording view; explicitly keep the rolling replay buffer after each save.
- [x] Confirm completed clip files and optionally send a desktop notification.
- [x] Focused-window F8 and Ctrl+F8 shortcuts with user-configurable desktop CLI fallback.
- [x] Implement XDG GlobalShortcuts portal registration with the command fallback.
- [x] Verify the original KDE portal F8/F9 bindings.
- [ ] Verify the new Ctrl+F8 long recording shortcut on the desktop.
- [ ] Verify global shortcut activation while a game has focus and other desktop environments.
- [x] Detect selectable system/microphone audio sources and validate selections.
- [x] Automatically run Instant Replay only during detected games, with opt-out.
- [x] Long recording with explicit Ctrl+F8 start/stop, both audio sources, single hardware encoder and concurrent game-only F8 save.
- [x] Now playing Home card with local game icon, session timer and distinct recording sounds.
- [x] Test mode selection, capture CLI arguments, game-restricted replay saves and long recording IPC responses.
- [ ] Verify real automatic replay start/stop, long recordings, mixed microphone/system audio and sounds in the graphical session.
- [ ] Verify capture using individual devices in the desktop session.
- [x] Verify actual replay capture and a 60-second saved MP4 on the user's GTX 1060.
- [x] Verify normal replay stop and removal of the backend control socket.
- [ ] Verify audio audibility, desktop shortcut behavior and cleanup when closing the entire GUI on the user's desktop.

The initial recording implementation builds successfully with GPU Screen Recorder 6.2.3 installed. Fifteen tests pass; one socket binding integration test needs a regular desktop session. The user saved a full 60.52-second H.264 replay with an AAC audio stream using hardware Vulkan Video. The revised monitor selector successfully recorded HDMI-A-1, and clips saved three seconds apart during buffer fill were 39.45 and 42.30 seconds long, confirming that saves preserve the rolling buffer. The portal shortcut integration and audio device selector are implemented and await desktop verification.

## Phase 3 — Library

- [x] SQLite metadata index and import without overwriting existing files.
- [x] Cached asynchronous FFmpeg thumbnails.
- [x] Search, sorting, favorites filter, rename and confirmed deletion.
- [x] File location and external playback actions.
- [x] Embedded libmpv playback, pause, relative seek and volume.
- [ ] Verify interactive library actions and audio/video playback in the desktop session.
- [x] Game metadata, game filter, manual assignment and inheritance for saved edits.

## Phase 4 — Extended features

- [x] Expanded video preview within the application window and close button.
- [x] Playback timeline with cached filmstrip, large handles in a dedicated trim lane, volume and export quality.
- [x] Persistent non-destructive edits, save rendered clips to Library and export to a chosen folder.
- [x] Fast keyframe stream-copy and exact H.264/AAC MP4 export with non-overwriting output.
- [x] Verify absolute seek, export duration, audio volume and preservation of source files with generated media.
- [ ] Verify the interactive filmstrip, trim handles, large preview and save/export controls in a regular desktop session.
- [x] Steam/Proton process and manifest detection, Lutris/Heroic launch metadata, native desktop games and manual executable registration.
- [x] Local per-game time, game clip counts and profile panel.
- [x] Discord OAuth2 PKCE profile linking and opt-in Rich Presence IPC.
- [x] Iced background daemon, explicit exit and StatusNotifier tray adapter.
- [x] Desktop entry, original profile icon and per-user login integration.
- [ ] Verify actual Discord authorization, Rich Presence, game detection across the supported launchers, tray and ongoing recording after closing the window on the desktop.

## Phase 5 — Optimization and packaging

- [x] Record sampled application/backend RAM, backend CPU and an available NVIDIA global VRAM snapshot for each replay session.
- [x] Benchmark indexing of ten existing clips and cached thumbnail reuse.
- [x] Verify live RAM and CPU sampling and total GPU VRAM snapshot in one replay session.
- [x] Lazy libmpv loading, event-driven preview, bounded thumbnail loading and cached low-frequency game scanning.
- [x] Benchmark CLI library scanning: 55.12 MiB → 11.31 MiB peak child RSS on eight cached clips.
- [x] Cache library ordering and reuse visible previews. Add session artwork and recording controls to Home.
- [x] Test shortcut conflicts, local dispatch, game transitions and replay duration limits. Include ClipForge CPU in session reports.
- [x] Responsive clip grid, Home previews for up to three recent videos, shared game statistics and cached filters.
- [x] Offscreen rendering tests for six pages, including narrow Home and Library views. Verify thumbnail reuse and recent selection.
- [x] Record CLI benchmark results for home-check, library-check and games-check in README.
- [ ] Verify desktop scrolling, global shortcuts, two consecutive F8 saves and game exit during long recording.
- [ ] Measure game frame-time overhead, per-process VRAM and idle GUI/daemon resource use.
- Run end-to-end tests on NVIDIA, AMD and Intel systems with available hardware.
- [x] Per-user installer with a source fallback and binary Arch package with a generated PKGBUILD.
- [x] Native save notifications with thumbnails, in-app toast, compact controls and timer.
- [x] Active monitor lookup on X11, Plasma Wayland, Hyprland and Sway. Zenity and KDialog support.
- [x] Per-stream capture volume, on-demand hover previews, refreshed timeline, larger artwork and gaming mode.
- [x] NVIDIA per-process snapshot reporting when available.
- [ ] Verify on GNOME Wayland, Plasma, Sway, Hyprland and X11. Test installation on older glibc distributions and verify stream volume on PipeWire-Pulse.
- [ ] Explore signed builds targeting an older Linux baseline.
- [x] Opt-in folder targets and Trash-based retention for unchanged ClipForge captures.

## Later

Per-game profiles, automatic grouping, custom themes, optional clip sharing and self-hosted synchronization.

After completing the Linux application, port ClipForge to Windows using platform-specific recording, audio, shortcut and desktop integrations while sharing the configuration, library and GUI code where practical.

## 0.2.1 — First launch and distribution

- [x] Welcome screen with display, clip length, startup, background and audio choices. Delay recording services until settings are saved.
- [x] Preserve existing profiles and allow explicit review with `--setup`.
- [x] Build a standalone Linux binary and verify a local Flatpak host launcher through temporary import.
- [x] Add a GitHub Actions workflow for AppImage, Flatpak, native archive and Arch package.
- [ ] Verify the first GitHub Actions build and AppImage launch on different desktops.
- [ ] Test Flatpak launch, host integration and removal in a graphical session. Explore a sandboxed frontend with a separate native recording service.
