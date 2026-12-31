use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use super::nvml::Nvml;
use super::Gpu;
use crate::linux::{at, list, name, number, text};
use crate::win;

const AMD: u32 = 0x1002;
const NVIDIA: u32 = 0x10DE;
const INTEL: u32 = 0x8086;

struct Card {
    dir: PathBuf,
    vendor: u32,
    id: u32,
    rev: u32,
    module: String,
    vram: u64,
}

fn hex(p: PathBuf) -> u32 {
    text(p).and_then(|t| u32::from_str_radix(t.trim_start_matches("0x"), 16).ok()).unwrap_or(0)
}

fn cards() -> Vec<Card> {
    let is_card = |p: &PathBuf| name(p).strip_prefix("card").is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
    let open = |dir: PathBuf| {
        let dev = dir.join("device");
        let vendor = hex(dev.join("vendor"));
        let module = std::fs::read_link(dev.join("driver")).map(|p| name(&p)).unwrap_or_default();
        let vram = number(dev.join("mem_info_vram_total")).or_else(|| number(dir.join("lmem_total_bytes"))).unwrap_or(0.0) as u64;
        (vendor != 0).then(|| Card { vendor, id: hex(dev.join("device")), rev: hex(dev.join("revision")), module, vram, dir })
    };
    list(at("/sys/class/drm")).into_iter().filter(is_card).filter_map(open).collect()
}

fn rank(c: &Card) -> u64 {
    match c.vendor {
        NVIDIA if c.module == "nvidia" => 8 << 30,
        NVIDIA => 1 << 30,
        AMD | INTEL => c.vram,
        _ => 0,
    }
}

fn read_lossy(paths: &[&str]) -> String {
    paths.iter().find_map(|p| std::fs::read(at(p)).ok()).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default()
}

fn amd_name(table: &str, id: u32, rev: u32) -> Option<String> {
    table.lines().find_map(|l| {
        let mut f = l.splitn(3, ',').map(str::trim);
        let hit = |v: Option<&str>, n: u32| v.and_then(|v| u32::from_str_radix(v, 16).ok()) == Some(n);
        (hit(f.next(), id) && hit(f.next(), rev)).then(|| f.next().unwrap_or("").to_string())
    })
}

fn pci_name(table: &str, vendor: u32, id: u32) -> Option<String> {
    let mut lines = table.lines().skip_while(|l| !l.starts_with(&format!("{vendor:04x}  "))).skip(1);
    let key = format!("\t{id:04x}  ");
    let full = lines.by_ref().take_while(|l| l.starts_with('\t') || l.starts_with('#')).find_map(|l| l.strip_prefix(&key))?;
    let short = full.rsplit_once('[').and_then(|(_, r)| r.split(']').next()).unwrap_or(full);
    let maker = match vendor {
        AMD => "AMD ",
        NVIDIA => "NVIDIA ",
        INTEL => "Intel ",
        _ => "",
    };
    Some(if short.starts_with(maker.trim()) { short.to_string() } else { format!("{maker}{short}") })
}

fn full_name(c: &Card) -> String {
    let nvidia = || {
        let info = list(at("/proc/driver/nvidia/gpus")).into_iter().next()?;
        text(info.join("information"))?.lines().find_map(|l| l.strip_prefix("Model:")).map(|m| m.trim().to_string())
    };
    let own = match c.vendor {
        AMD => amd_name(&read_lossy(&["/usr/share/libdrm/amdgpu.ids", "/opt/amdgpu/share/libdrm/amdgpu.ids"]), c.id, c.rev),
        NVIDIA => nvidia(),
        _ => None,
    };
    let listed = || pci_name(&read_lossy(&["/usr/share/hwdata/pci.ids", "/usr/share/misc/pci.ids", "/usr/share/pci.ids"]), c.vendor, c.id);
    own.filter(|n| !n.is_empty()).or_else(listed).unwrap_or_else(|| {
        match c.vendor {
            AMD => "Placa AMD",
            NVIDIA => "Placa NVIDIA",
            INTEL => "Placa Intel",
            _ => "Placa de vídeo",
        }
        .to_string()
    })
}

#[derive(Default)]
struct Clients {
    files: Vec<PathBuf>,
    found: Option<Instant>,
    last: HashMap<u64, (u64, u64)>,
    at: Option<Instant>,
    usage: Option<f32>,
}

fn client(info: &str) -> Option<(u64, u64, u64)> {
    let get = |k: &str| info.lines().find_map(|l| l.strip_prefix(k)).and_then(|v| v.split_whitespace().next()).and_then(|v| v.parse::<u64>().ok());
    let id = get("drm-client-id:")?;
    if let Some(ns) = get("drm-engine-render:") {
        return Some((id, ns, 0));
    }
    Some((id, get("drm-cycles-rcs:")?, get("drm-total-cycles-rcs:")?))
}

impl Clients {
    fn read(&mut self) -> Option<f32> {
        if self.at.is_some_and(|t| t.elapsed() < Duration::from_millis(900)) {
            return self.usage;
        }
        if self.found.map_or(true, |t| t.elapsed() > Duration::from_secs(6)) {
            self.found = Some(Instant::now());
            self.files.clear();
            for pid in win::pids() {
                let dir = at("/proc").join(pid.to_string());
                for fd in std::fs::read_dir(dir.join("fd")).into_iter().flatten().flatten() {
                    if std::fs::read_link(fd.path()).is_ok_and(|t| t.starts_with("/dev/dri")) {
                        self.files.push(dir.join("fdinfo").join(fd.file_name()));
                    }
                }
            }
        }
        let secs = self.at.map_or(0.0, |t| t.elapsed().as_secs_f64());
        self.at = Some(Instant::now());
        let (mut seen, mut now) = (HashSet::new(), HashMap::new());
        let mut busy = 0.0;
        for f in &self.files {
            let Some((id, used, all)) = std::fs::read_to_string(f).ok().and_then(|t| client(&t)) else { continue };
            if !seen.insert(id) {
                continue;
            }
            if let (Some(old), true) = (self.last.get(&id), secs > 0.1) {
                let spent = used.saturating_sub(old.0) as f64;
                busy += if all > 0 { spent / all.saturating_sub(old.1).max(1) as f64 } else { spent / 1e9 / secs };
            }
            now.insert(id, (used, all));
        }
        let first = self.last.is_empty();
        self.last = now;
        self.usage = (!self.last.is_empty() && !first).then(|| (busy * 100.0).clamp(0.0, 100.0) as f32);
        self.usage
    }
}

struct Files {
    dev: PathBuf,
    dir: PathBuf,
    hwmon: Option<PathBuf>,
    temps: Vec<(PathBuf, usize)>,
    busy: bool,
    clients: Clients,
    last: Option<(Instant, f64, f64)>,
    idle: Vec<PathBuf>,
    clock: Option<PathBuf>,
}

fn first(dir: &PathBuf, options: &[&str]) -> Option<PathBuf> {
    options.iter().map(|o| dir.join(o)).find(|p| number(p).is_some())
}

impl Files {
    fn new(c: &Card) -> Files {
        let dev = c.dir.join("device");
        let hwmon = list(dev.join("hwmon")).into_iter().next();
        let mut temps = Vec::new();
        if let Some(h) = &hwmon {
            for i in 1..=4 {
                let file = h.join(format!("temp{i}_input"));
                let kind = match text(h.join(format!("temp{i}_label"))).as_deref() {
                    Some("junction") => 1,
                    Some("mem" | "vram") => 2,
                    _ => 0,
                };
                if number(&file).is_some() && !temps.iter().any(|t: &(PathBuf, usize)| t.1 == kind) {
                    temps.push((file, kind));
                }
            }
        }
        let act = ["gt/gt0/rps_act_freq_mhz", "gt_act_freq_mhz", "device/tile0/gt0/freq0/act_freq"];
        let rc6 = ["gt/gt0/rc6_residency_ms", "power/rc6_residency_ms", "device/tile0/gt0/gtidle/idle_residency_ms"];
        Files {
            busy: number(dev.join("gpu_busy_percent")).is_some(),
            clock: first(&c.dir, &act),
            idle: first(&c.dir, &rc6).into_iter().collect(),
            dir: c.dir.clone(),
            dev,
            hwmon,
            temps,
            clients: Clients::default(),
            last: None,
        }
    }

    fn read(&mut self, g: &mut Gpu) {
        if self.busy {
            g.usage = number(self.dev.join("gpu_busy_percent")).unwrap_or(0.0) as f32;
        }
        g.vram_total = number(self.dev.join("mem_info_vram_total")).or_else(|| number(self.dir.join("lmem_total_bytes"))).unwrap_or(0.0) as u64;
        g.vram_used = number(self.dev.join("mem_info_vram_used")).unwrap_or(0.0) as u64;
        for (file, kind) in &self.temps {
            let v = number(file).map(|v| v as f32 / 1000.0).filter(|v| *v > 1.0 && *v < 150.0);
            match kind {
                0 => g.temp = v,
                1 => g.hotspot = v,
                _ => g.mem_temp = v,
            }
        }
        g.temp = g.temp.or(g.hotspot);
        let mut energy = 0.0;
        if let Some(h) = &self.hwmon {
            let get = |f: &str| number(h.join(f)).map(|v| v as f32);
            g.watts = get("power1_average").or_else(|| get("power1_input")).map(|v| v / 1e6).filter(|v| *v > 0.0);
            g.clock = get("freq1_input").map(|v| v / 1e6);
            g.mem_clock = get("freq2_input").map(|v| v / 1e6);
            g.fan_rpm = get("fan1_input");
            g.fan_pct = get("pwm1").map(|v| v / get("pwm1_max").filter(|m| *m > 0.0).unwrap_or(255.0) * 100.0);
            g.voltage = get("in0_input").map(|v| v / 1000.0).filter(|v| *v > 0.0);
            energy = number(h.join("energy1_input")).unwrap_or(0.0);
        }
        if let Some(f) = &self.clock {
            g.clock = number(f).map(|v| v as f32);
        }
        if self.busy && energy == 0.0 {
            return;
        }
        let idle = self.idle.first().and_then(number).unwrap_or(0.0);
        let now = Instant::now();
        let mut awake = None;
        if let Some((at, old_idle, old_energy)) = self.last {
            let secs = (now - at).as_secs_f64();
            if secs < 0.09 {
                return;
            }
            awake = (!self.idle.is_empty()).then(|| (100.0 - (idle - old_idle) / secs / 10.0).clamp(0.0, 100.0) as f32);
            if energy > old_energy && old_energy > 0.0 {
                g.watts = g.watts.or(Some(((energy - old_energy) / 1e6 / secs) as f32));
            }
        }
        self.last = Some((now, idle, energy));
        if !self.busy {
            g.usage = self.clients.read().or(awake).unwrap_or(0.0);
        }
    }
}

enum Driver {
    Nothing,
    Files(Files),
    Nvidia(Option<Nvml>),
}

pub struct GpuReader {
    driver: Driver,
    base: Gpu,
    power: Option<PathBuf>,
    hybrid: bool,
    quiet: Option<Instant>,
    tried: Option<Instant>,
    recent: VecDeque<(Instant, [f32; 4])>,
}

impl GpuReader {
    pub fn new() -> GpuReader {
        let mut all = cards();
        all.sort_by_key(|c| std::cmp::Reverse(rank(c)));
        let mut base = Gpu { source: "Sistema", name: "Nenhuma placa de vídeo".into(), ..Default::default() };
        let mut driver = Driver::Nothing;
        let mut power = None;
        if let Some(c) = all.first() {
            base.name = full_name(c);
            base.vendor = c.vendor;
            let version = text(at(&format!("/sys/module/{}/version", c.module))).unwrap_or_default();
            base.driver = format!("{} {version}", c.module).trim().to_string();
            power = Some(c.dir.join("device/power/runtime_status"));
            if c.vendor == NVIDIA && c.module == "nvidia" {
                base.source = "Driver NVIDIA";
                driver = Driver::Nvidia(None);
            } else {
                base.source = match c.vendor {
                    AMD => "Driver AMD",
                    INTEL => "Driver Intel",
                    _ => "Driver do Linux",
                };
                driver = Driver::Files(Files::new(c));
            }
        } else if let Some(n) = unsafe { Nvml::load() } {
            base.name = "Placa NVIDIA".into();
            base.vendor = NVIDIA;
            base.source = "Driver NVIDIA";
            driver = Driver::Nvidia(Some(n));
        }
        GpuReader { driver, base, power, hybrid: all.len() > 1, quiet: None, tried: None, recent: VecDeque::new() }
    }

    fn asleep(&self) -> bool {
        self.power.as_ref().is_some_and(|p| text(p).as_deref() == Some("suspended"))
    }

    fn driver(&mut self, g: &mut Gpu) -> bool {
        if self.asleep() {
            if let Driver::Nvidia(n) = &mut self.driver {
                *n = None;
            }
            return false;
        }
        match &mut self.driver {
            Driver::Nothing => {}
            Driver::Files(f) => f.read(g),
            Driver::Nvidia(slot) => {
                if slot.is_none() && self.tried.map_or(true, |t| t.elapsed() > Duration::from_secs(15)) {
                    self.tried = Some(Instant::now());
                    *slot = unsafe { Nvml::load() };
                }
                let Some(n) = slot else { return true };
                unsafe { n.read(g) };
                if g.usage > 0.0 || !self.hybrid {
                    self.quiet = None;
                } else if self.quiet.get_or_insert_with(Instant::now).elapsed() > Duration::from_secs(10) {
                    self.quiet = None;
                    self.tried = Some(Instant::now());
                    *slot = None;
                }
            }
        }
        true
    }

    fn keep(&mut self, g: &Gpu) {
        let v = [g.usage, g.clock.unwrap_or(0.0), g.mem_clock.unwrap_or(0.0), g.watts.unwrap_or(0.0)];
        self.recent.push_back((Instant::now(), v));
    }

    pub fn sample(&mut self) {
        let ready = matches!(&self.driver, Driver::Files(f) if f.busy) || matches!(&self.driver, Driver::Nvidia(Some(_)));
        let mut g = self.base.clone();
        if ready && self.driver(&mut g) {
            self.keep(&g);
        }
    }

    pub fn read(&mut self, window: Duration) -> Gpu {
        let mut g = self.base.clone();
        if !self.driver(&mut g) {
            self.recent.clear();
            return g;
        }
        self.keep(&g);
        self.recent.retain(|s| s.0.elapsed() <= window);
        let n = self.recent.len().max(1) as f32;
        let mean = |i: usize| self.recent.iter().map(|s| s.1[i]).sum::<f32>() / n;
        g.usage = mean(0);
        g.clock = g.clock.map(|_| mean(1));
        g.mem_clock = g.mem_clock.map(|_| mean(2));
        g.watts = g.watts.map(|_| mean(3));
        g
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_from_the_lists() {
        let amd = "# lista\n1.0.0\n744C,\tC8,\tAMD Radeon RX 7900 XTX\n744C,\tCC,\tAMD Radeon RX 7900 XT\n";
        assert_eq!(amd_name(amd, 0x744C, 0xCC).as_deref(), Some("AMD Radeon RX 7900 XT"));
        assert_eq!(amd_name(amd, 0x1234, 0), None);
        let pci = "1002  Advanced Micro Devices\n\t744c  Navi 31 [Radeon RX 7900 XT/7900 XTX]\n\t\t1002 0e3b  outra\n8086  Intel Corporation\n\t56a0  DG2 [Arc A770]\n\t9a49  TigerLake-LP GT2 [Iris Xe Graphics]\n";
        assert_eq!(pci_name(pci, AMD, 0x744C).as_deref(), Some("AMD Radeon RX 7900 XT/7900 XTX"));
        assert_eq!(pci_name(pci, INTEL, 0x9A49).as_deref(), Some("Intel Iris Xe Graphics"));
        assert_eq!(pci_name(pci, AMD, 0x9A49), None);
    }

    #[test]
    fn both_intel_drivers_report_clients() {
        assert_eq!(client("drm-driver:\ti915\ndrm-client-id:\t7\ndrm-engine-render:\t2500 ns\n"), Some((7, 2500, 0)));
        assert_eq!(client("drm-client-id:\t9\ndrm-cycles-rcs:\t10\ndrm-total-cycles-rcs:\t40\n"), Some((9, 10, 40)));
        assert_eq!(client("pos:\t0\n"), None);
    }

    #[test]
    fn a_computer_without_a_card_still_works() {
        let mut r = GpuReader::new();
        r.sample();
        let g = r.read(Duration::from_secs(1));
        assert!((0.0..=100.0).contains(&g.usage) && !g.name.is_empty());
    }
}
