use super::{Matrix3x2, Painter};
use crate::theme::Color;

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct R {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl R {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        R { x, y, w, h }
    }
    pub fn right(&self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }
    pub fn cx(&self) -> f32 {
        self.x + self.w / 2.0
    }
    pub fn cy(&self) -> f32 {
        self.y + self.h / 2.0
    }
    pub fn has(&self, px: f32, py: f32) -> bool {
        px >= self.x && px < self.right() && py >= self.y && py < self.bottom()
    }
    pub fn inset(&self, d: f32) -> R {
        R::new(self.x + d, self.y + d, self.w - 2.0 * d, self.h - 2.0 * d)
    }
    pub(super) fn round(&self, radius: f32) -> f32 {
        radius.min(self.w / 2.0).min(self.h / 2.0).max(0.0)
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Align {
    Left,
    Center,
    Right,
}

pub(super) fn mul(a: &Matrix3x2, b: &Matrix3x2) -> Matrix3x2 {
    Matrix3x2 {
        M11: a.M11 * b.M11 + a.M12 * b.M21,
        M12: a.M11 * b.M12 + a.M12 * b.M22,
        M21: a.M21 * b.M11 + a.M22 * b.M21,
        M22: a.M21 * b.M12 + a.M22 * b.M22,
        M31: a.M31 * b.M11 + a.M32 * b.M21 + b.M31,
        M32: a.M31 * b.M12 + a.M32 * b.M22 + b.M32,
    }
}

pub(super) struct Curve {
    pub points: Vec<(f32, f32)>,
    slope: Vec<f32>,
    step: f32,
}

impl Curve {
    pub fn new(r: R, data: &[f32], capacity: usize, max: f32) -> Curve {
        let n = capacity.max(data.len()).max(2);
        let step = r.w / (n - 1) as f32;
        let x0 = r.right() - step * (data.len() - 1) as f32;
        let at = |i: usize| (x0 + step * i as f32, r.bottom() - (data[i] / max).clamp(0.0, 1.0) * r.h);
        let points: Vec<_> = (0..data.len()).map(at).collect();
        let slope = (0..points.len())
            .map(|i| {
                if i == 0 || i + 1 == points.len() {
                    return 0.0;
                }
                let (a, b) = (points[i].1 - points[i - 1].1, points[i + 1].1 - points[i].1);
                if a * b <= 0.0 { 0.0 } else { 2.0 * a * b / (a + b) }
            })
            .collect();
        Curve { points, slope, step }
    }

    pub fn pieces(&self) -> impl Iterator<Item = [(f32, f32); 3]> + '_ {
        (1..self.points.len()).map(|i| {
            let (a, b) = (self.points[i - 1], self.points[i]);
            [
                (a.0 + self.step / 3.0, a.1 + self.slope[i - 1] / 3.0),
                (b.0 - self.step / 3.0, b.1 - self.slope[i] / 3.0),
                b,
            ]
        })
    }
}

impl Painter<'_> {
    pub(super) fn hidden(&self, y0: f32, y1: f32) -> bool {
        match self.band {
            Some((top, bottom)) if self.m.M12 == 0.0 => {
                y1 * self.m.M22 + self.m.M32 < top || y0 * self.m.M22 + self.m.M32 > bottom
            }
            _ => false,
        }
    }

    pub fn transform(&self) -> Matrix3x2 {
        self.m
    }

    pub fn set_transform(&mut self, m: Matrix3x2) {
        self.m = m;
        self.apply();
    }

    pub fn push(&mut self, cx: f32, cy: f32, scale: f32, degrees: f32) {
        let (s, c) = degrees.to_radians().sin_cos();
        let local = Matrix3x2 {
            M11: c * scale,
            M12: s * scale,
            M21: -s * scale,
            M22: c * scale,
            M31: cx - (cx * c - cy * s) * scale,
            M32: cy - (cx * s + cy * c) * scale,
        };
        self.stack.push(self.m);
        self.m = mul(&local, &self.m);
        self.apply();
    }

    pub fn translate(&mut self, dx: f32, dy: f32) {
        let local = Matrix3x2 { M11: 1.0, M12: 0.0, M21: 0.0, M22: 1.0, M31: dx, M32: dy };
        self.stack.push(self.m);
        self.m = mul(&local, &self.m);
        self.apply();
    }

    pub fn pop(&mut self) {
        if let Some(m) = self.stack.pop() {
            self.m = m;
            self.apply();
        }
    }

    pub fn spark(&mut self, r: R, data: &[f32], capacity: usize, max: f32, c: Color) {
        self.curve(r, data, capacity, max, c, 1.8, 0.26);
    }

    pub fn text(&mut self, s: &str, r: R, size: f32, weight: u16, c: Color, align: Align) {
        self.draw_text(s, r, size, weight, c, align, false)
    }

    pub fn text_wrap(&mut self, s: &str, r: R, size: f32, weight: u16, c: Color, align: Align) {
        self.draw_text(s, r, size, weight, c, align, true)
    }

    pub(super) fn palm(&mut self, cx: f32, cy: f32, size: f32, c: Color) {
        let at = |x: f32, y: f32| (cx + x * size, cy + y * size);
        let curve = |a: (f32, f32), k: (f32, f32), b: (f32, f32), t: f32| {
            let u = 1.0 - t;
            at(u * u * a.0 + 2.0 * u * t * k.0 + t * t * b.0, u * u * a.1 + 2.0 * u * t * k.1 + t * t * b.1)
        };
        const STEPS: usize = 14;
        let step = |i: usize| i as f32 / STEPS as f32;
        let sand: Vec<_> = (0..=STEPS)
            .map(|i| {
                let a = std::f32::consts::PI * (1.0 + step(i));
                at(0.38 * a.cos(), 0.36 + 0.16 * a.sin())
            })
            .collect();
        self.path(&sand, true, Some(c), None);
        let trunk: Vec<_> = (0..=STEPS).map(|i| curve((0.07, 0.22), (0.11, -0.02), (-0.02, -0.17), step(i))).collect();
        self.path(&trunk, false, None, Some((size * 0.095, c)));
        let crown = (-0.02, -0.18);
        let leaves = [
            ((-0.42, -0.03), (-0.30, -0.36), (-0.22, -0.18)),
            ((-0.28, -0.40), (-0.08, -0.46), (-0.14, -0.26)),
            ((0.26, -0.41), (0.04, -0.47), (0.10, -0.26)),
            ((0.40, -0.06), (0.28, -0.38), (0.19, -0.19)),
        ];
        for (tip, outer, inner) in leaves {
            let mut leaf: Vec<_> = (0..=STEPS).map(|i| curve(crown, outer, tip, step(i))).collect();
            leaf.extend((0..=STEPS).map(|i| curve(tip, inner, crown, step(i))));
            self.path(&leaf, true, Some(c), Some((size * 0.02, c)));
        }
    }
}
