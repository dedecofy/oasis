pub mod bus;
pub mod c;
pub mod draw;
pub mod image;
pub mod menu;
pub mod owner;
pub mod pulse;
pub mod single;
pub mod tray;
pub mod xlib;

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

pub fn at(path: &str) -> PathBuf {
    static ROOT: OnceLock<Option<PathBuf>> = OnceLock::new();
    match ROOT.get_or_init(|| std::env::var_os("OASIS_ROOT").map(PathBuf::from)) {
        Some(root) => root.join(path.trim_start_matches('/')),
        None => PathBuf::from(path),
    }
}

pub fn text(path: impl AsRef<Path>) -> Option<String> {
    let raw = std::fs::read(path).ok()?;
    let s = String::from_utf8_lossy(&raw).trim().to_string();
    (!s.is_empty()).then_some(s)
}

pub fn number(path: impl AsRef<Path>) -> Option<f64> {
    text(path)?.split_whitespace().next()?.parse().ok()
}

pub fn list(dir: impl AsRef<Path>) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).collect();
    out.sort();
    out
}

pub fn name(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

pub fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/"))
}

pub fn xdg(var: &str, usual: &str) -> PathBuf {
    match std::env::var_os(var).map(PathBuf::from) {
        Some(p) if p.is_absolute() => p,
        _ => home().join(usual),
    }
}

pub fn unescape(s: &str) -> Vec<u8> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = (b[i] == b'%').then(|| s.get(i + 1..i + 3)).flatten().and_then(|h| u8::from_str_radix(h, 16).ok());
        out.push(hex.unwrap_or(b[i]));
        i += if hex.is_some() { 3 } else { 1 };
    }
    out
}

pub fn file_of(uri: &str) -> PathBuf {
    use std::os::unix::ffi::OsStringExt;
    match uri.strip_prefix("file://") {
        Some(p) => PathBuf::from(std::ffi::OsString::from_vec(unescape(p))),
        None => PathBuf::from(uri),
    }
}

pub fn wayland() -> bool {
    std::env::var_os("WAYLAND_DISPLAY").is_some()
}
