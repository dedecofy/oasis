use std::ffi::c_void;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use windows::core::{GUID, PCWSTR, PWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::NetworkManagement::IpHelper::*;
use windows::Win32::System::Memory::SetSystemFileCacheSize;
use windows::Win32::System::Power::*;
use windows::Win32::System::ProcessStatus::K32EmptyWorkingSet;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

use super::{available, Category};
use crate::win;

pub fn is_link(m: &std::fs::Metadata) -> bool {
    m.file_attributes() & 0x400 != 0
}

pub fn empty_bin() -> bool {
    let flags = SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI | SHERB_NOSOUND;
    unsafe { SHEmptyRecycleBinW(HWND::default(), PCWSTR::null(), flags) }.is_ok()
}

pub fn boost_now() -> (u64, u32, bool) {
    let before = available();
    let mut count = 0;
    let mut front = 0u32;
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut front)) };
    for (pid, _) in win::processes() {
        if pid == 0 || pid == front {
            continue;
        }
        unsafe {
            if let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SET_QUOTA, false, pid) {
                if K32EmptyWorkingSet(h).as_bool() {
                    count += 1;
                }
                let _ = CloseHandle(h);
            }
        }
    }
    let mut deep = false;
    if win::is_elevated() {
        win::enable_privilege("SeProfileSingleProcessPrivilege");
        win::enable_privilege("SeIncreaseQuotaPrivilege");
        unsafe {
            if let Some(f) = win::proc_addr("ntdll.dll", "NtSetSystemInformation") {
                type F = unsafe extern "system" fn(u32, *const c_void, u32) -> i32;
                let set: F = std::mem::transmute(f);
                for command in [3u32, 4] {
                    deep |= set(80, &command as *const u32 as *const c_void, 4) == 0;
                }
            }
            let _ = SetSystemFileCacheSize(usize::MAX, usize::MAX, 0);
        }
    }
    std::thread::sleep(Duration::from_millis(700));
    (available().saturating_sub(before), count, deep)
}

pub fn categories() -> Vec<Category> {
    let local = PathBuf::from(win::env("LOCALAPPDATA"));
    let windir = PathBuf::from(win::env("SystemRoot"));
    let program_data = PathBuf::from(win::env("ProgramData"));
    let cat = |id, name, desc, paths: Vec<PathBuf>, selected, admin| Category {
        id,
        name,
        desc,
        paths,
        prefix: "",
        min_age: Duration::ZERO,
        admin,
        selected,
        bytes: 0,
        files: 0,
    };
    let mut temp = cat("temp", "Temporários do usuário", "Sobras de instaladores e programas", vec![std::env::temp_dir()], true, false);
    temp.min_age = Duration::from_secs(24 * 3600);
    let mut wtemp = cat("wtemp", "Temporários do Windows", "Pasta Temp do sistema", vec![windir.join("Temp")], true, true);
    wtemp.min_age = Duration::from_secs(24 * 3600);
    let mut thumbs = cat(
        "thumbs",
        "Miniaturas",
        "O Windows recria quando precisar",
        vec![local.join(r"Microsoft\Windows\Explorer")],
        true,
        false,
    );
    thumbs.prefix = "thumbcache_";

    let mut browsers = Vec::new();
    for base in [r"Microsoft\Edge\User Data", r"Google\Chrome\User Data", r"BraveSoftware\Brave-Browser\User Data"] {
        let root = local.join(base);
        let Ok(entries) = std::fs::read_dir(&root) else { continue };
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if name == "Default" || name.starts_with("Profile ") {
                for sub in [r"Cache\Cache_Data", "Code Cache", "GPUCache"] {
                    browsers.push(e.path().join(sub));
                }
            }
        }
    }
    for e in std::fs::read_dir(local.join(r"Mozilla\Firefox\Profiles")).into_iter().flatten().flatten() {
        browsers.push(e.path().join("cache2"));
    }
    let roaming = PathBuf::from(win::env("APPDATA"));
    let mut apps = Vec::new();
    for app in ["discord", "Slack", "Code"] {
        for sub in [r"Cache\Cache_Data", "Code Cache", "GPUCache"] {
            apps.push(roaming.join(app).join(sub));
        }
    }

    vec![
        temp,
        wtemp,
        thumbs,
        cat(
            "wer",
            "Relatórios de erro",
            "Despejos de travamentos antigos",
            vec![
                local.join(r"Microsoft\Windows\WER"),
                local.join("CrashDumps"),
                program_data.join(r"Microsoft\Windows\WER\ReportArchive"),
                program_data.join(r"Microsoft\Windows\WER\ReportQueue"),
            ],
            true,
            false,
        ),
        cat("browser", "Cache dos navegadores", "Edge, Chrome, Brave e Firefox (só o cache)", browsers, false, false),
        cat("apps", "Cache de programas", "Discord, Slack e VS Code (só o cache)", apps, false, false),
        cat(
            "shader",
            "Cache de shaders",
            "Jogos recompilam na próxima vez",
            vec![
                local.join("D3DSCache"),
                local.join(r"NVIDIA\DXCache"),
                local.join(r"NVIDIA\GLCache"),
                local.join(r"AMD\DxCache"),
                local.join(r"AMD\DxcCache"),
                local.join(r"AMD\VkCache"),
            ],
            false,
            false,
        ),
        cat(
            "update",
            "Downloads do Windows Update",
            "Instaladores já baixados",
            vec![windir.join(r"SoftwareDistribution\Download")],
            false,
            true,
        ),
        cat(
            "delivery",
            "Entrega de atualizações",
            "Cópias guardadas para outros PCs",
            vec![windir.join(r"ServiceProfiles\NetworkService\AppData\Local\Microsoft\Windows\DeliveryOptimization\Cache")],
            false,
            true,
        ),
        cat("bin", "Lixeira", "Arquivos que você apagou", Vec::new(), false, false),
    ]
}

pub fn recycle_size() -> (u64, u32) {
    let mut info = SHQUERYRBINFO { cbSize: std::mem::size_of::<SHQUERYRBINFO>() as u32, ..Default::default() };
    unsafe {
        if SHQueryRecycleBinW(PCWSTR::null(), &mut info).is_err() {
            return (0, 0);
        }
    }
    (info.i64Size.max(0) as u64, info.i64NumItems.max(0) as u32)
}

#[derive(Clone)]
pub struct Startup {
    pub name: String,
    pub command: String,
    pub machine: bool,
    approved: &'static str,
    pub enabled: bool,
}

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved";

fn enabled(root: HKEY, approved: &str, name: &str) -> bool {
    win::reg_binary(root, &format!(r"{APPROVED}\{approved}"), name).map_or(true, |v| v.first().map_or(true, |b| b & 1 == 0))
}

pub fn startup_list() -> Vec<Startup> {
    let mut out = Vec::new();
    let sources = [
        (HKEY_CURRENT_USER, RUN, false, "Run"),
        (HKEY_LOCAL_MACHINE, RUN, true, "Run"),
        (HKEY_LOCAL_MACHINE, r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Run", true, "Run32"),
    ];
    for (root, key, machine, approved) in sources {
        for name in win::reg_value_names(root, key) {
            if name.is_empty() {
                continue;
            }
            out.push(Startup {
                command: win::reg_string(root, key, &name).unwrap_or_default(),
                enabled: enabled(root, approved, &name),
                name,
                machine,
                approved,
            });
        }
    }
    let folder = PathBuf::from(win::env("APPDATA")).join(r"Microsoft\Windows\Start Menu\Programs\Startup");
    if let Ok(entries) = std::fs::read_dir(folder) {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if name.eq_ignore_ascii_case("desktop.ini") {
                continue;
            }
            out.push(Startup {
                command: "Pasta Inicializar".into(),
                enabled: enabled(HKEY_CURRENT_USER, "StartupFolder", &name),
                name,
                machine: false,
                approved: "StartupFolder",
            });
        }
    }
    out
}

pub fn set_startup(item: &Startup, on: bool) -> bool {
    let root = if item.machine { HKEY_LOCAL_MACHINE } else { HKEY_CURRENT_USER };
    let mut data = [0u8; 12];
    data[0] = if on { 2 } else { 3 };
    if !on {
        let unix = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        data[4..].copy_from_slice(&((unix + 11_644_473_600) * 10_000_000).to_le_bytes());
    }
    win::reg_set(root, &format!(r"{APPROVED}\{}", item.approved), &item.name, REG_BINARY, &data)
}

pub fn autostart_enabled() -> bool {
    win::reg_string(HKEY_CURRENT_USER, RUN, "Oasis").is_some() || task_exists()
}

fn task_exists() -> bool {
    let root = win::env("SystemRoot");
    Path::new(&root).join(r"System32\Tasks\OasisAutostart").exists()
}

pub fn autostart_movable() -> bool {
    win::is_elevated() || !task_exists()
}

pub fn start_by_task(exe: &str) -> bool {
    task_text().is_some_and(|t| t.contains(&exe.to_lowercase())) && schtasks(&["/Run", "/TN", "OasisAutostart"])
}

fn task_text() -> Option<String> {
    let path = Path::new(&win::env("SystemRoot")).join(r"System32\Tasks\OasisAutostart");
    let raw = std::fs::read(path).ok()?;
    let text: Vec<u16> = raw.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect();
    Some(String::from_utf16_lossy(&text).to_lowercase())
}

pub fn adopt_autostart() {
    let Some(text) = task_text() else { return };
    let exe = win::exe_path();
    if !text.contains(&exe.to_lowercase()) {
        set_autostart(true, &exe);
    }
}

fn schtasks(args: &[&str]) -> bool {
    use std::os::windows::process::CommandExt;
    std::process::Command::new("schtasks.exe")
        .args(args)
        .creation_flags(0x0800_0000)
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

pub fn set_autostart(on: bool, exe: &str) {
    win::reg_delete(HKEY_CURRENT_USER, RUN, "Oasis");
    if win::is_elevated() {
        if task_exists() {
            schtasks(&["/Delete", "/TN", "OasisAutostart", "/F"]);
        }
        if on {
            let cmd = format!("\"{exe}\" --hidden");
            schtasks(&["/Create", "/TN", "OasisAutostart", "/SC", "ONLOGON", "/RL", "HIGHEST", "/TR", &cmd, "/F"]);
        }
    } else if on {
        win::reg_set_string(HKEY_CURRENT_USER, RUN, "Oasis", &format!("\"{exe}\" --hidden"));
    }
}

pub fn power_plans() -> Vec<(u128, String, bool)> {
    let mut out = Vec::new();
    unsafe {
        let mut active: *mut GUID = std::ptr::null_mut();
        if PowerGetActiveScheme(HKEY::default(), &mut active) != ERROR_SUCCESS || active.is_null() {
            return out;
        }
        let current = *active;
        let _ = LocalFree(HLOCAL(active as *mut c_void));
        for i in 0..12 {
            let mut guid = GUID::zeroed();
            let mut size = std::mem::size_of::<GUID>() as u32;
            if PowerEnumerate(HKEY::default(), None, None, ACCESS_SCHEME, i, Some(&mut guid as *mut GUID as *mut u8), &mut size)
                != ERROR_SUCCESS
            {
                break;
            }
            let mut name = [0u16; 128];
            let mut len = (name.len() * 2) as u32;
            let _ = PowerReadFriendlyName(
                HKEY::default(),
                Some(&guid),
                None,
                None,
                Some(name.as_mut_ptr() as *mut u8),
                &mut len,
            );
            out.push((guid.to_u128(), win::from_wide(&name), guid == current));
        }
    }
    out
}

pub fn set_power_plan(plan: u128) -> bool {
    unsafe { PowerSetActiveScheme(HKEY::default(), Some(&GUID::from_u128(plan))) == ERROR_SUCCESS }
}

pub fn fast_plan() -> Option<u128> {
    const HIGH: u128 = 0x8c5e7fda_e8bf_4a96_9a85_a6e23a8c635c;
    let plans = power_plans();
    let now = plans.iter().find(|p| p.2)?.0;
    (now != HIGH && plans.iter().any(|p| p.0 == HIGH) && set_power_plan(HIGH)).then_some(now)
}

pub fn shutdown(on: bool) -> bool {
    use std::os::windows::process::CommandExt;
    const NO_WINDOW: u32 = 0x0800_0000;
    let args: &[&str] = if on { &["/s", "/t", "60"] } else { &["/a"] };
    let exe = PathBuf::from(win::env("SystemRoot")).join(r"System32\shutdown.exe");
    std::process::Command::new(exe).args(args).creation_flags(NO_WINDOW).spawn().is_ok()
}

pub fn flush_dns() -> bool {
    unsafe {
        match win::proc_addr("dnsapi.dll", "DnsFlushResolverCache") {
            Some(f) => {
                let f: unsafe extern "system" fn() -> i32 = std::mem::transmute(f);
                f() != 0
            }
            None => false,
        }
    }
}

pub fn ping(ip: [u8; 4]) -> Option<u32> {
    unsafe {
        let h = IcmpCreateFile().ok()?;
        let data = [0u8; 16];
        let mut reply = [0u64; 32];
        let n = IcmpSendEcho(
            h,
            u32::from_le_bytes(ip),
            data.as_ptr() as *const c_void,
            data.len() as u16,
            None,
            reply.as_mut_ptr() as *mut c_void,
            std::mem::size_of_val(&reply) as u32,
            1500,
        );
        let _ = IcmpCloseHandle(h);
        let r = &*(reply.as_ptr() as *const ICMP_ECHO_REPLY);
        (n > 0 && r.Status == 0).then_some(r.RoundTripTime)
    }
}

pub fn protected(name: &str) -> bool {
    const LIST: [&str; 17] = [
        "system", "registry", "smss", "csrss", "wininit", "services", "lsass", "winlogon", "dwm", "svchost",
        "fontdrvhost", "memory compression", "sihost", "explorer", "msmpeng", "oasis", "oásis",
    ];
    LIST.iter().any(|p| name.eq_ignore_ascii_case(p))
}

pub fn kill(pids: &[u32]) -> u32 {
    let mut n = 0;
    for &pid in pids {
        unsafe {
            if let Ok(h) = OpenProcess(PROCESS_TERMINATE, false, pid) {
                if TerminateProcess(h, 1).is_ok() {
                    n += 1;
                }
                let _ = CloseHandle(h);
            }
        }
    }
    let _ = PWSTR::null();
    n
}

pub fn cpu_sensor(_real: bool) -> (&'static str, &'static str) {
    ("", "")
}
