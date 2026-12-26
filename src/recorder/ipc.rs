use super::{Action, Job};
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::{DirBuilderExt, FileTypeExt, MetadataExt, OpenOptionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

pub const CONTROL_SOCKET: &str = "control.sock";
pub const GSR_SOCKET: &str = "gsr.sock";

pub struct Runtime {
    _lock: File,
    pub control: PathBuf,
    pub backend: PathBuf,
}

impl Runtime {
    pub fn open(directory: &Path) -> Result<(Self, UnixListener), String> {
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(directory)
            .map_err(|error| format!("Cannot create replay control directory: {error}"))?;
        let metadata = fs::symlink_metadata(directory).map_err(|error| error.to_string())?;
        if !metadata.is_dir()
            || metadata.uid() != unsafe { libc::geteuid() }
            || metadata.mode() & 0o077 != 0
        {
            return Err(
                "Replay control directory must be private and owned by your account.".into(),
            );
        }

        let lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW)
            .open(directory.join("instance.lock"))
            .map_err(|error| error.to_string())?;
        if unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == -1 {
            return Err(
                "MangoClips is already running, or its control directory cannot be locked.".into(),
            );
        }

        let control = directory.join(CONTROL_SOCKET);
        let backend = directory.join(GSR_SOCKET);
        remove_stale_socket(&control)?;
        remove_stale_socket(&backend)?;
        let listener = UnixListener::bind(&control)
            .map_err(|error| format!("Cannot open replay commands: {error}"))?;
        Ok((
            Self {
                _lock: lock,
                control,
                backend,
            },
            listener,
        ))
    }
}

impl Drop for Runtime {
    fn drop(&mut self) {
        let _ = remove_stale_socket(&self.control);
        let _ = remove_stale_socket(&self.backend);
    }
}

/// Never unlink a live recorder socket or an unrelated file.
pub fn remove_stale_socket(path: &Path) -> Result<(), String> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error.to_string()),
    };
    if !metadata.file_type().is_socket() {
        return Err(format!("Expected a socket at {}", path.display()));
    }
    match UnixStream::connect(path) {
        Ok(_) => Err(format!(
            "A replay control socket is already active: {}",
            path.display()
        )),
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::ConnectionRefused | io::ErrorKind::NotFound
            ) =>
        {
            fs::remove_file(path)
                .or_else(|error| {
                    if error.kind() == io::ErrorKind::NotFound {
                        Ok(())
                    } else {
                        Err(error)
                    }
                })
                .map_err(|error| error.to_string())
        }
        Err(error) => Err(format!("Cannot inspect replay socket: {error}")),
    }
}

pub fn listen(listener: UnixListener, jobs: mpsc::Sender<Job>, shutdown: &AtomicBool) {
    for stream in listener.incoming() {
        if shutdown.load(Ordering::Acquire) {
            break;
        }
        let Ok(mut stream) = stream else { break };
        let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
        let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
        let response = (|| {
            let mut line = String::new();
            BufReader::new(&stream)
                .take(64)
                .read_line(&mut line)
                .map_err(|error| error.to_string())?;
            let action = Action::parse(line.trim()).ok_or("Unknown replay command.")?;
            let (reply, result) = mpsc::sync_channel(1);
            let deadline = Instant::now() + Duration::from_secs(20);
            jobs.send(Job::External(action, reply, deadline))
                .map_err(|_| "MangoClips is shutting down.")?;
            result
                .recv_timeout(Duration::from_secs(20))
                .map_err(|_| "MangoClips did not answer.")?
        })();
        let _ = serde_json::to_writer(&mut stream, &response);
        let _ = stream.write_all(b"\n");
    }
}

pub fn send_cli(directory: &Path, action: Action) -> Result<String, String> {
    let mut stream = UnixStream::connect(directory.join(CONTROL_SOCKET))
        .map_err(|_| "Open MangoClips before issuing replay commands.".to_owned())?;
    stream
        .set_read_timeout(Some(Duration::from_secs(22)))
        .map_err(|error| error.to_string())?;
    stream
        .set_write_timeout(Some(Duration::from_secs(2)))
        .map_err(|error| error.to_string())?;
    writeln!(stream, "{}", action.name()).map_err(|error| error.to_string())?;
    let mut response = String::new();
    BufReader::new(stream)
        .take(4096)
        .read_line(&mut response)
        .map_err(|error| error.to_string())?;
    serde_json::from_str::<Result<String, String>>(&response)
        .map_err(|error| format!("Invalid MangoClips response: {error}"))?
}

/// GSR replies only after it has finished writing the requested file.
pub fn save_replay(socket: &Path, output: &Path, seconds: Option<u64>) -> Result<PathBuf, String> {
    let stream = connect(socket, Duration::from_secs(90))?;
    save_over_stream(stream, output, seconds)
}

pub fn start_long(socket: &Path) -> Result<(), String> {
    request(
        connect(socket, Duration::from_secs(3))?,
        "start-replay-recording",
        serde_json::Value::Null,
    )
    .map(|_| ())
}

pub fn stop_long(socket: &Path, output: &Path, timeout: Duration) -> Result<PathBuf, String> {
    let data = request(
        connect(socket, timeout)?,
        "stop-replay-recording",
        serde_json::Value::Null,
    )?;
    saved_path(&data, output)
}

fn connect(socket: &Path, timeout: Duration) -> Result<UnixStream, String> {
    let stream = UnixStream::connect(socket)
        .map_err(|error| format!("Cannot connect to the recorder: {error}"))?;
    stream
        .set_read_timeout(Some(timeout))
        .map_err(|error| error.to_string())?;
    stream
        .set_write_timeout(Some(Duration::from_secs(2)))
        .map_err(|error| error.to_string())?;
    Ok(stream)
}

fn save_over_stream(
    stream: impl Read + Write,
    output: &Path,
    seconds: Option<u64>,
) -> Result<PathBuf, String> {
    let mut data = serde_json::json!({"restart-replay":false});
    if let Some(seconds) = seconds {
        data["seconds"] = serde_json::json!(seconds.max(1));
    }
    let data = request(stream, "save-replay", data)?;
    saved_path(&data, output)
}

fn request(
    mut stream: impl Read + Write,
    name: &str,
    data: serde_json::Value,
) -> Result<String, String> {
    let request = serde_json::json!({"id":1,"name":name,"data":data});
    writeln!(stream, "{request}").map_err(|error| error.to_string())?;
    let mut line = String::new();
    BufReader::new(stream)
        .take(64 * 1024)
        .read_line(&mut line)
        .map_err(|error| format!("Recorder command was not confirmed: {error}"))?;
    let reply: serde_json::Value =
        serde_json::from_str(&line).map_err(|error| format!("Invalid recorder reply: {error}"))?;
    if reply["id"].as_u64() != Some(1) {
        return Err("Unexpected recorder response ID.".into());
    }
    let data = reply["data"].as_str().unwrap_or("");
    if reply["result"].as_str() != Some("ok") {
        return Err(if data.is_empty() {
            format!("Recorder command failed: {name}")
        } else {
            data.into()
        });
    }
    Ok(data.to_owned())
}

fn saved_path(data: &str, output: &Path) -> Result<PathBuf, String> {
    let path = Path::new(data);
    if !path.is_absolute() {
        return Err("The recorder returned a relative clip path.".into());
    }
    let path = fs::canonicalize(path)
        .map_err(|error| format!("Cannot locate saved recording: {error}"))?;
    if !path.starts_with(output) {
        return Err("The saved clip is outside the configured clip folder.".into());
    }
    let metadata = fs::metadata(&path).map_err(|error| error.to_string())?;
    if !metadata.is_file() || metadata.len() == 0 {
        return Err("The recorder did not produce a non-empty clip.".into());
    }
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    struct MockStream {
        reply: Cursor<Vec<u8>>,
        request: Vec<u8>,
    }

    impl Read for MockStream {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            self.reply.read(buffer)
        }
    }

    impl Write for MockStream {
        fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
            self.request.write(buffer)
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn replay_reply_returns_the_actual_file() {
        let temp = tempfile::tempdir().expect("temp directory");
        let clip = temp.path().join("Replay 1.mp4");
        fs::write(&clip, b"test video").expect("clip");
        let reply = serde_json::json!({"id": 1, "result": "ok", "data": clip});
        let mut stream = MockStream {
            reply: Cursor::new(format!("{reply}\n").into_bytes()),
            request: Vec::new(),
        };
        assert_eq!(
            save_over_stream(&mut stream, temp.path(), None).expect("saved clip"),
            clip
        );
        let request = serde_json::from_slice::<serde_json::Value>(&stream.request).expect("JSON");
        assert_eq!(request["name"], "save-replay");
        assert_eq!(request["data"]["restart-replay"], false);
        assert!(request["data"]["seconds"].is_null());
    }

    #[test]
    fn long_session_uses_documented_commands_and_confirms_file() {
        let mut start = MockStream {
            reply: Cursor::new(b"{\"id\":1,\"result\":\"ok\"}\n".to_vec()),
            request: Vec::new(),
        };
        assert!(
            request(
                &mut start,
                "start-replay-recording",
                serde_json::Value::Null
            )
            .is_ok()
        );
        let payload: serde_json::Value = serde_json::from_slice(&start.request).unwrap();
        assert_eq!(payload["name"], "start-replay-recording");
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("full.mp4");
        fs::write(&path, b"video").unwrap();
        let reply = serde_json::json!({"id":1,"result":"ok","data":path});
        let mut stop = MockStream {
            reply: Cursor::new(format!("{reply}\n").into_bytes()),
            request: Vec::new(),
        };
        let result = request(&mut stop, "stop-replay-recording", serde_json::Value::Null).unwrap();
        assert_eq!(saved_path(&result, temp.path()).unwrap(), path);
    }

    #[test]
    fn replay_in_long_session_excludes_earlier_desktop_time() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("clip.mp4");
        fs::write(&path, b"video").unwrap();
        let reply = serde_json::json!({"id":1,"result":"ok","data":path});
        let mut stream = MockStream {
            reply: Cursor::new(format!("{reply}\n").into_bytes()),
            request: Vec::new(),
        };
        save_over_stream(&mut stream, temp.path(), Some(5)).unwrap();
        let payload: serde_json::Value = serde_json::from_slice(&stream.request).unwrap();
        assert_eq!(payload["data"]["seconds"], 5);
        assert_eq!(payload["data"]["restart-replay"], false);
    }

    #[test]
    fn recorder_error_does_not_report_a_saved_clip() {
        let temp = tempfile::tempdir().expect("temp directory");
        let mut stream = MockStream {
            reply: Cursor::new(
                b"{\"id\":1,\"result\":\"error\",\"data\":\"Replay buffer is empty\"}\n".to_vec(),
            ),
            request: Vec::new(),
        };
        assert_eq!(
            save_over_stream(&mut stream, temp.path(), None),
            Err("Replay buffer is empty".into())
        );
    }

    #[test]
    fn refuses_to_remove_an_unrelated_file() {
        let temp = tempfile::tempdir().expect("temp directory");
        let socket = temp.path().join("gsr.sock");
        fs::write(&socket, b"unrelated file").expect("file");
        assert!(remove_stale_socket(&socket).is_err());
        assert_eq!(fs::read(&socket).expect("read file"), b"unrelated file");
    }

    #[test]
    #[ignore = "requires permission to bind a Unix-domain socket in the desktop session"]
    fn cannot_remove_an_active_socket() {
        let temp = tempfile::tempdir().expect("temp directory");
        let socket = temp.path().join("gsr.sock");
        let _listener = UnixListener::bind(&socket).expect("socket");
        assert!(remove_stale_socket(&socket).is_err());
        assert!(socket.exists());
    }
}
