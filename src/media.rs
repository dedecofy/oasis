use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::Instant;

#[cfg(windows)]
mod winrt;
#[cfg(windows)]
use winrt as source;

#[cfg(target_os = "linux")]
#[path = "linux/media.rs"]
mod mpris;
#[cfg(target_os = "linux")]
use mpris as source;

pub use source::Meter;

pub const ART: u32 = 160;

#[derive(Clone, Default)]
pub struct Media {
    pub has: bool,
    pub title: String,
    pub artist: String,
    pub app: String,
    pub playing: bool,
    pub art: Option<Arc<Vec<u8>>>,
    pub tint: Option<u32>,
    pub time: Option<(f32, f32, Instant)>,
    pub volume: f32,
    pub muted: bool,
    pub volume_seq: u32,
    pub track_seq: u32,
}

impl Media {
    pub fn position(&self) -> Option<(f32, f32)> {
        let (pos, len, at) = self.time?;
        let run = if self.playing { at.elapsed().as_secs_f32() } else { 0.0 };
        Some(((pos + run).min(len), len))
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Cmd {
    PlayPause,
    Next,
    Prev,
    Volume(f32),
    Mute,
}

pub fn start(shared: Arc<Mutex<Media>>, notify: isize) -> Sender<Cmd> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .name("midia".into())
        .spawn(move || source::run(shared, rx, notify))
        .ok();
    tx
}

fn tone(bgra: &[u8]) -> Option<u32> {
    let mut bins = [(0.0f32, [0.0f32; 3]); 12];
    for px in bgra.chunks_exact(4).step_by(7) {
        let c = [px[2] as f32 / 255.0, px[1] as f32 / 255.0, px[0] as f32 / 255.0];
        let max = c[0].max(c[1]).max(c[2]);
        let span = max - c[0].min(c[1]).min(c[2]);
        if max < 0.2 || span / max < 0.28 {
            continue;
        }
        let hue = if max == c[0] {
            ((c[1] - c[2]) / span).rem_euclid(6.0)
        } else if max == c[1] {
            (c[2] - c[0]) / span + 2.0
        } else {
            (c[0] - c[1]) / span + 4.0
        };
        let weight = span * span / max;
        let bin = &mut bins[(hue * 2.0) as usize % 12];
        bin.0 += weight;
        for i in 0..3 {
            bin.1[i] += c[i] * weight;
        }
    }
    let best = bins.iter().max_by(|a, b| a.0.total_cmp(&b.0))?;
    if best.0 < (bgra.len() / 4 / 7) as f32 * 0.008 {
        return None;
    }
    let c = best.1.map(|v| v / best.0);
    let max = c[0].max(c[1]).max(c[2]).max(0.01);
    let lit = c.map(|v| (v / max * 0.86 + 0.14).min(1.0));
    let byte = |v: f32| (v * 255.0).round() as u32;
    Some(byte(lit[0]) << 16 | byte(lit[1]) << 8 | byte(lit[2]))
}

const UNNAMED: &str = "Tocando no ";

const EDITORS: [&str; 16] = [
    "clipchamp", "capcut", "premiere", "afterfx", "resolve", "filmora", "camtasia", "shotcut", "kdenlive",
    "openshot", "vegas", "audacity", "audition", "obs64", "fl studio", "screensketch",
];

const PLAYERS: [(&str, &str); 24] = [
    ("firefox.exe", "Firefox"),
    ("chrome.exe", "Chrome"),
    ("msedge.exe", "Edge"),
    ("opera.exe", "Opera"),
    ("brave.exe", "Brave"),
    ("vivaldi.exe", "Vivaldi"),
    ("zen.exe", "Zen"),
    ("librewolf.exe", "LibreWolf"),
    ("waterfox.exe", "Waterfox"),
    ("floorp.exe", "Floorp"),
    ("arc.exe", "Arc"),
    ("thorium.exe", "Thorium"),
    ("vlc.exe", "VLC"),
    ("mpv.exe", "mpv"),
    ("mpc-hc64.exe", "MPC-HC"),
    ("mpc-be64.exe", "MPC-BE"),
    ("potplayermini64.exe", "PotPlayer"),
    ("kmplayer64.exe", "KMPlayer"),
    ("foobar2000.exe", "foobar2000"),
    ("winamp.exe", "Winamp"),
    ("aimp.exe", "AIMP"),
    ("musicbee.exe", "MusicBee"),
    ("spotify.exe", "Spotify"),
    ("deezer.exe", "Deezer"),
];
#[cfg(windows)]
const BROWSERS: usize = 12;

#[cfg_attr(target_os = "linux", allow(dead_code))]
const SITES: [&str; 16] = [
    "YouTube Music", "YouTube", "Spotify", "SoundCloud", "Deezer", "Twitch", "Netflix", "Vimeo", "Prime Video",
    "Disney+", "Globoplay", "Crunchyroll", "Max", "Tidal", "Dailymotion", "Kick",
];

fn is_media(app: &str, title: &str, artist: &str) -> bool {
    let (app, lower) = (app.to_lowercase(), title.to_lowercase());
    !title.trim().is_empty()
        && !EDITORS.iter().any(|e| app.contains(e) || (artist.trim().is_empty() && lower.contains(e)))
}

fn app_name(id: &str) -> String {
    let low = id.to_lowercase();
    if low.len() == 16 && low.chars().all(|c| c.is_ascii_hexdigit()) {
        return "Firefox".into();
    }
    for (exe, name) in PLAYERS {
        if low.contains(exe.trim_end_matches(".exe")) {
            return name.into();
        }
    }
    let tail = id.rsplit(['!', '\\']).next().unwrap_or(id).trim_end_matches(".exe");
    if tail.eq_ignore_ascii_case("app") {
        let pack = id.split(['_', '!']).next().unwrap_or(id);
        return pack.rsplit('.').next().unwrap_or(pack).to_string();
    }
    tail.to_string()
}

#[cfg_attr(target_os = "linux", allow(dead_code))]
fn from_title(window: &str, browser: bool) -> Option<(String, String)> {
    let mut t = window.trim();
    if let Some((n, rest)) = t.strip_prefix('(').and_then(|r| r.split_once(") ")) {
        if n.chars().all(|c| c.is_ascii_digit() || c == '+') {
            t = rest;
        }
    }
    let t = t.replace('\u{a0}', " ").replace(" — ", " - ").replace(" – ", " - ").replace(" | ", " - ");
    let parts: Vec<&str> = t.split(" - ").map(str::trim).filter(|p| !p.is_empty()).collect();
    if !browser {
        let keep = if parts.len() > 1 { parts.len() - 1 } else { parts.len() };
        return (keep > 0).then(|| (parts[..keep].join(" - "), String::new()));
    }
    let at = parts.iter().rposition(|p| SITES.iter().any(|s| s.eq_ignore_ascii_case(p)))?;
    if at == 0 {
        return None;
    }
    Some((parts[..at].join(" - "), parts[at].to_string()))
}

fn announce(last: &mut (String, String), title: &str, artist: &str, playing: bool) -> bool {
    if !playing || title.trim().is_empty() || title.starts_with(UNNAMED) || (last.0 == title && last.1 == artist) {
        return false;
    }
    *last = (title.to_string(), artist.to_string());
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editors_are_not_media() {
        assert!(!is_media("Chrome", "Clipchamp - free video editor", ""));
        assert!(!is_media("Clipchamp.Clipchamp_yxz26nhyzhsrt!App", "Projeto", "Eu"));
        assert!(!is_media("chrome.exe", "", ""));
        assert!(is_media("Spotify.exe", "Faixa", "Artista"));
        assert!(is_media("msedge", "Um filme", ""));
        assert!(is_media("Chrome", "Tutorial de CapCut", "Canal"));
    }

    #[test]
    fn only_new_named_tracks_are_announced() {
        let mut last = (String::new(), String::new());
        assert!(!announce(&mut last, "", "", true));
        assert!(!announce(&mut last, "  ", "x", true));
        assert!(announce(&mut last, "Faixa", "Artista", true));
        assert!(!announce(&mut last, "", "", true));
        assert!(!announce(&mut last, "Faixa", "Artista", true));
        assert!(!announce(&mut last, "Outra", "Artista", false));
        assert!(announce(&mut last, "Outra", "Artista", true));
        assert!(!announce(&mut last, "Tocando no Brave", "", true));
        assert!(!announce(&mut last, "Outra", "Artista", true));
    }

    #[test]
    fn the_cover_gives_the_color() {
        let paint = |bgr: [u8; 3]| [bgr[0], bgr[1], bgr[2], 255].repeat(160 * 160);
        let red = tone(&paint([20, 30, 200])).unwrap();
        assert!(red >> 16 > 230 && (red & 0xFF) < 90, "{red:06x}");
        assert_eq!(tone(&paint([128, 128, 128])), None);
        assert_eq!(tone(&paint([0, 0, 0])), None);
    }

    #[test]
    fn browser_titles_become_tracks() {
        let t = |s: &str| from_title(s, true);
        assert_eq!(t("(3) Banda - Faixa - YouTube — Mozilla Firefox"), Some(("Banda - Faixa".into(), "YouTube".into())));
        assert_eq!(t("Faixa | Spotify - Google Chrome"), Some(("Faixa".into(), "Spotify".into())));
        assert_eq!(t("Minha planilha - Google Chrome"), None);
        assert_eq!(t("YouTube — Mozilla Firefox"), None);
        assert_eq!(from_title("filme.mkv - VLC media player", false), Some(("filme.mkv".into(), String::new())));
    }

    #[test]
    fn app_names() {
        assert_eq!(app_name("308046B0AF4A39CB"), "Firefox");
        assert_eq!(app_name("Spotify.exe"), "Spotify");
        assert_eq!(app_name("Clipchamp.Clipchamp_yxz26nhyzhsrt!App"), "Clipchamp");
    }
}
