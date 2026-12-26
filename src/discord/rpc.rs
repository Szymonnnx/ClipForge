use super::APPLICATION_ID;
use crate::games::Game;
use serde_json::{Value, json};
use std::{
    env,
    io::{self, Read, Write},
    os::unix::net::UnixStream,
    path::PathBuf,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

fn send(stream: &mut UnixStream, op: u32, payload: &[u8]) -> io::Result<()> {
    stream.write_all(&op.to_le_bytes())?;
    stream.write_all(&(payload.len() as u32).to_le_bytes())?;
    stream.write_all(payload)
}

fn receive(stream: &mut UnixStream) -> io::Result<(u32, Vec<u8>)> {
    let mut header = [0u8; 8];
    stream.read_exact(&mut header)?;
    let op = u32::from_le_bytes(header[..4].try_into().unwrap_or_default());
    let size = u32::from_le_bytes(header[4..].try_into().unwrap_or_default()) as usize;
    if size > 1_048_576 {
        return Err(io::Error::other("Invalid Discord IPC frame"));
    }
    let mut payload = vec![0; size];
    stream.read_exact(&mut payload)?;
    Ok((op, payload))
}

fn connect() -> io::Result<UnixStream> {
    let mut dirs: Vec<_> = ["XDG_RUNTIME_DIR", "TMPDIR", "TMP", "TEMP"]
        .into_iter()
        .filter_map(env::var_os)
        .map(PathBuf::from)
        .collect();
    if let Some(runtime) = env::var_os("XDG_RUNTIME_DIR") {
        dirs.push(PathBuf::from(runtime).join("app/com.discordapp.Discord"));
    }
    dirs.push(PathBuf::from("/tmp"));
    let mut stream = dirs
        .into_iter()
        .find_map(|dir| {
            (0..10).find_map(|n| UnixStream::connect(dir.join(format!("discord-ipc-{n}"))).ok())
        })
        .ok_or_else(|| io::Error::other("Discord desktop client is not running"))?;
    stream.set_read_timeout(Some(Duration::from_millis(600)))?;
    stream.set_write_timeout(Some(Duration::from_millis(600)))?;
    send(
        &mut stream,
        0,
        json!({"v":1,"client_id":APPLICATION_ID})
            .to_string()
            .as_bytes(),
    )?;
    let (op, payload) = receive(&mut stream)?;
    let response: Value = serde_json::from_slice(&payload).map_err(io::Error::other)?;
    if op != 1 || response["evt"] != "READY" {
        return Err(io::Error::other("Discord IPC handshake failed"));
    }
    Ok(stream)
}

#[derive(Default)]
pub struct Presence {
    stream: Option<UnixStream>,
    last: Option<Instant>,
    game_id: Option<String>,
    since: u64,
    nonce: u64,
}

impl Presence {
    pub fn update(&mut self, enabled: bool, game: Option<&Game>) -> String {
        if !enabled {
            self.clear();
            return "Rich Presence off".into();
        }
        let game_id = game.map(|game| game.id.clone());
        if self.game_id != game_id {
            self.game_id = game_id;
            self.since = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs();
            self.last = None;
        }
        if self.stream.is_none() {
            if self
                .last
                .is_some_and(|last| last.elapsed() < Duration::from_secs(30))
            {
                return "Waiting for Discord desktop…".into();
            }
            self.last = Some(Instant::now());
            self.stream = connect().ok();
            if self.stream.is_none() {
                return "Waiting for Discord desktop…".into();
            }
            self.last = None;
        }
        if self
            .last
            .is_none_or(|last| last.elapsed() >= Duration::from_secs(45))
        {
            self.last = Some(Instant::now());
            let activity = game.map(|game| json!({"type":0,"details":game.name.chars().take(120).collect::<String>(),"state":"Playing with MangoClips","timestamps":{"start":self.since}})).unwrap_or(Value::Null);
            self.nonce += 1;
            let nonce = self.nonce.to_string();
            let payload = json!({"cmd":"SET_ACTIVITY","args":{"pid":std::process::id(),"activity":activity},"nonce":&nonce});
            if let Some(stream) = &mut self.stream {
                let result = send(stream, 1, payload.to_string().as_bytes()).and_then(|_| {
                    loop {
                        let (op, bytes) = receive(stream)?;
                        if op == 3 {
                            send(stream, 4, &bytes)?;
                            continue;
                        }
                        if op != 1 {
                            return Err(io::Error::other("Discord IPC closed"));
                        }
                        let response: Value =
                            serde_json::from_slice(&bytes).map_err(io::Error::other)?;
                        if response["evt"] == "ERROR" {
                            return Err(io::Error::other("Discord rejected activity"));
                        }
                        if response["nonce"].as_str() == Some(nonce.as_str()) {
                            return Ok(());
                        }
                    }
                });
                if result.is_err() {
                    self.stream = None;
                    return "Discord activity unavailable; retrying…".into();
                }
            }
        }
        if game.is_some() {
            "Rich Presence active".into()
        } else {
            "Discord connected · waiting for a game".into()
        }
    }

    fn clear(&mut self) {
        if let Some(mut stream) = self.stream.take() {
            let _ = send(&mut stream, 1, json!({"cmd":"SET_ACTIVITY","args":{"pid":std::process::id(),"activity":null},"nonce":"clear"}).to_string().as_bytes());
        }
        self.last = None;
        self.game_id = None;
    }
}
impl Drop for Presence {
    fn drop(&mut self) {
        self.clear();
    }
}
