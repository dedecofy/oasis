use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use super::{Battery, Drive, Proc, Ram, Sys};
use crate::linux::{at, c, list, name, number, text};
use crate::{plat, win};

fn cpu_dirs() -> Vec<PathBuf> {
    let is_cpu = |p: &PathBuf| name(p).strip_prefix("cpu").is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
    list(at("/sys/devices/system/cpu")).into_iter().filter(is_cpu).collect()
}

fn base_clock(info: &str, model: &str) -> u32 {
    let cpu0 = at("/sys/devices/system/cpu/cpu0");
    let khz = |f: &str| number(cpu0.join(f)).filter(|v| *v > 0.0).map(|v| (v / 1000.0) as u32);
    let named = || model.split('@').nth(1)?.trim().trim_end_matches("GHz").trim().parse::<f64>().ok().map(|g| (g * 1000.0) as u32);
    khz("cpufreq/base_frequency")
        .or_else(named)
        .or_else(|| number(cpu0.join("acpi_cppc/nominal_freq")).filter(|v| *v > 0.0).map(|v| v as u32))
        .or_else(|| khz("cpufreq/cpuinfo_max_freq"))
        .or_else(|| info.lines().find(|l| l.starts_with("cpu MHz"))?.split(':').nth(1)?.trim().parse::<f64>().ok().map(|v| v as u32))
        .unwrap_or(0)
}

pub fn cpu_static() -> (String, u32, u32, u32) {
    let info = text(at("/proc/cpuinfo")).unwrap_or_default();
    let field = |key: &str| info.lines().find(|l| l.starts_with(key)).and_then(|l| l.split(':').nth(1)).map(|v| v.trim().to_string());
    let model = field("model name").or_else(|| text(at("/proc/device-tree/model"))).unwrap_or_else(|| "Processador".into());
    let model = model.trim_end_matches('\0').split_whitespace().collect::<Vec<_>>().join(" ");
    let threads = info.lines().filter(|l| l.starts_with("processor")).count() as u32;
    let core = |p: &PathBuf| Some((number(p.join("topology/physical_package_id"))? as i32, number(p.join("topology/core_id"))? as i32));
    let cores = cpu_dirs().iter().filter_map(core).collect::<HashSet<_>>().len() as u32;
    let threads = threads.max(1);
    (model.clone(), base_clock(&info, &model), if cores == 0 { threads } else { cores.min(threads) }, threads)
}

pub fn memory(r: &mut Ram) {
    let info = std::fs::read_to_string(at("/proc/meminfo")).unwrap_or_default();
    let mut of: HashMap<&str, u64> = HashMap::with_capacity(56);
    for l in info.lines() {
        if let Some((k, v)) = l.split_once(':') {
            of.insert(k, v.split_whitespace().next().and_then(|v| v.parse::<u64>().ok()).unwrap_or(0) * 1024);
        }
    }
    let get = |k: &str| of.get(k).copied().unwrap_or(0);
    r.total = get("MemTotal");
    r.avail = of.get("MemAvailable").copied().unwrap_or_else(|| get("MemFree") + get("Cached")).min(r.total);
    r.used = r.total - r.avail;
    r.load = r.used as f32 / r.total.max(1) as f32 * 100.0;
    r.cached = get("Cached") + get("Buffers") + get("SReclaimable");
    r.commit_used = get("Committed_AS");
    r.commit_total = r.total + get("SwapTotal");
    r.paged = get("SReclaimable");
    r.nonpaged = get("SUnreclaim") + get("KernelStack") + get("PageTables");
    static COUNT: Mutex<Option<(Instant, u32)>> = Mutex::new(None);
    let mut count = COUNT.lock().unwrap();
    if count.map_or(true, |c| c.0.elapsed() > Duration::from_secs(3)) {
        *count = Some((Instant::now(), win::pids().len() as u32));
    }
    r.processes = count.map_or(0, |c| c.1);
    let load = text(at("/proc/loadavg")).unwrap_or_default();
    r.threads = load.split(' ').nth(3).and_then(|v| v.split('/').nth(1)).and_then(|v| v.parse().ok()).unwrap_or(0);
    r.handles = number(at("/proc/sys/fs/file-nr")).unwrap_or(0.0) as u32;
}

pub fn memory_modules(r: &mut Ram) {
    let db = text(at("/run/udev/data/+dmi:id")).unwrap_or_default();
    let of: HashMap<&str, &str> = db.lines().filter_map(|l| l.strip_prefix("E:")?.split_once('=')).collect();
    let n = of.get("MEMORY_ARRAY_NUM_DEVICES").and_then(|v| v.parse::<u32>().ok()).unwrap_or(0);
    r.slots_total = n;
    for i in 0..n.min(64) {
        let get = |k: &str| of.get(format!("MEMORY_DEVICE_{i}_{k}").as_str()).map(|v| v.trim()).unwrap_or("");
        let size = get("SIZE").parse::<u64>().unwrap_or(0);
        if get("PRESENT") == "0" || size == 0 {
            continue;
        }
        r.slots_used += 1;
        let speed = [get("CONFIGURED_SPEED_MTS"), get("SPEED_MTS")].iter().find_map(|v| v.parse::<u32>().ok()).unwrap_or(0);
        let kind = if get("TYPE").is_empty() { "RAM" } else { get("TYPE") };
        r.kind = kind.to_string();
        r.speed = r.speed.max(speed);
        let real = |v: &str| {
            let low = v.to_ascii_lowercase();
            let filler = ["undefined", "unknown", "not specified", "to be filled", "default string"];
            if filler.iter().any(|f| low.contains(f)) || v.chars().all(|c| c == '0') { String::new() } else { v.to_string() }
        };
        let line = format!("{} GB {kind} {speed} MT/s  {} {}", size >> 30, real(get("MANUFACTURER")), real(get("PART_NUMBER")));
        r.modules.push(line.trim().to_string());
    }
}

fn unescape(s: &str) -> String {
    let b = s.as_bytes();
    let (mut out, mut i) = (Vec::with_capacity(b.len()), 0);
    while i < b.len() {
        let octal = (b[i] == b'\\').then(|| s.get(i + 1..i + 4)).flatten().and_then(|o| u8::from_str_radix(o, 8).ok());
        out.push(octal.unwrap_or(b[i]));
        i += if octal.is_some() { 4 } else { 1 };
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn mounts(table: &str) -> Vec<(String, String, String)> {
    let mut out: Vec<(String, String, String)> = Vec::new();
    for l in table.lines() {
        let mut f = l.split(' ');
        let (Some(dev), Some(dir), Some(fs)) = (f.next(), f.next(), f.next()) else { continue };
        let own = dev.starts_with("/dev/") && !dev.starts_with("/dev/loop") && !dev.starts_with("/dev/fuse");
        let hidden = ["/boot", "/efi", "/snap/", "/var/snap", "/var/lib/docker", "/var/lib/containers", "/recovery", "/usr/", "/mnt/wslg"];
        if !(own || fs == "zfs" || fs == "bcachefs") || hidden.iter().any(|h| dir.starts_with(h)) || matches!(fs, "squashfs" | "iso9660") {
            continue;
        }
        let dir = unescape(dir);
        let pool = if fs == "zfs" { dev.split('/').next().unwrap_or(dev) } else { dev };
        match out.iter_mut().find(|m| m.0 == pool) {
            Some(m) if dir.len() < m.1.len() => m.1 = dir,
            Some(_) => {}
            None => out.push((pool.to_string(), dir, fs.to_string())),
        }
    }
    out.sort_by(|a, b| a.1.cmp(&b.1));
    out
}

fn block(dev: &str) -> Option<PathBuf> {
    let real = std::fs::canonicalize(dev).unwrap_or_else(|_| PathBuf::from(dev));
    let dir = std::fs::canonicalize(at("/sys/class/block").join(name(&real))).ok()?;
    if dir.join("partition").exists() { dir.parent().map(Path::to_path_buf) } else { Some(dir) }
}

pub fn drives() -> Vec<Drive> {
    let table = std::fs::read_to_string(at("/proc/self/mounts")).unwrap_or_default();
    let labels: HashMap<PathBuf, String> = list(at("/dev/disk/by-label"))
        .into_iter()
        .filter_map(|p| Some((std::fs::canonicalize(&p).ok()?, name(&p).replace("\\x20", " "))))
        .collect();
    let mut out = Vec::new();
    let found = mounts(&table);
    let root = found.iter().any(|m| m.1 == "/");
    for (dev, dir, fs) in found {
        let mut v = c::statvfs::default();
        if unsafe { c::statvfs(c::cstr(&dir).as_ptr(), &mut v) } != 0 || v.blocks == 0 {
            continue;
        }
        let disk = block(&dev);
        let removable = disk.as_ref().is_some_and(|d| number(d.join("removable")) == Some(1.0) || d.to_string_lossy().contains("/usb"));
        let outside = ["/media/", "/run/media/", "/mnt/"].iter().any(|p| dir.starts_with(p));
        let letter = if outside { name(Path::new(&dir)) } else { dir.clone() };
        let letter = if !root && matches!(dir.as_str(), "/etc" | "/var" | "/sysroot") { "/".into() } else { letter };
        let model = || disk.as_ref().and_then(|d| text(d.join("device/model"))).unwrap_or_default();
        let label = std::fs::canonicalize(&dev).ok().and_then(|r| labels.get(&r).cloned()).filter(|l| *l != letter).unwrap_or_else(model);
        let total = (v.blocks - v.bfree + v.bavail) * v.frsize as u64;
        out.push(Drive { letter, label, fs: if fs == "fuseblk" { "ntfs".into() } else { fs }, total, free: v.bavail * v.frsize as u64, removable });
    }
    out
}

pub struct NetRaw {
    pub rx: u64,
    pub tx: u64,
    pub up: bool,
    pub name: String,
    pub link_mbps: u64,
}

fn default_route() -> Option<String> {
    let table = std::fs::read_to_string(at("/proc/net/route")).ok()?;
    let mut best: Option<(u32, String)> = None;
    for l in table.lines().skip(1) {
        let f: Vec<&str> = l.split_whitespace().collect();
        if f.len() > 6 && f[1] == "00000000" {
            let metric = f[6].parse().unwrap_or(0);
            if best.as_ref().map_or(true, |b| metric < b.0) {
                best = Some((metric, f[0].to_string()));
            }
        }
    }
    best.map(|b| b.1)
}

pub fn network() -> NetRaw {
    let mut out = NetRaw { rx: 0, tx: 0, up: false, name: String::new(), link_mbps: 0 };
    let route = default_route();
    let all = list(at("/sys/class/net"));
    let physical: Vec<&PathBuf> = all.iter().filter(|p| p.join("device").exists()).collect();
    let used = if physical.is_empty() { all.iter().filter(|p| Some(name(p)) == route).collect() } else { physical };
    let mut best = None;
    for p in used {
        let state = text(p.join("operstate")).unwrap_or_default();
        if state != "up" && !(state == "unknown" && number(p.join("carrier")) == Some(1.0)) {
            continue;
        }
        let get = |f: &str| number(p.join("statistics").join(f)).unwrap_or(0.0) as u64;
        let (rx, tx) = (get("rx_bytes"), get("tx_bytes"));
        out.up = true;
        out.rx += rx;
        out.tx += tx;
        let rank = (Some(name(p)) == route, rx + tx);
        if best.map_or(true, |b| rank >= b) {
            best = Some(rank);
            let wifi = p.join("wireless").exists() || p.join("phy80211").exists();
            out.name = if wifi { "Wi-Fi" } else { "Ethernet" }.to_string();
            out.link_mbps = number(p.join("speed")).filter(|v| *v > 0.0).unwrap_or(0.0) as u64;
        }
    }
    out
}

pub fn local_ip() -> String {
    let ask = || {
        let s = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
        s.connect("1.1.1.1:53").ok()?;
        Some(s.local_addr().ok()?.ip().to_string())
    };
    ask().unwrap_or_default()
}

pub fn battery() -> Option<Battery> {
    let (mut on_ac, mut plug) = (false, false);
    let (mut now, mut full, mut watts, mut percent) = (0.0f64, 0.0f64, 0.0f64, Vec::new());
    let mut status = Vec::new();
    for p in list(at("/sys/class/power_supply")) {
        let get = |f: &str| number(p.join(f));
        match text(p.join("type")).as_deref() {
            Some("Battery") if text(p.join("scope")).as_deref() != Some("Device") && get("present") != Some(0.0) => {
                let volts = get("voltage_now").unwrap_or(0.0) / 1e6;
                let energy = |e: &str, q: &str| get(e).map(|v| v / 1e6).or_else(|| get(q).map(|v| v / 1e6 * volts)).unwrap_or(0.0);
                now += energy("energy_now", "charge_now");
                full += energy("energy_full", "charge_full");
                watts += get("power_now").map(|v| v / 1e6).or_else(|| get("current_now").map(|v| v / 1e6 * volts)).unwrap_or(0.0).abs();
                percent.extend(get("capacity"));
                status.push(text(p.join("status")).unwrap_or_default());
            }
            Some("Mains" | "USB") => {
                plug = true;
                on_ac |= get("online") == Some(1.0);
            }
            _ => {}
        }
    }
    if percent.is_empty() {
        return None;
    }
    let is = |s: &str| status.iter().any(|v| v == s);
    if !plug || is("Discharging") {
        on_ac = !is("Discharging");
    }
    let level = if percent.len() > 1 && full > 0.0 { now / full * 100.0 } else { percent[0] };
    Some(Battery {
        percent: level.clamp(0.0, 100.0).round() as u8,
        charging: is("Charging"),
        on_ac,
        secs: (is("Discharging") && watts > 0.2 && now > 0.0).then(|| (now / watts * 3600.0) as u32),
        rate_w: (watts > 0.05).then_some(watts as f32),
    })
}

pub fn system() -> Sys {
    let release = text(at("/etc/os-release")).or_else(|| text(at("/usr/lib/os-release"))).unwrap_or_default();
    let pretty = release.lines().find_map(|l| l.strip_prefix("PRETTY_NAME=")).unwrap_or("Linux").trim_matches('"').to_string();
    let kernel = text(at("/proc/sys/kernel/osrelease")).unwrap_or_default();
    let dmi = |f: &str| text(at("/sys/class/dmi/id").join(f)).unwrap_or_default();
    Sys {
        os: format!("{pretty} (Linux {})", kernel.split('-').next().unwrap_or("")),
        host: text(at("/proc/sys/kernel/hostname")).unwrap_or_default(),
        user: win::env("USER"),
        board: format!("{} {}", dmi("board_vendor"), dmi("board_name")).trim().to_string(),
        bios: format!("{} {}", dmi("bios_version"), dmi("bios_date")).trim().to_string(),
        uptime: 0,
        screens: Vec::new(),
    }
}

pub fn screens() -> Vec<String> {
    plat::screens().into_iter().map(|(w, h, hz)| format!("{w}×{h} a {hz} Hz")).collect()
}

#[derive(Default)]
pub struct ProcReader {
    last: HashMap<u32, Seen>,
    at: Option<Instant>,
}

struct Seen {
    ticks: u64,
    born: u64,
    name: Option<String>,
}

fn ticks(stat: &str) -> Option<(u64, u64)> {
    let f: Vec<&str> = stat.rsplit_once(") ")?.1.split(' ').collect();
    Some((f.get(11)?.parse::<u64>().ok()? + f.get(12)?.parse::<u64>().ok()?, f.get(19)?.parse().ok()?))
}

impl ProcReader {
    pub fn read(&mut self, threads: u32) -> Vec<Proc> {
        let elapsed = self.at.map(|t| t.elapsed().as_secs_f64()).unwrap_or(0.0);
        self.at = Some(Instant::now());
        let (hz, page) = unsafe { (c::sysconf(2).max(1) as f64, c::sysconf(30).max(1) as u64) };
        let mut now = HashMap::with_capacity(self.last.len() + 16);
        let mut groups: HashMap<String, Proc> = HashMap::new();
        for pid in win::pids() {
            let dir = at("/proc").join(pid.to_string());
            let Some((total, born)) = std::fs::read_to_string(dir.join("stat")).ok().and_then(|s| ticks(&s)) else { continue };
            let old = self.last.remove(&pid).filter(|o| o.born == born);
            let label = match &old {
                Some(o) => o.name.clone(),
                None => Some(win::process_name(pid)).filter(|n| !n.is_empty()),
            };
            let before = old.map(|o| o.ticks);
            now.insert(pid, Seen { ticks: total, born, name: label.clone() });
            let Some(label) = label else { continue };
            let cpu = match before {
                Some(b) if elapsed > 0.1 => (total.saturating_sub(b) as f64 / hz / elapsed / threads as f64 * 100.0) as f32,
                _ => 0.0,
            };
            let pages = std::fs::read_to_string(dir.join("statm")).unwrap_or_default();
            let mut pages = pages.split(' ').skip(1).map(|v| v.parse::<u64>().unwrap_or(0));
            let mem = pages.next().unwrap_or(0).saturating_sub(pages.next().unwrap_or(0)) * page;
            let g = groups.entry(label.to_lowercase()).or_insert_with(|| Proc { name: label.trim_end_matches(".exe").to_string(), ..Default::default() });
            g.pids.push(pid);
            g.mem += mem;
            g.cpu += cpu;
        }
        self.last = now;
        let mut list: Vec<Proc> = groups.into_values().collect();
        list.sort_by(|a, b| b.mem.cmp(&a.mem));
        list.truncate(40);
        list
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_line_per_real_drive() {
        let table = "proc /proc proc rw 0 0\n/dev/nvme0n1p2 / btrfs rw,subvol=/@ 0 0\n/dev/nvme0n1p2 /home btrfs rw 0 0\n\
                     /dev/nvme0n1p1 /boot/efi vfat rw 0 0\n/dev/loop3 /snap/core/1 squashfs ro 0 0\n/dev/sdb1 /media/ana/Meus\\040Jogos fuseblk rw 0 0\n\
                     rpool/ROOT/x /tank zfs rw 0 0\nrpool/home /tank/home zfs rw 0 0\nC:\\134 /mnt/c 9p rw 0 0\n";
        let m = mounts(table);
        let dirs: Vec<&str> = m.iter().map(|m| m.1.as_str()).collect();
        assert_eq!(dirs, ["/", "/media/ana/Meus Jogos", "/tank"]);
    }

    #[test]
    fn names_with_spaces_and_parentheses() {
        let s = "42 (Web Content (x)) S 1 42 42 0 -1 4194560 9 0 0 0 150 50 0 0 20 0 30 0 7777 1 2";
        assert_eq!(ticks(s), Some((200, 7777)));
        assert_eq!(ticks("quebrado"), None);
    }

    #[test]
    fn this_machine_answers() {
        let mut r = Ram::default();
        memory(&mut r);
        assert!(r.total > 0 && r.avail <= r.total && r.processes > 0 && r.threads > 0);
        let (name, _, cores, threads) = cpu_static();
        assert!(!name.is_empty() && cores >= 1 && threads >= cores);
        let mut p = ProcReader::default();
        assert!(!p.read(threads).is_empty());
    }
}
