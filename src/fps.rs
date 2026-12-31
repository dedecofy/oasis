use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{Arc, Mutex};

#[cfg(windows)]
mod etw;
#[cfg(windows)]
use etw as source;

#[cfg(target_os = "linux")]
#[path = "linux/present.rs"]
mod present;
#[cfg(target_os = "linux")]
use present as source;

pub use source::{flush, start, stop_if_owner};

use crate::plat::{self, Win};
use crate::win;

const SESSION: &str = "OasisFpsSession";
const TEST_SESSION: &str = "OasisFpsTeste";
#[cfg(windows)]
const NOT_GAMES: [&str; 17] = [
    "explorer.exe", "dwm.exe", "searchhost.exe", "shellexperiencehost.exe", "applicationframehost.exe",
    "chrome.exe", "msedge.exe", "firefox.exe", "brave.exe", "opera.exe", "discord.exe", "radeonsoftware.exe",
    "steam.exe", "steamwebhelper.exe", "obs64.exe", "claude.exe", "windowsterminal.exe",
];
#[cfg(target_os = "linux")]
const NOT_GAMES: [&str; 45] = [
    "gnome-shell", "plasmashell", "kwin_wayland", "kwin_x11", "xwayland", "nautilus", "dolphin", "nemo", "thunar",
    "firefox", "firefox-bin", "chrome", "chromium", "brave", "msedge", "opera", "vivaldi-bin", "zen", "librewolf",
    "epiphany", "discord", "vesktop", "telegram-desktop", "spotify", "slack", "code", "codium", "electron",
    "steam", "steamwebhelper", "lutris", "heroic", "obs", "mpv", "vlc", "totem", "celluloid", "gnome-terminal-server",
    "konsole", "kitty", "alacritty", "ghostty", "wezterm-gui", "explorer.exe", "claude",
];
const HOLD_SECS: i64 = 4;
const KEEP: usize = 6000;

#[derive(Default)]
struct Frames {
    src: [VecDeque<i64>; 3],
}

pub struct FpsState {
    frames: Mutex<HashMap<u32, Frames>>,
    pub active: AtomicBool,
    pub error: Mutex<String>,
    freq: i64,
    #[cfg_attr(target_os = "linux", allow(dead_code))]
    session: &'static str,
    memory: Mutex<Memory>,
}

#[derive(Default)]
struct Memory {
    game: u32,
    last: FpsStats,
    last_at: i64,
}

#[derive(Clone, Default)]
pub struct FpsStats {
    pub active: bool,
    pub capturing: bool,
    pub process: String,
    pub pid: u32,
    pub fps: f32,
    pub frametime: f32,
    pub average: f32,
    pub low1: f32,
    pub low01: f32,
    pub history: Vec<f32>,
    pub in_game: bool,
}

#[derive(Default, Clone, PartialEq)]
pub struct Rules {
    pub only_list: bool,
    pub fullscreen_only: bool,
    pub yes: Vec<String>,
    pub no: Vec<String>,
}

fn not_a_game(name: &str) -> bool {
    let bare = |n: &str| n.to_ascii_lowercase().trim_end_matches(".exe").to_string();
    let name = bare(name);
    NOT_GAMES.iter().any(|n| bare(n) == name)
}

fn named(list: &[String], name: &str) -> bool {
    list.iter().any(|n| n.eq_ignore_ascii_case(name))
}

impl Rules {
    fn allows(&self, name: &str) -> bool {
        !named(&self.no, name) && (!self.only_list || named(&self.yes, name))
    }

    fn is_game(&self, name: &str, fps: f32, fullscreen: bool, known: bool) -> bool {
        if !self.allows(name) {
            return false;
        }
        if named(&self.yes, name) {
            return fps >= 5.0;
        }
        if not_a_game(name) {
            return false;
        }
        if known {
            return fps >= 5.0;
        }
        if self.fullscreen_only {
            return fps >= 20.0 && fullscreen;
        }
        fps >= 40.0 || fps >= 20.0 && fullscreen
    }
}

static RULES: Mutex<Rules> = Mutex::new(Rules { only_list: false, fullscreen_only: false, yes: Vec::new(), no: Vec::new() });
static SEEN: Mutex<Vec<String>> = Mutex::new(Vec::new());

pub fn set_rules(only_list: bool, fullscreen_only: bool, yes: &[String], no: &[String]) {
    let Ok(mut r) = RULES.lock() else { return };
    if r.only_list != only_list || r.fullscreen_only != fullscreen_only || r.yes != yes || r.no != no {
        *r = Rules { only_list, fullscreen_only, yes: yes.to_vec(), no: no.to_vec() };
    }
}

pub fn seen() -> Vec<String> {
    SEEN.lock().map(|s| s.clone()).unwrap_or_default()
}

fn remember(name: &str) {
    let Ok(mut seen) = SEEN.lock() else { return };
    if name.is_empty() || named(&seen, name) || not_a_game(name) {
        return;
    }
    if seen.len() >= 8 {
        seen.remove(0);
    }
    seen.push(name.to_string());
}

impl FpsState {
    pub fn new() -> Arc<FpsState> {
        Self::named(SESSION)
    }

    fn named(session: &'static str) -> Arc<FpsState> {
        Arc::new(FpsState {
            frames: Mutex::new(HashMap::new()),
            active: AtomicBool::new(false),
            error: Mutex::new(String::new()),
            freq: source::freq(),
            session,
            memory: Default::default(),
        })
    }
}

pub fn compute(stamps: &[i64], freq: i64, now: i64) -> Option<FpsStats> {
    if stamps.len() < 2 || now - stamps[stamps.len() - 1] > freq * 2 {
        return None;
    }
    let time = |w: &[i64]| ((w[1] - w[0]) as f64 / freq as f64 * 1000.0) as f32;
    let ms: Vec<f32> = stamps.windows(2).map(time).filter(|&ms| ms < 1000.0).collect();
    if ms.is_empty() {
        return None;
    }
    let recent_from = stamps[stamps.len() - 1] - freq;
    let count = stamps.windows(2).rev().take_while(|w| w[1] > recent_from).filter(|w| time(w) < 1000.0).count();
    let recent = &ms[ms.len() - count.clamp(1, ms.len())..];
    let mean = recent.iter().sum::<f32>() / recent.len() as f32;
    let all = ms.iter().sum::<f32>() / ms.len() as f32;

    let mut sorted = ms.clone();
    sorted.sort_by(|a, b| b.total_cmp(a));
    let low = |fraction: f32| {
        let n = ((sorted.len() as f32 * fraction).ceil() as usize).max(1);
        let avg = sorted[..n].iter().sum::<f32>() / n as f32;
        1000.0 / avg.max(0.001)
    };
    Some(FpsStats {
        active: true,
        fps: 1000.0 / mean.max(0.001),
        frametime: mean,
        average: 1000.0 / all.max(0.001),
        low1: low(0.01),
        low01: low(0.001),
        history: ms[ms.len().saturating_sub(160)..].to_vec(),
        ..Default::default()
    })
}

pub fn foreground_fullscreen() -> Option<(Win, u32)> {
    let (w, pid) = plat::foreground();
    (w.0 != 0 && pid != std::process::id() && plat::is_fullscreen(w)).then_some((w, pid))
}

#[cfg(windows)]
const CAPTURE_TOOLS: [&str; 7] =
    ["snippingtool.exe", "screenclippinghost.exe", "screensketch.exe", "gamebar.exe", "sharex.exe", "lightshot.exe", "flameshot.exe"];
#[cfg(target_os = "linux")]
const CAPTURE_TOOLS: [&str; 7] =
    ["spectacle", "flameshot", "gnome-screenshot", "ksnip", "xfce4-screenshooter", "mate-screenshot", "deepin-screen-recorder"];

pub fn capture_overlay() -> bool {
    static SEEN: AtomicIsize = AtomicIsize::new(0);
    static IS: AtomicBool = AtomicBool::new(false);
    let Some((w, pid)) = foreground_fullscreen() else { return false };
    if SEEN.swap(w.0, Ordering::Relaxed) != w.0 {
        let name = win::process_name(pid);
        IS.store(CAPTURE_TOOLS.iter().any(|t| name.eq_ignore_ascii_case(t)), Ordering::Relaxed);
    }
    IS.load(Ordering::Relaxed)
}

fn best_source(counts: [usize; 3]) -> Option<usize> {
    let most = (0..3).max_by_key(|&i| counts[i])?;
    if counts[most] == 0 {
        return None;
    }
    Some((0..2).find(|&i| counts[i] > 0 && counts[i] * 5 >= counts[most] * 2).unwrap_or(most))
}

fn measure(state: &FpsState, pid: u32, window_secs: u32, t: i64) -> Option<FpsStats> {
    let from = t - state.freq * window_secs as i64;
    let stamps: Vec<i64> = {
        let map = state.frames.lock().ok()?;
        let f = map.get(&pid)?;
        let lately = |q: &VecDeque<i64>| q.iter().rev().take_while(|&&x| t - x < state.freq * 3 / 2).count();
        let q = &f.src[best_source([lately(&f.src[0]), lately(&f.src[1]), lately(&f.src[2])])?];
        q.iter().copied().filter(|&x| x >= from).collect()
    };
    let mut out = compute(&stamps, state.freq, t)?;
    out.pid = pid;
    Some(out)
}

pub fn stats(state: &FpsState, window_secs: u32) -> FpsStats {
    if !state.active.load(Ordering::SeqCst) {
        return FpsStats::default();
    }
    let nothing = FpsStats { capturing: true, ..Default::default() };
    let (front_win, pid) = plat::foreground();
    let t = source::now();
    let Ok(mut memory) = state.memory.lock() else { return nothing };

    let mine = pid == 0 || pid == std::process::id();
    let mut front = if mine { None } else { measure(state, pid, window_secs, t) };
    let mut game = false;
    let rules = RULES.lock().map(|r| r.clone()).unwrap_or_default();
    if let Some(f) = &mut front {
        f.process = win::process_name(pid);
        if f.fps >= 15.0 {
            remember(&f.process);
        }
        game = rules.is_game(&f.process, f.fps, plat::is_fullscreen(front_win), pid == memory.game);
        f.in_game = game;
    }
    if game {
        memory.game = pid;
    }
    let kept = (!game && memory.game != 0 && memory.game != pid)
        .then(|| measure(state, memory.game, window_secs, t))
        .flatten()
        .filter(|f| f.fps >= 5.0)
        .map(|mut f| {
            f.process = win::process_name(f.pid);
            f.in_game = true;
            f
        })
        .filter(|f| rules.allows(&f.process));

    match kept.or(front.filter(|f| f.in_game)) {
        Some(mut out) => {
            out.capturing = true;
            memory.last = out.clone();
            memory.last_at = t;
            out
        }
        None if memory.last.active && t - memory.last_at < state.freq * HOLD_SECS => memory.last.clone(),
        None => nothing,
    }
}

pub fn selftest(secs: u64, path: &str) {
    let state = FpsState::named(TEST_SESSION);
    start(state.clone());
    let started = std::time::Instant::now();
    let mut shown = String::new();
    while started.elapsed() < std::time::Duration::from_secs(secs) {
        std::thread::sleep(std::time::Duration::from_millis(500));
        flush(&state);
        std::thread::sleep(std::time::Duration::from_millis(50));
        let s = stats(&state, 20);
        shown += &format!(
            "t={:.1} mostra ativo={} pid={} {} fps={:.1} low1={:.1} jogo={}\n",
            started.elapsed().as_secs_f32(), s.active, s.pid, s.process, s.fps, s.low1, s.in_game
        );
    }
    flush(&state);
    std::thread::sleep(std::time::Duration::from_millis(300));
    let mut report = format!("ativo={} erro={}\n{shown}", state.active.load(Ordering::SeqCst), state.error.lock().unwrap());
    let t = source::now();
    if let Ok(map) = state.frames.lock() {
        for (pid, f) in map.iter() {
            for (i, q) in f.src.iter().enumerate() {
                let stamps: Vec<i64> = q.iter().copied().collect();
                if let Some(s) = stamps.last().and_then(|&last| compute(&stamps, state.freq, last)) {
                    report += &format!(
                        "pid={pid} {} fonte={i} quadros={} fps={:.1} media={:.1} low1={:.1} frametime={:.2} parado_ha={:.2}s\n",
                        win::process_name(*pid),
                        stamps.len(),
                        s.fps,
                        s.average,
                        s.low1,
                        s.frametime,
                        (t - stamps[stamps.len() - 1]) as f64 / state.freq as f64
                    );
                }
            }
        }
    }
    stop_if_owner(&state);
    let _ = std::fs::write(path, report);
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_user_choice_wins() {
        let mut r = Rules::default();
        assert!(r.is_game("scrcpy.exe", 48.0, false, false));
        assert!(!r.is_game("chrome.exe", 60.0, true, false));
        r.no.push("SCRCPY.exe".into());
        assert!(!r.is_game("scrcpy.exe", 48.0, true, true));
        r.yes.push("lento.exe".into());
        assert!(r.is_game("lento.exe", 12.0, false, false));
        r.fullscreen_only = true;
        assert!(!r.is_game("janela.exe", 60.0, false, false));
        assert!(r.is_game("cheia.exe", 60.0, true, false));
        r.only_list = true;
        assert!(!r.is_game("cheia.exe", 60.0, true, true));
        assert!(r.is_game("lento.exe", 30.0, false, false));
    }

    #[test]
    fn steady_100fps_with_one_stutter() {
        let freq = 1_000_000;
        let mut t = 0;
        let mut stamps = vec![0];
        for i in 0..200 {
            t += if i == 50 { 50_000 } else { 10_000 };
            stamps.push(t);
        }
        let s = compute(&stamps, freq, t).unwrap();
        assert!((s.fps - 100.0).abs() < 0.5, "fps {}", s.fps);
        assert!((s.low1 - 33.33).abs() < 0.5, "low1 {}", s.low1);
        assert!((s.low01 - 20.0).abs() < 0.5, "low01 {}", s.low01);
    }

    #[test]
    fn right_source_is_counted() {
        assert_eq!(best_source([60, 0, 60]), Some(0));
        assert_eq!(best_source([60, 0, 120]), Some(0));
        assert_eq!(best_source([3, 0, 500]), Some(2));
        assert_eq!(best_source([0, 0, 0]), None);
    }

    #[test]
    fn a_pause_does_not_ruin_the_lows() {
        let mut stamps: Vec<i64> = (0..100).map(|i| i * 10_000).collect();
        stamps.extend((0..100).map(|i| 6_000_000 + i * 10_000));
        let s = compute(&stamps, 1_000_000, 6_990_000).unwrap();
        assert!((s.low1 - 100.0).abs() < 0.5 && (s.fps - 100.0).abs() < 0.5, "{} {}", s.low1, s.fps);
    }

    #[test]
    fn stale_data_is_ignored() {
        assert!(compute(&[0, 10_000, 20_000], 1_000_000, 10_000_000).is_none());
    }
}
