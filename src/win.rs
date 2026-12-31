use std::ffi::c_void;
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Security::*;
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::Win32::System::LibraryLoader::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

pub use crate::fmt::*;

pub const SCREENSHOT: &str = "ms-screenclip:";
pub const TASKS: &str = "taskmgr.exe";
pub const POWER: &str = "ms-settings:powersleep";
pub const NETWORK: &str = "ms-settings:network-status";

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn from_wide(s: &[u16]) -> String {
    let n = s.iter().position(|&c| c == 0).unwrap_or(s.len());
    String::from_utf16_lossy(&s[..n])
}

pub fn from_ansi(s: &[u8]) -> String {
    let n = s.iter().position(|&c| c == 0).unwrap_or(s.len());
    String::from_utf8_lossy(&s[..n]).trim().to_string()
}

pub fn env(name: &str) -> String {
    std::env::var(name).unwrap_or_default()
}

pub fn config_dir() -> std::path::PathBuf {
    std::env::var_os("APPDATA").map(std::path::PathBuf::from).unwrap_or_else(std::env::temp_dir)
}

pub unsafe fn proc_addr(dll: &str, name: &str) -> Option<*const c_void> {
    let module = LoadLibraryW(PCWSTR(wide(dll).as_ptr())).ok()?;
    let mut n = name.as_bytes().to_vec();
    n.push(0);
    GetProcAddress(module, windows::core::PCSTR(n.as_ptr())).map(|f| f as *const c_void)
}

pub fn reg_string(root: HKEY, key: &str, value: &str) -> Option<String> {
    unsafe {
        let (k, v) = (wide(key), wide(value));
        let mut buf = vec![0u16; 2048];
        let mut len = (buf.len() * 2) as u32;
        let r = RegGetValueW(
            root,
            PCWSTR(k.as_ptr()),
            PCWSTR(v.as_ptr()),
            RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ,
            None,
            Some(buf.as_mut_ptr() as *mut c_void),
            Some(&mut len),
        );
        (r == ERROR_SUCCESS).then(|| from_wide(&buf))
    }
}

pub fn reg_dword(root: HKEY, key: &str, value: &str) -> Option<u32> {
    unsafe {
        let (k, v) = (wide(key), wide(value));
        let mut out = 0u32;
        let mut len = 4u32;
        let r = RegGetValueW(
            root,
            PCWSTR(k.as_ptr()),
            PCWSTR(v.as_ptr()),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut out as *mut u32 as *mut c_void),
            Some(&mut len),
        );
        (r == ERROR_SUCCESS).then_some(out)
    }
}

pub fn reg_binary(root: HKEY, key: &str, value: &str) -> Option<Vec<u8>> {
    unsafe {
        let (k, v) = (wide(key), wide(value));
        let mut buf = vec![0u8; 256];
        let mut len = buf.len() as u32;
        let r = RegGetValueW(
            root,
            PCWSTR(k.as_ptr()),
            PCWSTR(v.as_ptr()),
            RRF_RT_REG_BINARY,
            None,
            Some(buf.as_mut_ptr() as *mut c_void),
            Some(&mut len),
        );
        (r == ERROR_SUCCESS).then(|| {
            buf.truncate(len as usize);
            buf
        })
    }
}

pub fn reg_set(root: HKEY, key: &str, value: &str, kind: REG_VALUE_TYPE, data: &[u8]) -> bool {
    unsafe {
        let (k, v) = (wide(key), wide(value));
        RegSetKeyValueW(
            root,
            PCWSTR(k.as_ptr()),
            PCWSTR(v.as_ptr()),
            kind.0,
            Some(data.as_ptr() as *const c_void),
            data.len() as u32,
        ) == ERROR_SUCCESS
    }
}

pub fn reg_set_string(root: HKEY, key: &str, value: &str, data: &str) -> bool {
    let w = wide(data);
    let bytes = unsafe { std::slice::from_raw_parts(w.as_ptr() as *const u8, w.len() * 2) };
    reg_set(root, key, value, REG_SZ, bytes)
}

pub fn reg_delete(root: HKEY, key: &str, value: &str) {
    unsafe {
        let (k, v) = (wide(key), wide(value));
        let _ = RegDeleteKeyValueW(root, PCWSTR(k.as_ptr()), PCWSTR(v.as_ptr()));
    }
}

pub fn reg_value_names(root: HKEY, key: &str) -> Vec<String> {
    let mut out = Vec::new();
    unsafe {
        let k = wide(key);
        let mut h = HKEY::default();
        if RegOpenKeyExW(root, PCWSTR(k.as_ptr()), 0, KEY_READ, &mut h) != ERROR_SUCCESS {
            return out;
        }
        for i in 0..512 {
            let mut name = vec![0u16; 512];
            let mut len = name.len() as u32;
            let r = RegEnumValueW(h, i, PWSTR(name.as_mut_ptr()), &mut len, None, None, None, None);
            if r != ERROR_SUCCESS {
                break;
            }
            out.push(from_wide(&name));
        }
        let _ = RegCloseKey(h);
    }
    out
}

pub fn is_elevated() -> bool {
    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
            return false;
        }
        let mut elevation = TOKEN_ELEVATION::default();
        let mut len = 0u32;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            Some(&mut elevation as *mut _ as *mut c_void),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut len,
        )
        .is_ok();
        let _ = CloseHandle(token);
        ok && elevation.TokenIsElevated != 0
    }
}

pub fn enable_privilege(name: &str) -> bool {
    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY, &mut token).is_err() {
            return false;
        }
        let n = wide(name);
        let mut luid = LUID::default();
        let mut ok = false;
        if LookupPrivilegeValueW(PCWSTR::null(), PCWSTR(n.as_ptr()), &mut luid).is_ok() {
            let tp = TOKEN_PRIVILEGES {
                PrivilegeCount: 1,
                Privileges: [LUID_AND_ATTRIBUTES { Luid: luid, Attributes: SE_PRIVILEGE_ENABLED }],
            };
            ok = AdjustTokenPrivileges(token, false, Some(&tp), 0, None, None).is_ok() && GetLastError() == ERROR_SUCCESS;
        }
        let _ = CloseHandle(token);
        ok
    }
}

pub fn can_open(_target: &str) -> bool {
    true
}

pub fn shell_open(target: &str, args: &str, verb: &str) -> bool {
    unsafe {
        let (t, a, v) = (wide(target), wide(args), wide(verb));
        let r = ShellExecuteW(
            HWND::default(),
            PCWSTR(v.as_ptr()),
            PCWSTR(t.as_ptr()),
            if args.is_empty() { PCWSTR::null() } else { PCWSTR(a.as_ptr()) },
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
        r.0 as isize > 32
    }
}

pub fn exe_path() -> String {
    std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default()
}

pub fn processes() -> Vec<(u32, String)> {
    let mut out = Vec::with_capacity(256);
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return out };
        let mut e = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        if Process32FirstW(snap, &mut e).is_ok() {
            loop {
                out.push((e.th32ProcessID, from_wide(&e.szExeFile)));
                if Process32NextW(snap, &mut e).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
    }
    out
}

pub fn pick_program() -> Option<String> {
    use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_INPROC_SERVER};
    use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
    use windows::Win32::UI::Shell::{FileOpenDialog, IFileOpenDialog, SIGDN_FILESYSPATH};
    unsafe {
        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let filter = [COMDLG_FILTERSPEC { pszName: windows::core::w!("Programas"), pszSpec: windows::core::w!("*.exe") }];
        let _ = dialog.SetFileTypes(&filter);
        let _ = dialog.SetTitle(windows::core::w!("Escolha o programa do jogo"));
        dialog.Show(None).ok()?;
        let path = dialog.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let full = path.to_string().ok();
        CoTaskMemFree(Some(path.0 as *const _));
        full?.rsplit('\\').next().map(String::from)
    }
}

pub fn process_name(pid: u32) -> String {
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return String::new() };
        let mut buf = [0u16; 520];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len).is_ok();
        let _ = CloseHandle(h);
        if !ok {
            return String::new();
        }
        let full = from_wide(&buf);
        full.rsplit('\\').next().unwrap_or("").to_string()
    }
}
