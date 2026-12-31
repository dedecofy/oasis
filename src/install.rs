use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};

use windows::core::{Interface, GUID, PCWSTR, PROPVARIANT};
use windows::Win32::System::Com::*;
use windows::Win32::System::Registry::*;
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, PROPERTYKEY};
use windows::Win32::UI::Shell::*;

use crate::{plat, tools, win};

const APP_ID: &str = "Oasis.Monitor";
const UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Oasis";
const APP_PATHS: &str = r"Software\Microsoft\Windows\CurrentVersion\App Paths\Oasis.exe";
const NO_WINDOW: u32 = 0x0800_0000;
const LICENSE: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/LICENCA-icones.txt"));
const LICENSE_FILE: &str = "LICENCA-icones.txt";

fn folder() -> PathBuf {
    PathBuf::from(win::env("LOCALAPPDATA")).join(r"Programs\Oasis")
}

pub fn target() -> PathBuf {
    folder().join("Oasis.exe")
}

fn shortcut() -> PathBuf {
    PathBuf::from(win::env("APPDATA")).join(r"Microsoft\Windows\Start Menu\Programs\Oásis.lnk")
}

fn desktop() -> Option<PathBuf> {
    if !win::env("OASIS_COPIA").is_empty() {
        return Some(folder().join("Oásis.lnk"));
    }
    unsafe {
        let p = SHGetKnownFolderPath(&FOLDERID_Desktop, KF_FLAG_DEFAULT, None).ok()?;
        let dir = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        Some(PathBuf::from(dir?).join("Oásis.lnk"))
    }
}

pub fn has_desktop_link() -> bool {
    desktop().is_some_and(|l| l.exists())
}

pub fn desktop_link(on: bool) {
    let Some(link) = desktop() else { return };
    if on {
        let _ = make_shortcut(&link, &target());
    } else {
        let _ = std::fs::remove_file(link);
    }
}

fn same(a: &Path, b: &Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

pub fn managed() -> bool {
    false
}

pub fn running_installed() -> bool {
    same(Path::new(&win::exe_path()), &target())
}

pub fn set_identity() {
    if running_installed() {
        unsafe {
            let _ = SetCurrentProcessExplicitAppUserModelID(PCWSTR(win::wide(APP_ID).as_ptr()));
        }
    }
}

fn make_shortcut(link: &Path, exe: &Path) -> windows::core::Result<()> {
    let s = |p: &Path| win::wide(&p.display().to_string());
    let key = PROPERTYKEY { fmtid: GUID::from_u128(0x9F4C2855_9F79_4B39_A8D0_E1D42DE1D5F3), pid: 5 };
    unsafe {
        let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        l.SetPath(PCWSTR(s(exe).as_ptr()))?;
        l.SetWorkingDirectory(PCWSTR(s(&folder()).as_ptr()))?;
        l.SetDescription(windows::core::w!("Monitor de desempenho com ilha dinâmica"))?;
        l.SetIconLocation(PCWSTR(s(exe).as_ptr()), 0)?;
        let store: IPropertyStore = l.cast()?;
        store.SetValue(&key, &PROPVARIANT::from(APP_ID))?;
        store.Commit()?;
        let file: IPersistFile = l.cast()?;
        file.Save(PCWSTR(s(link).as_ptr()), true)
    }
}

pub fn install() -> Result<PathBuf, String> {
    let exe = target();
    let from = PathBuf::from(win::exe_path());
    std::fs::create_dir_all(folder()).map_err(|e| format!("pasta: {e}"))?;
    if !same(&from, &exe) {
        let old = folder().join("Oasis.old");
        let _ = std::fs::remove_file(&old);
        let moved = exe.exists() && std::fs::rename(&exe, &old).is_ok();
        if let Err(e) = std::fs::read(&from).and_then(|data| std::fs::write(&exe, data)) {
            if moved {
                let _ = std::fs::rename(&old, &exe);
            }
            return Err(format!("cópia: {e}"));
        }
        let _ = std::fs::remove_file(&old);
    }
    let _ = std::fs::write(folder().join(LICENSE_FILE), LICENSE);
    make_shortcut(&shortcut(), &exe).map_err(|e| format!("atalho: {e}"))?;

    let path = exe.display().to_string();
    let set = |name: &str, v: &str| win::reg_set_string(HKEY_CURRENT_USER, UNINSTALL, name, v);
    let mut ok = set("DisplayName", "Oásis");
    ok &= set("DisplayVersion", env!("CARGO_PKG_VERSION"));
    ok &= set("Publisher", "Oásis");
    ok &= set("DisplayIcon", &path);
    ok &= set("InstallLocation", &folder().display().to_string());
    ok &= set("UninstallString", &format!("\"{path}\" --uninstall"));
    let number = |name: &str, v: u32| win::reg_set(HKEY_CURRENT_USER, UNINSTALL, name, REG_DWORD, &v.to_le_bytes());
    let kb = std::fs::metadata(&exe).map_or(0, |m| m.len() / 1024) as u32;
    ok &= number("EstimatedSize", kb) && number("NoModify", 1) && number("NoRepair", 1);
    ok &= win::reg_set_string(HKEY_CURRENT_USER, APP_PATHS, "", &path);
    if !ok {
        return Err("registro do Windows".into());
    }
    if tools::autostart_enabled() && tools::autostart_movable() {
        tools::set_autostart(true, &path);
    }
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
    Ok(exe)
}

pub fn tidy() {
    let old = folder().join("Oasis.old");
    if !old.exists() || !running_installed() {
        return;
    }
    std::thread::spawn(move || {
        for _ in 0..30 {
            std::thread::sleep(std::time::Duration::from_secs(1));
            if std::fs::remove_file(&old).is_ok() {
                return;
            }
        }
    });
}

pub fn uninstall() {
    if tools::autostart_enabled() {
        tools::set_autostart(false, "");
    }
    let _ = std::fs::remove_file(shortcut());
    desktop_link(false);
    let _ = std::fs::remove_file(folder().join(LICENSE_FILE));
    for key in [UNINSTALL, APP_PATHS] {
        unsafe {
            let _ = RegDeleteTreeW(HKEY_CURRENT_USER, PCWSTR(win::wide(key).as_ptr()));
        }
    }
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
    let dir = folder();
    let drop = |f: PathBuf| format!("if exist \"{0}\" (ping 127.0.0.1 -n 2 >nul & del /q \"{0}\")", f.display());
    let cmd = format!(
        "/d /c (for /l %i in (1,1,30) do @({} & {})) & rmdir \"{}\"",
        drop(target()),
        drop(dir.join("Oasis.old")),
        dir.display()
    );
    let _ = std::process::Command::new("cmd.exe").raw_arg(cmd).creation_flags(NO_WINDOW).current_dir(win::env("SystemRoot")).spawn();
}

pub fn uninstall_dialog() {
    let yes = plat::ask("Desinstalar o Oásis?\n\nO programa e os atalhos saem do Windows. Seus ajustes ficam guardados.");
    if yes {
        plat::close_running();
        uninstall();
    }
}
