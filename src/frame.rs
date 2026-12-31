use std::cell::Cell;

use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWINDOWATTRIBUTE};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::gfx::Surface;
use crate::plat::Win;
use crate::theme::Color;

pub const TITLE_H: f32 = 40.0;
pub const BUTTON_W: f32 = 46.0;
pub const MIN_W: f32 = 960.0;
pub const MIN_H: f32 = 600.0;

pub type LiveFn = unsafe fn(*mut ());
type Live = (LiveFn, *mut ());

thread_local! {
    static APP: Cell<isize> = const { Cell::new(0) };
    static SCALE: Cell<f32> = const { Cell::new(1.0) };
    static FRAME: Cell<(isize, i32, i32, u32)> = const { Cell::new((0, 0, 0, 0)) };
    static LIVE: Cell<Option<Live>> = const { Cell::new(None) };
    static SIZING: Cell<bool> = const { Cell::new(false) };
    static GPU: Cell<bool> = const { Cell::new(false) };
}

pub fn register(hwnd: HWND) {
    APP.set(hwnd.0 as isize);
}

pub fn set_scale(s: f32) {
    SCALE.set(s);
}

pub fn set_live(f: Option<Live>) {
    LIVE.set(f);
}

fn live() {
    if let Some((f, data)) = LIVE.take() {
        unsafe { f(data) };
        LIVE.set(Some((f, data)));
    }
}

pub fn colorref(c: Color) -> u32 {
    let b = |v: f32| (v.clamp(0.0, 1.0) * 255.0) as u32;
    b(c.r) | (b(c.g) << 8) | (b(c.b) << 16)
}

pub fn set_gpu() {
    GPU.set(true);
    FRAME.set((0, 0, 0, 0));
}

pub fn clear_frame() {
    GPU.set(false);
    FRAME.set((0, 0, 0, 0));
}

fn blit(hwnd: HWND, dc: HDC) {
    let (src, w, h, bg) = FRAME.get();
    let mut rc = RECT::default();
    unsafe {
        let _ = GetClientRect(hwnd, &mut rc);
        let (bw, bh) = if src == 0 { (0, 0) } else { (w.min(rc.right), h.min(rc.bottom)) };
        if bw > 0 && bh > 0 {
            let _ = BitBlt(dc, 0, 0, bw, bh, HDC(src as *mut _), 0, 0, SRCCOPY);
        }
        let brush = CreateSolidBrush(COLORREF(bg));
        if bw < rc.right {
            FillRect(dc, &RECT { left: bw, top: 0, right: rc.right, bottom: rc.bottom }, brush);
        }
        if bh < rc.bottom {
            FillRect(dc, &RECT { left: 0, top: bh, right: bw, bottom: rc.bottom }, brush);
        }
        let _ = DeleteObject(brush);
    }
}

pub fn present(w: Win, surf: &mut Surface, pw: i32, ph: i32, bg: Color) {
    GPU.set(false);
    FRAME.set((surf.dc().0 as isize, pw, ph, colorref(bg)));
    unsafe {
        let dc = GetDC(w.hwnd());
        blit(w.hwnd(), dc);
        ReleaseDC(w.hwnd(), dc);
    }
}

pub fn apply_theme(w: Win, dark: bool, border: Color) {
    const USE_IMMERSIVE_DARK_MODE: i32 = 20;
    const BORDER_COLOR: i32 = 34;
    let hwnd = w.hwnd();
    unsafe {
        let on: i32 = dark as i32;
        let _ = DwmSetWindowAttribute(hwnd, DWMWINDOWATTRIBUTE(USE_IMMERSIVE_DARK_MODE), &on as *const _ as *const _, 4);
        let c = colorref(border);
        let _ = DwmSetWindowAttribute(hwnd, DWMWINDOWATTRIBUTE(BORDER_COLOR), &c as *const _ as *const _, 4);
    }
}

pub fn round(hwnd: HWND) {
    const CORNER_PREFERENCE: i32 = 33;
    let round: i32 = 2;
    let _ = unsafe { DwmSetWindowAttribute(hwnd, DWMWINDOWATTRIBUTE(CORNER_PREFERENCE), &round as *const _ as *const _, 4) };
}

fn border(hwnd: HWND) -> i32 {
    unsafe {
        let dpi = GetDpiForWindow(hwnd).max(96);
        GetSystemMetricsForDpi(SM_CYSIZEFRAME, dpi) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi)
    }
}

pub unsafe fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    if hwnd.0 as isize != APP.get() {
        return None;
    }
    match msg {
        WM_NCCALCSIZE if wp.0 != 0 => {
            let p = &mut *(lp.0 as *mut NCCALCSIZE_PARAMS);
            let top = p.rgrc[0].top;
            DefWindowProcW(hwnd, msg, wp, lp);
            p.rgrc[0].top = if IsZoomed(hwnd).as_bool() { top + border(hwnd) } else { top };
            Some(LRESULT(0))
        }
        WM_NCHITTEST => {
            let hit = DefWindowProcW(hwnd, msg, wp, lp);
            if hit.0 != HTCLIENT as isize {
                return Some(hit);
            }
            let mut pt = POINT { x: (lp.0 & 0xFFFF) as u16 as i16 as i32, y: ((lp.0 >> 16) & 0xFFFF) as u16 as i16 as i32 };
            let _ = ScreenToClient(hwnd, &mut pt);
            let mut rc = RECT::default();
            let _ = GetClientRect(hwnd, &mut rc);
            let s = SCALE.get();
            let b = border(hwnd);
            if !IsZoomed(hwnd).as_bool() && pt.y < b {
                let code = if pt.x < b * 2 {
                    HTTOPLEFT
                } else if pt.x > rc.right - b * 2 {
                    HTTOPRIGHT
                } else {
                    HTTOP
                };
                return Some(LRESULT(code as isize));
            }
            if (pt.y as f32) < TITLE_H * s && (pt.x as f32) < rc.right as f32 - BUTTON_W * 3.0 * s {
                return Some(LRESULT(HTCAPTION as isize));
            }
            Some(LRESULT(HTCLIENT as isize))
        }
        WM_GETMINMAXINFO => {
            let m = &mut *(lp.0 as *mut MINMAXINFO);
            let s = SCALE.get();
            m.ptMinTrackSize = POINT { x: (MIN_W * s) as i32, y: (MIN_H * s) as i32 };
            Some(LRESULT(0))
        }
        WM_ERASEBKGND => Some(LRESULT(1)),
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(hwnd, &mut ps);
            if !GPU.get() {
                blit(hwnd, dc);
            }
            let _ = EndPaint(hwnd, &ps);
            Some(LRESULT(0))
        }
        WM_ENTERSIZEMOVE => {
            SIZING.set(true);
            SetTimer(hwnd, 1, 15, None);
            None
        }
        WM_EXITSIZEMOVE => {
            SIZING.set(false);
            let _ = KillTimer(hwnd, 1);
            None
        }
        WM_TIMER if SIZING.get() => {
            live();
            Some(LRESULT(0))
        }
        WM_SIZE if SIZING.get() => {
            live();
            None
        }
        WM_DPICHANGED => {
            let r = *(lp.0 as *const RECT);
            let _ = SetWindowPos(hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
            None
        }
        _ => None,
    }
}
