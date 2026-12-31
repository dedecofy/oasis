#![allow(non_camel_case_types)]

use std::ffi::{c_char, c_double as f64_, c_int, c_uchar, c_uint, c_void};

pub enum cairo_t {}
pub enum cairo_surface_t {}
pub enum cairo_pattern_t {}
pub enum cairo_path_t {}
pub enum cairo_font_options_t {}
pub enum PangoContext {}
pub enum PangoLayout {}
pub enum PangoFontDescription {}
pub enum PangoFontMap {}

#[repr(C)]
pub struct cairo_matrix_t {
    pub xx: f64,
    pub yx: f64,
    pub xy: f64,
    pub yy: f64,
    pub x0: f64,
    pub y0: f64,
}

#[repr(C)]
#[derive(Default)]
pub struct PangoRectangle {
    pub x: c_int,
    pub y: c_int,
    pub width: c_int,
    pub height: c_int,
}

pub const PANGO_SCALE: f32 = 1024.0;
pub const ARGB32: c_int = 0;

#[link(name = "cairo")]
extern "C" {
    pub fn cairo_image_surface_create_for_data(data: *mut c_uchar, format: c_int, w: c_int, h: c_int, stride: c_int) -> *mut cairo_surface_t;
    pub fn cairo_surface_flush(s: *mut cairo_surface_t);
    pub fn cairo_surface_mark_dirty(s: *mut cairo_surface_t);
    pub fn cairo_surface_destroy(s: *mut cairo_surface_t);
    pub fn cairo_surface_status(s: *mut cairo_surface_t) -> c_int;
    pub fn cairo_surface_write_to_png(s: *mut cairo_surface_t, name: *const c_char) -> c_int;
    pub fn cairo_create(s: *mut cairo_surface_t) -> *mut cairo_t;
    pub fn cairo_destroy(cr: *mut cairo_t);
    pub fn cairo_save(cr: *mut cairo_t);
    pub fn cairo_restore(cr: *mut cairo_t);
    pub fn cairo_identity_matrix(cr: *mut cairo_t);
    pub fn cairo_set_matrix(cr: *mut cairo_t, m: *const cairo_matrix_t);
    pub fn cairo_transform(cr: *mut cairo_t, m: *const cairo_matrix_t);
    pub fn cairo_translate(cr: *mut cairo_t, x: f64_, y: f64_);
    pub fn cairo_scale(cr: *mut cairo_t, x: f64_, y: f64_);
    pub fn cairo_rotate(cr: *mut cairo_t, a: f64_);
    pub fn cairo_set_source_rgba(cr: *mut cairo_t, r: f64_, g: f64_, b: f64_, a: f64_);
    pub fn cairo_set_source(cr: *mut cairo_t, p: *mut cairo_pattern_t);
    pub fn cairo_set_line_width(cr: *mut cairo_t, w: f64_);
    pub fn cairo_set_line_cap(cr: *mut cairo_t, v: c_int);
    pub fn cairo_set_line_join(cr: *mut cairo_t, v: c_int);
    pub fn cairo_set_fill_rule(cr: *mut cairo_t, v: c_int);
    pub fn cairo_set_tolerance(cr: *mut cairo_t, v: f64_);
    pub fn cairo_new_path(cr: *mut cairo_t);
    pub fn cairo_new_sub_path(cr: *mut cairo_t);
    pub fn cairo_close_path(cr: *mut cairo_t);
    pub fn cairo_move_to(cr: *mut cairo_t, x: f64_, y: f64_);
    pub fn cairo_line_to(cr: *mut cairo_t, x: f64_, y: f64_);
    pub fn cairo_curve_to(cr: *mut cairo_t, x1: f64_, y1: f64_, x2: f64_, y2: f64_, x3: f64_, y3: f64_);
    pub fn cairo_arc(cr: *mut cairo_t, x: f64_, y: f64_, r: f64_, a: f64_, b: f64_);
    pub fn cairo_arc_negative(cr: *mut cairo_t, x: f64_, y: f64_, r: f64_, a: f64_, b: f64_);
    pub fn cairo_rectangle(cr: *mut cairo_t, x: f64_, y: f64_, w: f64_, h: f64_);
    pub fn cairo_fill(cr: *mut cairo_t);
    pub fn cairo_fill_preserve(cr: *mut cairo_t);
    pub fn cairo_stroke(cr: *mut cairo_t);
    pub fn cairo_clip(cr: *mut cairo_t);
    pub fn cairo_copy_path(cr: *mut cairo_t) -> *mut cairo_path_t;
    pub fn cairo_append_path(cr: *mut cairo_t, p: *const cairo_path_t);
    pub fn cairo_path_destroy(p: *mut cairo_path_t);
    pub fn cairo_pattern_create_linear(x0: f64_, y0: f64_, x1: f64_, y1: f64_) -> *mut cairo_pattern_t;
    pub fn cairo_pattern_create_radial(x0: f64_, y0: f64_, r0: f64_, x1: f64_, y1: f64_, r1: f64_) -> *mut cairo_pattern_t;
    pub fn cairo_pattern_create_for_surface(s: *mut cairo_surface_t) -> *mut cairo_pattern_t;
    pub fn cairo_pattern_add_color_stop_rgba(p: *mut cairo_pattern_t, at: f64_, r: f64_, g: f64_, b: f64_, a: f64_);
    pub fn cairo_pattern_set_matrix(p: *mut cairo_pattern_t, m: *const cairo_matrix_t);
    pub fn cairo_pattern_set_filter(p: *mut cairo_pattern_t, f: c_int);
    pub fn cairo_pattern_set_extend(p: *mut cairo_pattern_t, e: c_int);
    pub fn cairo_pattern_destroy(p: *mut cairo_pattern_t);
    pub fn cairo_paint_with_alpha(cr: *mut cairo_t, a: f64_);
    pub fn cairo_font_options_create() -> *mut cairo_font_options_t;
    pub fn cairo_font_options_destroy(o: *mut cairo_font_options_t);
    pub fn cairo_font_options_set_antialias(o: *mut cairo_font_options_t, v: c_int);
    pub fn cairo_font_options_set_hint_style(o: *mut cairo_font_options_t, v: c_int);
    pub fn cairo_font_options_set_hint_metrics(o: *mut cairo_font_options_t, v: c_int);
}

#[link(name = "pango-1.0")]
extern "C" {
    pub fn pango_font_map_create_context(m: *mut PangoFontMap) -> *mut PangoContext;
    pub fn pango_context_set_round_glyph_positions(c: *mut PangoContext, round: c_int);
    pub fn pango_layout_new(c: *mut PangoContext) -> *mut PangoLayout;
    pub fn pango_layout_set_text(l: *mut PangoLayout, s: *const c_char, n: c_int);
    pub fn pango_layout_set_font_description(l: *mut PangoLayout, d: *const PangoFontDescription);
    pub fn pango_layout_set_width(l: *mut PangoLayout, w: c_int);
    pub fn pango_layout_set_height(l: *mut PangoLayout, h: c_int);
    pub fn pango_layout_set_wrap(l: *mut PangoLayout, w: c_int);
    pub fn pango_layout_set_ellipsize(l: *mut PangoLayout, e: c_int);
    pub fn pango_layout_set_alignment(l: *mut PangoLayout, a: c_int);
    pub fn pango_layout_set_spacing(l: *mut PangoLayout, s: c_int);
    pub fn pango_layout_get_extents(l: *mut PangoLayout, ink: *mut PangoRectangle, logical: *mut PangoRectangle);
    pub fn pango_font_description_new() -> *mut PangoFontDescription;
    pub fn pango_font_description_free(d: *mut PangoFontDescription);
    pub fn pango_font_description_set_family(d: *mut PangoFontDescription, s: *const c_char);
    pub fn pango_font_description_set_weight(d: *mut PangoFontDescription, w: c_int);
    pub fn pango_font_description_set_absolute_size(d: *mut PangoFontDescription, s: f64_);
}

#[link(name = "pangocairo-1.0")]
extern "C" {
    pub fn pango_cairo_font_map_new() -> *mut PangoFontMap;
    pub fn pango_cairo_context_set_font_options(c: *mut PangoContext, o: *const cairo_font_options_t);
    pub fn pango_cairo_show_layout(cr: *mut cairo_t, l: *mut PangoLayout);
}

#[link(name = "fontconfig")]
extern "C" {
    pub fn FcInit() -> c_int;
    pub fn FcConfigGetCurrent() -> *mut c_void;
    pub fn FcConfigAppFontAddFile(config: *mut c_void, file: *const c_char) -> c_int;
}

#[link(name = "gobject-2.0")]
extern "C" {
    pub fn g_object_unref(o: *mut c_void);
}

#[allow(dead_code)]
const _: Option<c_uint> = None;
