use crate::config::{Paths, Preferences};
use iced::futures::channel::mpsc as events;
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    os::unix::process::CommandExt,
    path::Path,
    process::{Child, Command, Stdio},
    thread,
};

fn write_if_changed(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if fs::read(path).is_ok_and(|old| old == bytes) {
        return Ok(());
    }
    let folder = path.parent().ok_or("Missing desktop entry folder")?;
    fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    let mut file = tempfile::NamedTempFile::new_in(folder).map_err(|e| e.to_string())?;
    file.write_all(bytes).map_err(|e| e.to_string())?;
    file.persist(path).map_err(|e| e.to_string())?;
    Ok(())
}

const FLATPAK: &str = "flatpak run io.clipforge.ClipForge";

fn executable() -> std::io::Result<std::path::PathBuf> {
    if let Some(path) = std::env::var_os("CLIPFORGE_APPIMAGE").map(std::path::PathBuf::from)
        && path.is_absolute()
        && path.is_file()
    {
        return Ok(path);
    }
    // After an atomic self-update Linux appends " (deleted)" to /proc/self/exe.
    // Keep the original launcher path for shortcuts until the next process start.
    static ORIGINAL: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();
    if let Some(path) = ORIGINAL.get() {
        return Ok(path.clone());
    }
    let path = std::env::current_exe()?;
    Ok(ORIGINAL.get_or_init(|| path).clone())
}

pub fn shortcut_command() -> std::io::Result<String> {
    if std::env::var_os("CLIPFORGE_FLATPAK").is_some() {
        return Ok(FLATPAK.into());
    }
    let path = executable()?;
    let path = path.to_string_lossy().replace('\'', "'\"'\"'");
    Ok(format!("'{path}'"))
}

pub fn desktop_command() -> Result<String, String> {
    if std::env::var_os("CLIPFORGE_FLATPAK").is_some() {
        return Ok(FLATPAK.into());
    }
    let executable = executable().map_err(|e| e.to_string())?;
    let exec = executable
        .to_string_lossy()
        .replace('\\', r"\\")
        .replace('"', r#"\""#)
        .replace('%', "%%")
        .replace('$', r"\$")
        .replace('`', r"\`");
    if exec.contains(['\n', '\r']) {
        return Err("Invalid executable path".into());
    }
    Ok(format!(r#""{exec}""#))
}

pub fn install(paths: &Paths, preferences: &Preferences) -> Result<(), String> {
    let data = paths.data.parent().ok_or("Missing XDG data folder")?;
    let config = paths
        .config
        .parent()
        .and_then(Path::parent)
        .ok_or("Missing XDG config folder")?;
    let exec = desktop_command()?;
    let entry = format!(
        "[Desktop Entry]\nType=Application\nName=MangoClips\nComment=Save gaming moments\nExec={exec} open\nIcon=mangoclips\nTerminal=false\nCategories=AudioVideo;Recorder;\nStartupNotify=true\n"
    );
    write_if_changed(
        &data.join("applications/io.clipforge.ClipForge.desktop"),
        entry.as_bytes(),
    )?;
    write_if_changed(
        &data.join("icons/hicolor/256x256/apps/mangoclips.png"),
        include_bytes!("../assets/mangoclips-icon.png"),
    )?;
    let autostart = config.join("autostart/io.clipforge.ClipForge.desktop");
    if preferences.autostart {
        let mode = if preferences.background || preferences.minimize_to_tray {
            "--background"
        } else {
            "open"
        };
        let entry = format!(
            "[Desktop Entry]\nType=Application\nName=MangoClips\nExec={exec} {mode}\nIcon=mangoclips\nTerminal=false\n"
        );
        write_if_changed(&autostart, entry.as_bytes())?;
    } else if autostart.exists() {
        fs::remove_file(autostart).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[derive(Debug, Clone)]
pub enum TrayEvent {
    Ready,
    Open,
    Quit,
    Unavailable(String),
}

pub struct Tray {
    child: Child,
}

impl Tray {
    pub fn start() -> Result<(Self, events::UnboundedReceiver<TrayEvent>), String> {
        let parent = std::process::id();
        let mut command = Command::new("python3");
        unsafe {
            command.pre_exec(move || {
                if libc::prctl(
                    libc::PR_SET_PDEATHSIG,
                    libc::SIGTERM as libc::c_ulong,
                    0,
                    0,
                    0,
                ) == -1
                {
                    return Err(std::io::Error::last_os_error());
                }
                if libc::getppid() as u32 != parent {
                    return Err(std::io::Error::from_raw_os_error(libc::ESRCH));
                }
                Ok(())
            });
        }
        let mut child = command
            .args(["-u", "-c", include_str!("tray.py")])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| e.to_string())?;
        let Some(stdout) = child.stdout.take() else {
            let _ = child.kill();
            let _ = child.wait();
            return Err("Tray output unavailable".into());
        };
        let (sender, receiver) = events::unbounded();
        thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                let event = match line.as_str() {
                    "ready" => TrayEvent::Ready,
                    "open" => TrayEvent::Open,
                    "quit" => TrayEvent::Quit,
                    other => TrayEvent::Unavailable(other.to_owned()),
                };
                if sender.unbounded_send(event).is_err() {
                    return;
                }
            }
            let _ = sender.unbounded_send(TrayEvent::Unavailable(
                "System tray is unavailable. Use mangoclips open.".into(),
            ));
        });
        Ok((Self { child }, receiver))
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Honor the session's native picker, with a fallback when only the other one is installed.
pub fn pick(
    title: &str,
    folder: Option<&Path>,
    video: bool,
) -> Result<Option<std::path::PathBuf>, String> {
    let kde = std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|v| v.to_uppercase().contains("KDE"));
    for qt in [kde, !kde] {
        let mut cmd = Command::new(if qt { "kdialog" } else { "zenity" });
        if qt {
            if let Some(dir) = folder {
                cmd.arg("--getexistingdirectory").arg(dir);
            } else {
                cmd.args([
                    "--getopenfilename",
                    ".",
                    if video {
                        "Video files (*.mp4 *.mkv *.webm *.mov *.avi)"
                    } else {
                        "All files (*)"
                    },
                ]);
            }
        } else {
            cmd.arg("--file-selection");
            if let Some(dir) = folder {
                cmd.arg("--directory")
                    .arg(format!("--filename={}/", dir.display()));
            }
            if video {
                cmd.arg("--file-filter=Video | *.mp4 *.mkv *.webm *.mov *.avi");
            }
        }
        let output = match cmd.args(["--title", title]).stdin(Stdio::null()).output() {
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => continue,
            Err(err) => return Err(format!("File picker: {err}")),
            Ok(out) => out,
        };
        if output.status.code() == Some(1) {
            return Ok(None);
        }
        if !output.status.success() {
            continue;
        }
        let value = String::from_utf8(output.stdout).map_err(|_| "Invalid file name")?;
        let path = Path::new(value.trim_end_matches(['\n', '\r']));
        if !path.is_absolute() {
            return Err("Expected an absolute local path.".into());
        }
        return Ok(Some(path.to_owned()));
    }
    Err("No usable file picker. Install Zenity or KDialog.".into())
}
