use std::collections::{HashMap, VecDeque};
use std::ffi::c_void;
use std::time::{Duration, Instant};
use windows::core::PCWSTR;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::NetworkManagement::IpHelper::*;
use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows::Win32::Networking::WinSock::{AF_INET, SOCKADDR_IN};
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Power::*;
use windows::Win32::System::ProcessStatus::*;
use windows::Win32::System::Registry::HKEY_LOCAL_MACHINE as HKLM;
use windows::Win32::System::SystemInformation::*;
use windows::Win32::System::Threading::*;

use super::{Battery, Drive, Proc, Ram, Sys};
use crate::win;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct PerfInfo {
    idle: i64,
    kernel: i64,
    user: i64,
    reserved: [i64; 2],
    reserved2: u32,
}

type FnQuerySys = unsafe extern "system" fn(u32, *mut c_void, u32, *mut u32) -> i32;

pub struct CpuUsage {
    query: Option<FnQuerySys>,
    past: VecDeque<(Instant, Vec<PerfInfo>)>,
    n: usize,
}

impl CpuUsage {
    pub fn new(threads: usize) -> CpuUsage {
        let query = unsafe {
            win::proc_addr("ntdll.dll", "NtQuerySystemInformation").map(|p| std::mem::transmute::<*const c_void, FnQuerySys>(p))
        };
        CpuUsage { query, past: VecDeque::new(), n: threads.clamp(1, 64) }
    }

    pub fn read(&mut self, window: Duration) -> (f32, Vec<f32>) {
        let Some(q) = self.query else { return (0.0, Vec::new()) };
        let mut now = vec![PerfInfo::default(); self.n];
        let mut len = 0u32;
        let bytes = (std::mem::size_of::<PerfInfo>() * self.n) as u32;
        if unsafe { q(8, now.as_mut_ptr() as *mut c_void, bytes, &mut len) } != 0 {
            return (0.0, Vec::new());
        }
        let mut per = vec![0.0; self.n];
        let (mut busy, mut all) = (0i64, 0i64);
        while self.past.len() > 1 && self.past[1].0.elapsed() + Duration::from_millis(30) >= window {
            self.past.pop_front();
        }
        if let Some((_, last)) = self.past.front() {
            for i in 0..self.n {
                let total = (now[i].kernel - last[i].kernel) + (now[i].user - last[i].user);
                let used = total - (now[i].idle - last[i].idle);
                if total > 0 {
                    per[i] = (used as f32 / total as f32 * 100.0).clamp(0.0, 100.0);
                    busy += used;
                    all += total;
                }
            }
        }
        self.past.push_back((Instant::now(), now));
        let total = if all > 0 { (busy as f32 / all as f32 * 100.0).clamp(0.0, 100.0) } else { 0.0 };
        (total, per)
    }
}

pub fn cpu_static() -> (String, u32, u32, u32) {
    const KEY: &str = r"HARDWARE\DESCRIPTION\System\CentralProcessor\0";
    let name = win::reg_string(HKLM, KEY, "ProcessorNameString").unwrap_or_else(|| "Processador".into());
    let mhz = win::reg_dword(HKLM, KEY, "~MHz").unwrap_or(0);
    let mut si = SYSTEM_INFO::default();
    unsafe { GetSystemInfo(&mut si) };
    let threads = si.dwNumberOfProcessors;
    let mut cores = 0;
    unsafe {
        let mut len = 0u32;
        let _ = GetLogicalProcessorInformation(None, &mut len);
        let n = len as usize / std::mem::size_of::<SYSTEM_LOGICAL_PROCESSOR_INFORMATION>();
        if n > 0 {
            let mut list = vec![SYSTEM_LOGICAL_PROCESSOR_INFORMATION::default(); n];
            if GetLogicalProcessorInformation(Some(list.as_mut_ptr()), &mut len).is_ok() {
                cores = list.iter().filter(|p| p.Relationship == RelationProcessorCore).count() as u32;
            }
        }
    }
    (name.split_whitespace().collect::<Vec<_>>().join(" "), mhz, cores.max(1), threads.max(1))
}

pub fn memory(r: &mut Ram) {
    unsafe {
        let mut m = MEMORYSTATUSEX { dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
        if GlobalMemoryStatusEx(&mut m).is_ok() {
            r.total = m.ullTotalPhys;
            r.avail = m.ullAvailPhys;
            r.used = m.ullTotalPhys - m.ullAvailPhys;
            r.load = r.used as f32 / r.total.max(1) as f32 * 100.0;
        }
        let mut p = PERFORMANCE_INFORMATION::default();
        let size = std::mem::size_of::<PERFORMANCE_INFORMATION>() as u32;
        if GetPerformanceInfo(&mut p, size).is_ok() {
            let page = p.PageSize as u64;
            r.cached = p.SystemCache as u64 * page;
            r.commit_used = p.CommitTotal as u64 * page;
            r.commit_total = p.CommitLimit as u64 * page;
            r.paged = p.KernelPaged as u64 * page;
            r.nonpaged = p.KernelNonpaged as u64 * page;
            r.processes = p.ProcessCount;
            r.threads = p.ThreadCount;
            r.handles = p.HandleCount;
        }
    }
}

pub fn memory_modules(r: &mut Ram) {
    unsafe {
        let provider = FIRMWARE_TABLE_PROVIDER(u32::from_be_bytes(*b"RSMB"));
        let size = GetSystemFirmwareTable(provider, 0, None);
        if size < 8 {
            return;
        }
        let mut buf = vec![0u8; size as usize];
        GetSystemFirmwareTable(provider, 0, Some(&mut buf));
        let data = &buf[8..];
        let mut i = 0;
        while i + 4 <= data.len() {
            let (kind, len) = (data[i], data[i + 1] as usize);
            if len < 4 || i + len > data.len() {
                break;
            }
            let mut j = i + len;
            while j + 1 < data.len() && !(data[j] == 0 && data[j + 1] == 0) {
                j += 1;
            }
            let strings: Vec<&[u8]> = data[i + len..j.max(i + len)].split(|&b| b == 0).collect();
            let s = &data[i..i + len];
            let word = |o: usize| if o + 2 <= s.len() { u16::from_le_bytes([s[o], s[o + 1]]) as u32 } else { 0 };
            let text = |o: usize| {
                let n = if o < s.len() { s[o] as usize } else { 0 };
                if n == 0 || n > strings.len() {
                    String::new()
                } else {
                    String::from_utf8_lossy(strings[n - 1]).trim().to_string()
                }
            };
            if kind == 17 && len >= 0x15 {
                r.slots_total += 1;
                let mut mb = word(0x0C);
                if mb == 0x7FFF && len >= 0x20 {
                    mb = u32::from_le_bytes([s[0x1C], s[0x1D], s[0x1E], s[0x1F]]);
                } else if mb & 0x8000 != 0 {
                    mb = (mb & 0x7FFF) / 1024;
                }
                if mb > 0 && mb != 0xFFFF {
                    r.slots_used += 1;
                    let t = match s[0x12] {
                        0x12 => "DDR",
                        0x13 => "DDR2",
                        0x18 => "DDR3",
                        0x1A => "DDR4",
                        0x22 => "DDR5",
                        0x1E => "LPDDR4",
                        0x23 => "LPDDR5",
                        _ => "RAM",
                    };
                    let configured = word(0x20);
                    let speed = if configured > 0 { configured } else { word(0x15) };
                    r.kind = t.to_string();
                    r.speed = r.speed.max(speed);
                    let real = |v: String| {
                        let low = v.to_ascii_lowercase();
                        let filler = ["undefined", "unknown", "not specified", "to be filled", "default string"];
                        if filler.iter().any(|f| low.contains(f)) || v.chars().all(|c| c == '0') {
                            String::new()
                        } else {
                            v
                        }
                    };
                    let maker = real(text(0x17));
                    let part = if len > 0x1A { real(text(0x1A)) } else { String::new() };
                    r.modules.push(format!("{} GB {t} {speed} MT/s  {maker} {part}", mb / 1024).trim().to_string());
                }
            }
            i = j + 2;
        }
    }
}

pub fn drives() -> Vec<Drive> {
    let mut out = Vec::new();
    unsafe {
        let mask = GetLogicalDrives();
        for i in 0..26u8 {
            if mask & (1 << i) == 0 {
                continue;
            }
            let letter = format!("{}:", (b'A' + i) as char);
            let root = win::wide(&format!("{letter}\\"));
            let kind = GetDriveTypeW(PCWSTR(root.as_ptr()));
            if kind != 2 && kind != 3 {
                continue;
            }
            let (mut total, mut free) = (0u64, 0u64);
            if GetDiskFreeSpaceExW(PCWSTR(root.as_ptr()), None, Some(&mut total), Some(&mut free)).is_err() || total == 0 {
                continue;
            }
            let mut label = [0u16; 64];
            let mut fs = [0u16; 16];
            let _ = GetVolumeInformationW(PCWSTR(root.as_ptr()), Some(&mut label), None, None, None, Some(&mut fs));
            out.push(Drive {
                letter,
                label: win::from_wide(&label),
                fs: win::from_wide(&fs),
                total,
                free,
                removable: kind == 2,
            });
        }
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

pub fn network() -> NetRaw {
    let mut out = NetRaw { rx: 0, tx: 0, up: false, name: String::new(), link_mbps: 0 };
    unsafe {
        let mut table: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
        if GetIfTable2(&mut table).is_err() || table.is_null() {
            return out;
        }
        let n = (*table).NumEntries as usize;
        let rows = std::slice::from_raw_parts((*table).Table.as_ptr(), n);
        let mut best = 0u64;
        for r in rows {
            let hardware = r.InterfaceAndOperStatusFlags._bitfield & 1 != 0;
            if !hardware || r.OperStatus != IfOperStatusUp {
                continue;
            }
            out.up = true;
            out.rx += r.InOctets;
            out.tx += r.OutOctets;
            let traffic = r.InOctets + r.OutOctets;
            if traffic >= best {
                best = traffic;
                out.name = win::from_wide(&r.Alias);
                out.link_mbps = r.ReceiveLinkSpeed / 1_000_000;
            }
        }
        FreeMibTable(table as *const c_void);
    }
    out
}

pub fn local_ip() -> String {
    unsafe {
        let mut size = 32 * 1024u32;
        let mut buf = vec![0u64; size as usize / 8];
        let first = buf.as_mut_ptr() as *mut IP_ADAPTER_ADDRESSES_LH;
        let flags = GAA_FLAG_INCLUDE_GATEWAYS | GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST;
        if GetAdaptersAddresses(AF_INET.0 as u32, flags, None, Some(first), &mut size) != 0 {
            return String::new();
        }
        let mut a = first;
        while !a.is_null() {
            let x = &*a;
            if x.OperStatus == IfOperStatusUp && !x.FirstGatewayAddress.is_null() && !x.FirstUnicastAddress.is_null() {
                let sa = (*x.FirstUnicastAddress).Address.lpSockaddr as *const SOCKADDR_IN;
                if !sa.is_null() {
                    let b = (*sa).sin_addr.S_un.S_addr.to_le_bytes();
                    return format!("{}.{}.{}.{}", b[0], b[1], b[2], b[3]);
                }
            }
            a = x.Next;
        }
    }
    String::new()
}

pub fn battery() -> Option<Battery> {
    unsafe {
        let mut s = SYSTEM_POWER_STATUS::default();
        GetSystemPowerStatus(&mut s).ok()?;
        if s.BatteryFlag & 128 != 0 || s.BatteryFlag == 255 {
            return None;
        }
        let mut st = SYSTEM_BATTERY_STATE::default();
        let ok = CallNtPowerInformation(
            SystemBatteryState,
            None,
            0,
            Some(&mut st as *mut _ as *mut c_void),
            std::mem::size_of::<SYSTEM_BATTERY_STATE>() as u32,
        )
        .is_ok();
        let rate = st.Rate as i32;
        Some(Battery {
            percent: s.BatteryLifePercent.min(100),
            charging: s.BatteryFlag & 8 != 0,
            on_ac: s.ACLineStatus == 1,
            secs: (s.BatteryLifeTime != u32::MAX).then_some(s.BatteryLifeTime),
            rate_w: (ok && rate != 0 && rate != i32::MIN).then(|| rate.unsigned_abs() as f32 / 1000.0),
        })
    }
}

pub fn system() -> Sys {
    const NT: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
    const BIOS: &str = r"HARDWARE\DESCRIPTION\System\BIOS";
    let get = |k: &str, v: &str| win::reg_string(HKLM, k, v).unwrap_or_default();
    let build = get(NT, "CurrentBuildNumber");
    let mut product = get(NT, "ProductName");
    if build.parse::<u32>().unwrap_or(0) >= 22000 {
        product = product.replace("Windows 10", "Windows 11");
    }
    Sys {
        os: format!("{product} {} (build {build})", get(NT, "DisplayVersion")),
        host: win::env("COMPUTERNAME"),
        user: win::env("USERNAME"),
        board: format!("{} {}", get(BIOS, "BaseBoardManufacturer"), get(BIOS, "BaseBoardProduct")).trim().to_string(),
        bios: format!("{} {}", get(BIOS, "BIOSVersion"), get(BIOS, "BIOSReleaseDate")).trim().to_string(),
        uptime: 0,
        screens: Vec::new(),
    }
}

pub fn screens() -> Vec<String> {
    let mut out = Vec::new();
    unsafe {
        for i in 0..8 {
            let mut d = DISPLAY_DEVICEW { cb: std::mem::size_of::<DISPLAY_DEVICEW>() as u32, ..Default::default() };
            if !EnumDisplayDevicesW(PCWSTR::null(), i, &mut d, 0).as_bool() {
                break;
            }
            if d.StateFlags & DISPLAY_DEVICE_ATTACHED_TO_DESKTOP == 0 {
                continue;
            }
            let mut m = DEVMODEW { dmSize: std::mem::size_of::<DEVMODEW>() as u16, ..Default::default() };
            if EnumDisplaySettingsW(PCWSTR(d.DeviceName.as_ptr()), ENUM_CURRENT_SETTINGS, &mut m).as_bool() {
                out.push(format!("{}×{} a {} Hz", m.dmPelsWidth, m.dmPelsHeight, m.dmDisplayFrequency));
            }
        }
    }
    out
}

#[derive(Default)]
pub struct ProcReader {
    last: HashMap<u32, u64>,
    at: Option<std::time::Instant>,
}

fn filetime(f: FILETIME) -> u64 {
    ((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64
}

impl ProcReader {
    pub fn read(&mut self, threads: u32) -> Vec<Proc> {
        let elapsed = self.at.map(|t| t.elapsed().as_secs_f64()).unwrap_or(0.0);
        self.at = Some(std::time::Instant::now());
        let mut now = HashMap::new();
        let mut groups: HashMap<String, Proc> = HashMap::new();
        for (pid, name) in win::processes() {
            if pid == 0 {
                continue;
            }
            unsafe {
                let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { continue };
                let mut mem = PROCESS_MEMORY_COUNTERS_EX::default();
                let cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
                let _ = K32GetProcessMemoryInfo(h, &mut mem as *mut _ as *mut PROCESS_MEMORY_COUNTERS, cb);
                let (mut c, mut e, mut k, mut u) =
                    (FILETIME::default(), FILETIME::default(), FILETIME::default(), FILETIME::default());
                let mut cpu = 0.0;
                if GetProcessTimes(h, &mut c, &mut e, &mut k, &mut u).is_ok() {
                    let total = filetime(k) + filetime(u);
                    if let (Some(&prev), true) = (self.last.get(&pid), elapsed > 0.1) {
                        cpu = (total.saturating_sub(prev) as f64 / 1e7 / elapsed / threads as f64 * 100.0) as f32;
                    }
                    now.insert(pid, total);
                }
                let _ = CloseHandle(h);
                let g = groups.entry(name.to_lowercase()).or_insert_with(|| Proc {
                    name: name.trim_end_matches(".exe").to_string(),
                    pids: Vec::new(),
                    mem: 0,
                    cpu: 0.0,
                });
                g.pids.push(pid);
                g.mem += mem.WorkingSetSize as u64;
                g.cpu += cpu;
            }
        }
        self.last = now;
        let mut list: Vec<Proc> = groups.into_values().collect();
        list.sort_by(|a, b| b.mem.cmp(&a.mem));
        list.truncate(40);
        list
    }
}
