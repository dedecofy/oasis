use std::cell::RefCell;
use std::collections::HashMap;
use std::io::Write;
use std::os::fd::FromRawFd;
use std::rc::Rc;

use crate::linux::c::cstr;
use crate::linux::draw::*;
use crate::plat::{self, Win};
use crate::svg::{self, Seg};
use crate::theme::Color;
use crate::Result;

#[path = "../gfx/shape.rs"]
mod shape;
use shape::Curve;
pub use shape::{Align, R};

#[allow(non_snake_case)]
#[derive(Clone, Copy, Debug)]
pub struct Matrix3x2 {
    pub M11: f32,
    pub M12: f32,
    pub M21: f32,
    pub M22: f32,
    pub M31: f32,
    pub M32: f32,
}

impl Matrix3x2 {
    fn cairo(&self) -> cairo_matrix_t {
        cairo_matrix_t {
            xx: self.M11 as f64,
            yx: self.M12 as f64,
            xy: self.M21 as f64,
            yy: self.M22 as f64,
            x0: self.M31 as f64,
            y0: self.M32 as f64,
        }
    }
}

struct Shaped {
    layout: *mut PangoLayout,
    w: f32,
    h: f32,
    x: f32,
}

impl Drop for Shaped {
    fn drop(&mut self) {
        unsafe { g_object_unref(self.layout as *mut _) }
    }
}

struct Path(*mut cairo_path_t);

impl Drop for Path {
    fn drop(&mut self) {
        unsafe { cairo_path_destroy(self.0) }
    }
}

type Icon = Rc<Vec<(Path, f32, bool)>>;
type LineKey = (String, u32, u16);
type BoxKey = (String, u32, u16, u8, bool, u32);

const CACHE_LIMIT: usize = 600;

const FONTS: [&[u8]; 4] = [
    include_bytes!("../../assets/fontes/inter-Medium.otf"),
    include_bytes!("../../assets/fontes/inter-SemiBold.otf"),
    include_bytes!("../../assets/fontes/inter-Bold.otf"),
    include_bytes!("../../assets/fontes/inter-ExtraBold.otf"),
];
const FIT: f32 = 0.955;

unsafe fn add_fonts() {
    FcInit();
    let config = FcConfigGetCurrent();
    for data in FONTS {
        let fd = crate::linux::c::memfd_create(c"oasis-letra".as_ptr(), 1);
        if fd < 0 {
            return;
        }
        let mut f = std::fs::File::from_raw_fd(fd);
        if f.write_all(data).is_ok() {
            let path = cstr(&format!("/proc/self/fd/{fd}"));
            FcConfigAppFontAddFile(config, path.as_ptr());
        }
        std::mem::forget(f);
    }
}

pub struct Gfx {
    context: *mut PangoContext,
    icons: RefCell<HashMap<String, Icon>>,
    lines: RefCell<HashMap<LineKey, Rc<Shaped>>>,
    boxes: RefCell<HashMap<BoxKey, Rc<Shaped>>>,
}

impl Gfx {
    pub fn new() -> Result<Gfx> {
        unsafe {
            add_fonts();
            let map = pango_cairo_font_map_new();
            if map.is_null() {
                return Err("o Pango não abriu as fontes".into());
            }
            let context = pango_font_map_create_context(map);
            let o = cairo_font_options_create();
            cairo_font_options_set_antialias(o, 2);
            cairo_font_options_set_hint_style(o, 1);
            cairo_font_options_set_hint_metrics(o, 1);
            pango_cairo_context_set_font_options(context, o);
            cairo_font_options_destroy(o);
            pango_context_set_round_glyph_positions(context, 0);
            Ok(Gfx { context, icons: RefCell::default(), lines: RefCell::default(), boxes: RefCell::default() })
        }
    }

    unsafe fn layout(&self, s: &str, size: f32, weight: u16) -> *mut PangoLayout {
        let l = pango_layout_new(self.context);
        let d = pango_font_description_new();
        pango_font_description_set_family(d, c"Inter, Noto Sans, Cantarell, DejaVu Sans, sans-serif".as_ptr());
        pango_font_description_set_weight(d, weight.max(500) as i32);
        pango_font_description_set_absolute_size(d, (size * FIT * PANGO_SCALE) as f64);
        pango_layout_set_font_description(l, d);
        pango_font_description_free(d);
        pango_layout_set_text(l, s.as_ptr() as *const _, s.len() as i32);
        l
    }

    fn line(&self, s: &str, size: f32, weight: u16) -> Rc<Shaped> {
        let key = (s.to_string(), (size * 10.0) as u32, weight);
        if let Some(t) = self.lines.borrow().get(&key) {
            return t.clone();
        }
        let t = unsafe {
            let layout = self.layout(s, size, weight);
            let mut r = PangoRectangle::default();
            pango_layout_get_extents(layout, std::ptr::null_mut(), &mut r);
            Rc::new(Shaped { layout, w: r.width as f32 / PANGO_SCALE, h: r.height as f32 / PANGO_SCALE, x: 0.0 })
        };
        let mut lines = self.lines.borrow_mut();
        if lines.len() >= CACHE_LIMIT {
            lines.clear();
        }
        lines.insert(key, t.clone());
        t
    }

    fn boxed(&self, s: &str, width: f32, size: f32, weight: u16, align: Align, wrap: bool) -> Rc<Shaped> {
        let key = (s.to_string(), (size * 10.0) as u32, weight, align as u8, wrap, width.to_bits());
        if let Some(t) = self.boxes.borrow().get(&key) {
            return t.clone();
        }
        let t = unsafe {
            let layout = self.layout(s, size, weight);
            pango_layout_set_width(layout, (width.max(1.0) * PANGO_SCALE) as i32);
            pango_layout_set_alignment(
                layout,
                match align {
                    Align::Left => 0,
                    Align::Center => 1,
                    Align::Right => 2,
                },
            );
            if wrap {
                pango_layout_set_wrap(layout, 2);
                pango_layout_set_spacing(layout, (size * 0.12 * PANGO_SCALE) as i32);
            } else {
                pango_layout_set_height(layout, -1);
                pango_layout_set_ellipsize(layout, 3);
            }
            let mut r = PangoRectangle::default();
            pango_layout_get_extents(layout, std::ptr::null_mut(), &mut r);
            Rc::new(Shaped { layout, w: width, h: r.height as f32 / PANGO_SCALE, x: 0.0 })
        };
        let mut boxes = self.boxes.borrow_mut();
        if boxes.len() >= CACHE_LIMIT {
            boxes.clear();
        }
        boxes.insert(key, t.clone());
        t
    }

    pub fn text_width(&self, s: &str, size: f32, weight: u16) -> f32 {
        self.line(s, size, weight).w
    }
}

struct Picture {
    key: usize,
    surface: *mut cairo_surface_t,
    _data: Vec<u8>,
}

impl Drop for Picture {
    fn drop(&mut self) {
        unsafe { cairo_surface_destroy(self.surface) }
    }
}

pub struct Surface {
    pub w: i32,
    pub h: i32,
    data: Vec<u32>,
    surface: *mut cairo_surface_t,
    cr: *mut cairo_t,
    art: RefCell<Option<Picture>>,
    part: Option<(i32, i32, i32, i32)>,
}

impl Surface {
    pub fn only(&mut self, r: Option<R>, scale: f32) {
        self.part = r.map(|r| {
            let (a, b) = (|v: f32| (v * scale).floor() as i32 - 1, |v: f32| (v * scale).ceil() as i32 + 1);
            (a(r.x).max(0), a(r.y).max(0), b(r.right()).min(self.w), b(r.bottom()).min(self.h))
        });
    }

    pub fn rows(&self) -> (i32, i32) {
        self.part.map_or((0, i32::MAX), |p| (p.1, p.3))
    }

    pub fn new(_gfx: &Gfx, w: i32, h: i32) -> Result<Surface> {
        let mut data = vec![0u32; (w * h) as usize];
        unsafe {
            let surface = cairo_image_surface_create_for_data(data.as_mut_ptr() as *mut u8, ARGB32, w, h, w * 4);
            if cairo_surface_status(surface) != 0 {
                return Err("sem memória para desenhar".into());
            }
            let cr = cairo_create(surface);
            cairo_set_line_cap(cr, 1);
            cairo_set_line_join(cr, 1);
            Ok(Surface { w, h, data, surface, cr, art: RefCell::default(), part: None })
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

    pub fn pixels(&mut self) -> &mut [u32] {
        unsafe { cairo_surface_flush(self.surface) };
        &mut self.data
    }

    pub fn clear(&mut self) {
        self.pixels().fill(0);
    }

    pub fn paint(&mut self, gfx: &Gfx, scale: f32, origin: (f32, f32), f: impl FnOnce(&mut Painter)) {
        let m = Matrix3x2 { M11: scale, M12: 0.0, M21: 0.0, M22: scale, M31: origin.0, M32: origin.1 };
        unsafe {
            cairo_surface_mark_dirty(self.surface);
            cairo_save(self.cr);
            cairo_set_tolerance(self.cr, 0.2);
            let mut whole = None;
            if let Some((x0, y0, x1, y1)) = self.part {
                cairo_new_path(self.cr);
                cairo_rectangle(self.cr, x0 as f64, y0 as f64, (x1 - x0) as f64, (y1 - y0) as f64);
                cairo_clip(self.cr);
                whole = Some((y0 as f32, y1 as f32));
            }
            let mut p = Painter { gfx, cr: self.cr, art: &self.art, m, stack: Vec::new(), alpha: 1.0, band: whole, whole, clips: Vec::new(), surface: self.surface, size: (self.w, self.h), px: self.data.as_mut_ptr() };
            p.apply();
            f(&mut p);
            while !p.clips.is_empty() {
                p.unclip_round();
            }
            cairo_restore(self.cr);
            cairo_surface_flush(self.surface);
        }
    }

    pub fn present(&mut self, win: Win, x: i32, y: i32, w: i32, h: i32, alpha: f32) {
        let (w, h) = (w.clamp(1, self.w), h.clamp(1, self.h));
        let stride = self.w as usize;
        plat::float(win, self.pixels(), stride, (x, y, w, h), alpha);
    }

    pub fn save_png(&mut self, gfx: &Gfx, path: &str, w: i32, h: i32, backdrop: u32) -> Result<()> {
        let (w, h) = (w.min(self.w), h.min(self.h));
        let stride = self.w as usize;
        let mut out = Surface::new(gfx, w, h)?;
        let src = self.pixels();
        for y in 0..h as usize {
            for x in 0..w as usize {
                let p = src[y * stride + x];
                let a = p >> 24;
                let over = |shift: u32| {
                    let c = (p >> shift) & 255;
                    let b = (backdrop >> shift) & 255;
                    (c + b * (255 - a) / 255).min(255) << shift
                };
                out.data[y * w as usize + x] = 0xFF00_0000 | over(0) | over(8) | over(16);
            }
        }
        out.write_png(path)
    }

    pub fn write_png(&mut self, path: &str) -> Result<()> {
        unsafe {
            cairo_surface_mark_dirty(self.surface);
            match cairo_surface_write_to_png(self.surface, cstr(path).as_ptr()) {
                0 => Ok(()),
                n => Err(format!("não gravou {path} ({n})").into()),
            }
        }
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            cairo_destroy(self.cr);
            cairo_surface_destroy(self.surface);
        }
    }
}

pub struct Gpu;

impl Gpu {
    pub fn new(_win: Win, _w: i32, _h: i32) -> Result<Gpu> {
        Err("sem desenho pela placa".into())
    }

    pub fn paint(&mut self, _gfx: &Gfx, _w: i32, _h: i32, _scale: f32, _f: impl FnOnce(&mut Painter)) -> bool {
        false
    }
}

pub struct Painter<'a> {
    pub gfx: &'a Gfx,
    cr: *mut cairo_t,
    art: &'a RefCell<Option<Picture>>,
    m: Matrix3x2,
    stack: Vec<Matrix3x2>,
    pub alpha: f32,
    band: Option<(f32, f32)>,
    whole: Option<(f32, f32)>,
    clips: Vec<Vec<Corner>>,
    surface: *mut cairo_surface_t,
    size: (i32, i32),
    px: *mut u32,
}

struct Corner {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    cx: f32,
    cy: f32,
    radius: f32,
    old: Vec<u32>,
}

const TAU: f64 = std::f64::consts::TAU;

impl Painter<'_> {
    fn apply(&self) {
        unsafe { cairo_set_matrix(self.cr, &self.m.cairo()) }
    }

    fn use_color(&self, c: Color) {
        unsafe { cairo_set_source_rgba(self.cr, c.r as f64, c.g as f64, c.b as f64, (c.a * self.alpha) as f64) }
    }

    fn outline(&self, r: &R, radius: f32) {
        let k = r.round(radius) as f64;
        let (x, y, x2, y2) = (r.x as f64, r.y as f64, r.right() as f64, r.bottom() as f64);
        unsafe {
            cairo_new_path(self.cr);
            if k < 0.05 {
                cairo_rectangle(self.cr, x, y, x2 - x, y2 - y);
                return;
            }
            cairo_arc(self.cr, x2 - k, y + k, k, -TAU / 4.0, 0.0);
            cairo_arc(self.cr, x2 - k, y2 - k, k, 0.0, TAU / 4.0);
            cairo_arc(self.cr, x + k, y2 - k, k, TAU / 4.0, TAU / 2.0);
            cairo_arc(self.cr, x + k, y + k, k, TAU / 2.0, TAU * 0.75);
            cairo_close_path(self.cr);
        }
    }

    fn fill(&self, c: Color) {
        self.use_color(c);
        unsafe { cairo_fill(self.cr) }
    }

    fn draw(&self, width: f32, c: Color) {
        self.use_color(c);
        unsafe {
            cairo_set_line_width(self.cr, width as f64);
            cairo_stroke(self.cr);
        }
    }

    pub fn rrect(&mut self, r: R, radius: f32, c: Color) {
        if r.w <= 0.0 || r.h <= 0.0 || self.hidden(r.y, r.bottom()) {
            return;
        }
        self.outline(&r, radius);
        self.fill(c);
    }

    pub fn stroke(&mut self, r: R, radius: f32, width: f32, c: Color) {
        if self.hidden(r.y - width, r.bottom() + width) {
            return;
        }
        self.outline(&r, radius);
        self.draw(width, c);
    }

    fn fill_grad(&self, y0: f32, y1: f32, top: Color, bottom: Color) {
        unsafe {
            let p = cairo_pattern_create_linear(0.0, y0 as f64, 0.0, y1 as f64);
            for (at, c) in [(0.0, top), (1.0, bottom)] {
                cairo_pattern_add_color_stop_rgba(p, at, c.r as f64, c.g as f64, c.b as f64, (c.a * self.alpha) as f64);
            }
            cairo_set_source(self.cr, p);
            cairo_pattern_destroy(p);
            cairo_fill(self.cr);
        }
    }

    pub fn gradient(&mut self, r: R, radius: f32, top: Color, bottom: Color) {
        if self.hidden(r.y, r.bottom()) {
            return;
        }
        self.outline(&r, radius);
        self.fill_grad(r.y, r.bottom(), top, bottom);
    }

    fn round(&self, cx: f32, cy: f32, radius: f32) {
        unsafe {
            cairo_new_path(self.cr);
            cairo_arc(self.cr, cx as f64, cy as f64, radius.max(0.0) as f64, 0.0, TAU);
            cairo_close_path(self.cr);
        }
    }

    pub fn circle(&mut self, cx: f32, cy: f32, radius: f32, c: Color) {
        if self.hidden(cy - radius, cy + radius) {
            return;
        }
        self.round(cx, cy, radius);
        self.fill(c);
    }

    pub fn glow(&mut self, cx: f32, cy: f32, radius: f32, c: Color) {
        if c.a <= 0.002 || radius <= 0.0 || self.hidden(cy - radius, cy + radius) {
            return;
        }
        self.round(cx, cy, radius);
        let (x, y, a) = (cx as f64, cy as f64, (c.a * self.alpha) as f64);
        unsafe {
            let p = cairo_pattern_create_radial(x, y, 0.0, x, y, radius as f64);
            for (at, k) in [(0.0, 1.0), (0.35, 0.72), (0.7, 0.22), (1.0, 0.0)] {
                cairo_pattern_add_color_stop_rgba(p, at, c.r as f64, c.g as f64, c.b as f64, a * k);
            }
            cairo_set_source(self.cr, p);
            cairo_pattern_destroy(p);
            cairo_fill(self.cr);
        }
    }

    pub fn ring(&mut self, cx: f32, cy: f32, radius: f32, width: f32, c: Color) {
        if self.hidden(cy - radius - width, cy + radius + width) {
            return;
        }
        self.round(cx, cy, radius);
        self.draw(width, c);
    }

    pub fn line(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, width: f32, c: Color) {
        if self.hidden(y1.min(y2) - width, y1.max(y2) + width) {
            return;
        }
        unsafe {
            cairo_new_path(self.cr);
            cairo_move_to(self.cr, x1 as f64, y1 as f64);
            cairo_line_to(self.cr, x2 as f64, y2 as f64);
        }
        self.draw(width, c);
    }

    pub fn arc(&mut self, cx: f32, cy: f32, radius: f32, from: f32, sweep: f32, width: f32, c: Color) {
        let sweep = sweep.clamp(0.0, 0.9999);
        if sweep <= 0.001 || self.hidden(cy - radius - width, cy + radius + width) {
            return;
        }
        let at = |f: f32| (f as f64 - 0.25) * TAU;
        unsafe {
            cairo_new_path(self.cr);
            cairo_arc(self.cr, cx as f64, cy as f64, radius as f64, at(from), at(from + sweep));
        }
        self.draw(width, c);
    }

    pub fn path(&mut self, points: &[(f32, f32)], closed: bool, fill: Option<Color>, stroke: Option<(f32, Color)>) {
        if points.len() < 2 {
            return;
        }
        unsafe {
            cairo_new_path(self.cr);
            for p in points {
                cairo_line_to(self.cr, p.0 as f64, p.1 as f64);
            }
            if closed {
                cairo_close_path(self.cr);
            }
            if let Some(c) = fill {
                self.use_color(c);
                cairo_fill_preserve(self.cr);
            }
            match stroke {
                Some((w, c)) => self.draw(w, c),
                None => cairo_new_path(self.cr),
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
        let trace = || unsafe {
            cairo_new_path(self.cr);
            cairo_move_to(self.cr, first.0 as f64, first.1 as f64);
            for [a, b, c] in curve.pieces() {
                cairo_curve_to(self.cr, a.0 as f64, a.1 as f64, b.0 as f64, b.1 as f64, c.0 as f64, c.1 as f64);
            }
        };
        if fill > 0.0 {
            trace();
            unsafe {
                cairo_line_to(self.cr, r.right() as f64, r.bottom() as f64);
                cairo_line_to(self.cr, first.0 as f64, r.bottom() as f64);
                cairo_close_path(self.cr);
            }
            self.fill_grad(r.y, r.bottom(), c.alpha(c.a * fill), c.alpha(0.0));
        }
        trace();
        self.draw(width, c);
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_text(&mut self, s: &str, r: R, size: f32, weight: u16, c: Color, align: Align, wrap: bool) {
        if s.is_empty() || r.w <= 0.0 || self.hidden(r.y, r.bottom()) {
            return;
        }
        let line = (!wrap).then(|| self.gfx.line(s, size, weight)).filter(|t| t.w <= r.w + 0.5);
        let (t, x) = match line {
            Some(t) => {
                let x = match align {
                    Align::Left => r.x,
                    Align::Center => r.x + (r.w - t.w) / 2.0,
                    Align::Right => r.x + r.w - t.w,
                };
                (t, x)
            }
            None => (self.gfx.boxed(s, r.w, size, weight, align, wrap), r.x),
        };
        let y = if wrap { r.y } else { r.y + (r.h - t.h) / 2.0 };
        self.use_color(c);
        unsafe {
            cairo_move_to(self.cr, (x - t.x) as f64, y as f64);
            pango_cairo_show_layout(self.cr, t.layout);
            cairo_new_path(self.cr);
        }
    }

    fn shapes(&self, name: &str) -> Icon {
        if let Some(i) = self.gfx.icons.borrow().get(name) {
            return i.clone();
        }
        let parts = svg::shapes(name)
            .map(|(d, op, even)| unsafe {
                cairo_save(self.cr);
                cairo_set_matrix(self.cr, &cairo_matrix_t { xx: 1.0, yx: 0.0, xy: 0.0, yy: 1.0, x0: 0.0, y0: 0.0 });
                cairo_new_path(self.cr);
                trace(self.cr, d);
                let p = Path(cairo_copy_path(self.cr));
                cairo_new_path(self.cr);
                cairo_restore(self.cr);
                (p, op, even)
            })
            .collect();
        let icon: Icon = Rc::new(parts);
        self.gfx.icons.borrow_mut().insert(name.to_string(), icon.clone());
        icon
    }

    pub fn icon(&mut self, name: &str, cx: f32, cy: f32, size: f32, c: Color) {
        if self.hidden(cy - size, cy + size) {
            return;
        }
        if name == "palm" {
            self.palm(cx, cy, size, c);
            return;
        }
        let parts = self.shapes(name);
        let k = size / svg::BOX;
        let local = Matrix3x2 { M11: k, M12: 0.0, M21: 0.0, M22: k, M31: cx - size / 2.0, M32: cy - size / 2.0 };
        unsafe {
            cairo_save(self.cr);
            cairo_transform(self.cr, &local.cairo());
            for (path, op, even) in parts.iter() {
                cairo_new_path(self.cr);
                cairo_append_path(self.cr, path.0);
                cairo_set_fill_rule(self.cr, i32::from(*even));
                self.fill(c.alpha(c.a * op));
            }
            cairo_restore(self.cr);
        }
    }

    pub fn clip(&mut self, r: R) {
        let (top, bottom) = (r.y * self.m.M22 + self.m.M32, r.bottom() * self.m.M22 + self.m.M32);
        let (first, last) = self.whole.unwrap_or((top, bottom));
        self.band = Some((top.max(first), bottom.min(last)));
        self.clip_round(r, 0.0);
    }

    pub fn unclip(&mut self) {
        self.band = self.whole;
        self.unclip_round();
    }

    pub fn clip_round(&mut self, r: R, radius: f32) {
        unsafe { cairo_save(self.cr) };
        let m = self.m;
        let (x0, y0) = ((r.x * m.M11 + m.M31).round(), (r.y * m.M22 + m.M32).round());
        let (x1, y1) = ((r.right() * m.M11 + m.M31).round(), (r.bottom() * m.M22 + m.M32).round());
        let k = r.round(radius) * m.M11;
        let big = (x1 - x0) * (y1 - y0) > 20_000.0;
        if m.M12 != 0.0 || m.M21 != 0.0 || !big || k * 4.0 > (x1 - x0).min(y1 - y0) {
            self.clips.push(Vec::new());
            self.outline(&r, radius);
            unsafe { cairo_clip(self.cr) };
            return;
        }
        let mut corners = Vec::new();
        if k >= 0.5 {
            let n = k.ceil();
            unsafe { cairo_surface_flush(self.surface) };
            for (left, top) in [(x0, y0), (x1 - n, y0), (x0, y1 - n), (x1 - n, y1 - n)] {
                let (x, y) = (left.max(0.0) as i32, top.max(0.0) as i32);
                let (w, h) = (((left + n) as i32).min(self.size.0) - x, ((top + n) as i32).min(self.size.1) - y);
                if w <= 0 || h <= 0 {
                    continue;
                }
                let mut old = Vec::with_capacity((w * h) as usize);
                for row in y..y + h {
                    old.extend_from_slice(unsafe { self.row(x, row, w) });
                }
                let cx = if left == x0 { x0 + k } else { x1 - k };
                let cy = if top == y0 { y0 + k } else { y1 - k };
                corners.push(Corner { x, y, w, h, cx, cy, radius: k, old });
            }
        }
        self.clips.push(corners);
        unsafe {
            cairo_identity_matrix(self.cr);
            cairo_new_path(self.cr);
            cairo_rectangle(self.cr, x0 as f64, y0 as f64, (x1 - x0).max(0.0) as f64, (y1 - y0).max(0.0) as f64);
            cairo_clip(self.cr);
        }
        self.apply();
    }

    #[allow(clippy::mut_from_ref)]
    unsafe fn row(&self, x: i32, y: i32, w: i32) -> &mut [u32] {
        std::slice::from_raw_parts_mut(self.px.add((y * self.size.0 + x) as usize), w as usize)
    }

    pub fn unclip_round(&mut self) {
        let Some(corners) = self.clips.pop() else { return };
        unsafe { cairo_restore(self.cr) };
        self.apply();
        if corners.is_empty() {
            return;
        }
        unsafe { cairo_surface_flush(self.surface) };
        for c in &corners {
            for j in 0..c.h {
                let now = unsafe { self.row(c.x, c.y + j, c.w) };
                let old = &c.old[(j * c.w) as usize..][..c.w as usize];
                for i in 0..c.w as usize {
                    let (dx, dy) = (c.x as f32 + i as f32 + 0.5 - c.cx, (c.y + j) as f32 + 0.5 - c.cy);
                    let inside = ((c.radius - (dx * dx + dy * dy).sqrt() + 0.5).clamp(0.0, 1.0) * 256.0) as u32;
                    if inside < 256 && now[i] != old[i] {
                        let mix = |a: u32, b: u32| (((a & 0x00FF_00FF) * (256 - inside) + (b & 0x00FF_00FF) * inside) >> 8) & 0x00FF_00FF;
                        now[i] = mix(old[i], now[i]) | mix(old[i] >> 8, now[i] >> 8) << 8;
                    }
                }
            }
        }
        unsafe { cairo_surface_mark_dirty(self.surface) };
    }

    pub fn image(&mut self, r: R, radius: f32, data: &[u8], side: u32) {
        let bytes = (side * side * 4) as usize;
        if data.len() < bytes || side == 0 || self.hidden(r.y, r.bottom()) {
            return;
        }
        let key = data.iter().step_by(997).fold(data.as_ptr() as usize, |h, &b| h.wrapping_mul(31).wrapping_add(b as usize));
        let mut art = self.art.borrow_mut();
        if art.as_ref().map_or(true, |a| a.key != key) {
            let mut own = data[..bytes].to_vec();
            let side = side as i32;
            let surface = unsafe { cairo_image_surface_create_for_data(own.as_mut_ptr(), ARGB32, side, side, side * 4) };
            *art = Some(Picture { key, surface, _data: own });
        }
        let Some(pic) = art.as_ref() else { return };
        self.outline(&r, radius);
        let k = (side as f64 / r.w as f64, side as f64 / r.h as f64);
        unsafe {
            let p = cairo_pattern_create_for_surface(pic.surface);
            cairo_pattern_set_filter(p, 4);
            cairo_pattern_set_extend(p, 3);
            let m = cairo_matrix_t { xx: k.0, yx: 0.0, xy: 0.0, yy: k.1, x0: -r.x as f64 * k.0, y0: -r.y as f64 * k.1 };
            cairo_pattern_set_matrix(p, &m);
            cairo_set_source(self.cr, p);
            cairo_pattern_destroy(p);
            if self.alpha >= 0.999 {
                cairo_fill(self.cr);
            } else {
                cairo_save(self.cr);
                cairo_clip(self.cr);
                cairo_paint_with_alpha(self.cr, self.alpha as f64);
                cairo_restore(self.cr);
            }
        }
    }
}

unsafe fn trace(cr: *mut cairo_t, d: &str) {
    let mut at = (0.0f64, 0.0f64);
    let two = |p: (f32, f32)| (p.0 as f64, p.1 as f64);
    svg::parse(d, |s| match s {
        Seg::Move(x, y) => {
            at = two((x, y));
            cairo_new_sub_path(cr);
            cairo_move_to(cr, at.0, at.1);
        }
        Seg::Line(x, y) => {
            at = two((x, y));
            cairo_line_to(cr, at.0, at.1);
        }
        Seg::Cubic(a, b, c) => {
            let (a, b) = (two(a), two(b));
            at = two(c);
            cairo_curve_to(cr, a.0, a.1, b.0, b.1, at.0, at.1);
        }
        Seg::Arc { rx, ry, turn, large, sweep, to } => {
            let to = two(to);
            arc(cr, at, two((rx, ry)), (turn as f64).to_radians(), large, sweep, to);
            at = to;
        }
        Seg::End(closed) => {
            if closed {
                cairo_close_path(cr);
            }
        }
    });
}

unsafe fn arc(cr: *mut cairo_t, from: (f64, f64), radii: (f64, f64), turn: f64, large: bool, sweep: bool, to: (f64, f64)) {
    let (mut rx, mut ry) = (radii.0.abs(), radii.1.abs());
    if rx < 1e-6 || ry < 1e-6 || (from.0 == to.0 && from.1 == to.1) {
        cairo_line_to(cr, to.0, to.1);
        return;
    }
    let (s, c) = turn.sin_cos();
    let (dx, dy) = ((from.0 - to.0) / 2.0, (from.1 - to.1) / 2.0);
    let (x, y) = (c * dx + s * dy, -s * dx + c * dy);
    let fit = (x / rx).powi(2) + (y / ry).powi(2);
    if fit > 1.0 {
        rx *= fit.sqrt();
        ry *= fit.sqrt();
    }
    let top = (rx * ry).powi(2) - (rx * y).powi(2) - (ry * x).powi(2);
    let k = (top.max(0.0) / ((rx * y).powi(2) + (ry * x).powi(2))).sqrt() * if large == sweep { -1.0 } else { 1.0 };
    let (ox, oy) = (k * rx * y / ry, -k * ry * x / rx);
    let center = (c * ox - s * oy + (from.0 + to.0) / 2.0, s * ox + c * oy + (from.1 + to.1) / 2.0);
    let a0 = ((y - oy) / ry).atan2((x - ox) / rx);
    let a1 = ((-y - oy) / ry).atan2((-x - ox) / rx);
    cairo_save(cr);
    cairo_translate(cr, center.0, center.1);
    cairo_rotate(cr, turn);
    cairo_scale(cr, rx, ry);
    if sweep {
        cairo_arc(cr, 0.0, 0.0, 1.0, a0, a1);
    } else {
        cairo_arc_negative(cr, 0.0, 0.0, 1.0, a0, a1);
    }
    cairo_restore(cr);
}
