use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

#[cfg(windows)]
mod win32;
#[cfg(windows)]
pub use win32::*;

#[cfg(target_os = "linux")]
#[path = "linux/tools.rs"]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::*;

use crate::plat::{post, Wake};
use crate::win;

#[derive(Clone)]
pub struct Category {
    pub id: &'static str,
    pub name: &'static str,
    pub desc: &'static str,
    pub paths: Vec<PathBuf>,
    pub prefix: &'static str,
    pub min_age: Duration,
    pub admin: bool,
    pub selected: bool,
    pub bytes: u64,
    pub files: u32,
}

#[derive(Clone, Copy, PartialEq, Default)]
pub enum Job {
    #[default]
    Idle,
    Boost,
    Scan,
    Clean,
}

#[derive(Default, Clone)]
pub struct ToolState {
    pub job: Job,
    pub done_seq: u32,
    pub done_job: Job,
    pub freed: u64,
    pub count: u32,
    pub deep: bool,
    pub categories: Vec<Category>,
    pub scanned: bool,
}

pub type Tools = Arc<Mutex<ToolState>>;

fn notify(to: isize) {
    if to != 0 {
        post(to, Wake::Tools);
    }
}

fn available() -> u64 {
    let mut r = crate::sensors::Ram::default();
    crate::sensors::memory(&mut r);
    r.avail
}

pub fn boost(tools: &Tools, hwnd: isize) {
    {
        let mut t = tools.lock().unwrap();
        if t.job != Job::Idle {
            return;
        }
        t.job = Job::Boost;
    }
    let tools = tools.clone();
    std::thread::spawn(move || {
        let started = std::time::Instant::now();
        let (freed, count, deep) = boost_now();
        std::thread::sleep(Duration::from_millis(1400).saturating_sub(started.elapsed()));
        let mut t = tools.lock().unwrap();
        t.freed = freed;
        t.count = count;
        t.deep = deep;
        t.job = Job::Idle;
        t.done_job = Job::Boost;
        t.done_seq += 1;
        drop(t);
        notify(hwnd);
    });
}

fn one(path: &Path, meta: &std::fs::Metadata, min_age: Duration, delete: bool) -> Option<u64> {
    let age = meta.modified().ok().and_then(|t| SystemTime::now().duration_since(t).ok());
    if !min_age.is_zero() && age.map_or(true, |a| a < min_age) {
        return None;
    }
    if delete && std::fs::remove_file(path).is_err() {
        return None;
    }
    Some(meta.len())
}

pub fn walk(dir: &Path, prefix: &str, min_age: Duration, delete: bool, depth: u32) -> (u64, u32) {
    let (mut bytes, mut files) = (0u64, 0u32);
    if depth == 0 {
        match std::fs::symlink_metadata(dir) {
            Ok(m) if is_link(&m) => return (0, 0),
            Ok(m) if m.is_file() => return one(dir, &m, min_age, delete).map_or((0, 0), |b| (b, 1)),
            Ok(_) => {}
            Err(_) => return (0, 0),
        }
    }
    if depth > 24 {
        return (0, 0);
    }
    let Ok(entries) = std::fs::read_dir(dir) else { return (0, 0) };
    for e in entries.flatten() {
        let Ok(meta) = e.metadata() else { continue };
        if is_link(&meta) {
            continue;
        }
        let path = e.path();
        if meta.is_dir() {
            if prefix.is_empty() {
                let (b, f) = walk(&path, prefix, min_age, delete, depth + 1);
                bytes += b;
                files += f;
                if delete {
                    let _ = std::fs::remove_dir(&path);
                }
            }
            continue;
        }
        if !meta.is_file() {
            continue;
        }
        if !prefix.is_empty() && !e.file_name().to_string_lossy().starts_with(prefix) {
            continue;
        }
        if let Some(b) = one(&path, &meta, min_age, delete) {
            bytes += b;
            files += 1;
        }
    }
    (bytes, files)
}

pub fn scan(tools: &Tools, hwnd: isize) {
    let previous = {
        let mut t = tools.lock().unwrap();
        if t.job != Job::Idle {
            return;
        }
        t.job = Job::Scan;
        t.categories.clone()
    };
    let tools = tools.clone();
    std::thread::spawn(move || {
        let mut list = categories();
        let elevated = win::is_elevated();
        for c in &mut list {
            if let Some(old) = previous.iter().find(|o| o.id == c.id) {
                c.selected = old.selected;
            }
            if c.admin && !elevated {
                c.selected = false;
                continue;
            }
            if c.id == "bin" {
                (c.bytes, c.files) = recycle_size();
                continue;
            }
            for p in &c.paths {
                let (b, f) = walk(p, c.prefix, c.min_age, false, 0);
                c.bytes += b;
                c.files += f;
            }
        }
        let mut t = tools.lock().unwrap();
        t.categories = list;
        t.scanned = true;
        t.job = Job::Idle;
        t.done_job = Job::Scan;
        t.done_seq += 1;
        drop(t);
        notify(hwnd);
    });
}

pub fn clean(tools: &Tools, hwnd: isize) {
    let list = {
        let mut t = tools.lock().unwrap();
        if t.job != Job::Idle {
            return;
        }
        t.job = Job::Clean;
        t.categories.clone()
    };
    let tools = tools.clone();
    std::thread::spawn(move || {
        let started = std::time::Instant::now();
        let (mut bytes, mut files) = (0u64, 0u32);
        for c in list.iter().filter(|c| c.selected && c.bytes > 0) {
            if c.id == "bin" {
                if empty_bin() {
                    bytes += c.bytes;
                    files += c.files;
                }
                continue;
            }
            for p in &c.paths {
                let (b, f) = walk(p, c.prefix, c.min_age, true, 0);
                bytes += b;
                files += f;
            }
        }
        std::thread::sleep(Duration::from_millis(1600).saturating_sub(started.elapsed()));
        let mut t = tools.lock().unwrap();
        t.freed = bytes;
        t.count = files;
        t.scanned = false;
        t.job = Job::Idle;
        t.done_job = Job::Clean;
        t.done_seq += 1;
        drop(t);
        notify(hwnd);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleaning_never_follows_junctions() {
        let base = std::env::temp_dir().join(format!("oasis-test-{}", std::process::id()));
        let target = base.join("limpar");
        let outside = base.join("precioso");
        std::fs::create_dir_all(target.join("sub")).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(target.join("a.tmp"), b"12345").unwrap();
        std::fs::write(target.join("sub").join("b.tmp"), b"123").unwrap();
        std::fs::write(outside.join("importante.txt"), b"nao apague").unwrap();
        let link = target.join("atalho");
        #[cfg(windows)]
        let ok = std::process::Command::new("cmd").args(["/C", "mklink", "/J"]).arg(&link).arg(&outside).status().unwrap().success();
        #[cfg(unix)]
        let ok = std::os::unix::fs::symlink(&outside, &link).is_ok();
        assert!(ok, "nao consegui criar a juncao de teste");

        assert_eq!(walk(&target, "", Duration::ZERO, false, 0), (8, 2));
        assert_eq!(walk(&target, "", Duration::ZERO, true, 0), (8, 2));
        assert!(outside.join("importante.txt").exists(), "apagou atraves da juncao!");
        assert!(!target.join("a.tmp").exists() && !target.join("sub").exists());
        assert_eq!(walk(&link, "", Duration::ZERO, true, 0), (0, 0));
        assert!(outside.join("importante.txt").exists());

        #[cfg(windows)]
        std::fs::remove_dir(&link).unwrap();
        #[cfg(unix)]
        std::fs::remove_file(&link).unwrap();
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn recent_files_are_kept() {
        let base = std::env::temp_dir().join(format!("oasis-age-{}", std::process::id()));
        std::fs::create_dir_all(&base).unwrap();
        std::fs::write(base.join("novo.tmp"), b"x").unwrap();
        assert_eq!(walk(&base, "", Duration::from_secs(3600), true, 0), (0, 0));
        assert!(base.join("novo.tmp").exists());
        std::fs::remove_dir_all(&base).unwrap();
    }
}
