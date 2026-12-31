use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use super::{gpu, Cpu, Gpu, Now, Reading};
use crate::linux::{at, c, list, name, number, text};

struct Past<T>(VecDeque<(Instant, T)>);

impl<T> Past<T> {
    fn new() -> Past<T> {
        Past(VecDeque::new())
    }

    fn swap(&mut self, now: T, window: Duration) -> Option<(f64, &T, &T)> {
        while self.0.len() > 1 && self.0[1].0.elapsed() + Duration::from_millis(30) >= window {
            self.0.pop_front();
        }
        self.0.push_back((Instant::now(), now));
        let (first, last) = (self.0.front()?, self.0.back()?);
        (self.0.len() > 1).then(|| ((last.0 - first.0).as_secs_f64().max(0.001), &first.1, &last.1))
    }
}

fn times(stat: &str) -> Vec<(u64, u64)> {
    let line = |l: &str| {
        let v: Vec<u64> = l.split_whitespace().skip(1).map(|v| v.parse().unwrap_or(0)).collect();
        let all: u64 = v.iter().take(8).sum();
        let idle = v.get(3).unwrap_or(&0) + v.get(4).unwrap_or(&0);
        (all - idle, all)
    };
    stat.lines().take_while(|l| l.starts_with("cpu")).map(line).collect()
}

type Disks = HashMap<String, [u64; 3]>;

fn disks(stats: &str, whole: &dyn Fn(&str) -> bool) -> Disks {
    let mut out = Disks::new();
    for l in stats.lines() {
        let f: Vec<&str> = l.split_whitespace().collect();
        if f.len() < 13 || !whole(f[2]) {
            continue;
        }
        let n = |i: usize| f[i].parse::<u64>().unwrap_or(0);
        out.insert(f[2].to_string(), [n(5) * 512, n(9) * 512, n(12)]);
    }
    out
}

struct Rapl {
    parts: Vec<(PathBuf, f64)>,
    last: Option<(Instant, Vec<f64>)>,
}

impl Rapl {
    fn find() -> Option<Rapl> {
        let package = |p: &PathBuf| !name(p).contains("mmio") && text(p.join("name")).is_some_and(|n| n.starts_with("package"));
        let open = |p: PathBuf| {
            let file = p.join("energy_uj");
            number(&file).map(|_| (file, number(p.join("max_energy_range_uj")).unwrap_or(0.0)))
        };
        let parts: Vec<_> = list(at("/sys/class/powercap")).into_iter().filter(package).filter_map(open).collect();
        (!parts.is_empty()).then_some(Rapl { parts, last: None })
    }

    fn watts(&mut self) -> Option<f32> {
        let now: Vec<f64> = self.parts.iter().map(|p| number(&p.0).unwrap_or(0.0)).collect();
        let last = self.last.replace((Instant::now(), now.clone()))?;
        let secs = last.0.elapsed().as_secs_f64().max(0.001);
        let spent = |i: usize| {
            let d = now[i] - last.1[i];
            if d < 0.0 { d + self.parts[i].1 } else { d }
        };
        let w = (0..now.len()).map(spent).sum::<f64>() / 1e6 / secs;
        (w > 0.0 && w < 2000.0).then_some(w as f32)
    }
}

fn thermometer() -> Option<PathBuf> {
    let mut best: Option<(u32, PathBuf)> = None;
    let mut offer = |rank: u32, p: PathBuf| {
        if number(&p).is_some_and(|v| v > 1000.0 && v < 125_000.0) && best.as_ref().map_or(true, |b| rank < b.0) {
            best = Some((rank, p));
        }
    };
    for h in list(at("/sys/class/hwmon")) {
        let chip = text(h.join("name")).unwrap_or_default();
        if !matches!(chip.as_str(), "k10temp" | "zenpower" | "coretemp" | "cpu_thermal" | "k8temp" | "via_cputemp") {
            continue;
        }
        for i in 1..=8 {
            let file = h.join(format!("temp{i}_input"));
            let label = text(h.join(format!("temp{i}_label"))).unwrap_or_default();
            let rank = match label.as_str() {
                "Tdie" => 0,
                l if l.starts_with("Package id") => 1,
                "Tctl" => 2,
                _ => 3 + i,
            };
            offer(rank, file);
        }
    }
    for z in list(at("/sys/class/thermal")) {
        match text(z.join("type")).as_deref() {
            Some("x86_pkg_temp") => offer(20, z.join("temp")),
            Some(t) if t.contains("cpu") => offer(21, z.join("temp")),
            Some("acpitz") => offer(30, z.join("temp")),
            _ => {}
        }
    }
    best.map(|b| b.1)
}

fn clock(files: &[PathBuf], per_core: &[f32]) -> Option<f32> {
    let weigh = |list: &mut dyn Iterator<Item = f32>| {
        let (mut sum, mut n) = (0.0, 0.0);
        for (i, mhz) in list.enumerate() {
            let w = per_core.get(i).copied().unwrap_or(0.0) + 1.0;
            sum += mhz * w;
            n += w;
        }
        (n > 0.0).then(|| sum / n)
    };
    if !files.is_empty() {
        return weigh(&mut files.iter().filter_map(|f| number(f)).map(|k| k as f32 / 1000.0));
    }
    let info = std::fs::read_to_string(at("/proc/cpuinfo")).ok()?;
    let value = |l: &str| l.strip_prefix("cpu MHz")?.split(':').nth(1)?.trim().parse::<f32>().ok();
    weigh(&mut info.lines().filter_map(value))
}

pub struct Source {
    cpu: Past<Vec<(u64, u64)>>,
    disk: Past<Disks>,
    base: f32,
    clocks: Vec<PathBuf>,
    clock: Option<(Instant, f32)>,
    temp: Option<PathBuf>,
    rapl: Option<Rapl>,
    looked: Instant,
    gpu: gpu::GpuReader,
}

impl Source {
    pub fn new(cpu: &Cpu) -> Source {
        let clocks = (0..cpu.threads).map(|i| at(&format!("/sys/devices/system/cpu/cpu{i}/cpufreq/scaling_cur_freq"))).filter(|p| p.exists()).collect();
        let mut s = Source {
            cpu: Past::new(),
            disk: Past::new(),
            base: cpu.base_mhz as f32,
            clocks,
            clock: None,
            temp: thermometer(),
            rapl: Rapl::find(),
            looked: Instant::now(),
            gpu: gpu::GpuReader::new(),
        };
        s.read(Duration::ZERO);
        s
    }

    pub fn read(&mut self, window: Duration) -> Reading {
        let mut out = Reading { ratio: 1.0, ..Default::default() };
        let stat = std::fs::read_to_string(at("/proc/stat")).unwrap_or_default();
        if let Some((_, old, new)) = self.cpu.swap(times(&stat), window) {
            let usage = |(a, b): (&(u64, u64), &(u64, u64))| {
                let all = b.1.saturating_sub(a.1);
                if all == 0 { 0.0 } else { (b.0.saturating_sub(a.0) as f32 / all as f32 * 100.0).min(100.0) }
            };
            let mut each = old.iter().zip(new).map(usage);
            out.usage = each.next().unwrap_or(0.0);
            out.per_core = each.collect();
        }

        if self.clock.map_or(true, |c| c.0.elapsed() > Duration::from_millis(480)) {
            self.clock = clock(&self.clocks, &out.per_core).map(|v| (Instant::now(), v));
        }
        if let (Some((_, mhz)), true) = (self.clock, self.base > 0.0) {
            out.ratio = mhz / self.base;
        }

        if self.temp.is_none() && self.looked.elapsed() > Duration::from_secs(30) {
            self.looked = Instant::now();
            self.temp = thermometer();
        }
        out.temp = self.temp.as_ref().and_then(number).map(|v| v as f32 / 1000.0).filter(|v| *v > 1.0 && *v < 125.0);
        out.watts = self.rapl.as_mut().and_then(Rapl::watts);

        let stats = std::fs::read_to_string(at("/proc/diskstats")).unwrap_or_default();
        let skip = ["loop", "ram", "zram", "dm-", "md", "sr", "fd", "nbd"];
        let whole = |n: &str| !skip.iter().any(|s| n.starts_with(s)) && at("/sys/block").join(n).exists();
        if let Some((secs, old, new)) = self.disk.swap(disks(&stats, &whole), window) {
            for (disk, b) in new {
                let Some(a) = old.get(disk) else { continue };
                let rate = |i: usize| b[i].saturating_sub(a[i]) as f64 / secs;
                out.read_bps += rate(0);
                out.write_bps += rate(1);
                out.disk_active = out.disk_active.max((rate(2) / 10.0).min(100.0) as f32);
            }
        }
        out
    }

    pub fn gpu(&mut self, window: Duration) -> Gpu {
        self.gpu.read(window)
    }

    pub fn sample(&mut self) {
        self.gpu.sample();
    }
}

pub fn uptime() -> u64 {
    number(at("/proc/uptime")).unwrap_or(0.0) as u64
}

pub fn local_time() -> Now {
    let mut t = c::tm::default();
    unsafe {
        let now = c::time(std::ptr::null_mut());
        c::localtime_r(&now, &mut t);
    }
    Now { year: t.year as u32 + 1900, month: t.mon as u32 + 1, day: t.mday as u32, hour: t.hour as u32, minute: t.min as u32, second: t.sec as u32 }
}

pub fn dump(samples: u32, path: &str) {
    let (name_, mhz, cores, threads) = super::sys::cpu_static();
    let mut source = Source::new(&Cpu { threads, base_mhz: mhz, ..Default::default() });
    let mut out = format!("cpu={name_} base={mhz} nucleos={cores} threads={threads}\ntermometro={:?} rapl={}\n", source.temp, source.rapl.is_some());
    for h in list(at("/sys/class/hwmon")) {
        let inputs = list(&h).into_iter().filter(|p| name(p).ends_with("_input") || name(p).ends_with("_average"));
        let all: Vec<String> = inputs.map(|p| format!("{}={}", name(&p), number(&p).unwrap_or(-1.0))).collect();
        out += &format!("hwmon {}: {}\n", text(h.join("name")).unwrap_or_default(), all.join(" "));
    }
    let mut r = super::Ram::default();
    super::sys::memory(&mut r);
    super::sys::memory_modules(&mut r);
    out += &format!("ram total={} livre={} pentes={:?} vagas={}\n", r.total, r.avail, r.modules, r.slots_total);
    for d in super::sys::drives() {
        out += &format!("unidade {} [{}] {} total={} livre={} removivel={}\n", d.letter, d.label, d.fs, d.total, d.free, d.removable);
    }
    let n = super::sys::network();
    out += &format!("rede {} ligada={} {} Mbps ip={}\n", n.name, n.up, n.link_mbps, super::sys::local_ip());
    if let Some(b) = super::sys::battery() {
        out += &format!("bateria {}% carregando={} tomada={} watts={:?} segundos={:?}\n", b.percent, b.charging, b.on_ac, b.rate_w, b.secs);
    }
    for i in 0..samples {
        std::thread::sleep(Duration::from_millis(1000));
        let t = Instant::now();
        let v = source.read(Duration::from_secs(1));
        let cpu_ms = t.elapsed().as_secs_f32() * 1000.0;
        let t = Instant::now();
        let g = source.gpu(Duration::from_secs(1));
        out += &format!(
            "#{i} cpu={:.1}% clock={:.0} temp={:?} watts={:?} disco={:.0}/{:.0} B/s {:.0}% ({cpu_ms:.2} ms)\n   gpu {} [{}, {}] uso={:.1} temp={:?}/{:?}/{:?} watts={:?} clock={:?}/{:?} fan={:?}/{:?} v={:?} vram={}/{} ({:.2} ms)\n",
            v.usage, v.ratio * mhz as f32, v.temp, v.watts, v.read_bps, v.write_bps, v.disk_active,
            g.name, g.source, g.driver, g.usage, g.temp, g.hotspot, g.mem_temp, g.watts, g.clock, g.mem_clock, g.fan_rpm, g.fan_pct, g.voltage,
            g.vram_used, g.vram_total, t.elapsed().as_secs_f32() * 1000.0
        );
    }
    let _ = std::fs::write(path, out);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cpu_and_disk_tables() {
        let t = times("cpu  100 0 50 800 50 0 0 0 30 0\ncpu0 10 0 10 80 0 0 0 0 0 0\nintr 5\n");
        assert_eq!(t, [(150, 1000), (20, 100)]);
        let table = " 259 0 nvme0n1 10 0 2 5 20 0 4 5 0 700 10 0\n 259 1 nvme0n1p1 10 0 2 5 20 0 4 5 0 700 10 0\n";
        let d = disks(table, &|n| n == "nvme0n1");
        assert_eq!(d.len(), 1);
        assert_eq!(d["nvme0n1"], [1024, 2048, 700]);
    }

    #[test]
    fn date_is_sane() {
        let n = local_time();
        assert!(n.year >= 2024 && (1..=12).contains(&n.month) && (1..=31).contains(&n.day) && uptime() > 0);
    }
}
