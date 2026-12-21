## ClipForge 0.2.1 for Linux x86-64

The new welcome screen lets you choose login startup, background mode, display, clip duration and audio before automatic replay begins. Existing profiles can reopen it with `--setup` after quitting.

**For most users**, download the AppImage, move it to a permanent folder and mark it executable in file properties. Double-click to launch. The plain Linux executable also runs directly. These builds target glibc 2.39 or newer. Recording needs native GPU Screen Recorder, supported graphics drivers and capture permissions. Playback and library features need libmpv, FFmpeg and SQLite.

**Arch Linux** users can install the package with `sudo pacman -U ./clipforge-0.2.1-1-x86_64.pkg.tar.zst`.

**Experimental Flatpak launcher** requires GNOME runtime 51, full host access via org.freedesktop.Flatpak and the native dependencies. The bundled program runs outside the sandbox with your account permissions to detect games and use host recording tools. Install only if you accept this access.

F8 saves an instant replay. Ctrl+F8 toggles full recording with microphone and system audio. See README for setup and dependencies. Verify your download with SHA256SUMS.
