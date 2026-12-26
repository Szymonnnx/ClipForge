use std::{
    io::Write,
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

fn uri_list(paths: &[PathBuf]) -> String {
    use std::fmt::Write;
    let mut list = String::new();
    for path in paths {
        list.push_str("file://");
        for &b in path.as_os_str().as_bytes() {
            if b.is_ascii_alphanumeric() || b"/-._~".contains(&b) {
                list.push(char::from(b));
            } else {
                let _ = write!(list, "%{b:02X}");
            }
        }
        list.push_str("\r\n");
    }
    list
}

pub fn copy(paths: Vec<PathBuf>) -> Result<Option<String>, String> {
    if paths.is_empty() || paths.iter().any(|p| !p.is_absolute() || !p.is_file()) {
        return Err("Some files are no longer available. Refresh the library.".into());
    }
    let mut command = if std::env::var_os("WAYLAND_DISPLAY").is_some() {
        let mut cmd = Command::new("wl-copy");
        cmd.args(["--type", "text/uri-list"]);
        cmd
    } else {
        let mut cmd = Command::new("xclip");
        cmd.args(["-selection", "clipboard", "-t", "text/uri-list", "-i"]);
        cmd
    };
    if let Ok(mut child) = command
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        let written = child
            .stdin
            .take()
            .is_some_and(|mut input| input.write_all(uri_list(&paths).as_bytes()).is_ok());
        if child.wait().is_ok_and(|s| s.success()) && written {
            return Ok(None);
        }
    }
    Ok(Some(
        paths
            .iter()
            .map(|p| p.to_string_lossy())
            .collect::<Vec<_>>()
            .join("\n"),
    ))
}

pub fn import_file(folder: &Path, path: &Path) -> Result<(), String> {
    if !path.is_absolute() || !super::supported(path) || !path.is_file() {
        return Err("Choose a local MP4, MKV, MOV, WebM or AVI file.".into());
    }
    std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    let dest = folder.join(path.file_name().ok_or("Missing video name.")?);
    if dest.exists() {
        return Err("A clip with this name already exists.".into());
    }
    if super::probe(path) <= 0. {
        return Err("Cannot read the video. Check the file and FFprobe.".into());
    }
    // An in-progress copy must never appear in a concurrent library scan.
    let mut tmp = tempfile::NamedTempFile::new_in(folder).map_err(|e| e.to_string())?;
    let mut source = std::fs::File::open(path).map_err(|e| e.to_string())?;
    std::io::copy(&mut source, &mut tmp).map_err(|e| e.to_string())?;
    tmp.persist_noclobber(dest).map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clipboard_encodes_names_and_separates_files() {
        assert_eq!(
            uri_list(&["/a b/#1%.mp4".into(), "/ż.mov".into()]),
            "file:///a%20b/%231%25.mp4\r\nfile:///%C5%BC.mov\r\n"
        );
    }
    #[test]
    fn imports_never_overwrite() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("clip.mp4");
        std::fs::write(&file, b"original").unwrap();
        assert!(import_file(dir.path(), &file).is_err());
        assert_eq!(std::fs::read(file).unwrap(), b"original");
    }
}
