use std::cell::Cell;

use crate::gfx::Surface;
use crate::plat::{self, Win};
use crate::theme::Color;

pub const TITLE_H: f32 = 40.0;
pub const BUTTON_W: f32 = 46.0;
pub const MIN_W: f32 = 960.0;
pub const MIN_H: f32 = 600.0;

pub type LiveFn = unsafe fn(*mut ());

thread_local! {
    static SCALE: Cell<f32> = const { Cell::new(1.0) };
    static BORDER: Cell<u32> = const { Cell::new(0xFF33_3333) };
}

pub fn set_scale(s: f32) {
    SCALE.set(s);
    plat::min_size((MIN_W * s) as i32, (MIN_H * s) as i32);
}

pub fn colorref(c: Color) -> u32 {
    let b = |v: f32| (v.clamp(0.0, 1.0) * 255.0) as u32;
    0xFF00_0000 | (b(c.r) << 16) | (b(c.g) << 8) | b(c.b)
}

pub fn set_gpu() {}

pub fn clear_frame() {}

pub fn present(w: Win, surf: &mut Surface, pw: i32, ph: i32, bg: Color) {
    let stride = surf.w as usize;
    let edge = (!plat::maximized(w)).then(|| BORDER.get());
    let rows = surf.rows();
    plat::blit(w, surf.pixels(), stride, (pw, ph), edge, colorref(bg), rows);
}

pub fn apply_theme(_w: Win, _dark: bool, border: Color) {
    BORDER.set(colorref(border));
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Area {
    Inside,
    Title,
    Edge(i64),
}

pub fn area(x: i32, y: i32, w: i32, h: i32, maximized: bool) -> Area {
    let s = SCALE.get();
    if !maximized {
        let (b, c) = ((6.0 * s) as i32, (16.0 * s) as i32);
        let (left, right, top, bottom) = (x < b, x >= w - b, y < b, y >= h - b);
        if left || right || top || bottom {
            let (l, r, t, m) = (x < c, x >= w - c, y < c, y >= h - c);
            return Area::Edge(match (l, r, t, m) {
                (true, _, true, _) => 0,
                (_, true, true, _) => 2,
                (_, true, _, true) => 4,
                (true, _, _, true) => 6,
                _ if top => 1,
                _ if right => 3,
                _ if bottom => 5,
                _ => 7,
            });
        }
    }
    if (y as f32) < TITLE_H * s && (x as f32) < w as f32 - BUTTON_W * 3.0 * s {
        return Area::Title;
    }
    Area::Inside
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edges_title_and_content() {
        assert_eq!(area(2, 2, 1000, 700, false), Area::Edge(0));
        assert_eq!(area(998, 698, 1000, 700, false), Area::Edge(4));
        assert_eq!(area(500, 1, 1000, 700, false), Area::Edge(1));
        assert_eq!(area(1, 300, 1000, 700, false), Area::Edge(7));
        assert_eq!(area(500, 20, 1000, 700, false), Area::Title);
        assert_eq!(area(980, 20, 1000, 700, false), Area::Inside);
        assert_eq!(area(500, 300, 1000, 700, false), Area::Inside);
        assert_eq!(area(500, 0, 1000, 700, true), Area::Title);
    }
}
