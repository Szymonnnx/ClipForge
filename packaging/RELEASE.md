## MangoClips 0.5.0 for Linux x86-64

Use **Mix & export** to adjust two separate audio tracks or export a vertical 1080 × 1920 clip. Zoom in on the waveform and press Ctrl+Z to undo edits. The original video stays untouched.

**Mango Overlay** can show game detection and replay readiness. Choose a size, duration and corner, then preview your settings. Select custom WAV files in **Sounds**. Voice training now shows live microphone levels and offers three sensitivity settings.

ClipForge is now **MangoClips**. A new mango icon and a softer amber theme accompany offline voice control. In Settings, train **“Mango, clip that”** with three repetitions, test it, enable listening and save. This optional feature needs `parec` and an active game replay. F8 remains available. No recorded voice audio is saved by the command detector.

Select clips across pages, copy files and group by game or date. Home has a larger game banner. Settings includes reduced motion and a report from the last recording. Gaming mode postpones automatic Home refreshes while playing.

Set replay length and FPS per game under Games. Check for new versions in Settings, enable optional Steam header downloads and open newly saved clips from the in-app notification. This release reduces SQLite launches and the memory used to read Heroic catalogs. Both network options default to off.

If you have an earlier build, quit ClipForge completely and install this release manually using your previous format. Settings and clips are preserved.

**For most users**, download the AppImage, move it to a permanent folder and mark it executable in file properties. Double-click to launch. The plain Linux executable also runs directly. These builds target glibc 2.39 or newer. Recording needs native GPU Screen Recorder, supported graphics drivers and capture permissions. Playback and library features need libmpv, FFmpeg and SQLite.

**Arch Linux** users can install the package with `sudo pacman -U ./mangoclips-0.5.0-1-x86_64.pkg.tar.zst`.

**Experimental Flatpak launcher** requires GNOME runtime 51, full host access via org.freedesktop.Flatpak and the native dependencies. The bundled program runs outside the sandbox with your account permissions to detect games and use host recording tools. Install only if you accept this access.

F8 saves an instant replay. Ctrl+F8 toggles full recording with microphone and system audio. See README for setup and dependencies. Verify your download with SHA256SUMS.
