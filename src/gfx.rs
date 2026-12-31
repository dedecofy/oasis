use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;
use std::mem::ManuallyDrop;

use windows::core::{Interface, Result, PCWSTR};
pub use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::*;
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::plat::Win;
use crate::svg::{self, Seg};
use crate::theme::Color;
use crate::win::wide;

mod shape;
use shape::{mul, Curve};
pub use shape::{Align, R};

fn rc(r: &R) -> D2D_RECT_F {
    D2D_RECT_F { left: r.x, top: r.y, right: r.right(), bottom: r.bottom() }
}

fn rounded(r: &R, radius: f32) -> D2D1_ROUNDED_RECT {
    let k = r.round(radius);
    D2D1_ROUNDED_RECT { rect: rc(r), radiusX: k, radiusY: k }
}

struct Shaped {
    layout: IDWriteTextLayout,
    w: f32,
    h: f32,
}

type LineKey = (String, u32, u16);
type BoxKey = (String, u32, u16, u8, bool, u32, u32);

const CACHE_LIMIT: usize = 600;

pub struct Kit {
    d2d: ID2D1Factory,
    icons: RefCell<HashMap<String, Vec<(ID2D1PathGeometry, f32)>>>,
    round: ID2D1StrokeStyle,
}

struct Ink {
    brush: ID2D1SolidColorBrush,
    grads: RefCell<HashMap<[u32; 8], ID2D1LinearGradientBrush>>,
    glows: RefCell<HashMap<[u32; 3], ID2D1RadialGradientBrush>>,
    art: RefCell<Option<(usize, ID2D1Bitmap)>>,
}

impl Ink {
    fn new(rt: &ID2D1RenderTarget) -> Result<Ink> {
        let black = D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 1.0 };
        let brush = unsafe { rt.CreateSolidColorBrush(&black, None)? };
        Ok(Ink { brush, grads: RefCell::default(), glows: RefCell::default(), art: RefCell::default() })
    }
}

impl Kit {
    fn new() -> Result<Kit> {
        unsafe {
            let d2d: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let round = d2d.CreateStrokeStyle(
                &D2D1_STROKE_STYLE_PROPERTIES {
                    startCap: D2D1_CAP_STYLE_ROUND,
                    endCap: D2D1_CAP_STYLE_ROUND,
                    dashCap: D2D1_CAP_STYLE_ROUND,
                    lineJoin: D2D1_LINE_JOIN_ROUND,
                    miterLimit: 1.0,
                    dashStyle: D2D1_DASH_STYLE_SOLID,
                    dashOffset: 0.0,
                },
                None,
            )?;
            Ok(Kit { d2d, icons: RefCell::default(), round })
        }
    }
}

pub struct Gfx {
    kit: Kit,
    pub dw: IDWriteFactory,
    pub wic: IWICImagingFactory,
    font_text: Vec<u16>,
    font_display: Vec<u16>,
    formats: RefCell<HashMap<(u32, u16, u8, bool), IDWriteTextFormat>>,
    lines: RefCell<HashMap<LineKey, Shaped>>,
    boxes: RefCell<HashMap<BoxKey, IDWriteTextLayout>>,
}

impl Gfx {
    pub fn new() -> Result<Gfx> {
        unsafe {
            let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;

            let mut collection = None;
            dw.GetSystemFontCollection(&mut collection, false)?;
            let has = |name: &str| {
                let w = wide(name);
                let (mut idx, mut found) = (0u32, BOOL(0));
                collection
                    .as_ref()
                    .map(|c| c.FindFamilyName(PCWSTR(w.as_ptr()), &mut idx, &mut found).is_ok() && found.as_bool())
                    .unwrap_or(false)
            };
            let font_text = wide(if has("Segoe UI Variable Text") { "Segoe UI Variable Text" } else { "Segoe UI" });
            let font_display =
                wide(if has("Segoe UI Variable Display") { "Segoe UI Variable Display" } else { "Segoe UI" });

            Ok(Gfx {
                kit: Kit::new()?,
                dw,
                wic,
                font_text,
                font_display,
                formats: RefCell::default(),
                lines: RefCell::default(),
                boxes: RefCell::default(),
            })
        }
    }

    fn format(&self, size: f32, weight: u16, align: Align, wrap: bool) -> Option<IDWriteTextFormat> {
        let key = ((size * 10.0) as u32, weight, align as u8, wrap);
        if let Some(f) = self.formats.borrow().get(&key) {
            return Some(f.clone());
        }
        unsafe {
            let family = if size >= 20.0 { &self.font_display } else { &self.font_text };
            let locale = wide("pt-br");
            let f = self
                .dw
                .CreateTextFormat(
                    PCWSTR(family.as_ptr()),
                    None,
                    DWRITE_FONT_WEIGHT(weight as i32),
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size,
                    PCWSTR(locale.as_ptr()),
                )
                .ok()?;
            let _ = f.SetTextAlignment(match align {
                Align::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
                Align::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
                Align::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
            });
            if wrap {
                let _ = f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_NEAR);
            } else {
                let _ = f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                let _ = f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                if let Ok(sign) = self.dw.CreateEllipsisTrimmingSign(&f) {
                    let trim = DWRITE_TRIMMING {
                        granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                        delimiter: 0,
                        delimiterCount: 0,
                    };
                    let _ = f.SetTrimming(&trim, &sign);
                }
            }
            self.formats.borrow_mut().insert(key, f.clone());
            Some(f)
        }
    }

    fn line(&self, s: &str, size: f32, weight: u16) -> Option<(IDWriteTextLayout, f32, f32)> {
        let key = (s.to_string(), (size * 10.0) as u32, weight);
        if let Some(t) = self.lines.borrow().get(&key) {
            return Some((t.layout.clone(), t.w, t.h));
        }
        let f = self.format(size, weight, Align::Left, false)?;
        let w: Vec<u16> = s.encode_utf16().collect();
        let t = unsafe {
            let layout = self.dw.CreateTextLayout(&w, &f, 4000.0, 100.0).ok()?;
            let mut m = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut m).ok()?;
            let width = m.widthIncludingTrailingWhitespace;
            let _ = layout.SetMaxWidth(width.ceil() + 1.0);
            let _ = layout.SetMaxHeight(m.height);
            Shaped { layout, w: width, h: m.height }
        };
        let out = (t.layout.clone(), t.w, t.h);
        let mut lines = self.lines.borrow_mut();
        if lines.len() >= CACHE_LIMIT {
            lines.clear();
        }
        lines.insert(key, t);
        Some(out)
    }

    fn boxed(&self, s: &str, r: R, size: f32, weight: u16, align: Align, wrap: bool) -> Option<IDWriteTextLayout> {
        let key = (s.to_string(), (size * 10.0) as u32, weight, align as u8, wrap, r.w.to_bits(), r.h.to_bits());
        if let Some(l) = self.boxes.borrow().get(&key) {
            return Some(l.clone());
        }
        let f = self.format(size, weight, align, wrap)?;
        let w: Vec<u16> = s.encode_utf16().collect();
        let layout = unsafe { self.dw.CreateTextLayout(&w, &f, r.w, r.h.max(0.0)).ok()? };
        let mut boxes = self.boxes.borrow_mut();
        if boxes.len() >= CACHE_LIMIT {
            boxes.clear();
        }
        boxes.insert(key, layout.clone());
        Some(layout)
    }

    pub fn text_width(&self, s: &str, size: f32, weight: u16) -> f32 {
        self.line(s, size, weight).map_or(0.0, |t| t.1)
    }
}

pub struct Surface {
    pub w: i32,
    pub h: i32,
    dc: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u32,
    rt: ID2D1DCRenderTarget,
    ink: Ink,
}

impl Surface {
    pub fn new(gfx: &Gfx, w: i32, h: i32) -> Result<Surface> {
        unsafe {
            let dc = CreateCompatibleDC(HDC::default());
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits: *mut c_void = std::ptr::null_mut();
            let bmp = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, HANDLE::default(), 0)?;
            let old = SelectObject(dc, bmp);
            let props = D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
                usage: D2D1_RENDER_TARGET_USAGE_NONE,
                minLevel: D2D1_FEATURE_LEVEL_DEFAULT,
            };
            let rt = gfx.kit.d2d.CreateDCRenderTarget(&props)?;
            rt.BindDC(dc, &RECT { left: 0, top: 0, right: w, bottom: h })?;
            rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let ink = Ink::new(&rt.cast()?)?;
            Ok(Surface { w, h, dc, bmp, old, bits: bits as *mut u32, rt, ink })
        }
    }

    pub fn ensure(&mut self, gfx: &Gfx, w: i32, h: i32) {
        if w > self.w || h > self.h {
            let nw = ((w.max(self.w) + 63) / 64) * 64;
            let nh = ((h.max(self.h) + 63) / 64) * 64;
            if let Ok(s) = Surface::new(gfx, nw, nh) {
                *self = s;
            }
        }
    }

    pub fn dc(&self) -> HDC {
        self.dc
    }

    pub fn pixels(&mut self) -> &mut [u32] {
        unsafe {
            let _ = GdiFlush();
            std::slice::from_raw_parts_mut(self.bits, (self.w * self.h) as usize)
        }
    }

    pub fn clear(&mut self) {
        self.pixels().fill(0);
    }

    pub fn paint(&mut self, gfx: &Gfx, scale: f32, origin: (f32, f32), f: impl FnOnce(&mut Painter)) {
        unsafe {
            let rt: ID2D1RenderTarget = match self.rt.cast() {
                Ok(r) => r,
                Err(_) => return,
            };
            run_frame(gfx, &gfx.kit, &rt, &self.ink, scale, origin, f);
            let _ = GdiFlush();
        }
    }

    pub fn present(&mut self, win: Win, x: i32, y: i32, w: i32, h: i32, alpha: f32) {
        unsafe {
            let pos = POINT { x, y };
            let size = SIZE { cx: w.min(self.w).max(1), cy: h.min(self.h).max(1) };
            let src = POINT { x: 0, y: 0 };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: (alpha.clamp(0.0, 1.0) * 255.0) as u8,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            let screen = GetDC(HWND::default());
            let _ = UpdateLayeredWindow(
                win.hwnd(),
                screen,
                Some(&pos),
                Some(&size),
                self.dc,
                Some(&src),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            );
            ReleaseDC(HWND::default(), screen);
        }
    }

    pub fn save_png(&mut self, gfx: &Gfx, path: &str, w: i32, h: i32, backdrop: u32) -> Result<()> {
        let (w, h) = (w.min(self.w), h.min(self.h));
        let stride = self.w as usize;
        let src = self.pixels();
        let mut out = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h as usize {
            for x in 0..w as usize {
                let p = src[y * stride + x];
                let a = p >> 24;
                let over = |shift: u32| {
                    let c = (p >> shift) & 255;
                    let b = (backdrop >> shift) & 255;
                    (c + b * (255 - a) / 255).min(255) as u8
                };
                out.extend_from_slice(&[over(0), over(8), over(16), 255]);
            }
        }
        unsafe {
            let stream = gfx.wic.CreateStream()?;
            let wpath = wide(path);
            stream.InitializeFromFilename(PCWSTR(wpath.as_ptr()), GENERIC_WRITE.0)?;
            let enc = gfx.wic.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
            enc.Initialize(&stream, WICBitmapEncoderNoCache)?;
            let mut frame = None;
            let mut bag = None;
            enc.CreateNewFrame(&mut frame, &mut bag)?;
            let frame = frame.ok_or(windows::core::Error::from(E_FAIL))?;
            frame.Initialize(None)?;
            frame.SetSize(w as u32, h as u32)?;
            let mut fmt = GUID_WICPixelFormat32bppBGRA;
            frame.SetPixelFormat(&mut fmt)?;
            frame.WritePixels(h as u32, w as u32 * 4, &out)?;
            frame.Commit()?;
            enc.Commit()?;
        }
        Ok(())
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteObject(self.bmp);
            let _ = DeleteDC(self.dc);
        }
    }
}

fn run_frame(
    gfx: &Gfx,
    kit: &Kit,
    rt: &ID2D1RenderTarget,
    ink: &Ink,
    scale: f32,
    origin: (f32, f32),
    f: impl FnOnce(&mut Painter),
) -> bool {
    unsafe {
        rt.BeginDraw();
        let base = Matrix3x2 { M11: scale, M12: 0.0, M21: 0.0, M22: scale, M31: origin.0, M32: origin.1 };
        rt.SetTransform(&base);
        {
            let mut p = Painter { gfx, kit, rt, ink, brush: &ink.brush, m: base, stack: Vec::new(), alpha: 1.0, band: None };
            f(&mut p);
        }
        rt.EndDraw(None, None).is_ok()
    }
}

pub struct Gpu {
    target: ID2D1HwndRenderTarget,
    rt: ID2D1RenderTarget,
    ink: Ink,
    size: (i32, i32),
    kit: Kit,
}

impl Gpu {
    pub fn new(win: Win, w: i32, h: i32) -> Result<Gpu> {
        let hwnd = win.hwnd();
        unsafe {
            let props = D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_HARDWARE,
                pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_IGNORE },
                dpiX: 96.0,
                dpiY: 96.0,
                usage: D2D1_RENDER_TARGET_USAGE_NONE,
                minLevel: D2D1_FEATURE_LEVEL_DEFAULT,
            };
            let window = D2D1_HWND_RENDER_TARGET_PROPERTIES {
                hwnd,
                pixelSize: D2D_SIZE_U { width: w.max(1) as u32, height: h.max(1) as u32 },
                presentOptions: D2D1_PRESENT_OPTIONS_IMMEDIATELY,
            };
            let kit = Kit::new()?;
            let target = kit.d2d.CreateHwndRenderTarget(&props, &window)?;
            let rt: ID2D1RenderTarget = target.cast()?;
            rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let ink = Ink::new(&rt)?;
            Ok(Gpu { target, rt, ink, size: (w, h), kit })
        }
    }

    pub fn paint(&mut self, gfx: &Gfx, w: i32, h: i32, scale: f32, f: impl FnOnce(&mut Painter)) -> bool {
        if (w, h) != self.size {
            self.size = (w, h);
            let size = D2D_SIZE_U { width: w.max(1) as u32, height: h.max(1) as u32 };
            if unsafe { self.target.Resize(&size) }.is_err() {
                return false;
            }
        }
        run_frame(gfx, &self.kit, &self.rt, &self.ink, scale, (0.0, 0.0), f)
    }
}

fn pt(x: f32, y: f32) -> D2D_POINT_2F {
    D2D_POINT_2F { x, y }
}

pub struct Painter<'a> {
    pub gfx: &'a Gfx,
    kit: &'a Kit,
    rt: &'a ID2D1RenderTarget,
    ink: &'a Ink,
    brush: &'a ID2D1SolidColorBrush,
    m: Matrix3x2,
    stack: Vec<Matrix3x2>,
    pub alpha: f32,
    band: Option<(f32, f32)>,
}

impl Painter<'_> {
    fn use_color(&self, c: Color) {
        unsafe { self.brush.SetColor(&D2D1_COLOR_F { r: c.r, g: c.g, b: c.b, a: c.a * self.alpha }) }
    }

    fn apply(&self) {
        unsafe { self.rt.SetTransform(&self.m) }
    }

    pub fn rrect(&mut self, r: R, radius: f32, c: Color) {
        if r.w <= 0.0 || r.h <= 0.0 || self.hidden(r.y, r.bottom()) {
            return;
        }
        self.use_color(c);
        unsafe { self.rt.FillRoundedRectangle(&rounded(&r, radius), self.brush) }
    }

    pub fn stroke(&mut self, r: R, radius: f32, width: f32, c: Color) {
        if self.hidden(r.y - width, r.bottom() + width) {
            return;
        }
        self.use_color(c);
        unsafe { self.rt.DrawRoundedRectangle(&rounded(&r, radius), self.brush, width, None) }
    }

    fn grad(&self, y0: f32, y1: f32, top: Color, bottom: Color) -> Option<ID2D1LinearGradientBrush> {
        let key = [top.r, top.g, top.b, top.a, bottom.r, bottom.g, bottom.b, bottom.a].map(f32::to_bits);
        let mut grads = self.ink.grads.borrow_mut();
        let brush = match grads.get(&key) {
            Some(b) => b.clone(),
            None => unsafe {
                let col = |c: Color| D2D1_COLOR_F { r: c.r, g: c.g, b: c.b, a: c.a };
                let stops = [
                    D2D1_GRADIENT_STOP { position: 0.0, color: col(top) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: col(bottom) },
                ];
                let coll = self.rt.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP).ok()?;
                let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: pt(0.0, y0), endPoint: pt(0.0, y1) };
                let b = self.rt.CreateLinearGradientBrush(&props, None, &coll).ok()?;
                if grads.len() > 64 {
                    grads.clear();
                }
                grads.insert(key, b.clone());
                b
            },
        };
        unsafe {
            brush.SetStartPoint(pt(0.0, y0));
            brush.SetEndPoint(pt(0.0, y1));
            brush.SetOpacity(self.alpha);
        }
        Some(brush)
    }

    pub fn gradient(&mut self, r: R, radius: f32, top: Color, bottom: Color) {
        let Some(brush) = self.grad(r.y, r.bottom(), top, bottom) else { return };
        unsafe { self.rt.FillRoundedRectangle(&rounded(&r, radius), &brush) }
    }

    pub fn circle(&mut self, cx: f32, cy: f32, radius: f32, c: Color) {
        if self.hidden(cy - radius, cy + radius) {
            return;
        }
        self.use_color(c);
        unsafe { self.rt.FillEllipse(&D2D1_ELLIPSE { point: pt(cx, cy), radiusX: radius, radiusY: radius }, self.brush) }
    }

    pub fn glow(&mut self, cx: f32, cy: f32, radius: f32, c: Color) {
        if c.a <= 0.002 || self.hidden(cy - radius, cy + radius) {
            return;
        }
        let key = [c.r, c.g, c.b].map(f32::to_bits);
        let mut glows = self.ink.glows.borrow_mut();
        let brush = match glows.get(&key) {
            Some(b) => b.clone(),
            None => unsafe {
                let stop = |position: f32, a: f32| D2D1_GRADIENT_STOP { position, color: D2D1_COLOR_F { r: c.r, g: c.g, b: c.b, a } };
                let stops = [stop(0.0, 1.0), stop(0.35, 0.72), stop(0.7, 0.22), stop(1.0, 0.0)];
                let Ok(coll) = self.rt.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP) else { return };
                let props = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES { center: pt(0.0, 0.0), gradientOriginOffset: pt(0.0, 0.0), radiusX: 1.0, radiusY: 1.0 };
                let Ok(b) = self.rt.CreateRadialGradientBrush(&props, None, &coll) else { return };
                if glows.len() > 96 {
                    glows.clear();
                }
                glows.insert(key, b.clone());
                b
            },
        };
        unsafe {
            brush.SetCenter(pt(cx, cy));
            brush.SetRadiusX(radius);
            brush.SetRadiusY(radius);
            brush.SetOpacity(c.a * self.alpha);
            self.rt.FillEllipse(&D2D1_ELLIPSE { point: pt(cx, cy), radiusX: radius, radiusY: radius }, &brush);
        }
    }

    pub fn ring(&mut self, cx: f32, cy: f32, radius: f32, width: f32, c: Color) {
        self.use_color(c);
        unsafe {
            self.rt.DrawEllipse(
                &D2D1_ELLIPSE { point: pt(cx, cy), radiusX: radius, radiusY: radius },
                self.brush,
                width,
                None,
            )
        }
    }

    pub fn line(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, width: f32, c: Color) {
        if self.hidden(y1.min(y2) - width, y1.max(y2) + width) {
            return;
        }
        self.use_color(c);
        unsafe { self.rt.DrawLine(pt(x1, y1), pt(x2, y2), self.brush, width, &self.kit.round) }
    }

    pub fn arc(&mut self, cx: f32, cy: f32, radius: f32, from: f32, sweep: f32, width: f32, c: Color) {
        let sweep = sweep.clamp(0.0, 0.9999);
        if sweep <= 0.001 {
            return;
        }
        let at = |f: f32| {
            let a = (f - 0.25) * std::f32::consts::TAU;
            pt(cx + radius * a.cos(), cy + radius * a.sin())
        };
        unsafe {
            let Ok(geo) = self.kit.d2d.CreatePathGeometry() else { return };
            let Ok(sink) = geo.Open() else { return };
            sink.BeginFigure(at(from), D2D1_FIGURE_BEGIN_HOLLOW);
            sink.AddArc(&D2D1_ARC_SEGMENT {
                point: at(from + sweep),
                size: D2D_SIZE_F { width: radius, height: radius },
                rotationAngle: 0.0,
                sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                arcSize: if sweep > 0.5 { D2D1_ARC_SIZE_LARGE } else { D2D1_ARC_SIZE_SMALL },
            });
            sink.EndFigure(D2D1_FIGURE_END_OPEN);
            if sink.Close().is_ok() {
                self.use_color(c);
                self.rt.DrawGeometry(&geo, self.brush, width, &self.kit.round);
            }
        }
    }

    pub fn path(&mut self, points: &[(f32, f32)], closed: bool, fill: Option<Color>, stroke: Option<(f32, Color)>) {
        if points.len() < 2 {
            return;
        }
        unsafe {
            let Ok(geo) = self.kit.d2d.CreatePathGeometry() else { return };
            let Ok(sink) = geo.Open() else { return };
            sink.BeginFigure(pt(points[0].0, points[0].1), D2D1_FIGURE_BEGIN_FILLED);
            for p in &points[1..] {
                sink.AddLine(pt(p.0, p.1));
            }
            sink.EndFigure(if closed { D2D1_FIGURE_END_CLOSED } else { D2D1_FIGURE_END_OPEN });
            if sink.Close().is_err() {
                return;
            }
            if let Some(c) = fill {
                self.use_color(c);
                self.rt.FillGeometry(&geo, self.brush, None);
            }
            if let Some((w, c)) = stroke {
                self.use_color(c);
                self.rt.DrawGeometry(&geo, self.brush, w, &self.kit.round);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn curve(&mut self, r: R, data: &[f32], capacity: usize, max: f32, c: Color, width: f32, fill: f32) {
        if data.len() < 2 || max <= 0.0 || self.hidden(r.y - width, r.bottom() + width) {
            return;
        }
        let curve = Curve::new(r, data, capacity, max);
        let first = curve.points[0];
        unsafe {
            let build = |closed: bool| -> Option<ID2D1PathGeometry> {
                let geo = self.kit.d2d.CreatePathGeometry().ok()?;
                let sink = geo.Open().ok()?;
                sink.BeginFigure(pt(first.0, first.1), if closed { D2D1_FIGURE_BEGIN_FILLED } else { D2D1_FIGURE_BEGIN_HOLLOW });
                for [a, b, c] in curve.pieces() {
                    sink.AddBezier(&D2D1_BEZIER_SEGMENT { point1: pt(a.0, a.1), point2: pt(b.0, b.1), point3: pt(c.0, c.1) });
                }
                if closed {
                    sink.AddLine(pt(r.right(), r.bottom()));
                    sink.AddLine(pt(first.0, r.bottom()));
                }
                sink.EndFigure(if closed { D2D1_FIGURE_END_CLOSED } else { D2D1_FIGURE_END_OPEN });
                sink.Close().ok()?;
                Some(geo)
            };
            if fill > 0.0 {
                if let (Some(geo), Some(brush)) = (build(true), self.grad(r.y, r.bottom(), c.alpha(c.a * fill), c.alpha(0.0))) {
                    self.rt.FillGeometry(&geo, &brush, None);
                }
            }
            if let Some(geo) = build(false) {
                self.use_color(c);
                self.rt.DrawGeometry(&geo, self.brush, width, &self.kit.round);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_text(&mut self, s: &str, r: R, size: f32, weight: u16, c: Color, align: Align, wrap: bool) {
        if s.is_empty() || r.w <= 0.0 || self.hidden(r.y, r.bottom()) {
            return;
        }
        let line = if wrap { None } else { self.gfx.line(s, size, weight).filter(|t| t.1 <= r.w) };
        let (layout, x, y) = match line {
            Some((layout, w, h)) => {
                let x = match align {
                    Align::Left => r.x,
                    Align::Center => r.x + (r.w - w) / 2.0,
                    Align::Right => r.x + r.w - w,
                };
                (layout, x, r.y + (r.h - h) / 2.0)
            }
            None => {
                let Some(layout) = self.gfx.boxed(s, r, size, weight, align, wrap) else { return };
                (layout, r.x, r.y)
            }
        };
        self.use_color(c);
        unsafe { self.rt.DrawTextLayout(pt(x, y), &layout, self.brush, D2D1_DRAW_TEXT_OPTIONS_NONE) }
    }

    pub fn icon(&mut self, name: &str, cx: f32, cy: f32, size: f32, c: Color) {
        if self.hidden(cy - size, cy + size) {
            return;
        }
        if name == "palm" {
            self.palm(cx, cy, size, c);
            return;
        }
        if !self.kit.icons.borrow().contains_key(name) {
            let load = |(d, op, even)| Some((geometry(&self.kit.d2d, d, even).ok()?, op));
            let parts = svg::shapes(name).filter_map(load).collect();
            self.kit.icons.borrow_mut().insert(name.to_string(), parts);
        }
        let icons = self.kit.icons.borrow();
        let Some(parts) = icons.get(name) else { return };
        let k = size / svg::BOX;
        let local = Matrix3x2 { M11: k, M12: 0.0, M21: 0.0, M22: k, M31: cx - size / 2.0, M32: cy - size / 2.0 };
        let m = mul(&local, &self.m);
        unsafe {
            self.rt.SetTransform(&m);
            for (geo, op) in parts {
                self.use_color(c.alpha(c.a * op));
                self.rt.FillGeometry(geo, self.brush, None);
            }
            self.rt.SetTransform(&self.m);
        }
    }

    pub fn clip(&mut self, r: R) {
        self.band = Some((r.y * self.m.M22 + self.m.M32, r.bottom() * self.m.M22 + self.m.M32));
        unsafe { self.rt.PushAxisAlignedClip(&rc(&r), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE) }
    }

    pub fn unclip(&mut self) {
        self.band = None;
        unsafe { self.rt.PopAxisAlignedClip() }
    }

    pub fn clip_round(&mut self, r: R, radius: f32) {
        unsafe {
            let geo = self.kit.d2d
                .CreateRoundedRectangleGeometry(&rounded(&r, radius))
                .ok()
                .and_then(|g| g.cast::<ID2D1Geometry>().ok());
            let mut params = D2D1_LAYER_PARAMETERS {
                contentBounds: rc(&r),
                geometricMask: ManuallyDrop::new(geo),
                maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                maskTransform: Matrix3x2 { M11: 1.0, M12: 0.0, M21: 0.0, M22: 1.0, M31: 0.0, M32: 0.0 },
                opacity: 1.0,
                opacityBrush: ManuallyDrop::new(None),
                layerOptions: D2D1_LAYER_OPTIONS_NONE,
            };
            self.rt.PushLayer(&params, None);
            ManuallyDrop::drop(&mut params.geometricMask);
        }
    }

    pub fn unclip_round(&mut self) {
        unsafe { self.rt.PopLayer() }
    }

    pub fn image(&mut self, r: R, radius: f32, data: &[u8], side: u32) {
        if data.len() < (side * side * 4) as usize || side == 0 || self.hidden(r.y, r.bottom()) {
            return;
        }
        unsafe {
            let props = D2D1_BITMAP_PROPERTIES {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
            };
            let size = D2D_SIZE_U { width: side, height: side };
            let key = data.iter().step_by(997).fold(data.as_ptr() as usize, |h, &b| h.wrapping_mul(31).wrapping_add(b as usize));
            let kept = self.ink.art.borrow().as_ref().filter(|a| a.0 == key).map(|a| a.1.clone());
            let bmp = match kept {
                Some(b) => b,
                None => {
                    let Ok(b) = self.rt.CreateBitmap(size, Some(data.as_ptr() as *const c_void), side * 4, &props) else {
                        return;
                    };
                    *self.ink.art.borrow_mut() = Some((key, b.clone()));
                    b
                }
            };
            let k = (r.w / side as f32, r.h / side as f32);
            let paint = D2D1_BRUSH_PROPERTIES {
                opacity: self.alpha,
                transform: Matrix3x2 { M11: k.0, M12: 0.0, M21: 0.0, M22: k.1, M31: r.x, M32: r.y },
            };
            let how = D2D1_BITMAP_BRUSH_PROPERTIES {
                extendModeX: D2D1_EXTEND_MODE_CLAMP,
                extendModeY: D2D1_EXTEND_MODE_CLAMP,
                interpolationMode: D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
            };
            if let Ok(tint) = self.rt.CreateBitmapBrush(&bmp, Some(&how), Some(&paint)) {
                self.rt.FillRoundedRectangle(&rounded(&r, radius), &tint);
            }
        }
    }
}

fn geometry(factory: &ID2D1Factory, d: &str, even: bool) -> Result<ID2D1PathGeometry> {
    unsafe {
        let geo = factory.CreatePathGeometry()?;
        let sink = geo.Open()?;
        sink.SetFillMode(if even { D2D1_FILL_MODE_ALTERNATE } else { D2D1_FILL_MODE_WINDING });
        svg::parse(d, |s| match s {
            Seg::Move(x, y) => sink.BeginFigure(pt(x, y), D2D1_FIGURE_BEGIN_FILLED),
            Seg::Line(x, y) => sink.AddLine(pt(x, y)),
            Seg::Cubic(a, b, c) => sink.AddBezier(&D2D1_BEZIER_SEGMENT { point1: pt(a.0, a.1), point2: pt(b.0, b.1), point3: pt(c.0, c.1) }),
            Seg::Arc { rx, ry, turn, large, sweep, to } => sink.AddArc(&D2D1_ARC_SEGMENT {
                point: pt(to.0, to.1),
                size: D2D_SIZE_F { width: rx, height: ry },
                rotationAngle: turn,
                sweepDirection: if sweep { D2D1_SWEEP_DIRECTION_CLOCKWISE } else { D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE },
                arcSize: if large { D2D1_ARC_SIZE_LARGE } else { D2D1_ARC_SIZE_SMALL },
            }),
            Seg::End(closed) => sink.EndFigure(if closed { D2D1_FIGURE_END_CLOSED } else { D2D1_FIGURE_END_OPEN }),
        });
        sink.Close()?;
        Ok(geo)
    }
}
