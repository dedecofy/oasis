use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::gfx::Gfx;
use crate::linux::{home, xdg};
use crate::{icon, plat, tools, win};

const LICENSES: [(&str, &str); 2] = [
    ("LICENCA-icones.txt", include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/LICENCA-icones.txt"))),
    ("LICENCA-Inter.txt", include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/fontes/LICENCA-Inter.txt"))),
];
const SIZES: [i32; 4] = [48, 64, 128, 256];

pub fn target() -> PathBuf {
    home().join(".local/bin/oasis")
}

fn data() -> PathBuf {
    xdg("XDG_DATA_HOME", ".local/share")
}

fn docs() -> PathBuf {
    data().join("oasis")
}

fn shortcut() -> PathBuf {
    data().join("applications/oasis.desktop")
}

fn picture(size: i32) -> PathBuf {
    data().join(format!("icons/hicolor/{size}x{size}/apps/oasis.png"))
}

fn same(a: &Path, b: &Path) -> bool {
    matches!((std::fs::canonicalize(a), std::fs::canonicalize(b)), (Ok(a), Ok(b)) if a == b)
}

pub fn managed() -> bool {
    let exe = win::exe_path();
    ["/usr/", "/opt/", "/app/", "/nix/", "/gnu/"].iter().any(|p| exe.starts_with(p))
}

pub fn running_installed() -> bool {
    managed() || same(Path::new(&win::exe_path()), &target())
}

pub fn set_identity() {}

pub fn quoted(path: &str) -> String {
    let mut out = String::from("\"");
    for ch in path.chars() {
        match ch {
            '\\' => out += r"\\\\",
            '"' | '`' | '$' => {
                out += r"\\";
                out.push(ch);
            }
            '%' => out += "%%",
            _ => out.push(ch),
        }
    }
    out + "\""
}

fn entry(exe: &str) -> String {
    format!(
        "[Desktop Entry]\nType=Application\nVersion=1.0\nName=Oásis\nGenericName=Monitor de desempenho\nComment=Monitor de desempenho com ilha dinâmica\n\
         Exec={}\nIcon=oasis\nTerminal=false\nCategories=System;Monitor;\nKeywords=fps;cpu;gpu;ram;temperatura;monitor;\n\
         StartupWMClass=Oasis\nStartupNotify=false\n",
        quoted(exe)
    )
}

fn refresh() {
    let icons = data().join("icons/hicolor");
    for (tool, dir) in [("update-desktop-database", data().join("applications")), ("xdg-icon-resource", PathBuf::from("forceupdate"))] {
        if win::has_program(tool) {
            let _ = Command::new(tool).arg(dir).stdout(Stdio::null()).stderr(Stdio::null()).status();
        }
    }
    let mark = icons.join(".oasis");
    let _ = std::fs::write(&mark, "");
    let _ = std::fs::remove_file(mark);
}

fn put(from: &Path, to: &Path) -> std::io::Result<()> {
    let fresh = to.with_extension("novo");
    std::fs::copy(from, &fresh)?;
    std::fs::set_permissions(&fresh, std::fs::Permissions::from_mode(0o755))?;
    std::fs::rename(&fresh, to)
}

pub fn install() -> Result<PathBuf, String> {
    if managed() {
        return Ok(PathBuf::from(win::exe_path()));
    }
    let exe = target();
    let from = PathBuf::from(win::exe_path());
    let folder = |p: &Path| p.parent().map_or(Ok(()), std::fs::create_dir_all).map_err(|e| format!("pasta: {e}"));
    folder(&exe)?;
    if !same(&from, &exe) {
        put(&from, &exe).map_err(|e| format!("cópia: {e}"))?;
    }
    if std::fs::create_dir_all(docs()).is_ok() {
        for (name, text) in LICENSES {
            let _ = std::fs::write(docs().join(name), text);
        }
    }
    if let Ok(gfx) = Gfx::new() {
        for size in SIZES {
            let file = picture(size);
            if folder(&file).is_ok() {
                let _ = icon::save(&gfx, size, &file.display().to_string());
            }
        }
    }
    let path = exe.display().to_string();
    folder(&shortcut())?;
    std::fs::write(shortcut(), entry(&path)).map_err(|e| format!("atalho: {e}"))?;
    refresh();
    if tools::autostart_enabled() {
        tools::set_autostart(true, &path);
    }
    Ok(exe)
}

pub fn uninstall() {
    if managed() {
        return;
    }
    if tools::autostart_enabled() {
        tools::set_autostart(false, "");
    }
    for (name, _) in LICENSES {
        let _ = std::fs::remove_file(docs().join(name));
    }
    let _ = std::fs::remove_dir(docs());
    for size in SIZES {
        let _ = std::fs::remove_file(picture(size));
    }
    let _ = std::fs::remove_file(shortcut());
    let _ = std::fs::remove_file(target());
    refresh();
}

pub fn uninstall_dialog() {
    if plat::ask("Desinstalar o Oásis?\n\nO programa e os atalhos saem do sistema. Seus ajustes ficam guardados.") {
        plat::close_running();
        uninstall();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn odd_folders_stay_one_argument() {
        assert_eq!(quoted("/home/ana/bin/oasis"), "\"/home/ana/bin/oasis\"");
        assert_eq!(quoted("/a b/50%$x"), "\"/a b/50%%\\\\$x\"");
        assert!(entry("/x/oasis").contains("\nExec=\"/x/oasis\"\nIcon=oasis\n"));
    }
}
