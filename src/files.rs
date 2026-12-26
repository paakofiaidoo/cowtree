//! Pictures, voice notes and files in chat. A message names its file in a line of its own, so every view of the message carries it.

use std::path::{Path, PathBuf};

use crate::hub::{self, Res, refused};

pub const MAX_FILE: usize = 5 * 1024 * 1024;
pub const MAX_FILES: usize = 5;

fn dir() -> PathBuf {
    hub::hub_dir().join("files")
}

/// The kind comes from the bytes, never from the name: only these are shown in the page.
fn ext(data: &[u8], name: &str) -> &'static str {
    let at = |i: usize, sign: &[u8]| data.get(i..i + sign.len()) == Some(sign);
    if at(0, b"\x89PNG") { "png" }
    else if at(0, b"\xff\xd8\xff") { "jpg" }
    else if at(0, b"GIF8") { "gif" }
    else if at(0, b"RIFF") && at(8, b"WEBP") { "webp" }
    else if at(0, b"\x1aE\xdf\xa3") { "webm" }
    else if at(0, b"OggS") { "ogg" }
    else if at(4, b"ftyp") { "m4a" }
    else if at(0, b"%PDF") { "pdf" }
    else if std::str::from_utf8(data).is_ok() && name.to_lowercase().ends_with(".md") { "md" }
    else if std::str::from_utf8(data).is_ok() { "txt" }
    else { "bin" }
}

pub fn content_type(stored: &str) -> &'static str {
    match stored.rsplit('.').next().unwrap_or("") {
        "png" => "image/png",
        "jpg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "webm" => "audio/webm",
        "ogg" => "audio/ogg",
        "m4a" => "audio/mp4",
        "pdf" => "application/pdf",
        _ => "application/octet-stream",
    }
}

fn valid(stored: &str) -> bool {
    stored.split_once('.').is_some_and(|(id, ext)| id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit()) && !ext.is_empty() && ext.bytes().all(|b| b.is_ascii_alphanumeric()))
}

pub fn path(stored: &str) -> Option<PathBuf> {
    Some(dir().join(stored)).filter(|p| valid(stored) && p.is_file())
}

/// Keeps the bytes and gives the name they are kept under.
pub fn save(data: &[u8], name: &str) -> Res<String> {
    if data.is_empty() { return refused("the file is empty") }
    if data.len() > MAX_FILE { return refused("the file is over 5 MB") }
    std::fs::create_dir_all(dir())?;
    let stored = format!("{}.{}", hub::token_hex(16), ext(data, name));
    std::fs::write(dir().join(&stored), data)?;
    Ok(stored)
}

/// The line a message carries for one file.
pub fn line(stored: &str, name: &str) -> Res<String> {
    let Some(p) = path(stored) else { return refused("that file is not here; add it again") };
    let name = hub::short(&hub::clean(name).replace(['·', '\n'], " "), 80);
    Ok(format!("\n[file] {name} · {}", p.display()))
}

/// A file of this computer, sent by an agent. An agent over the network could read the files of this computer with it.
pub fn attach(file: &str) -> Res<String> {
    if std::env::var_os("COWTREE_REMOTE").is_some() { return refused("files cannot be sent over the network") }
    let file = Path::new(file);
    let name = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    if std::fs::metadata(file).map_or(true, |m| !m.is_file() || m.len() > MAX_FILE as u64) { return refused("give a file of at most 5 MB") }
    line(&save(&std::fs::read(file)?, &name)?, &name)
}
