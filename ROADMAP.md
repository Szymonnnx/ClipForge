# MangoClips roadmap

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
- [x] Test shortcut conflicts, local dispatch, game transitions and replay duration limits. Include MangoClips CPU in session reports.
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
- [x] Opt-in folder targets and Trash-based retention for unchanged MangoClips captures.

## Later

Per-game profiles, automatic grouping, custom themes, optional clip sharing and self-hosted synchronization.

After completing the Linux application, port MangoClips to Windows using platform-specific recording, audio, shortcut and desktop integrations while sharing the configuration, library and GUI code where practical.

## 0.2.1 — First launch and distribution

- [x] Welcome screen with display, clip length, startup, background and audio choices. Delay recording services until settings are saved.
- [x] Preserve existing profiles and allow explicit review with `--setup`.
- [x] Build a standalone Linux binary and verify a local Flatpak host launcher through temporary import.
- [x] Add a GitHub Actions workflow for AppImage, Flatpak, native archive and Arch package.
- [ ] Verify the first GitHub Actions build and AppImage launch on different desktops.
- [ ] Test Flatpak launch, host integration and removal in a graphical session. Explore a sandboxed frontend with a separate native recording service.

## 0.3.0 — Updates, game profiles and performance

- [x] Opt-in startup checks and on-demand GitHub release lookup. Verify supported direct downloads before replacing the local file.
- [x] Per-game duration and FPS, Proton compatibility path detection, optional cached Steam headers.
- [x] Larger session artwork, replay profile indicator and quick playback from indexed clip notices.
- [x] One SQLite invocation for a cached library read. Read only the required fields in Heroic metadata. Record before and after CLI measurements in the README.
- [ ] Verify a real upgrade across two published releases, Steam image downloads and live game switching on Wayland and X11.
- [ ] Measure input latency, VRAM and game frame times on physical GPUs. Revisit scrolling after interactive profiling.

### Library and motion polish

- [x] Add game and local-day groupings, selection across pages, bulk favorites and file clipboard integration with text fallback.
- [x] Queue file drops on supported window backends and keep import available everywhere.
- [x] Add dashboard and navigation transitions, hover feedback, a timed save notice and a reduced motion preference.
- [x] Suspend automatic Home refreshes while gaming and display the last session's CPU, memory and available VRAM samples.
- [x] Render README screenshots from synthetic data, without personal footage.
- [ ] Validate file paste across KDE and GNOME, and interactive motion and frame pacing with a live game.

### Save overlay and memory use

- [x] Add a click-through save panel for Wayland layer shell and X11, monitor selection by connector name, four corners, test mode and desktop notification fallback.
- [x] Animate the panel, page transitions, session art and thumbnail hover. Respect reduced motion and drop inactive hover work.
- [x] Bound local playback buffering, recycle preview memory after the last viewer releases it and share filmstrip storage. Cancel obsolete editor work.
- [x] Defer library refreshes during background saves. Reuse the thumbnail cache between save notices and Library.
- [x] Check presentation and clipping offscreen, decode sample media and document isolated release playback memory in README.
- [ ] Verify keyboard focus and click-through in full-screen games on Plasma, Sway, Hyprland and X11. Check GNOME fallback, HiDPI, two displays and rapid saves during long recording.
- [ ] Compare live game frame times, CPU, RSS and VRAM with the overlay on and off on the same system.


## 0.4.0 — MangoClips

- [x] Rebrand the desktop app, icons, profiles, installer, release assets, update checks, overlay and tray. Preserve previous user data and external service identifiers.
- [x] Use subdued amber controls, leaf green indicators, dark neutral surfaces and dark text on primary buttons.
- [x] Add opt-in, offline voice command training, a dry run, a microphone status and profile removal. Gate saves on active game replay and reject stale callbacks.
- [x] Test simulated audio, cancellation, configuration compatibility and synthetic speech. Render the new screens offscreen.
- [ ] Verify on a live gaming microphone with different accents, headset noise and speaker bleed. Check CPU use, false triggers and missed commands during a game.
- [ ] Update the external Discord name and icon, then verify the branded build on GitHub before publication.

## 0.5.0 — Linux editing and in-game feedback

- [x] Add an opt-in microphone meter for training and tests, adjustable matching and steady-tone rejection. Check all settings against synthetic command samples.
- [x] Zoom around the playhead, pan the timeline, show a cached waveform, undo edits and save mix and framing settings.
- [x] Preview a center crop and export a vertical MP4. Allow independent levels for two separate tracks. Test the export and audio level with FFmpeg.
- [x] Animate the mango badge, add game and replay notices, selectable size and duration, and optional local WAV cues.
- [x] Exercise offscreen UI layouts and measure isolated player RSS. Retest the installer with an earlier configuration.
- [ ] Verify on a live Wayland and X11 desktop. Measure FPS, CPU, RSS and VRAM while playing with voice control on and off. Check audio cues, latency and recognition with real headsets.
- [x] Preview the release in a temporary clone and verify migration, atomic branch and tag updates, and conflict handling with a local Git remote.
- [ ] Publish the reviewed Linux build on GitHub, verify AppImage and upgrade paths and test update discovery from a previous installation.
- [ ] Plan Windows support around platform interfaces for capture, audio input, global shortcuts, notifications, game discovery and installation. Keep the editor and library shared.
