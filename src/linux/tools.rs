use std::collections::BTreeMap;
use std::ffi::c_void;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime};

use super::{available, walk, Category};
use crate::app::Link;
use crate::install;
use crate::linux::bus::{self, Var};
use crate::linux::{at, c, home, list, name, text, xdg};
use crate::{plat, win};

pub fn is_link(m: &std::fs::Metadata) -> bool {
    m.file_type().is_symlink()
}

fn trash() -> PathBuf {
    xdg("XDG_DATA_HOME", ".local/share").join("Trash")
}

pub fn empty_bin() -> bool {
    let root = trash();
    if std::fs::symlink_metadata(&root).map_or(true, |m| !m.is_dir()) {
        return false;
    }
    let mut ok = true;
    for part in ["files", "info", "expunged"] {
        let dir = root.join(part);
        if std::fs::symlink_metadata(&dir).map_or(true, |m| !m.is_dir()) {
            continue;
        }
        for item in list(&dir) {
            let folder = std::fs::symlink_metadata(&item).is_ok_and(|m| m.is_dir());
            ok &= if folder { std::fs::remove_dir_all(&item) } else { std::fs::remove_file(&item) }.is_ok();
        }
    }
    let _ = std::fs::remove_file(root.join("directorysizes"));
    ok
}

pub fn recycle_size() -> (u64, u32) {
    walk(&trash().join("files"), "", Duration::ZERO, false, 0)
}

fn group(pid: &str) -> Option<String> {
    let all = text(at("/proc").join(pid).join("cgroup"))?;
    all.lines().find_map(|l| l.strip_prefix("0::")).map(str::to_string)
}

fn stat(all: &str, key: &str) -> u64 {
    all.lines().find_map(|l| l.strip_prefix(key)?.strip_prefix(' ')?.parse().ok()).unwrap_or(0)
}

pub fn boost_now() -> (u64, u32, bool) {
    let before = available();
    let until = Instant::now() + Duration::from_millis(2500);
    let mut count = 0;
    unsafe { c::malloc_trim(0) };
    let front = plat::foreground().1;
    let front = if front == 0 { None } else { group(&front.to_string()) };
    let root = at("/sys/fs/cgroup");
    let user = format!("user@{}.service", unsafe { c::geteuid() });
    let apps = root.join(format!("user.slice/user-{}.slice/{user}/app.slice", unsafe { c::geteuid() }));
    let mut groups: Vec<PathBuf> = Vec::new();
    for g in list(&apps) {
        if name(&g).ends_with(".slice") {
            groups.extend(list(&g).into_iter().filter(|p| p.is_dir()));
        } else if g.is_dir() {
            groups.push(g);
        }
    }
    for g in groups {
        let path = format!("/{}", g.strip_prefix(&root).unwrap_or(&g).display());
        if front.as_ref().is_some_and(|f| f == &path || f.starts_with(&format!("{path}/"))) {
            continue;
        }
        let Some(all) = text(g.join("memory.stat")) else { continue };
        let mut idle = stat(&all, "inactive_anon") + stat(&all, "inactive_file");
        let mut some = false;
        while idle > 1 << 20 && Instant::now() < until {
            let step = idle.min(64 << 20);
            if std::fs::write(g.join("memory.reclaim"), step.to_string()).is_err() {
                break;
            }
            some = true;
            idle -= step;
        }
        count += some as u32;
    }
    let mut deep = false;
    if win::is_elevated() {
        deep = std::fs::write("/proc/sys/vm/drop_caches", "3").is_ok();
    }
    std::thread::sleep(Duration::from_millis(300));
    (available().saturating_sub(before), count, deep)
}

fn mine(dir: &str, days: u64) -> Vec<PathBuf> {
    let me = unsafe { c::geteuid() };
    let old = |m: &std::fs::Metadata| {
        m.modified().ok().and_then(|t| SystemTime::now().duration_since(t).ok()).is_some_and(|a| a > Duration::from_secs(days * 86_400))
    };
    list(dir)
        .into_iter()
        .filter(|p| {
            let n = name(p);
            let ours = std::fs::symlink_metadata(p).is_ok_and(|m| m.uid() == me && (m.is_dir() || m.is_file()) && old(&m));
            ours && !n.starts_with('.') && !n.starts_with("systemd-") && !n.starts_with("snap")
        })
        .collect()
}

fn chromium(root: &Path, out: &mut Vec<PathBuf>) {
    for p in list(root) {
        let n = name(&p);
        if n == "Default" || n.starts_with("Profile ") {
            out.extend(["Cache", "Code Cache", "GPUCache"].map(|s| p.join(s)));
        }
    }
}

fn browsers() -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut roots = vec![xdg("XDG_CACHE_HOME", ".cache")];
    roots.extend(list(home().join(".var/app")).into_iter().map(|p| p.join("cache")));
    roots.extend(["firefox", "chromium", "brave", "opera"].map(|s| home().join("snap").join(s).join("common/.cache")));
    for root in roots {
        for b in ["google-chrome", "chromium", "BraveSoftware/Brave-Browser", "microsoft-edge", "vivaldi", "opera"] {
            chromium(&root.join(b), &mut out);
        }
        for b in ["mozilla/firefox", "librewolf", "zen"] {
            out.extend(list(root.join(b)).into_iter().map(|p| p.join("cache2")));
        }
    }
    out
}

fn programs() -> Vec<PathBuf> {
    let config = win::config_dir();
    let boxed = home().join(".var/app");
    let roots = [
        config.join("discord"),
        config.join("Slack"),
        config.join("Code"),
        config.join("VSCodium"),
        boxed.join("com.discordapp.Discord/config/discord"),
        boxed.join("com.slack.Slack/config/Slack"),
        boxed.join("com.visualstudio.code/config/Code"),
    ];
    roots.iter().flat_map(|r| ["Cache", "Code Cache", "GPUCache", "CachedData"].map(|s| r.join(s))).collect()
}

fn shaders() -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut roots = vec![xdg("XDG_CACHE_HOME", ".cache")];
    roots.extend(list(home().join(".var/app")).into_iter().map(|p| p.join("cache")));
    for r in roots {
        out.extend(["mesa_shader_cache", "mesa_shader_cache_db", "radv_builtin_shaders64", "nvidia/GLCache", "AMD/VkCache"].map(|s| r.join(s)));
    }
    out.push(home().join(".nv/GLCache"));
    out.push(home().join(".local/share/Steam/steamapps/shadercache"));
    out
}

pub fn categories() -> Vec<Category> {
    let cache = xdg("XDG_CACHE_HOME", ".cache");
    let cat = |id, name, desc, paths: Vec<PathBuf>, selected| Category {
        id,
        name,
        desc,
        paths: paths.into_iter().filter(|p| std::fs::symlink_metadata(p).is_ok_and(|m| !is_link(&m))).collect(),
        prefix: "",
        min_age: Duration::ZERO,
        admin: false,
        selected,
        bytes: 0,
        files: 0,
    };
    let mut temp = mine("/tmp", 10);
    temp.extend(mine("/var/tmp", 30));
    let mut temp = cat("temp", "Temporários", "Sobras de programas, paradas há mais de 10 dias", temp, true);
    temp.min_age = Duration::from_secs(10 * 86_400);
    let mut crash = mine("/var/crash", 0);
    crash.extend([cache.join("drkonqi"), home().join(".xsession-errors.old")]);
    let mut out = vec![
        temp,
        cat("thumbs", "Miniaturas", "O sistema recria quando precisar", vec![cache.join("thumbnails")], true),
        cat("crash", "Relatórios de erro", "Despejos de travamentos antigos", crash, true),
        cat("browser", "Cache dos navegadores", "Firefox, Chrome, Brave e Edge (só o cache)", browsers(), false),
        cat("apps", "Cache de programas", "Discord, Slack e VS Code (só o cache)", programs(), false),
        cat("shader", "Cache de shaders", "Jogos recompilam na próxima vez", shaders(), false),
        cat(
            "dev",
            "Cache de programação",
            "pip, npm, Yarn, Go e Cargo baixam de novo",
            vec![
                cache.join("pip"),
                cache.join("yarn"),
                cache.join("go-build"),
                home().join(".npm/_cacache"),
                home().join(".cargo/registry/cache"),
            ],
            false,
        ),
    ];
    out.retain(|c| !matches!(c.id, "apps" | "shader" | "dev") || !c.paths.is_empty());
    out.push(cat("bin", "Lixeira", "Arquivos que você apagou", Vec::new(), false));
    out
}

#[derive(Clone)]
pub struct Startup {
    pub name: String,
    pub command: String,
    pub machine: bool,
    file: String,
    pub enabled: bool,
}

fn fields(raw: &str) -> BTreeMap<&str, &str> {
    let mut inside = false;
    let mut out = BTreeMap::new();
    for l in raw.lines().map(str::trim) {
        if l.starts_with('[') {
            inside = l == "[Desktop Entry]";
        } else if let Some((k, v)) = l.split_once('=').filter(|_| inside && !l.starts_with('#')) {
            out.entry(k.trim()).or_insert(v.trim());
        }
    }
    out
}

fn runs(f: &BTreeMap<&str, &str>) -> bool {
    f.get("Hidden") != Some(&"true") && f.get("X-GNOME-Autostart-enabled") != Some(&"false")
}

fn internal(f: &BTreeMap<&str, &str>, desktop: &str) -> bool {
    let listed = |k: &str| f.get(k).map(|v| v.split(';').any(|d| !d.is_empty() && desktop.split(':').any(|n| n.eq_ignore_ascii_case(d))));
    f.get("NoDisplay") == Some(&"true")
        || f.keys().any(|k| k.eq_ignore_ascii_case("X-GNOME-Autostart-Phase") || k.eq_ignore_ascii_case("X-KDE-autostart-phase"))
        || listed("OnlyShowIn") == Some(false)
        || listed("NotShowIn") == Some(true)
}

fn mine_dir() -> PathBuf {
    win::config_dir().join("autostart")
}

fn system_file(file: &str) -> Option<String> {
    let dirs = win::env("XDG_CONFIG_DIRS");
    let dirs = if dirs.is_empty() { "/etc/xdg" } else { &dirs };
    dirs.split(':').find_map(|d| std::fs::read_to_string(Path::new(d).join("autostart").join(file)).ok())
}

pub fn startup_list() -> Vec<Startup> {
    let dirs = win::env("XDG_CONFIG_DIRS");
    let dirs = if dirs.is_empty() { "/etc/xdg" } else { &dirs };
    let mut found: BTreeMap<String, (PathBuf, bool)> = BTreeMap::new();
    for d in dirs.split(':').rev() {
        found.extend(list(Path::new(d).join("autostart")).into_iter().map(|p| (name(&p), (p, false))));
    }
    found.extend(list(mine_dir()).into_iter().map(|p| (name(&p), (p, true))));
    let desktop = win::env("XDG_CURRENT_DESKTOP");
    let mut out = Vec::new();
    for (file, (path, own)) in found {
        if !file.ends_with(".desktop") {
            continue;
        }
        let Ok(raw) = std::fs::read_to_string(&path) else { continue };
        let base = if own { system_file(&file).unwrap_or_default() } else { String::new() };
        let (f, below) = (fields(&raw), fields(&base));
        let get = |k: &str| f.get(k).or(below.get(k)).copied().unwrap_or("");
        let hidden = if below.is_empty() { !own && internal(&f, &desktop) } else { internal(&below, &desktop) };
        if hidden || get("Exec").is_empty() {
            continue;
        }
        let title = [get("Name[pt_BR]"), get("Name[pt]"), get("Name")].into_iter().find(|n| !n.is_empty()).unwrap_or(&file);
        out.push(Startup { name: title.to_string(), command: get("Exec").to_string(), machine: false, enabled: runs(&f), file });
    }
    out.sort_by_key(|s| s.name.to_lowercase());
    out
}

fn switched(raw: &str, on: bool) -> String {
    let mut out = String::new();
    let mut inside = false;
    for l in raw.lines() {
        let key = l.split('=').next().unwrap_or("").trim();
        if inside && matches!(key, "Hidden" | "X-GNOME-Autostart-enabled") {
            continue;
        }
        out += l;
        out.push('\n');
        if l.trim_start().starts_with('[') {
            inside = l.trim() == "[Desktop Entry]";
            if inside {
                out += if on { "Hidden=false\n" } else { "Hidden=true\n" };
            }
        }
    }
    out
}

pub fn set_startup(item: &Startup, on: bool) -> bool {
    let path = mine_dir().join(&item.file);
    let own = std::fs::read_to_string(&path).ok().filter(|r| fields(r).contains_key("Exec"));
    let Some(raw) = own.or_else(|| system_file(&item.file)) else { return false };
    std::fs::create_dir_all(mine_dir()).is_ok() && std::fs::write(path, switched(&raw, on)).is_ok()
}

fn autostart_file() -> PathBuf {
    mine_dir().join("oasis.desktop")
}

pub fn autostart_enabled() -> bool {
    std::fs::read_to_string(autostart_file()).is_ok_and(|raw| runs(&fields(&raw)))
}

pub fn adopt_autostart() {
    let exe = win::exe_path();
    let here = install::quoted(&exe);
    if autostart_enabled() && std::fs::read_to_string(autostart_file()).is_ok_and(|raw| !raw.contains(&here)) {
        set_autostart(true, &exe);
    }
}

pub fn set_autostart(on: bool, exe: &str) {
    if !on {
        let _ = std::fs::remove_file(autostart_file());
        return;
    }
    let entry = format!(
        "[Desktop Entry]\nType=Application\nName=Oásis\nComment=Monitor de desempenho com ilha dinâmica\nExec={} --hidden\nTryExec={}\nIcon=oasis\nTerminal=false\n",
        install::quoted(exe),
        exe.replace('\\', r"\\")
    );
    let _ = std::fs::create_dir_all(mine_dir());
    let _ = std::fs::write(autostart_file(), entry);
}

const PROFILES: [(&str, &str); 2] = [
    ("org.freedesktop.UPower.PowerProfiles", "/org/freedesktop/UPower/PowerProfiles"),
    ("net.hadess.PowerProfiles", "/net/hadess/PowerProfiles"),
];
const PLANS: [(u128, &str, &str); 3] =
    [(1, "power-saver", "Economia de energia"), (2, "balanced", "Equilibrado"), (3, "performance", "Alto desempenho")];

pub fn power_plans() -> Vec<(u128, String, bool)> {
    let Some(b) = bus::system() else { return Vec::new() };
    for (service, path) in PROFILES {
        let Some(all) = b.get(service, path, service, "Profiles") else { continue };
        let have: Vec<String> = all.items().filter_map(|p| p.field("Profile")?.text()).collect();
        let now = b.get(service, path, service, "ActiveProfile").and_then(|v| v.text()).unwrap_or_default();
        return PLANS.iter().filter(|p| have.iter().any(|h| h == p.1)).map(|p| (p.0, p.2.to_string(), p.1 == now)).collect();
    }
    Vec::new()
}

pub fn set_power_plan(plan: u128) -> bool {
    let Some(p) = PLANS.iter().find(|p| p.0 == plan) else { return false };
    bus::system().is_some_and(|b| PROFILES.iter().any(|(service, path)| b.set(service, path, service, "ActiveProfile", Var::s(p.1))))
}

pub fn fast_plan() -> Option<u128> {
    let plans = power_plans();
    let now = plans.iter().find(|p| p.2)?.0;
    (now != 3 && plans.iter().any(|p| p.0 == 3) && set_power_plan(3)).then_some(now)
}

pub fn shutdown(on: bool) -> bool {
    const LOGIN: (&str, &str, &str) = ("org.freedesktop.login1", "/org/freedesktop/login1", "org.freedesktop.login1.Manager");
    let done = bus::system().and_then(|b| {
        if on {
            let at = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).ok()? + Duration::from_secs(60);
            b.call(LOGIN.0, LOGIN.1, LOGIN.2, "ScheduleShutdown", &[Var::s("poweroff"), Var::t(at.as_micros() as u64)], 3000)
        } else {
            b.call(LOGIN.0, LOGIN.1, LOGIN.2, "CancelScheduledShutdown", &[], 3000)
        }
    });
    done.is_some() || win::launch("shutdown", if on { &["-h", "+1"] } else { &["-c"] })
}

pub fn flush_dns() -> bool {
    let name = "org.freedesktop.resolve1";
    let done = bus::system().and_then(|b| b.call(name, "/org/freedesktop/resolve1", "org.freedesktop.resolve1.Manager", "FlushCaches", &[], 3000));
    if done.is_some() {
        return true;
    }
    let quiet = |tool: &str, args: &[&str]| {
        win::has_program(tool) && Command::new(tool).args(args).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success())
    };
    quiet("resolvectl", &["flush-caches"]) || quiet("nscd", &["-i", "hosts"])
}

pub fn ping(ip: [u8; 4]) -> Option<u32> {
    const LIMIT: Duration = Duration::from_millis(1500);
    let fd = unsafe { c::socket(2, 2 | 0o2000000, 1) };
    if fd < 0 {
        return ping_tool(ip);
    }
    let fd = unsafe { OwnedFd::from_raw_fd(fd) };
    let to = c::sockaddr_in { family: 2, port: 0, addr: ip, zero: [0; 8] };
    let mut packet = [0u8; 24];
    packet[0] = 8;
    packet[7] = 1;
    let t = Instant::now();
    let n = unsafe { c::sendto(fd.as_raw_fd(), packet.as_ptr() as *const c_void, packet.len(), 0, &to, 16) };
    if n < 0 {
        return None;
    }
    while t.elapsed() < LIMIT {
        c::wait(&[fd.as_raw_fd()], LIMIT.saturating_sub(t.elapsed()));
        let mut back = [0u8; 64];
        let n = unsafe { c::recv(fd.as_raw_fd(), back.as_mut_ptr() as *mut c_void, back.len(), 0x40) };
        if n >= 8 && back[0] == 0 {
            return Some((t.elapsed().as_secs_f32() * 1000.0).round() as u32);
        }
        if n < 0 {
            break;
        }
    }
    None
}

fn ping_tool(ip: [u8; 4]) -> Option<u32> {
    let ip = ip.map(|n| n.to_string()).join(".");
    let out = Command::new("ping").args(["-n", "-c", "1", "-W", "2", &ip]).stderr(Stdio::null()).output().ok()?;
    let all = String::from_utf8_lossy(&out.stdout).into_owned();
    let ms = all.split("time=").nth(1)?.split_whitespace().next()?.parse::<f32>().ok()?;
    Some(ms.round() as u32)
}

pub fn protected(name: &str) -> bool {
    const LIST: [&str; 34] = [
        "init", "systemd", "systemd-logind", "systemd-udevd", "dbus-daemon", "dbus-broker", "dbus-broker-launch", "login", "sddm", "gdm3", "gdm",
        "gdm-x-session", "gdm-wayland-session", "lightdm", "Xorg", "Xwayland", "gnome-shell", "gnome-session-binary", "plasmashell", "kwin_x11",
        "kwin_wayland", "ksmserver", "startplasma-x11", "startplasma-wayland", "cinnamon", "cinnamon-session", "xfce4-session", "xfwm4",
        "mate-session", "marco", "sway", "Hyprland", "cosmic-comp", "oasis",
    ];
    LIST.iter().any(|p| name.eq_ignore_ascii_case(p)) || name == "(sd-pam)" || name == "pipewire" || name == "wireplumber"
}

pub fn kill(pids: &[u32]) -> u32 {
    let mut asked = Vec::new();
    for &pid in pids.iter().filter(|&&p| p > 1) {
        let born = win::born(pid);
        if unsafe { c::kill(pid as i32, 15) } == 0 {
            asked.push((pid, born));
        }
    }
    let n = asked.len() as u32;
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(3));
        for (pid, born) in asked {
            if born.is_some() && win::born(pid) == born {
                unsafe { c::kill(pid as i32, 9) };
            }
        }
    });
    n
}

pub fn cpu_sensor(real: bool) -> (&'static str, &'static str) {
    if real {
        ("Consumo do processador medido", "Vem do sensor do próprio processador")
    } else {
        ("Consumo do processador estimado", "O sistema só deixa o administrador ler esse sensor")
    }
}

pub const FASTER: [Link; 6] = [
    ("Efeitos visuais", "Menos animações, mais resposta", "sparkle", "@effects", ""),
    ("Perfil de energia", "Desempenho ou economia", "plug", "@power", ""),
    ("Telas", "Resolução e taxa de atualização", "monitor", "@display", ""),
    ("Inicialização", "O que abre com o sistema", "rocket", "@startup", ""),
    ("Unidades", "Saúde e velocidade dos discos", "drive", "@disks", ""),
    ("Tarefas", "O que está pesando agora", "list", "@tasks", ""),
];
pub const UPKEEP: [Link; 6] = [
    ("Uso do disco", "O que ocupa mais espaço", "folder", "@usage", ""),
    ("Programas", "Instalar e desinstalar", "apps", "@software", ""),
    ("Atualizações", "Buscar versões novas", "update", "@update", ""),
    ("Drivers", "Driver da placa de vídeo", "graphics-card", "@drivers", ""),
    ("Cópia do sistema", "Voltar se algo der errado", "shield", "@restore", ""),
    ("Registros", "Falhas e avisos do sistema", "warning", "@logs", ""),
];

#[cfg(test)]
mod tests {
    use super::*;

    const ENTRY: &str = "# x\n[Desktop Entry]\nName=Um\nName[pt_BR]=Olá\nExec=um --y=1\nOnlyShowIn=GNOME;Unity;\nHidden=true\n\n[Desktop Action a]\nName=Outro\nHidden=true\n";

    #[test]
    fn startup_files_are_read_and_switched() {
        let f = fields(ENTRY);
        assert_eq!((f["Name"], f["Name[pt_BR]"], f["Exec"]), ("Um", "Olá", "um --y=1"));
        assert!(!runs(&f));
        assert!(internal(&f, "KDE") && !internal(&f, "ubuntu:GNOME"));
        let on = switched(ENTRY, true);
        assert!(runs(&fields(&on)));
        assert!(on.ends_with("[Desktop Action a]\nName=Outro\nHidden=true\n"));
        assert_eq!(on.matches("Hidden=").count(), 2);
        assert!(!runs(&fields(&switched(&on, false))));
        assert!(!runs(&fields("[Desktop Entry]\nX-GNOME-Autostart-enabled=false")));
    }

    #[test]
    fn idle_memory_is_found() {
        let all = "anon 10\ninactive_anon 4096\nactive_anon 5\ninactive_file 8192";
        assert_eq!(stat(all, "inactive_anon") + stat(all, "inactive_file"), 12288);
        assert_eq!(stat(all, "inactive"), 0);
    }
}
