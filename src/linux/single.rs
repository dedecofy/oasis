use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;

use super::c;
use crate::plat::{deliver, Event};

static LOCK: Mutex<Option<File>> = Mutex::new(None);

fn folder() -> PathBuf {
    let me = unsafe { c::geteuid() };
    if let Some(d) = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from) {
        if fs::metadata(&d).is_ok_and(|m| m.is_dir() && m.uid() == me) {
            return d;
        }
    }
    let d = std::env::temp_dir().join(format!("oasis-{me}"));
    let _ = fs::DirBuilder::new().mode(0o700).create(&d);
    d
}

fn ask(what: &str) -> bool {
    let Ok(mut s) = UnixStream::connect(folder().join("oasis.sock")) else { return false };
    let _ = s.set_read_timeout(Some(Duration::from_millis(1500)));
    let mut ok = [0u8; 2];
    s.write_all(what.as_bytes()).is_ok() && s.shutdown(std::net::Shutdown::Write).is_ok() && s.read_exact(&mut ok).is_ok()
}

fn lock() -> bool {
    let path = folder().join("oasis.lock");
    let Ok(mut f) = OpenOptions::new().read(true).write(true).create(true).truncate(false).mode(0o600).open(path) else { return true };
    if f.try_lock().is_err() {
        return false;
    }
    let _ = f.set_len(0);
    let _ = write!(f, "{}", std::process::id());
    *LOCK.lock().unwrap() = Some(f);
    true
}

pub fn single_instance(wait: bool, _quiet: bool, tour: bool) -> bool {
    for _ in 0..50 {
        if lock() {
            listen();
            return true;
        }
        if !wait {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    ask(if tour { "tour" } else { "show" });
    false
}

fn listen() {
    let path = folder().join("oasis.sock");
    let _ = fs::remove_file(&path);
    let Ok(l) = UnixListener::bind(&path) else { return };
    std::thread::Builder::new()
        .name("pedidos".into())
        .stack_size(64 * 1024)
        .spawn(move || {
            for s in l.incoming() {
                let Ok(mut s) = s else { continue };
                let _ = s.set_read_timeout(Some(Duration::from_millis(500)));
                let mut text = String::new();
                let _ = (&mut s).take(16).read_to_string(&mut text);
                match text.trim() {
                    "show" => deliver(Event::ShowApp),
                    "tour" => deliver(Event::ShowTour),
                    "quit" => deliver(Event::Quit),
                    _ => continue,
                }
                let _ = s.write_all(b"ok");
            }
        })
        .ok();
}

fn free() -> bool {
    let Ok(f) = File::open(folder().join("oasis.lock")) else { return true };
    f.try_lock().is_ok()
}

fn wait_free(tries: u32) -> bool {
    (0..tries).any(|_| {
        let ok = free();
        if !ok {
            std::thread::sleep(Duration::from_millis(100));
        }
        ok
    })
}

pub fn close_running() {
    if !free() && ask("quit") {
        wait_free(30);
    }
}

pub fn replace_running() {
    if free() {
        return;
    }
    ask("quit");
    if !wait_free(40) {
        let pid = fs::read_to_string(folder().join("oasis.lock")).ok().and_then(|t| t.trim().parse::<i32>().ok());
        if let Some(pid) = pid.filter(|&p| p > 1 && crate::win::process_name(p as u32) == "oasis") {
            unsafe { c::kill(pid, 9) };
            wait_free(20);
        }
    }
}
