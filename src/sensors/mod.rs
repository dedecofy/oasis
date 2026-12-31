#[cfg(windows)]
mod gpu;
#[cfg(windows)]
mod hwinfo;
#[cfg(windows)]
mod pdh;
#[cfg(windows)]
mod sys;
#[cfg(windows)]
mod win32;
#[cfg(windows)]
use win32 as source;
#[cfg(windows)]
pub use gpu::dump;

#[cfg(target_os = "linux")]
#[path = "../linux/gpu.rs"]
mod gpu;
#[cfg(target_os = "linux")]
#[path = "../linux/sensors.rs"]
mod source;
#[cfg(target_os = "linux")]
#[path = "../linux/sys.rs"]
mod sys;
#[cfg(target_os = "linux")]
pub use source::dump;

mod nvml;

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::fps::{self, FpsState, FpsStats};
use crate::plat::{post, Wake};
use source::local_time;

pub use sys::memory;

pub const HISTORY: usize = 90;

#[derive(Clone, Default)]
pub struct Cpu {
    pub name: String,
    pub cores: u32,
    pub threads: u32,
    pub base_mhz: u32,
    pub mhz: f32,
    pub usage: f32,
    pub per_core: Vec<f32>,
    pub temp: Option<f32>,
    pub watts: f32,
    pub watts_real: bool,
    pub tdp: f32,
}

#[derive(Clone, Default)]
pub struct Gpu {
    pub name: String,
    pub vendor: u32,
    pub driver: String,
    pub source: &'static str,
    pub usage: f32,
    pub temp: Option<f32>,
    pub hotspot: Option<f32>,
    pub mem_temp: Option<f32>,
    pub watts: Option<f32>,
    pub clock: Option<f32>,
    pub mem_clock: Option<f32>,
    pub fan_rpm: Option<f32>,
    pub fan_pct: Option<f32>,
    pub voltage: Option<f32>,
    pub vram_used: u64,
    pub vram_total: u64,
}

#[derive(Clone, Default)]
pub struct Ram {
    pub total: u64,
    pub used: u64,
    pub avail: u64,
    pub load: f32,
    pub cached: u64,
    pub commit_used: u64,
    pub commit_total: u64,
    pub paged: u64,
    pub nonpaged: u64,
    pub processes: u32,
    pub threads: u32,
    pub handles: u32,
    pub speed: u32,
    pub kind: String,
    pub modules: Vec<String>,
    pub slots_used: u32,
    pub slots_total: u32,
}

#[derive(Clone, Default)]
pub struct Drive {
    pub letter: String,
    pub label: String,
    pub fs: String,
    pub total: u64,
    pub free: u64,
    pub removable: bool,
}

#[derive(Clone, Default)]
pub struct Disk {
    pub drives: Vec<Drive>,
    pub read_bps: f64,
    pub write_bps: f64,
    pub active: f32,
}

#[derive(Clone, Default)]
pub struct Net {
    pub ready: bool,
    pub up: bool,
    pub name: String,
    pub ip: String,
    pub link_mbps: u64,
    pub down_bps: f64,
    pub up_bps: f64,
    pub session_down: u64,
    pub session_up: u64,
}

#[derive(Clone, Default)]
pub struct Battery {
    pub percent: u8,
    pub charging: bool,
    pub on_ac: bool,
    pub secs: Option<u32>,
    pub rate_w: Option<f32>,
}

#[derive(Clone, Default)]
pub struct Power {
    pub total: f32,
    pub measured: bool,
    pub cpu: f32,
    pub gpu: f32,
    pub gpu_real: bool,
    pub other: f32,
    pub session_wh: f64,
}

#[derive(Clone, Default)]
pub struct Sys {
    pub os: String,
    pub host: String,
    pub user: String,
    pub board: String,
    pub bios: String,
    pub uptime: u64,
    pub screens: Vec<String>,
}

#[derive(Clone, Default)]
pub struct Proc {
    pub name: String,
    pub pids: Vec<u32>,
    pub mem: u64,
    pub cpu: f32,
}

#[derive(Clone, Default)]
pub struct History {
    pub cpu: VecDeque<f32>,
    pub gpu: VecDeque<f32>,
    pub ram: VecDeque<f32>,
    pub down: VecDeque<f32>,
    pub up: VecDeque<f32>,
    pub watts: VecDeque<f32>,
    pub vram: VecDeque<f32>,
    pub disk: VecDeque<f32>,
    pub cpu_temp: VecDeque<f32>,
    pub gpu_temp: VecDeque<f32>,
}

#[derive(Clone, Default)]
pub struct Snapshot {
    pub cpu: Cpu,
    pub gpu: Gpu,
    pub ram: Ram,
    pub disk: Disk,
    pub net: Net,
    pub battery: Option<Battery>,
    pub power: Power,
    pub sys: Sys,
    pub fps: FpsStats,
    pub procs: Vec<Proc>,
    pub hist: History,
    pub clock: String,
}

#[derive(Clone, Copy)]
pub struct PowerCfg {
    pub tdp: f32,
    pub base: f32,
    pub psu_eff: f32,
    pub fps_window: u32,
}

pub struct Shared {
    pub snap: Mutex<Snapshot>,
    pub interval_ms: AtomicU32,
    pub want_procs: AtomicBool,
    pub cfg: Mutex<PowerCfg>,
}

fn push(q: &mut VecDeque<f32>, v: f32) {
    if q.len() >= HISTORY {
        q.pop_front();
    }
    q.push_back(v);
}

pub struct Now {
    pub year: u32,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    #[cfg_attr(target_os = "linux", allow(dead_code))]
    pub second: u32,
}

pub fn hour() -> u32 {
    local_time().hour
}

pub fn date() -> String {
    let t = local_time();
    format!("{:02}/{:02}/{}", t.day, t.month, t.year)
}

pub fn today() -> u32 {
    let t = local_time();
    t.year * 10_000 + t.month * 100 + t.day
}

pub fn minute() -> u32 {
    let t = local_time();
    t.hour * 60 + t.minute
}

pub fn clock() -> String {
    let t = local_time();
    format!("{:02}:{:02}", t.hour, t.minute)
}

pub fn guess_tdp(name: &str, cores: u32) -> f32 {
    let u = name.to_uppercase();
    if u.contains("XEON") {
        return if u.contains("E5-26") {
            if cores >= 14 {
                120.0
            } else {
                135.0
            }
        } else {
            95.0
        };
    }
    let model = u.split(|c: char| !c.is_ascii_alphanumeric()).find(|t| t.len() >= 4 && t.chars().any(|c| c.is_ascii_digit()) && t.chars().filter(|c| c.is_ascii_digit()).count() >= 3);
    match model {
        Some(m) if m.ends_with('U') => 15.0,
        Some(m) if m.ends_with("HX") => 55.0,
        Some(m) if m.ends_with('H') || m.ends_with("HS") => 45.0,
        Some(m) if m.ends_with('K') || m.ends_with("KF") => 125.0,
        Some(m) if m.ends_with("X3D") => 120.0,
        Some(m) if m == "5600X" || m == "9600X" || m == "9700X" => 65.0,
        Some(m) if m.ends_with('X') => 105.0,
        _ => 65.0,
    }
}

#[derive(Default)]
pub struct Reading {
    pub usage: f32,
    pub per_core: Vec<f32>,
    pub ratio: f32,
    pub temp: Option<f32>,
    pub watts: Option<f32>,
    pub read_bps: f64,
    pub write_bps: f64,
    pub disk_active: f32,
}

pub fn start(shared: Arc<Shared>, fps_state: Arc<FpsState>, notify: isize) {
    std::thread::Builder::new()
        .name("sensores".into())
        .spawn(move || run(shared, fps_state, notify))
        .ok();
}

fn network_thread(shared: Arc<Shared>) -> Arc<Mutex<Net>> {
    let out = Arc::new(Mutex::new(Net::default()));
    let target = out.clone();
    let body = move || {
        let first = sys::network();
        let (base_rx, base_tx) = (first.rx, first.tx);
        let (mut last_rx, mut last_tx, mut last) = (first.rx, first.tx, Instant::now());
        let mut ip = String::new();
        let mut ip_at: Option<Instant> = None;
        std::thread::sleep(Duration::from_millis(250));
        loop {
            let net = sys::network();
            let dt = last.elapsed().as_secs_f64().max(0.05);
            last = Instant::now();
            if ip_at.map_or(true, |t| t.elapsed() > Duration::from_secs(10)) {
                ip_at = Some(Instant::now());
                ip = sys::local_ip();
            }
            *target.lock().unwrap() = Net {
                ready: true,
                down_bps: net.rx.saturating_sub(last_rx) as f64 / dt,
                up_bps: net.tx.saturating_sub(last_tx) as f64 / dt,
                session_down: net.rx.saturating_sub(base_rx),
                session_up: net.tx.saturating_sub(base_tx),
                up: net.up,
                name: net.name,
                link_mbps: net.link_mbps,
                ip: ip.clone(),
            };
            (last_rx, last_tx) = (net.rx, net.tx);
            std::thread::sleep(Duration::from_millis(shared.interval_ms.load(Ordering::Relaxed).max(500) as u64));
        }
    };
    std::thread::Builder::new().name("rede".into()).spawn(body).ok();
    out
}

fn run(shared: Arc<Shared>, fps_state: Arc<FpsState>, notify: isize) {
    let mut s = Snapshot::default();
    let (name, mhz, cores, threads) = sys::cpu_static();
    let tdp_guess = guess_tdp(&name, cores);
    s.cpu = Cpu { name, cores, threads, base_mhz: mhz, mhz: mhz as f32, ..Default::default() };
    s.sys = sys::system();
    sys::memory_modules(&mut s.ram);

    let mut source = source::Source::new(&s.cpu);
    let mut procs = sys::ProcReader::default();
    let mut cpu_watts: VecDeque<(Instant, f32)> = VecDeque::new();

    let network = network_thread(shared.clone());
    let mut last = Instant::now();
    let mut slow: Option<Instant> = None;
    let mut charted: Option<Instant> = None;
    let mut listed: Option<Instant> = None;
    std::thread::sleep(Duration::from_millis(250));

    loop {
        let cfg = *shared.cfg.lock().unwrap();
        let interval = Duration::from_millis(shared.interval_ms.load(Ordering::Relaxed) as u64);
        let window = interval.max(Duration::from_secs(1));
        fps::flush(&fps_state);
        let dt = last.elapsed().as_secs_f64().max(0.05);
        last = Instant::now();
        let now = source.read(window);

        let (usage, ratio) = (now.usage, now.ratio);
        s.cpu.usage = usage;
        s.cpu.per_core = now.per_core;
        s.cpu.mhz = s.cpu.base_mhz as f32 * ratio;
        s.cpu.temp = now.temp;
        s.cpu.tdp = if cfg.tdp > 0.0 { cfg.tdp } else { tdp_guess };
        s.cpu.watts_real = now.watts.is_some();
        let measured = now.watts.map(|w| {
            cpu_watts.push_back((Instant::now(), w));
            cpu_watts.retain(|v| v.0.elapsed() <= window);
            cpu_watts.iter().map(|v| v.1).sum::<f32>() / cpu_watts.len() as f32
        });
        s.cpu.watts = measured.unwrap_or_else(|| {
            let idle_w = s.cpu.tdp * 0.18;
            idle_w + (s.cpu.tdp - idle_w) * (usage / 100.0).powf(0.85) * ratio.clamp(0.6, 1.15)
        });

        sys::memory(&mut s.ram);
        s.gpu = source.gpu(window);

        s.disk.read_bps = now.read_bps;
        s.disk.write_bps = now.write_bps;
        s.disk.active = now.disk_active;

        s.net = network.lock().unwrap().clone();

        s.battery = sys::battery();

        if slow.map_or(true, |t| t.elapsed() > Duration::from_secs(10)) {
            slow = Some(Instant::now());
            s.disk.drives = sys::drives();
            s.sys.screens = sys::screens();
        }
        s.sys.uptime = source::uptime();
        s.clock = clock();

        let p = &mut s.power;
        p.cpu = s.cpu.watts;
        p.gpu_real = s.gpu.watts.is_some();
        let inside = cfg!(target_os = "linux") && s.gpu.vendor == 0x8086 && s.gpu.vram_total < 2 << 30;
        p.gpu = s.gpu.watts.unwrap_or(if inside { 1.0 + s.gpu.usage * 0.15 } else { 8.0 + s.gpu.usage * 1.1 });
        p.other = cfg.base;
        let discharging = s.battery.as_ref().filter(|b| !b.on_ac).and_then(|b| b.rate_w);
        p.measured = discharging.is_some();
        p.total = discharging.unwrap_or((p.cpu + p.gpu + p.other) / cfg.psu_eff.max(0.5));
        p.session_wh += p.total as f64 * dt.min(10.0) / 3600.0;

        s.fps = fps::stats(&fps_state, cfg.fps_window);

        if !shared.want_procs.load(Ordering::Relaxed) {
            s.procs = Vec::new();
        } else if s.procs.is_empty() || listed.map_or(true, |t| t.elapsed() >= Duration::from_millis(950)) {
            listed = Some(Instant::now());
            s.procs = procs.read(threads);
        }

        if charted.map_or(true, |t| t.elapsed() + Duration::from_millis(30) >= interval.max(Duration::from_secs(1))) {
            charted = Some(Instant::now());
            push(&mut s.hist.cpu, s.cpu.usage);
            push(&mut s.hist.gpu, s.gpu.usage);
            push(&mut s.hist.ram, s.ram.load);
            push(&mut s.hist.down, s.net.down_bps as f32);
            push(&mut s.hist.up, s.net.up_bps as f32);
            push(&mut s.hist.watts, s.power.total);
            push(&mut s.hist.vram, s.gpu.vram_used as f32 / s.gpu.vram_total.max(1) as f32 * 100.0);
            push(&mut s.hist.disk, (s.disk.read_bps + s.disk.write_bps) as f32);
            push(&mut s.hist.cpu_temp, s.cpu.temp.unwrap_or(0.0));
            push(&mut s.hist.gpu_temp, s.gpu.temp.unwrap_or(0.0));
        }

        *shared.snap.lock().unwrap() = s.clone();
        post(notify, Wake::Data);

        let mut sampled = Instant::now();
        loop {
            let want = Duration::from_millis(shared.interval_ms.load(Ordering::Relaxed) as u64);
            let gone = last.elapsed();
            if gone >= want {
                break;
            }
            std::thread::sleep(Duration::from_millis(50).min(want - gone));
            if sampled.elapsed() >= Duration::from_millis(100) && last.elapsed() + Duration::from_millis(30) < want {
                sampled = Instant::now();
                source.sample();
            }
        }
    }
}

#[cfg(test)]
mod tdp_tests {
    use super::guess_tdp;

    #[test]
    fn intel_and_amd_names() {
        for (name, cores, want) in [
            ("Intel(R) Xeon(R) CPU E5-2667 v4 @ 3.20GHz", 8, 135.0),
            ("12th Gen Intel(R) Core(TM) i5-12400F", 6, 65.0),
            ("Intel(R) Core(TM) i7-12700K", 12, 125.0),
            ("Intel(R) Core(TM) i5-1235U", 10, 15.0),
            ("AMD Ryzen 5 5600X 6-Core Processor", 6, 65.0),
            ("AMD Ryzen 7 5800X 8-Core Processor", 8, 105.0),
            ("AMD Ryzen 7 7800X3D 8-Core Processor", 8, 120.0),
            ("AMD Ryzen 7 7840HS w/ Radeon 780M Graphics", 8, 45.0),
            ("Processador", 4, 65.0),
        ] {
            assert_eq!(guess_tdp(name, cores), want, "{name}");
        }
    }
}
