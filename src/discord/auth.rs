use super::{APPLICATION_ID, Profile, User, save_profile};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use serde::Deserialize;
use std::{
    collections::HashMap,
    fs::File,
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    path::Path,
    process::{Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};

const REDIRECT: &str = "http://127.0.0.1:43891/callback";

fn random() -> Result<String, String> {
    let mut buffer = [0u8; 32];
    File::open("/dev/urandom")
        .and_then(|mut file| file.read_exact(&mut buffer))
        .map_err(|e| e.to_string())?;
    Ok(URL_SAFE_NO_PAD.encode(buffer))
}

fn challenge(verifier: &str) -> Result<String, String> {
    let mut child = Command::new("openssl")
        .args(["dgst", "-sha256", "-binary"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("OpenSSL: {e}"))?;
    let written = child
        .stdin
        .take()
        .ok_or("OpenSSL input unavailable")?
        .write_all(verifier.as_bytes());
    let output = child.wait_with_output().map_err(|e| e.to_string())?;
    if written.is_err() || !output.status.success() || output.stdout.len() != 32 {
        return Err("Could not generate the PKCE challenge.".into());
    }
    Ok(URL_SAFE_NO_PAD.encode(output.stdout))
}

fn encode(value: &str) -> String {
    let mut encoded = String::new();
    for b in value.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            encoded.push(b as char);
        } else {
            encoded.push_str(&format!("%{b:02X}"));
        }
    }
    encoded
}

fn decode(value: &str) -> Option<String> {
    let mut bytes = value.bytes();
    let mut decoded = Vec::new();
    while let Some(b) = bytes.next() {
        match b {
            b'%' => {
                let hi = (bytes.next()? as char).to_digit(16)?;
                let lo = (bytes.next()? as char).to_digit(16)?;
                decoded.push((hi * 16 + lo) as u8);
            }
            b'+' => decoded.push(b' '),
            _ => decoded.push(b),
        }
    }
    String::from_utf8(decoded).ok()
}

fn callback(stream: &mut TcpStream, state: &str) -> Result<Option<String>, String> {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
    let mut line = String::new();
    BufReader::new(&mut *stream)
        .take(8192)
        .read_line(&mut line)
        .map_err(|e| e.to_string())?;
    let target = line.split_whitespace().nth(1).unwrap_or_default();
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let params: HashMap<_, _> = query
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .filter_map(|(key, value)| Some((key, decode(value)?)))
        .collect();
    let correct = line.starts_with("GET ")
        && path == "/callback"
        && params.get("state").is_some_and(|v| v == state)
        && params.get("iss").is_none_or(|v| v == "https://discord.com");
    let result = if !correct {
        Ok(None)
    } else if params.contains_key("error") {
        Err("Discord authorization was cancelled or denied.".into())
    } else {
        params
            .get("code")
            .filter(|code| !code.is_empty() && code.len() <= 2048)
            .cloned()
            .map(Some)
            .ok_or_else(|| "Discord did not return an authorization code.".into())
    };
    let body = if matches!(result, Ok(Some(_))) {
        "Authorization received. You can close this tab and return to MangoClips."
    } else {
        "Authorization was not completed. Return to MangoClips."
    };
    let status = if correct { "200 OK" } else { "400 Bad Request" };
    let _ = write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: text/plain; charset=utf-8\r\nCache-Control: no-store\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
    result
}

fn curl(args: &[&str], input: &str) -> Result<Vec<u8>, String> {
    let mut child = Command::new("curl")
        .args([
            "-q",
            "--silent",
            "--fail",
            "--max-time",
            "12",
            "--proto",
            "=https",
        ])
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("curl: {e}"))?;
    let write = child
        .stdin
        .take()
        .ok_or("curl input unavailable")?
        .write_all(input.as_bytes());
    let output = child.wait_with_output().map_err(|e| e.to_string())?;
    if write.is_err() || !output.status.success() {
        return Err(
            "Discord API request failed. Check the connection and OAuth2 application settings."
                .into(),
        );
    }
    Ok(output.stdout)
}

pub fn connect(data: &Path, cancelled: &AtomicBool) -> Result<Profile, String> {
    let state = random()?;
    let verifier = random()?;
    let challenge = challenge(&verifier)?;
    let listener = TcpListener::bind("127.0.0.1:43891")
        .map_err(|e| format!("Cannot open local Discord callback: {e}"))?;
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    let url = format!(
        "https://discord.com/oauth2/authorize?client_id={APPLICATION_ID}&response_type=code&scope=identify&redirect_uri={}&state={state}&code_challenge={challenge}&code_challenge_method=S256",
        encode(REDIRECT)
    );
    let status = Command::new("xdg-open")
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|e| format!("Could not open browser: {e}"))?;
    if !status.success() {
        return Err("Could not open the Discord authorization page.".into());
    }
    let deadline = Instant::now() + Duration::from_secs(120);
    let code = loop {
        if cancelled.load(Ordering::Acquire) {
            return Err("Discord connection cancelled.".into());
        }
        if Instant::now() >= deadline {
            return Err("Discord authorization timed out. Try again.".into());
        }
        match listener.accept() {
            Ok((mut stream, _)) => {
                if let Some(code) = callback(&mut stream, &state)? {
                    break code;
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(100))
            }
            Err(e) => return Err(e.to_string()),
        }
    };
    drop(listener);
    let body = format!(
        "grant_type=authorization_code&client_id={APPLICATION_ID}&code={}&redirect_uri={}&code_verifier={verifier}",
        encode(&code),
        encode(REDIRECT)
    );
    let response = curl(
        &[
            "--header",
            "Content-Type: application/x-www-form-urlencoded",
            "--data-binary",
            "@-",
            "https://discord.com/api/v10/oauth2/token",
        ],
        &body,
    )?;
    #[derive(Deserialize)]
    struct Token {
        access_token: String,
    }
    let token: Token = serde_json::from_slice(&response).map_err(
        |_| "Discord could not authorize this application. Check Public Client and Redirect URI.",
    )?;
    // Secrets travel through process stdin and are never saved to files or process arguments.
    if token.access_token.contains(['\r', '\n']) {
        return Err("Invalid Discord token.".into());
    }
    let header = format!("Authorization: Bearer {}\n", token.access_token);
    let response = curl(
        &["--header", "@-", "https://discord.com/api/v10/users/@me"],
        &header,
    )?;
    let user: User =
        serde_json::from_slice(&response).map_err(|_| "Discord returned an invalid profile.")?;
    if cancelled.load(Ordering::Acquire) {
        return Err("Discord connection cancelled.".into());
    }
    save_profile(data, user)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pkce_rfc_vector() {
        assert_eq!(
            challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk").unwrap(),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
        assert_eq!(decode(&encode(REDIRECT)).as_deref(), Some(REDIRECT));
    }
}
