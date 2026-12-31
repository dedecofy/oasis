use std::collections::HashMap;
use std::ffi::c_void;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{LazyLock, Mutex};

pub use crate::fmt::*;
use crate::linux::bus::{self, Var};
use crate::linux::{at, c, file_of, home, name, xdg};

pub const SCREENSHOT: &str = "@capture";
pub const TASKS: &str = "@tasks";
pub const POWER: &str = "@power";
pub const NETWORK: &str = "@network";

const TOOLS: &[(&str, &str, &str)] = &[
    ("@capture", "kde", "spectacle -r"),
    ("@capture", "xfce", "xfce4-screenshooter -r"),
    ("@capture", "mate", "mate-screenshot -a"),
    ("@capture", "", "flameshot gui"),
    ("@capture", "", "gnome-screenshot -i"),
    ("@capture", "", "spectacle -r"),
    ("@capture", "", "xfce4-screenshooter -r"),
    ("@capture", "", "ksnip -r"),
    ("@tasks", "kde", "plasma-systemmonitor"),
    ("@tasks", "xfce", "xfce4-taskmanager"),
    ("@tasks", "mate", "mate-system-monitor"),
    ("@tasks", "", "missioncenter"),
    ("@tasks", "", "io.missioncenter.MissionCenter"),
    ("@tasks", "", "resources"),
    ("@tasks", "", "net.nokyan.Resources"),
    ("@tasks", "", "gnome-system-monitor"),
    ("@tasks", "", "plasma-systemmonitor"),
    ("@tasks", "", "ksysguard"),
    ("@tasks", "", "mate-system-monitor"),
    ("@tasks", "", "xfce4-taskmanager"),
    ("@tasks", "", "lxtask"),
    ("@tasks", "", "qps"),
    ("@power", "gnome", "gnome-control-center power"),
    ("@power", "unity", "gnome-control-center power"),
    ("@power", "kde", "systemsettings kcm_powerdevilprofilesconfig"),
    ("@power", "kde", "systemsettings5 powerdevilprofilesconfig"),
    ("@power", "xfce", "xfce4-power-manager-settings"),
    ("@power", "mate", "mate-power-preferences"),
    ("@power", "cinnamon", "cinnamon-settings power"),
    ("@power", "lxqt", "lxqt-config-powermanagement"),
    ("@power", "pantheon", "io.elementary.settings"),
    ("@power", "cosmic", "cosmic-settings power"),
    ("@network", "gnome", "gnome-control-center network"),
    ("@network", "unity", "gnome-control-center network"),
    ("@network", "kde", "systemsettings kcm_networkmanagement"),
    ("@network", "kde", "systemsettings5 kcm_networkmanagement"),
    ("@network", "cinnamon", "cinnamon-settings network"),
    ("@network", "cosmic", "cosmic-settings network"),
    ("@network", "", "nm-connection-editor"),
    ("@display", "gnome", "gnome-control-center display"),
    ("@display", "unity", "gnome-control-center display"),
    ("@display", "kde", "systemsettings kcm_kscreen"),
    ("@display", "kde", "systemsettings5 kcm_kscreen"),
    ("@display", "xfce", "xfce4-display-settings"),
    ("@display", "mate", "mate-display-properties"),
    ("@display", "cinnamon", "cinnamon-settings display"),
    ("@display", "lxqt", "lxqt-config-monitor"),
    ("@display", "cosmic", "cosmic-settings displays"),
    ("@display", "", "arandr"),
    ("@effects", "kde", "systemsettings kcm_kwin_effects"),
    ("@effects", "kde", "systemsettings5 kcm_kwin_effects"),
    ("@effects", "gnome", "gnome-tweaks"),
    ("@effects", "unity", "gnome-tweaks"),
    ("@effects", "gnome", "gnome-control-center universal-access"),
    ("@effects", "xfce", "xfwm4-tweaks-settings"),
    ("@effects", "cinnamon", "cinnamon-settings effects"),
    ("@effects", "mate", "mate-tweak"),
    ("@startup", "gnome", "gnome-session-properties"),
    ("@startup", "gnome", "gnome-tweaks"),
    ("@startup", "unity", "gnome-session-properties"),
    ("@startup", "kde", "systemsettings kcm_autostart"),
    ("@startup", "kde", "systemsettings5 kcm_autostart"),
    ("@startup", "xfce", "xfce4-session-settings"),
    ("@startup", "mate", "mate-session-properties"),
    ("@startup", "cinnamon", "cinnamon-settings startup"),
    ("@startup", "lxqt", "lxqt-config-session"),
    ("@disks", "kde", "partitionmanager"),
    ("@disks", "", "gnome-disks"),
    ("@disks", "", "gparted"),
    ("@disks", "", "partitionmanager"),
    ("@usage", "kde", "filelight"),
    ("@usage", "", "baobab"),
    ("@usage", "", "filelight"),
    ("@usage", "", "mate-disk-usage-analyzer"),
    ("@usage", "", "qdirstat"),
    ("@software", "kde", "plasma-discover"),
    ("@software", "cinnamon", "mintinstall"),
    ("@software", "", "snap-store"),
    ("@software", "", "gnome-software"),
    ("@software", "", "mintinstall"),
    ("@software", "", "plasma-discover"),
    ("@software", "", "pamac-manager"),
    ("@software", "", "io.elementary.appcenter"),
    ("@software", "", "cosmic-store"),
    ("@software", "", "yast2 sw_single"),
    ("@update", "", "update-manager"),
    ("@update", "", "mintupdate"),
    ("@update", "", "gnome-software --mode=updates"),
    ("@update", "", "plasma-discover --mode update"),
    ("@update", "", "pamac-manager --updates"),
    ("@drivers", "", "software-properties-gtk --open-tab=4"),
    ("@drivers", "", "software-properties-qt --open-tab=4"),
    ("@drivers", "", "driver-manager"),
    ("@drivers", "", "mintdrivers"),
    ("@drivers", "", "nvidia-settings"),
    ("@restore", "", "timeshift-launcher"),
    ("@restore", "", "btrfs-assistant-launcher"),
    ("@restore", "", "snapper-gui"),
    ("@logs", "", "gnome-logs"),
    ("@logs", "", "ksystemlog"),
    ("@logs", "", "org.gnome.Logs"),
    ("@logs", "", "mate-system-log"),
];

pub fn env(name: &str) -> String {
    std::env::var(name).unwrap_or_default()
}

pub fn config_dir() -> PathBuf {
    xdg("XDG_CONFIG_HOME", ".config")
}

pub unsafe fn proc_addr(lib: &str, name: &str) -> Option<*const c_void> {
    c::load(lib, name)
}

pub fn is_elevated() -> bool {
    unsafe { c::geteuid() == 0 }
}

pub fn desktop_is(which: &str) -> bool {
    static NOW: LazyLock<String> = LazyLock::new(|| env("XDG_CURRENT_DESKTOP").to_lowercase());
    which.is_empty() || NOW.contains(which)
}

pub fn has_program(name: &str) -> bool {
    static KNOWN: LazyLock<Mutex<HashMap<String, bool>>> = LazyLock::new(Default::default);
    let mut known = KNOWN.lock().unwrap();
    if let Some(&v) = known.get(name) {
        return v;
    }
    let mut dirs: Vec<PathBuf> = std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()).collect();
    dirs.extend(["/usr/bin", "/usr/sbin", "/sbin", "/var/lib/flatpak/exports/bin"].map(PathBuf::from));
    dirs.push(home().join(".local/share/flatpak/exports/bin"));
    let runs = |p: &Path| std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0);
    let v = dirs.iter().any(|d| !d.as_os_str().is_empty() && runs(&d.join(name)));
    known.insert(name.to_string(), v);
    v
}

fn tool(what: &str) -> Option<&'static str> {
    let fits = |t: &&(&str, &str, &'static str)| t.0 == what && desktop_is(t.1) && has_program(t.2.split(' ').next().unwrap_or(""));
    TOOLS.iter().find(fits).map(|t| t.2)
}

pub fn launch(program: &str, args: &[&str]) -> bool {
    let mut cmd = Command::new(program);
    cmd.args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).process_group(0);
    cmd.current_dir(home());
    let Ok(mut child) = cmd.spawn() else { return false };
    std::thread::Builder::new().stack_size(64 * 1024).spawn(move || child.wait()).is_ok()
}

fn portal_capture() {
    std::thread::spawn(|| {
        let got = bus::portal("org.freedesktop.portal.Screenshot", "Screenshot", &[Var::s("")], vec![("interactive", Var::b(true))]);
        if let Some(uri) = got.and_then(|r| r.field("uri")).and_then(|u| u.text()) {
            launch("xdg-open", &[&uri]);
        }
    });
}

pub fn can_open(target: &str) -> bool {
    match target {
        SCREENSHOT => true,
        t if t.starts_with('@') => tool(t).is_some(),
        t => t.starts_with('/') || t.contains("://") || has_program(t),
    }
}

pub fn shell_open(target: &str, args: &str, _verb: &str) -> bool {
    let mut args: Vec<&str> = args.split_whitespace().collect();
    let mut program = target;
    if target.starts_with('@') {
        match tool(target) {
            Some(cmd) => {
                let mut words = cmd.split(' ');
                program = words.next().unwrap_or("");
                args.splice(0..0, words);
            }
            None if target == SCREENSHOT => {
                portal_capture();
                return true;
            }
            None => return false,
        }
    } else if target.contains("://") || Path::new(target).is_dir() {
        return launch("xdg-open", &[target]);
    }
    launch(program, &args)
}

pub fn exe_path() -> String {
    let p = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default();
    p.trim_end_matches(" (deleted)").to_string()
}

fn base(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

fn readable(comm: &str, exe: Option<&str>, args: &[String]) -> String {
    if let Some(game) = args.iter().take(3).find(|a| a.to_lowercase().ends_with(".exe")) {
        return base(game).to_string();
    }
    let exe = exe.map(|e| base(e.trim_end_matches(" (deleted)"))).unwrap_or("");
    let script = ["python", "perl", "ruby", "node", "bash", "gjs", "sh", "dash", "electron"];
    let runs_script = script.iter().any(|s| exe == *s || exe.starts_with(s) && exe[s.len()..].starts_with(|c: char| c.is_ascii_digit()));
    if runs_script {
        if let Some(a) = args.iter().skip(1).take(3).find(|a| a.starts_with('/') && !a.ends_with('/')) {
            return base(a).trim_end_matches(".py").to_string();
        }
    }
    if !exe.is_empty() {
        return exe.to_string();
    }
    let words = args.iter().take(4).map(|a| base(a.split(' ').next().unwrap_or("")));
    let long = words.into_iter().find(|w| w.starts_with(comm)).unwrap_or("");
    if comm.len() >= 15 && !long.is_empty() { long.to_string() } else { comm.to_string() }
}

fn describe(pid: u32) -> Option<String> {
    let dir = at("/proc").join(pid.to_string());
    let raw = std::fs::read(dir.join("cmdline")).ok()?;
    if raw.is_empty() {
        return None;
    }
    let args: Vec<String> = raw.split(|&b| b == 0).take(6).map(|a| String::from_utf8_lossy(a).into_owned()).collect();
    let comm = std::fs::read(dir.join("comm")).map(|b| String::from_utf8_lossy(&b).trim().to_string()).unwrap_or_default();
    let exe = std::fs::read_link(dir.join("exe")).ok().map(|p| p.display().to_string());
    Some(readable(&comm, exe.as_deref(), &args)).filter(|n| !n.is_empty())
}

pub fn born(pid: u32) -> Option<u64> {
    let stat = std::fs::read_to_string(at("/proc").join(format!("{pid}/stat"))).ok()?;
    stat.rsplit_once(") ")?.1.split(' ').nth(19)?.parse().ok()
}

pub fn pids() -> Vec<u32> {
    let mut out: Vec<u32> = std::fs::read_dir(at("/proc")).into_iter().flatten().flatten().filter_map(|e| e.file_name().to_str()?.parse().ok()).collect();
    out.sort_unstable();
    out
}

#[cfg(test)]
pub fn processes() -> Vec<(u32, String)> {
    pids().into_iter().filter_map(|p| Some((p, describe(p)?))).collect()
}

pub fn process_name(pid: u32) -> String {
    describe(pid).unwrap_or_default()
}

pub fn pick_program() -> Option<String> {
    const TITLE: &str = "Escolha o programa do jogo";
    let answer = bus::portal("org.freedesktop.portal.FileChooser", "OpenFile", &[Var::s(""), Var::s(TITLE)], Vec::new());
    let picked = answer.and_then(|r| r.field("uris")).and_then(|l| l.at(0)).and_then(|u| u.text());
    let picked = picked.or_else(|| {
        let (tool, args): (&str, &[&str]) = if bus::has_portal() {
            return None;
        } else if has_program("zenity") {
            ("zenity", &["--file-selection", "--title", TITLE])
        } else {
            ("kdialog", &["--title", TITLE, "--getopenfilename"])
        };
        let out = Command::new(tool).args(args).output().ok()?;
        Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
    })?;
    Some(name(&file_of(&picked))).filter(|n| !n.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_people_recognize() {
        let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(readable("GameThread", Some("/opt/wine/bin/wine64-preloader"), &a(&["Z:\\jogos\\Hades II\\Hades2.exe", "-x"])), "Hades2.exe");
        assert_eq!(readable("java", Some("/usr/lib/jvm/21/bin/java"), &a(&["java", "-jar", "/x/y.jar"])), "java");
        assert_eq!(readable("python3", Some("/usr/bin/python3.12"), &a(&["/usr/bin/python3", "/usr/bin/lutris"])), "lutris");
        assert_eq!(readable("gnome-system-mo", None, &a(&["/usr/bin/gnome-system-monitor"])), "gnome-system-monitor");
        assert_eq!(readable("networkd-dispat", None, &a(&["/usr/bin/python3", "/usr/bin/networkd-dispatcher"])), "networkd-dispatcher");
        assert_eq!(readable("sshd", None, &a(&["sshd: alguem"])), "sshd");
        assert_eq!(readable("oasis", Some("/home/a/oasis (deleted)"), &a(&["./oasis"])), "oasis");
        assert_eq!(readable("sherlock", Some("/usr/bin/sherlock"), &a(&["sherlock", "/etc/x"])), "sherlock");
    }

    #[test]
    fn own_process_is_listed() {
        let me = std::process::id();
        assert!(!process_name(me).is_empty() && born(me).is_some());
        assert!(processes().iter().any(|p| p.0 == me));
        assert!(!has_program("um-programa-que-nao-existe") && has_program("sh"));
    }
}
