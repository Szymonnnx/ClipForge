use crate::{app::App, message::Message};
use iced::keyboard::{Event as KeyEvent, Key};
use iced::{Event, Subscription, event};

pub fn subscription(_: &App) -> Subscription<Message> {
    event::listen_with(|event, status, _window| {
        if status != event::Status::Ignored {
            return None;
        }
        let Event::Keyboard(KeyEvent::KeyPressed {
            key,
            modifiers,
            repeat: false,
            ..
        }) = event
        else {
            return None;
        };
        let key = match key {
            Key::Named(key) => format!("{key:?}"),
            Key::Character(key) if key.chars().count() == 1 => key.to_string(),
            _ => return None,
        };
        let mut parts = Vec::new();
        if modifiers.control() {
            parts.push("Ctrl");
        }
        if modifiers.alt() {
            parts.push("Alt");
        }
        if modifiers.shift() {
            parts.push("Shift");
        }
        if modifiers.logo() {
            parts.push("Super");
        }
        parts.push(&key);
        Some(Message::Shortcut(parts.join("+")))
    })
}

pub fn matches(binding: &str, pressed: &str) -> bool {
    fn normalized(shortcut: &str) -> Vec<String> {
        let mut parts: Vec<_> = shortcut
            .split('+')
            .map(|part| match part.trim().to_ascii_lowercase().as_str() {
                "control" => "ctrl".into(),
                "meta" | "win" => "super".into(),
                part => part.to_owned(),
            })
            .collect();
        parts.sort_unstable();
        parts
    }
    normalized(binding) == normalized(pressed)
}

use crate::recorder::Action;
use iced::futures::channel::mpsc as events;
use std::{
    io::{BufRead, BufReader},
    os::unix::process::CommandExt,
    process::{Child, Command, Stdio},
    thread,
};

#[derive(Debug, Clone)]
pub enum GlobalEvent {
    Bound(String),
    Action(Action),
    Error(String),
}

pub struct GlobalShortcuts {
    child: Child,
}

impl GlobalShortcuts {
    pub fn start(
        save: &str,
        long: &str,
    ) -> Result<(Self, events::UnboundedReceiver<GlobalEvent>), String> {
        let paths = crate::config::Paths::discover().map_err(|error| error.to_string())?;
        let applications = paths
            .data
            .parent()
            .ok_or("Invalid application data directory")?
            .join("applications");
        std::fs::create_dir_all(&applications).map_err(|error| error.to_string())?;
        let executable = std::env::current_exe().map_err(|error| error.to_string())?;
        let exec = executable
            .to_string_lossy()
            .replace('\\', r"\\")
            .replace('"', r#"\""#)
            .replace('%', "%%");
        let entry = format!(
            "[Desktop Entry]\nType=Application\nName=ClipForge\nExec=\"{exec}\"\nNoDisplay=true\nTerminal=false\n"
        );
        let desktop = applications.join("io.clipforge.ClipForge.desktop");
        if !desktop.exists() {
            std::fs::write(&desktop, entry).map_err(|error| error.to_string())?;
        }
        let trigger = |s: &str| {
            s.split('+')
                .map(str::trim)
                .map(|part| match part.to_ascii_lowercase().as_str() {
                    "ctrl" | "control" => "CTRL".into(),
                    "alt" => "ALT".into(),
                    "shift" => "SHIFT".into(),
                    "super" | "meta" | "win" => "LOGO".into(),
                    _ => part.to_owned(),
                })
                .collect::<Vec<_>>()
                .join("+")
        };
        let parent = std::process::id();
        let mut command = Command::new("python3");
        unsafe {
            command.pre_exec(move || {
                if libc::prctl(
                    libc::PR_SET_PDEATHSIG,
                    libc::SIGTERM as libc::c_ulong,
                    0 as libc::c_ulong,
                    0 as libc::c_ulong,
                    0 as libc::c_ulong,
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
            .args([
                "-u",
                "-c",
                include_str!("global_shortcuts.py"),
                &trigger(save),
                &trigger(long),
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| e.to_string())?;
        let stdout = child.stdout.take().ok_or("Missing portal output")?;
        let (sender, receiver) = events::unbounded();
        thread::spawn(move || {
            let mut reported_error = false;
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                let Ok(value) = serde_json::from_str::<serde_json::Value>(&line) else {
                    continue;
                };
                let content = value["value"].as_str().unwrap_or("");
                let event = match value["kind"].as_str() {
                    Some("bound") => GlobalEvent::Bound(content.into()),
                    Some("action") => {
                        let Some(action) = Action::parse(content) else {
                            continue;
                        };
                        GlobalEvent::Action(action)
                    }
                    Some("error") => {
                        reported_error = true;
                        GlobalEvent::Error(content.into())
                    }
                    _ => continue,
                };
                if sender.unbounded_send(event).is_err() {
                    return;
                }
            }
            if !reported_error {
                let _ = sender.unbounded_send(GlobalEvent::Error(
                    "Global shortcut portal disconnected. Use the desktop command fallback.".into(),
                ));
            }
        });
        Ok((Self { child }, receiver))
    }
}
impl Drop for GlobalShortcuts {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

pub fn local_action(
    prefs: &crate::config::Preferences,
    pressed: &str,
    global: bool,
) -> Option<Action> {
    if global {
        return None;
    }
    if matches(&prefs.save_hotkey, pressed) {
        Some(Action::Save)
    } else if matches(&prefs.long_hotkey, pressed) {
        Some(Action::LongToggle)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Preferences;

    #[test]
    fn plain_f8_never_toggles_the_microphone() {
        let prefs = Preferences::default();
        assert!(matches!(
            local_action(&prefs, "F8", false),
            Some(Action::Save)
        ));
        assert!(matches!(
            local_action(&prefs, "Control+F8", false),
            Some(Action::LongToggle)
        ));
        for key in ["F9", "Alt+F8", "Shift+Ctrl+F8"] {
            assert!(local_action(&prefs, key, false).is_none());
        }
    }

    #[test]
    fn portal_prevents_double_dispatch() {
        for key in ["F8", "Ctrl+F8"] {
            assert!(local_action(&Preferences::default(), key, true).is_none());
        }
        assert!(matches!(
            Action::parse("toggle"),
            Some(Action::LegacyToggle)
        ));
    }

    #[test]
    fn custom_bindings_replace_defaults() {
        let prefs = Preferences {
            save_hotkey: "Win + Shift + G".into(),
            long_hotkey: "F10".into(),
            ..Default::default()
        };
        assert!(matches!(
            local_action(&prefs, "Shift+Super+g", false),
            Some(Action::Save)
        ));
        assert!(local_action(&prefs, "Ctrl+F8", false).is_none());
    }
}
