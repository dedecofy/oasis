use std::ffi::{c_int, c_void};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use super::{announce, app_name, is_media, tone, Cmd, Media, ART};
use crate::linux::bus::{self, Bus, Var};
use crate::linux::{c, file_of, pulse, unescape};
use crate::plat::{post as wake, Wake};
use crate::win;

const PREFIX: &str = "org.mpris.MediaPlayer2.";
const PATH: &str = "/org/mpris/MediaPlayer2";
const PLAYER: &str = "org.mpris.MediaPlayer2.Player";
const DBUS: &str = "org.freedesktop.DBus";

#[derive(Default)]
pub struct Meter;

impl Meter {
    pub fn peak(&mut self) -> f32 {
        pulse::peak()
    }
}

struct Playing {
    bus: String,
    title: String,
    artist: String,
    app: String,
    playing: bool,
    time: Option<(f32, f32, Instant)>,
    art: String,
}

fn look(bus: &Bus, name: &str) -> Option<Playing> {
    let all = bus.call(name, PATH, "org.freedesktop.DBus.Properties", "GetAll", &[Var::s(PLAYER)], 700)?.at(0)?;
    let meta = all.field("Metadata")?;
    let title = meta.field("xesam:title").and_then(|v| v.text()).unwrap_or_default();
    let artist: Vec<String> = meta.field("xesam:artist").map(|l| l.items().filter_map(|v| v.text()).collect()).unwrap_or_default();
    let artist = artist.join(", ");
    let id = name.trim_start_matches(PREFIX);
    if !is_media(id, &title, &artist) {
        return None;
    }
    let status = all.field("PlaybackStatus").and_then(|v| v.text()).unwrap_or_default();
    if status == "Stopped" {
        return None;
    }
    let secs = |v: Option<Var>| v.and_then(|v| v.number()).unwrap_or(0.0) as f32 / 1e6;
    let len = secs(meta.field("mpris:length"));
    let time = (len >= 1.0).then(|| (secs(all.field("Position")).clamp(0.0, len), len, Instant::now()));
    Some(Playing {
        bus: name.to_string(),
        title,
        artist,
        app: String::new(),
        playing: status == "Playing",
        time,
        art: meta.field("mpris:artUrl").and_then(|v| v.text()).unwrap_or_default(),
    })
}

fn friendly(bus: &Bus, name: &str) -> String {
    let id = name.trim_start_matches(PREFIX).split(".instance").next().unwrap_or(name);
    let known = app_name(id);
    if known != id {
        return known;
    }
    bus.get(name, PATH, "org.mpris.MediaPlayer2", "Identity").and_then(|v| v.text()).filter(|t| !t.is_empty()).unwrap_or(known)
}

fn pick(bus: &Bus, last: Option<&str>) -> Option<Playing> {
    let names = bus.call(DBUS, "/org/freedesktop/DBus", DBUS, "ListNames", &[], 1000)?.at(0)?;
    let mut list: Vec<String> = names.items().filter_map(|v| v.text()).filter(|n| n.starts_with(PREFIX) && !n.ends_with(".playerctld")).collect();
    list.sort_by_key(|n| Some(n.as_str()) != last);
    let mut paused = None;
    for name in list {
        let Some(p) = look(bus, &name) else { continue };
        if p.playing {
            return Some(p);
        }
        paused = paused.or(Some(p));
    }
    paused
}

fn base64(s: &str) -> Vec<u8> {
    let (mut out, mut hold, mut bits) = (Vec::new(), 0u32, 0);
    for b in s.bytes() {
        let v = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => continue,
        };
        hold = hold << 6 | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((hold >> bits) as u8);
        }
    }
    out
}

const LIMIT: u64 = 8_000_000;

fn fetch(bus: &Bus, from: &Playing) -> Option<Vec<u8>> {
    let url = from.art.as_str();
    if let Some(rest) = url.strip_prefix("data:") {
        let (head, body) = rest.split_once(',')?;
        return Some(if head.ends_with("base64") { base64(body) } else { unescape(body) });
    }
    if url.starts_with("https://") || url.starts_with("http://") {
        let run = |tool: &str, args: &[&str]| {
            let out = std::process::Command::new(tool).args(args).arg(url).stderr(std::process::Stdio::null()).output().ok()?;
            (out.status.success() && !out.stdout.is_empty()).then_some(out.stdout)
        };
        return if win::has_program("curl") {
            run("curl", &["-sfL", "--max-time", "6", "--max-filesize", "8000000", "--proto", "=http,https", "--"])
        } else if win::has_program("wget") {
            run("wget", &["-q", "-T", "6", "-t", "1", "-O", "-", "--"])
        } else {
            None
        };
    }
    let path = file_of(url);
    let read = |p: &std::path::Path| std::fs::metadata(p).ok().filter(|m| m.is_file() && m.len() < LIMIT).and_then(|_| std::fs::read(p).ok());
    read(&path).or_else(|| {
        let pid = bus.call(DBUS, "/org/freedesktop/DBus", DBUS, "GetConnectionUnixProcessID", &[Var::s(&from.bus)], 700)?.at(0)?.number()?;
        read(&std::path::Path::new(&format!("/proc/{pid}/root")).join(path.strip_prefix("/").ok()?))
    })
}

struct Pixbuf {
    new: unsafe extern "C" fn() -> *mut c_void,
    write: unsafe extern "C" fn(*mut c_void, *const u8, usize, *mut *mut c_void) -> c_int,
    close: unsafe extern "C" fn(*mut c_void, *mut *mut c_void) -> c_int,
    get: unsafe extern "C" fn(*mut c_void) -> *mut c_void,
    ints: [unsafe extern "C" fn(*mut c_void) -> c_int; 4],
    pixels: unsafe extern "C" fn(*mut c_void) -> *const u8,
    unref: unsafe extern "C" fn(*mut c_void),
}

fn pixbuf() -> Option<&'static Pixbuf> {
    static LIB: OnceLock<Option<Pixbuf>> = OnceLock::new();
    LIB.get_or_init(|| unsafe {
        let f = |n: &str| c::load("libgdk_pixbuf-2.0.so.0", n);
        Some(Pixbuf {
            new: std::mem::transmute(f("gdk_pixbuf_loader_new")?),
            write: std::mem::transmute(f("gdk_pixbuf_loader_write")?),
            close: std::mem::transmute(f("gdk_pixbuf_loader_close")?),
            get: std::mem::transmute(f("gdk_pixbuf_loader_get_pixbuf")?),
            ints: [
                std::mem::transmute(f("gdk_pixbuf_get_width")?),
                std::mem::transmute(f("gdk_pixbuf_get_height")?),
                std::mem::transmute(f("gdk_pixbuf_get_rowstride")?),
                std::mem::transmute(f("gdk_pixbuf_get_n_channels")?),
            ],
            pixels: std::mem::transmute(f("gdk_pixbuf_get_pixels")?),
            unref: std::mem::transmute(c::load("libgobject-2.0.so.0", "g_object_unref")?),
        })
    })
    .as_ref()
}

fn decode(data: &[u8]) -> Option<Vec<u8>> {
    let p = pixbuf()?;
    unsafe {
        let loader = (p.new)();
        let none = std::ptr::null_mut();
        let ok = (p.write)(loader, data.as_ptr(), data.len(), none) != 0;
        let ok = (p.close)(loader, none) != 0 && ok;
        let image = if ok { (p.get)(loader) } else { std::ptr::null_mut() };
        let out = (!image.is_null()).then(|| {
            let [w, h, stride, n] = p.ints.map(|f| f(image).max(0) as usize);
            let px = std::slice::from_raw_parts((p.pixels)(image), stride * (h.max(1) - 1) + w * n);
            shrink(px, w, h, stride, n)
        });
        (p.unref)(loader);
        out.flatten()
    }
}

fn shrink(px: &[u8], w: usize, h: usize, stride: usize, n: usize) -> Option<Vec<u8>> {
    let side = w.min(h);
    if side == 0 || n < 3 {
        return None;
    }
    let (x0, y0) = ((w - side) / 2, (h - side) / 2);
    let art = ART as usize;
    let span = |i: usize| (i * side / art, ((i + 1) * side).div_ceil(art).min(side));
    let mut out = Vec::with_capacity(art * art * 4);
    for y in 0..art {
        let (ya, yb) = span(y);
        for x in 0..art {
            let (xa, xb) = span(x);
            let (mut sum, mut alpha) = ([0u32; 3], 0u32);
            for row in ya..yb {
                for col in xa..xb {
                    let at = (y0 + row) * stride + (x0 + col) * n;
                    let a = if n > 3 { px[at + 3] as u32 } else { 255 };
                    alpha += a;
                    for i in 0..3 {
                        sum[i] += px[at + i] as u32 * a / 255;
                    }
                }
            }
            let k = ((yb - ya) * (xb - xa)).max(1) as u32;
            out.extend([(sum[2] / k) as u8, (sum[1] / k) as u8, (sum[0] / k) as u8, (alpha / k) as u8]);
        }
    }
    Some(out)
}

fn command(cmd: Cmd, bus: Option<&Bus>, now: Option<&Playing>, shared: &Mutex<Media>) {
    let method = match cmd {
        Cmd::Volume(v) => {
            let v = v.clamp(0.0, 1.0);
            pulse::set(Some(v), v <= 0.0);
            let mut m = shared.lock().unwrap();
            (m.volume, m.muted) = (v, v <= 0.0);
            return;
        }
        Cmd::Mute => {
            let mut m = shared.lock().unwrap();
            m.muted = !m.muted;
            pulse::set(None, m.muted);
            return;
        }
        Cmd::PlayPause => "PlayPause",
        Cmd::Next => "Next",
        Cmd::Prev => "Previous",
    };
    if let (Some(b), Some(n)) = (bus, now) {
        b.call(&n.bus, PATH, PLAYER, method, &[], 1500);
    }
}

pub fn run(shared: Arc<Mutex<Media>>, rx: Receiver<Cmd>, notify: isize) {
    let post = || wake(notify, Wake::Media);
    let mut bus = bus::session();
    let mut last_connect = Instant::now();
    let mut last_media = Instant::now() - Duration::from_secs(5);
    let mut first = true;
    let mut heard = false;
    let mut announced = (String::new(), String::new());
    let mut now: Option<Playing> = None;
    let mut waiting_art = 0;
    let mut names: Vec<(String, String)> = Vec::new();
    let mut shown_art = String::new();
    loop {
        match rx.recv_timeout(Duration::from_millis(200)) {
            Ok(first_cmd) => {
                let mut list = vec![first_cmd];
                while let Ok(c) = rx.try_recv() {
                    if matches!((list.last(), c), (Some(Cmd::Volume(_)), Cmd::Volume(_))) {
                        list.pop();
                    }
                    list.push(c);
                }
                for c in list {
                    command(c, bus.as_ref(), now.as_ref(), &shared);
                    if matches!(c, Cmd::PlayPause | Cmd::Next | Cmd::Prev) {
                        last_media = Instant::now() - Duration::from_millis(800);
                    }
                }
                post();
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }

        pulse::tend();
        if let Some((level, muted)) = pulse::level() {
            let mut m = shared.lock().unwrap();
            if (m.volume - level).abs() > 0.005 || m.muted != muted {
                m.volume = level;
                m.muted = muted;
                if heard {
                    m.volume_seq += 1;
                }
                drop(m);
                post();
            }
            heard = true;
        }

        if last_media.elapsed() < Duration::from_millis(1000) {
            continue;
        }
        last_media = Instant::now();
        if bus.is_none() && last_connect.elapsed() > Duration::from_secs(10) {
            last_connect = Instant::now();
            bus = bus::session();
        }
        let last = now.take().map(|n| n.bus);
        now = bus.as_ref().and_then(|b| pick(b, last.as_deref()));
        if let (Some(n), Some(b)) = (now.as_mut(), bus.as_ref()) {
            if !names.iter().any(|p| p.0 == n.bus) {
                names.truncate(16);
                names.insert(0, (n.bus.clone(), friendly(b, &n.bus)));
            }
            n.app = names.iter().find(|p| p.0 == n.bus).map(|p| p.1.clone()).unwrap_or_default();
        }

        let (track, state) = {
            let m = shared.lock().unwrap();
            match &now {
                Some(n) => (!m.has || m.title != n.title || m.artist != n.artist, m.playing != n.playing || m.app != n.app),
                None => (false, m.has),
            }
        };
        let moved = now.as_ref().is_some_and(|n| !n.art.is_empty() && n.art != shown_art);
        if track {
            waiting_art = 8;
        }
        let retry = !track && (waiting_art > 0 || moved);
        let art = match (&now, &bus) {
            (Some(n), Some(b)) if (track || retry) && !n.art.is_empty() => {
                shown_art = n.art.clone();
                fetch(b, n).and_then(|d| decode(&d)).map(Arc::new)
            }
            _ => None,
        };
        waiting_art = if art.is_some() { 0 } else { waiting_art - i32::from(waiting_art > 0) };
        let tint = art.as_ref().and_then(|a| tone(a));
        let late = retry && art.is_some();
        let mut m = shared.lock().unwrap();
        match &now {
            Some(n) => {
                m.has = true;
                if track {
                    if announce(&mut announced, &n.title, &n.artist, n.playing) && !first {
                        m.track_seq += 1;
                    }
                    m.title = n.title.clone();
                    m.artist = n.artist.clone();
                }
                if track || late {
                    m.art = art;
                    m.tint = tint;
                }
                m.app = n.app.clone();
                m.playing = n.playing;
                m.time = n.time;
            }
            None => {
                m.has = false;
                m.playing = false;
                m.title.clear();
                m.artist.clear();
                m.art = None;
                m.tint = None;
                m.time = None;
            }
        }
        drop(m);
        if track || state || late {
            post();
        }
        first = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_and_inline_covers() {
        assert_eq!(unescape("/tmp/Caf%C3%A9%20a.png"), "/tmp/Café a.png".as_bytes());
        assert_eq!(unescape("100%"), b"100%");
        assert_eq!(base64("T8Ohc2lz"), "Oásis".as_bytes());
        assert_eq!(base64("aWxoYQ=="), b"ilha");
    }

    #[test]
    fn covers_are_squared_and_converted() {
        let mut px = vec![0u8; 4 * 2 * 3];
        for y in 0..2 {
            for x in 1..3 {
                px[(y * 4 + x) * 3] = 200;
            }
        }
        let out = shrink(&px, 4, 2, 12, 3).unwrap();
        assert_eq!(out.len(), (ART * ART * 4) as usize);
        assert_eq!(&out[..4], &[0, 0, 200, 255]);
        assert!(shrink(&px, 0, 2, 12, 3).is_none());
    }
}
