use std::cell::RefCell;
use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering};
use std::time::{Duration, Instant};

use windows::core::PCWSTR;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Power::{SetThreadExecutionState, ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED};
use windows::Win32::System::Registry::HKEY_CURRENT_USER;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

use super::{Event, Item, Key, Mon, Rect, Wake, Win};
use crate::gfx::Gfx;
use crate::{frame, icon, install, win, Result, Wait};

pub type Error = windows::core::Error;

const WM_TRAY: u32 = WM_APP + 1;
const WM_SHOWAPP: u32 = WM_APP + 2;
const WM_QUITAPP: u32 = WM_APP + 3;
const WM_DATA: u32 = WM_APP + 10;
const WM_MEDIA: u32 = WM_APP + 11;
const WM_TOOLS: u32 = WM_APP + 12;
const WM_MOUSELEAVE: u32 = 0x02A3;
const HK_ISLAND: i32 = 1;
const HK_LOCK: i32 = 2;

thread_local! {
    static QUEUE: RefCell<Vec<(Win, Event)>> = const { RefCell::new(Vec::new()) };
}
static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);
static ICON: AtomicIsize = AtomicIsize::new(0);

impl Win {
    pub fn hwnd(self) -> HWND {
        HWND(self.0 as *mut _)
    }
}

fn rect(r: RECT) -> Rect {
    Rect { left: r.left, top: r.top, right: r.right, bottom: r.bottom }
}

fn translate(msg: u32, wp: usize, lp: isize) -> Option<Event> {
    let taskbar = TASKBAR_CREATED.load(Ordering::Relaxed);
    Some(match msg {
        WM_LBUTTONDOWN => Event::LeftDown,
        WM_LBUTTONUP => Event::LeftUp,
        WM_MOUSEMOVE => Event::Move,
        WM_RBUTTONUP => Event::RightUp,
        WM_MOUSELEAVE => Event::Leave,
        WM_MOUSEWHEEL => Event::Wheel(((wp >> 16) as i16) as f32 / 120.0),
        WM_CAPTURECHANGED => Event::CaptureLost,
        WM_KEYDOWN => Event::Key(match VIRTUAL_KEY(wp as u16) {
            VK_ESCAPE => Key::Esc,
            VK_LEFT => Key::Left,
            VK_RIGHT => Key::Right,
            VK_RETURN => Key::Enter,
            _ => return None,
        }),
        WM_SIZE => Event::Size,
        WM_EXITSIZEMOVE => Event::SizeDone,
        WM_DPICHANGED => Event::DpiChanged,
        WM_PAINT => Event::Paint,
        WM_CLOSE => Event::Close,
        WM_HOTKEY if wp as i32 == HK_ISLAND => Event::HotIsland,
        WM_HOTKEY if wp as i32 == HK_LOCK => Event::HotLock,
        WM_SHOWAPP if wp == 1 => Event::ShowTour,
        WM_SHOWAPP => Event::ShowApp,
        WM_QUITAPP => Event::Quit,
        WM_TRAY if lp as u32 == WM_LBUTTONUP => Event::TrayClick,
        WM_TRAY if lp as u32 == WM_RBUTTONUP => Event::TrayMenu,
        WM_DISPLAYCHANGE | WM_SETTINGCHANGE => Event::Display,
        WM_DATA => Event::Data,
        WM_MEDIA => Event::Media,
        WM_TOOLS => Event::Tools,
        _ if taskbar != 0 && msg == taskbar => Event::TrayLost,
        _ => return None,
    })
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if let Some(e) = translate(msg, wp.0, lp.0) {
        QUEUE.with(|q| q.borrow_mut().push((Win(hwnd.0 as isize), e)));
    }
    if let Some(r) = frame::proc(hwnd, msg, wp, lp) {
        return r;
    }
    match msg {
        WM_CLOSE => LRESULT(0),
        WM_ENDSESSION => {
            crate::quit();
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

pub fn post(to: isize, what: Wake) {
    let msg = match what {
        Wake::Data => WM_DATA,
        Wake::Media => WM_MEDIA,
        Wake::Tools => WM_TOOLS,
    };
    unsafe {
        let _ = PostMessageW(HWND(to as *mut _), msg, WPARAM(0), LPARAM(0));
    }
}

pub fn run_loop<T>(g: &mut T, live: frame::LiveFn, handle: fn(&mut T, Win, Event), tick: fn(&mut T) -> Wait, rate: fn(&T) -> u32) {
    let timer = unsafe {
        CreateWaitableTimerExW(None, PCWSTR::null(), CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS.0)
            .or_else(|_| CreateWaitableTimerExW(None, PCWSTR::null(), 0, TIMER_ALL_ACCESS.0))
    };
    let (mut mark, mut quick) = (Instant::now(), 0u32);
    loop {
        frame::set_live(Some((live, g as *mut T as *mut ())));
        unsafe {
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                if msg.message == WM_QUIT {
                    return;
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        frame::set_live(None);
        let events = QUEUE.with(|q| std::mem::take(&mut *q.borrow_mut()));
        for (w, e) in events {
            handle(g, w, e);
        }
        if crate::quitting() {
            return;
        }
        let wait = tick(g);
        unsafe {
            let rest = match wait {
                Wait::Idle => {
                    MsgWaitForMultipleObjectsEx(None, 110, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
                    continue;
                }
                Wait::VSync => {
                    let frame = Duration::from_secs_f64(1.0 / rate(g) as f64);
                    if mark.elapsed() >= frame.mul_f32(0.9) {
                        mark = Instant::now();
                        continue;
                    }
                    let started = Instant::now();
                    let ok = DwmFlush().is_ok();
                    let took = started.elapsed();
                    mark = Instant::now();
                    quick = if took < Duration::from_micros(300) { quick + 1 } else { 0 };
                    if ok && took < Duration::from_millis(100) && quick < 4 {
                        continue;
                    }
                    frame
                }
                Wait::Timer(rest) => rest.max(Duration::from_micros(500)),
            };
            match &timer {
                Ok(t) => {
                    let due = -((rest.as_nanos() / 100) as i64);
                    if SetWaitableTimer(*t, &due, 0, None, None, false).is_ok() {
                        MsgWaitForMultipleObjectsEx(Some(&[*t]), 100, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
                    }
                }
                Err(_) => std::thread::sleep(rest),
            }
        }
    }
}

pub fn cursor() -> (i32, i32) {
    let mut p = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut p);
    }
    (p.x, p.y)
}

pub fn cursor_in(w: Win) -> (i32, i32) {
    let mut p = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut p);
        let _ = ScreenToClient(w.hwnd(), &mut p);
    }
    (p.x, p.y)
}

pub fn left_down() -> bool {
    unsafe { GetAsyncKeyState(VK_LBUTTON.0 as i32) < 0 }
}

pub fn ctrl_down() -> bool {
    unsafe { GetAsyncKeyState(VK_CONTROL.0 as i32) < 0 }
}

pub fn capture(w: Win) {
    unsafe {
        SetCapture(w.hwnd());
    }
}

pub fn release_capture() {
    unsafe {
        let _ = ReleaseCapture();
    }
}

pub fn has_capture(w: Win) -> bool {
    unsafe { GetCapture() == w.hwnd() }
}

pub fn track_leave(w: Win) {
    let mut track = TRACKMOUSEEVENT {
        cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
        dwFlags: TME_LEAVE,
        hwndTrack: w.hwnd(),
        dwHoverTime: 0,
    };
    unsafe {
        let _ = TrackMouseEvent(&mut track);
    }
}

pub fn hotkeys_everywhere() -> bool {
    true
}

pub fn hotkeys(w: Win, on: bool) {
    unsafe {
        if on {
            let mods = MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT;
            let _ = RegisterHotKey(w.hwnd(), HK_ISLAND, mods, 'G' as u32);
            let _ = RegisterHotKey(w.hwnd(), HK_LOCK, mods, 'L' as u32);
        } else {
            let _ = UnregisterHotKey(w.hwnd(), HK_ISLAND);
            let _ = UnregisterHotKey(w.hwnd(), HK_LOCK);
        }
    }
}

pub fn monitor_at(x: i32, y: i32) -> Mon {
    unsafe {
        let m = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(m, &mut mi);
        let (mut dx, mut dy) = (96u32, 96u32);
        let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
        Mon { full: rect(mi.rcMonitor), work: rect(mi.rcWork), dpi: dx.max(96) as f32 / 96.0 }
    }
}

pub fn primary_width() -> i32 {
    unsafe { GetSystemMetrics(SM_CXSCREEN) }
}

pub fn refresh_rate() -> u32 {
    let mut m = DEVMODEW { dmSize: std::mem::size_of::<DEVMODEW>() as u16, ..Default::default() };
    unsafe {
        if EnumDisplaySettingsW(PCWSTR::null(), ENUM_CURRENT_SETTINGS, &mut m).as_bool() && m.dmDisplayFrequency > 1 {
            return m.dmDisplayFrequency;
        }
    }
    60
}

pub fn system_light() -> bool {
    win::reg_dword(
        HKEY_CURRENT_USER,
        r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
        "AppsUseLightTheme",
    ) == Some(1)
}

pub fn keep_awake(on: bool) {
    let state = if on { ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED } else { ES_CONTINUOUS };
    unsafe { SetThreadExecutionState(state) };
}

pub fn client_size(w: Win) -> (i32, i32) {
    let mut r = RECT::default();
    unsafe {
        let _ = GetClientRect(w.hwnd(), &mut r);
    }
    (r.right, r.bottom)
}

pub fn window_rect(w: Win) -> Rect {
    let mut r = RECT::default();
    unsafe {
        let _ = GetWindowRect(w.hwnd(), &mut r);
    }
    rect(r)
}

pub fn place(w: Win, x: i32, y: i32, cw: i32, ch: i32, outer: bool) {
    unsafe {
        let flags = SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED;
        let _ = SetWindowPos(w.hwnd(), None, x, y, cw, ch, flags);
        let (gw, gh) = client_size(w);
        let edge = if outer { 0 } else { (cw - gw) / 2 };
        let _ = SetWindowPos(w.hwnd(), None, x - edge, y, cw + (cw - gw), ch + (ch - gh), flags);
    }
}

pub fn maximized(w: Win) -> bool {
    unsafe { IsZoomed(w.hwnd()).as_bool() }
}

pub fn minimized(w: Win) -> bool {
    unsafe { IsIconic(w.hwnd()).as_bool() }
}

pub fn minimize(w: Win) {
    unsafe {
        let _ = ShowWindow(w.hwnd(), SW_MINIMIZE);
    }
}

pub fn toggle_maximize(w: Win) {
    unsafe {
        let _ = ShowWindow(w.hwnd(), if maximized(w) { SW_RESTORE } else { SW_MAXIMIZE });
    }
}

pub fn show(w: Win, maximize: bool) {
    unsafe {
        let cmd = if minimized(w) {
            SW_RESTORE
        } else if maximize {
            SW_SHOWMAXIMIZED
        } else {
            SW_SHOW
        };
        let _ = ShowWindow(w.hwnd(), cmd);
        let _ = SetForegroundWindow(w.hwnd());
    }
}

pub fn hide(w: Win) {
    unsafe {
        let _ = ShowWindow(w.hwnd(), SW_HIDE);
    }
}

pub fn show_quiet(w: Win) {
    unsafe {
        let _ = ShowWindow(w.hwnd(), SW_SHOWNOACTIVATE);
    }
}

pub fn keep_on_top(w: Win) {
    unsafe {
        let _ = SetWindowPos(w.hwnd(), HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    }
}

pub fn click_through(w: Win, on: bool) {
    unsafe {
        let ex = GetWindowLongPtrW(w.hwnd(), GWL_EXSTYLE);
        let t = WS_EX_TRANSPARENT.0 as isize;
        let new = if on { ex | t } else { ex & !t };
        if new != ex {
            SetWindowLongPtrW(w.hwnd(), GWL_EXSTYLE, new);
        }
    }
}

pub fn is_front(w: Win) -> bool {
    unsafe { GetForegroundWindow() == w.hwnd() }
}

pub fn foreground() -> (Win, u32) {
    let mut pid = 0u32;
    let hwnd = unsafe { GetForegroundWindow() };
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    (Win(hwnd.0 as isize), pid)
}

pub fn is_fullscreen(w: Win) -> bool {
    unsafe {
        let hwnd = w.hwnd();
        let mut r = RECT::default();
        if GetWindowRect(hwnd, &mut r).is_err() {
            return false;
        }
        let mon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        if !GetMonitorInfoW(mon, &mut mi).as_bool() {
            return false;
        }
        let m = mi.rcMonitor;
        let mut class = [0u16; 64];
        GetClassNameW(hwnd, &mut class);
        let class = win::from_wide(&class);
        if class == "Progman" || class == "WorkerW" {
            return false;
        }
        r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom
    }
}

pub fn menu(_gfx: &Gfx, owner: Win, items: &[Item]) -> usize {
    unsafe fn fill(menu: HMENU, items: &[Item]) {
        for i in items {
            match i {
                Item::Pick { id, text, on } => {
                    let t = win::wide(text);
                    let flags = if *on { MF_STRING | MF_CHECKED } else { MF_STRING };
                    let _ = AppendMenuW(menu, flags, *id, PCWSTR(t.as_ptr()));
                }
                Item::Sub { text, items } => {
                    let Ok(sub) = CreatePopupMenu() else { continue };
                    fill(sub, items);
                    let t = win::wide(text);
                    let _ = AppendMenuW(menu, MF_POPUP, sub.0 as usize, PCWSTR(t.as_ptr()));
                }
                Item::Line => {
                    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
                }
            }
        }
    }
    unsafe {
        let Ok(menu) = CreatePopupMenu() else { return 0 };
        fill(menu, items);
        let (x, y) = cursor();
        let _ = SetForegroundWindow(owner.hwnd());
        let id = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, x, y, 0, owner.hwnd(), None).0;
        let _ = DestroyMenu(menu);
        id.max(0) as usize
    }
}

pub fn tray(w: Win, on: bool) {
    let mut data = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: w.hwnd(),
        uID: 1,
        uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
        uCallbackMessage: WM_TRAY,
        hIcon: HICON(ICON.load(Ordering::Relaxed) as *mut _),
        ..Default::default()
    };
    for (d, s) in data.szTip.iter_mut().zip("Oásis".encode_utf16()) {
        *d = s;
    }
    unsafe {
        let _ = Shell_NotifyIconW(if on { NIM_ADD } else { NIM_DELETE }, &data);
    }
}

pub fn has_tray() -> bool {
    true
}

pub fn tray_state(_island: bool, _locked: bool) {}

fn own(name: &str) -> String {
    format!("{name}{}", win::env("OASIS_COPIA"))
}

fn running() -> Option<HWND> {
    let class = win::wide(&own("OasisApp"));
    unsafe { FindWindowW(PCWSTR(class.as_ptr()), PCWSTR::null()) }.ok()
}

pub fn wait_running(time: Duration) -> bool {
    let from = Instant::now();
    while running().is_none() {
        if from.elapsed() > time {
            return false;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    true
}

pub fn setup_window(gfx: &Gfx) -> Result<Win> {
    class("OasisSetup", icon::create(gfx, 32)?)?;
    let w = window("OasisSetup", WS_EX_APPWINDOW, WS_POPUP | WS_SYSMENU | WS_MINIMIZEBOX)?;
    frame::round(w);
    Ok(Win(w.0 as isize))
}

pub fn drag_window(w: Win) {
    unsafe {
        let _ = ReleaseCapture();
        SendMessageW(w.hwnd(), WM_NCLBUTTONDOWN, WPARAM(HTCAPTION as usize), LPARAM(0));
    }
}

fn class(name: &str, icon: HICON) -> Result<()> {
    let wname = win::wide(&own(name));
    unsafe {
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wndproc),
            hInstance: GetModuleHandleW(None)?.into(),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            hIcon: icon,
            hIconSm: icon,
            lpszClassName: PCWSTR(wname.as_ptr()),
            ..Default::default()
        };
        if RegisterClassExW(&wc) == 0 {
            return Err(windows::core::Error::from_win32());
        }
    }
    Ok(())
}

fn window(class: &str, ex: WINDOW_EX_STYLE, style: WINDOW_STYLE) -> Result<HWND> {
    let c = win::wide(&own(class));
    let title = win::wide("Oásis");
    unsafe {
        CreateWindowExW(
            ex,
            PCWSTR(c.as_ptr()),
            PCWSTR(title.as_ptr()),
            style,
            0,
            0,
            10,
            10,
            None,
            None,
            GetModuleHandleW(None)?,
            None,
        )
    }
}

pub fn windows(gfx: &Gfx) -> Result<(Win, Win)> {
    let icon = icon::create(gfx, 32)?;
    ICON.store(icon.0 as isize, Ordering::Relaxed);
    class("OasisApp", icon)?;
    class("OasisIsland", icon)?;
    let app = window("OasisApp", WS_EX_APPWINDOW, WS_OVERLAPPEDWINDOW)?;
    let island_ex = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
    let island = window("OasisIsland", island_ex, WS_POPUP)?;
    for m in [WM_SHOWAPP, WM_QUITAPP] {
        unsafe {
            let _ = ChangeWindowMessageFilterEx(app, m, MSGFLT_ALLOW, None);
        }
    }
    frame::register(app);
    TASKBAR_CREATED.store(unsafe { RegisterWindowMessageW(windows::core::w!("TaskbarCreated")) }, Ordering::Relaxed);
    Ok((Win(app.0 as isize), Win(island.0 as isize)))
}

pub fn init() -> Result<()> {
    keep_full_speed();
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()
    }
}

pub fn single_instance(wait: bool, quiet: bool, tour: bool) -> bool {
    let name = win::wide(&own("Local\\OasisInstanciaUnica"));
    for _ in 0..50 {
        unsafe {
            match CreateMutexW(None, true, PCWSTR(name.as_ptr())) {
                Ok(h) => {
                    if GetLastError() != ERROR_ALREADY_EXISTS {
                        return true;
                    }
                    let _ = CloseHandle(h);
                }
                Err(_) => {}
            }
        }
        if !wait {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    unsafe {
        if let Some(h) = running() {
            let mut pid = 0;
            GetWindowThreadProcessId(h, Some(&mut pid));
            let _ = AllowSetForegroundWindow(pid);
            let sent = PostMessageW(h, WM_SHOWAPP, WPARAM(tour as usize), LPARAM(0));
            if sent.is_err() && !quiet {
                offer_replace();
            }
        }
    }
    false
}

fn offer_replace() {
    let title = windows::core::w!("Oásis");
    let ask = windows::core::w!("Já existe um Oásis aberto como administrador, e ele não respondeu.\n\nQuer fechar aquele e abrir este no lugar? O Windows vai pedir permissão.");
    unsafe {
        if MessageBoxW(None, ask, title, MB_OKCANCEL | MB_ICONQUESTION | MB_SETFOREGROUND) == IDOK
            && !win::shell_open(&win::exe_path(), "--replace", "runas")
        {
            let fail = windows::core::w!("Sem a permissão não dá para fechar o outro Oásis.\n\nSe preferir, clique com o botão direito no ícone dele perto do relógio e escolha Sair.");
            MessageBoxW(None, fail, title, MB_OK | MB_ICONWARNING | MB_SETFOREGROUND);
        }
    }
}

pub fn replace_running() {
    unsafe {
        let Some(h) = running() else { return };
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        let Ok(p) = OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_TERMINATE, false, pid) else { return };
        let _ = PostMessageW(h, WM_ENDSESSION, WPARAM(1), LPARAM(0));
        if WaitForSingleObject(p, 4000) != WAIT_OBJECT_0 {
            let _ = TerminateProcess(p, 0);
            WaitForSingleObject(p, 2000);
        }
        let _ = CloseHandle(p);
    }
}

pub fn close_running() {
    for i in 0..30 {
        let Some(h) = running() else { return };
        if i == 0 && unsafe { PostMessageW(h, WM_QUITAPP, WPARAM(0), LPARAM(0)) }.is_err() {
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn keep_full_speed() {
    let state = PROCESS_POWER_THROTTLING_STATE {
        Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
        ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
        StateMask: 0,
    };
    unsafe {
        let _ = SetProcessInformation(
            GetCurrentProcess(),
            ProcessPowerThrottling,
            &state as *const _ as *const std::ffi::c_void,
            std::mem::size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32,
        );
    }
}

pub fn message(text: &str, error: bool) {
    let t = win::wide(text);
    unsafe {
        MessageBoxW(None, PCWSTR(t.as_ptr()), windows::core::w!("Oásis"), if error { MB_ICONERROR } else { MB_ICONINFORMATION });
    }
}

pub fn ask(text: &str) -> bool {
    let t = win::wide(text);
    unsafe { MessageBoxW(None, PCWSTR(t.as_ptr()), windows::core::w!("Oásis"), MB_YESNO | MB_ICONQUESTION) == IDYES }
}

pub fn reopen(exe: &str) -> bool {
    win::shell_open(exe, "--wait", "open")
}

pub fn elevate() -> bool {
    win::shell_open(&win::exe_path(), "--wait", "runas")
}

pub fn adopt_install() {
    if install::running_installed() {
        std::thread::spawn(crate::tools::adopt_autostart);
    }
}
