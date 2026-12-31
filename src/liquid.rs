use crate::theme::Color;

#[derive(Default)]
pub struct Still {
    key: u64,
    pixels: Vec<u32>,
    lit: Vec<Lit>,
}

#[derive(Clone, Copy)]
struct Lit {
    at: u32,
    base: u32,
    weight: u8,
    tone: u8,
}

impl Still {
    #[allow(clippy::too_many_arguments)]
    pub fn render(&mut self, buf: &mut [u32], stride: usize, w: usize, h: usize, shapes: &[Shape], k: f32, st: &Style, warp: Option<&Warp>, moving_glow: bool) {
        if warp.is_some() {
            self.key = 0;
            self.lit.clear();
            return paint(buf, stride, w, h, shapes, k, st, warp, moving_glow.then_some(&mut self.lit));
        }
        let key = fingerprint(stride, w, h, shapes, k, st);
        let len = stride * h;
        if key == self.key && self.pixels.len() == len {
            buf[..len].copy_from_slice(&self.pixels);
            return;
        }
        self.lit.clear();
        paint(buf, stride, w, h, shapes, k, st, None, moving_glow.then_some(&mut self.lit));
        if key == self.key {
            self.pixels.clear();
            self.pixels.extend_from_slice(&buf[..len]);
        } else {
            self.key = key;
            self.pixels.clear();
        }
    }

    pub fn recolor(&self, buf: &mut [u32], glow: Color, spread: Spread) -> bool {
        let wheel = wheel(spread);
        for p in &self.lit {
            let c = wheel.get(p.tone as usize).copied().unwrap_or(glow);
            let weight = p.weight as f32;
            let add = |shift: u32, v: f32| (((p.base >> shift) & 255) + (v * weight + 0.5) as u32).min(255) << shift;
            if let Some(px) = buf.get_mut(p.at as usize) {
                *px = add(0, c.b) | add(8, c.g) | add(16, c.r) | (p.base & 0xff00_0000);
            }
        }
        !self.lit.is_empty()
    }

    pub fn forget(&mut self) {
        *self = Still::default();
    }
}

fn fingerprint(stride: usize, w: usize, h: usize, shapes: &[Shape], k: f32, st: &Style) -> u64 {
    let mut out = 0xcbf2_9ce4_8422_2325u64;
    let mut add = |v: u64| out = (out ^ v).wrapping_mul(0x100_0000_01b3).rotate_left(23);
    for v in [stride, w, h] {
        add(v as u64);
    }
    let mut num = |v: f32| add(v.to_bits() as u64);
    num(k);
    for s in shapes {
        match *s {
            Shape::Round { x, y, w, h, r } => [1.0, x, y, w, h, r].into_iter().for_each(&mut num),
            Shape::Circle { x, y, r } => [2.0, x, y, r].into_iter().for_each(&mut num),
            Shape::Neck { ax, ay, bx, by, ra, rb, pinch } => [3.0, ax, ay, bx, by, ra, rb, pinch].into_iter().for_each(&mut num),
            Shape::Edge { nx, ny, c } => [4.0, nx, ny, c].into_iter().for_each(&mut num),
        }
    }
    for c in [st.top, st.bottom, st.rim, st.inner, st.glow] {
        [c.r, c.g, c.b, c.a].into_iter().for_each(&mut num);
    }
    [st.inner_size, st.glow_size, st.glow_strength, st.shadow].into_iter().for_each(&mut num);
    match st.spread {
        Spread::One => num(0.0),
        Spread::Two(c) => [1.0, c.r, c.g, c.b].into_iter().for_each(&mut num),
        Spread::Rainbow(turn) => [2.0, turn].into_iter().for_each(&mut num),
    }
    out | 1
}

#[derive(Clone, Copy)]
pub enum Shape {
    Round { x: f32, y: f32, w: f32, h: f32, r: f32 },
    Circle { x: f32, y: f32, r: f32 },
    Neck { ax: f32, ay: f32, bx: f32, by: f32, ra: f32, rb: f32, pinch: f32 },
    Edge { nx: f32, ny: f32, c: f32 },
}

#[derive(Clone, Copy, PartialEq)]
pub enum Spread {
    One,
    Two(Color),
    Rainbow(f32),
}

pub fn hue(turn: f32) -> Color {
    let h = turn.rem_euclid(1.0) * 6.0;
    let ramp = |shift: f32| (((h + shift) % 6.0 - 3.0).abs() - 1.0).clamp(0.0, 1.0);
    Color { r: ramp(0.0), g: ramp(4.0), b: ramp(2.0), a: 1.0 }
}

pub struct Style {
    pub top: Color,
    pub bottom: Color,
    pub rim: Color,
    pub inner: Color,
    pub inner_size: f32,
    pub glow: Color,
    pub glow_size: f32,
    pub glow_strength: f32,
    pub spread: Spread,
    pub shadow: f32,
}

impl Shape {
    #[inline]
    fn dist(&self, px: f32, py: f32) -> f32 {
        match *self {
            Shape::Round { x, y, w, h, r } => {
                let (hw, hh) = (w * 0.5, h * 0.5);
                let r = r.min(hw).min(hh).max(0.0);
                let qx = (px - x - hw).abs() - (hw - r);
                let qy = (py - y - hh).abs() - (hh - r);
                if qx > 0.0 && qy > 0.0 {
                    (qx * qx + qy * qy).sqrt() - r
                } else {
                    qx.max(qy) - r
                }
            }
            Shape::Circle { x, y, r } => ((px - x).powi(2) + (py - y).powi(2)).sqrt() - r,
            Shape::Neck { ax, ay, bx, by, ra, rb, pinch } => {
                let (dx, dy) = (bx - ax, by - ay);
                let len2 = (dx * dx + dy * dy).max(0.001);
                let t = (((px - ax) * dx + (py - ay) * dy) / len2).clamp(0.0, 1.0);
                let (cx, cy) = (ax + dx * t, ay + dy * t);
                let waist = 1.0 - pinch * 4.0 * t * (1.0 - t);
                ((px - cx).powi(2) + (py - cy).powi(2)).sqrt() - (ra + (rb - ra) * t) * waist
            }
            Shape::Edge { nx, ny, c } => nx * px + ny * py + c,
        }
    }

    pub fn bounds(&self) -> Option<(f32, f32, f32, f32)> {
        match *self {
            Shape::Round { x, y, w, h, .. } => Some((x, y, x + w, y + h)),
            Shape::Circle { x, y, r } => Some((x - r, y - r, x + r, y + r)),
            Shape::Neck { ax, ay, bx, by, ra, rb, .. } => {
                let r = ra.max(rb);
                Some((ax.min(bx) - r, ay.min(by) - r, ax.max(bx) + r, ay.max(by) + r))
            }
            Shape::Edge { .. } => None,
        }
    }
}

const N: usize = 48;

pub struct Water {
    h: [f32; N],
    v: [f32; N],
    awake: bool,
    tank: bool,
}

impl Water {
    pub fn new() -> Water {
        Water { h: [0.0; N], v: [0.0; N], awake: false, tank: false }
    }

    pub fn tank() -> Water {
        Water { tank: true, ..Water::new() }
    }

    pub fn stroke(&mut self, at: f32, across: f32, up: f32) {
        for (i, v) in self.v.iter_mut().enumerate() {
            let d = (i as f32 / (N - 1) as f32 - at) * 11.0;
            *v += (up + across * d * 1.4) * (-d * d).exp();
        }
        self.awake = true;
    }

    pub fn touch(&mut self, at: f32, power: f32) {
        for (i, v) in self.v.iter_mut().enumerate() {
            let d = (i as f32 / (N - 1) as f32 - at) * 9.0;
            *v += power * (-d * d).exp();
        }
        self.awake = true;
    }

    pub fn slosh(&mut self, push: f32, skew: f32) {
        if push.abs() + skew.abs() < if self.tank { 0.01 } else { 0.4 } {
            return;
        }
        for (i, v) in self.v.iter_mut().enumerate() {
            let u = i as f32 / (N - 1) as f32 - 0.5;
            *v += push * (1.0 - 4.0 * u * u) + skew * u * 2.0;
        }
        self.awake = true;
    }

    pub fn step(&mut self, dt: f32) -> bool {
        const LINK: f32 = 7600.0;
        let (pull, drag, thick) = if self.tank { (40.0, 2.4, 46.0) } else { (210.0, 7.0, 0.0) };
        if !self.awake {
            return false;
        }
        let steps = (dt / 0.004).ceil().max(1.0) as u32;
        let s = dt / steps as f32;
        for _ in 0..steps {
            let h = self.h;
            let was = self.v;
            for i in 0..N {
                let l = h[i.saturating_sub(1)];
                let r = h[(i + 1).min(N - 1)];
                let mut a = LINK * (l + r - 2.0 * h[i]) - pull * h[i] - drag * was[i];
                if self.tank {
                    a += thick * (was[i.saturating_sub(1)] + was[(i + 1).min(N - 1)] - 2.0 * was[i]);
                }
                self.v[i] += a * s;
            }
            for i in 0..N {
                self.h[i] += self.v[i] * s;
            }
            if self.tank {
                let mean = self.h.iter().sum::<f32>() / N as f32;
                self.h.iter_mut().for_each(|h| *h -= mean);
            }
        }
        let still = self.h.iter().all(|h| h.abs() < 0.22) && self.v.iter().all(|v| v.abs() < 6.0);
        if still {
            *self = Water { tank: self.tank, ..Water::new() };
        }
        self.awake
    }

    pub fn awake(&self) -> bool {
        self.awake
    }

    pub fn at(&self, u: f32) -> f32 {
        let u = u.clamp(0.0, 1.0);
        let x = u * (N - 1) as f32;
        let i = (x as usize).min(N - 2);
        let t = x - i as f32;
        let p = |k: isize| self.h[(i as isize + k).clamp(0, N as isize - 1) as usize];
        let (a, b, c, d) = (p(-1), p(0), p(1), p(2));
        let y = b + 0.5 * t * (c - a + t * (2.0 * a - 5.0 * b + 4.0 * c - d + t * (3.0 * (b - c) + d - a)));
        if self.tank {
            return y;
        }
        let ends = (u.min(1.0 - u) * 7.0).min(1.0);
        y * ends * ends * (3.0 - 2.0 * ends)
    }
}

pub struct Warp {
    pub amount: Vec<f32>,
    pub vertical: bool,
    pub low: f32,
    pub high: f32,
}

#[inline]
fn smin(a: f32, b: f32, k: f32) -> f32 {
    let h = (k - (a - b).abs()).max(0.0) / k;
    a.min(b) - h * h * k * 0.25
}

#[inline]
fn over(dst: &mut [f32; 4], c: Color, a: f32) {
    let inv = 1.0 - a;
    dst[0] = c.b * a + dst[0] * inv;
    dst[1] = c.g * a + dst[1] * inv;
    dst[2] = c.r * a + dst[2] * inv;
    dst[3] = a + dst[3] * inv;
}

#[inline]
fn pack(p: [f32; 4]) -> u32 {
    let b = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u32;
    b(p[0]) | (b(p[1]) << 8) | (b(p[2]) << 16) | (b(p[3]) << 24)
}

fn solid_span(shapes: &[Shape], py: f32, w: usize, margin: f32) -> (usize, usize) {
    let Some(&Shape::Round { x, y, w: rw, h: rh, r }) = shapes.first() else { return (0, 0) };
    let r = r.min(rw * 0.5).min(rh * 0.5).max(0.0);
    let ir = (r - margin).max(0.0);
    let (top, bottom) = (y + margin, y + rh - margin);
    if py <= top || py >= bottom {
        return (0, 0);
    }
    let dy = (top + ir - py).max(py - (bottom - ir)).max(0.0).min(ir);
    let off = margin + ir - (ir * ir - dy * dy).max(0.0).sqrt();
    let a = (x + off - 0.5).ceil().max(0.0) as usize;
    let b = ((x + rw - off - 0.5).floor().max(0.0) as usize).min(w);
    if a < b {
        (a, b)
    } else {
        (0, 0)
    }
}

fn ramp(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn wheel(spread: Spread) -> Vec<Color> {
    match spread {
        Spread::Rainbow(turn) => (0..96).map(|i| hue(i as f32 / 96.0 - turn)).collect(),
        _ => Vec::new(),
    }
}

#[allow(clippy::too_many_arguments)]
pub fn render(buf: &mut [u32], stride: usize, w: usize, h: usize, shapes: &[Shape], k: f32, st: &Style, warp: Option<&Warp>) {
    paint(buf, stride, w, h, shapes, k, st, warp, None)
}

#[allow(clippy::too_many_arguments)]
fn paint(buf: &mut [u32], stride: usize, w: usize, h: usize, shapes: &[Shape], k: f32, st: &Style, warp: Option<&Warp>, mut lit: Option<&mut Vec<Lit>>) {
    let k = k.max(0.001);
    let mut bb = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for s in shapes {
        if let Some(b) = s.bounds() {
            bb = (bb.0.min(b.0), bb.1.min(b.1), bb.2.max(b.2), bb.3.max(b.3));
        }
    }
    if bb.0 > bb.2 {
        return;
    }
    let amp = warp.map_or(0.0, |w| w.amount.iter().fold(0.0f32, |a, v| a.max(v.abs())));
    let warp = warp.filter(|_| amp > 0.05);
    let shadow_size = if st.shadow > 0.0 { 16.0 } else { 0.0 };
    let glow_size = if st.glow_strength > 0.001 { st.glow_size.max(1.0) } else { 0.0 };
    let reach = glow_size.max(shadow_size + 4.0).max(k) + 2.0;
    let x0 = (bb.0 - reach - amp).floor().max(0.0) as usize;
    let y0 = (bb.1 - reach - amp).floor().max(0.0) as usize;
    let x1 = ((bb.2 + reach + amp).ceil().max(0.0) as usize).min(w);
    let y1 = ((bb.3 + reach + amp).ceil().max(0.0) as usize).min(h);

    let (mx, my, mw, mh) = match shapes.first() {
        Some(&Shape::Round { x, y, w, h, .. }) => (x, y, w.max(1.0), h.max(1.0)),
        _ => (0.0, 0.0, 1.0, 1.0),
    };
    let inner_size = if st.inner.a > 0.0 { st.inner_size } else { 0.0 };
    let wheel = if glow_size > 0.0 { wheel(st.spread) } else { Vec::new() };
    let tone_at = |px: f32, py: f32| {
        let angle = (py - my - mh * 0.5).atan2((px - mx - mw * 0.5) * (mh / mw).sqrt());
        ((angle / std::f32::consts::TAU + 0.5) * 95.99) as usize % 96
    };
    let glow_at = |px: f32, py: f32| match st.spread {
        Spread::One => st.glow,
        Spread::Two(other) => {
            let along = if mw >= mh { (px - mx) / mw } else { (py - my) / mh };
            let k = ((along - 0.15) / 0.7).clamp(0.0, 1.0);
            st.glow.mix(other, k * k * (3.0 - 2.0 * k))
        }
        Spread::Rainbow(_) => wheel[tone_at(px, py)],
    };
    let flat = 2.5f32.max(inner_size);
    let bend = |p: f32, start: f32, size: f32, w: &Warp| {
        let t = (p - start) / size * 2.0 - 1.0;
        if t >= 0.0 {
            -ramp(t) * w.high
        } else {
            ramp(-t) * w.low
        }
    };
    let across: Vec<f32> = match warp {
        Some(wp) if !wp.vertical => (0..w).map(|x| bend(x as f32 + 0.5, mx, mw, wp)).collect(),
        _ => Vec::new(),
    };

    for y in y0..y1 {
        let py = y as f32 + 0.5;
        let row = &mut buf[y * stride..y * stride + w];
        let t = ((py - my.max(0.0)) / (my + mh - my.max(0.0)).max(1.0)).clamp(0.0, 1.0);
        let fill = st.top.mix(st.bottom, t);
        let solid = {
            let mut p = [0.0; 4];
            over(&mut p, fill, fill.a);
            pack(p)
        };
        let light = 0.45 + 0.55 * (2.0 * t - 1.0).abs();
        let (sa, sb) = solid_span(shapes, py, w, flat + 0.1 + amp);
        if sa < sb {
            row[sa..sb].fill(solid);
        }
        let (col_bend, row_amount) = match warp {
            Some(wp) if wp.vertical => (bend(py, my, mh, wp), 0.0),
            Some(wp) => (0.0, wp.amount.get(y).copied().unwrap_or(0.0)),
            None => (0.0, 0.0),
        };
        let mut x = x0;
        while x < x1 {
            if x == sa && sa < sb {
                x = sb;
                continue;
            }
            let out = &mut row[x];
            let px = x as f32 + 0.5;
            let at = y * stride + x;
            let (dx, dy) = match warp {
                Some(wp) if wp.vertical => (0.0, wp.amount.get(x).copied().unwrap_or(0.0) * col_bend),
                Some(_) => (row_amount * across[x], 0.0),
                None => (0.0, 0.0),
            };
            x += 1;
            let mut d = f32::MAX;
            let mut main = f32::MAX;
            for (i, s) in shapes.iter().enumerate() {
                let v = if i == 0 { s.dist(px + dx, py + dy) } else { s.dist(px, py) };
                d = if d == f32::MAX { v } else { smin(d, v, k) };
                if !matches!(s, Shape::Edge { .. }) {
                    main = main.min(v);
                }
            }
            if d < -flat {
                *out = solid;
                continue;
            }
            let cov = (0.5 - d).clamp(0.0, 1.0);
            if cov <= 0.0 && main > reach {
                continue;
            }
            let mut p = [0.0f32; 4];
            let mut weight = 0.0f32;
            let outside = 1.0 - cov;
            if outside > 0.0 {
                if shadow_size > 0.0 {
                    let t = 1.0 - ((main - 1.0).max(0.0) / shadow_size).min(1.0);
                    let a = st.shadow * 0.42 * t * t * outside;
                    over(&mut p, crate::theme::BLACK, a);
                }
                if glow_size > 0.0 {
                    let t = 1.0 - (main.max(0.0) / glow_size).min(1.0);
                    let a = st.glow_strength * t * t * outside;
                    if a > 0.002 {
                        over(&mut p, glow_at(px, py), a);
                        weight = a;
                    }
                }
            }
            if cov > 0.0 {
                over(&mut p, fill, fill.a * cov);
                weight *= 1.0 - fill.a * cov;
                if inner_size > 0.0 {
                    let t = (1.0 + d / inner_size).clamp(0.0, 1.0);
                    let a = st.inner.a * t * t * light * cov;
                    over(&mut p, st.inner, a);
                    weight *= 1.0 - a;
                }
                let edge = (d + 1.8).clamp(0.0, 1.0);
                if edge > 0.0 && st.rim.a > 0.0 {
                    let a = (st.rim.a * edge * light.max(0.7) * cov).min(1.0);
                    over(&mut p, st.rim, a);
                    weight *= 1.0 - a;
                }
            }
            *out = pack(p);
            if weight > 0.004 {
                if let Some(list) = lit.as_deref_mut() {
                    let c = glow_at(px, py);
                    let base = pack([p[0] - c.b * weight, p[1] - c.g * weight, p[2] - c.r * weight, p[3]]);
                    let tone = if wheel.is_empty() { 0 } else { tone_at(px, py) as u8 };
                    list.push(Lit { at: at as u32, base, weight: (weight * 255.0 + 0.5) as u8, tone });
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resting_shape_is_reused_and_identical() {
        use crate::theme::{BLACK, WHITE};
        let st = |shadow| Style {
            top: BLACK,
            bottom: BLACK,
            rim: WHITE.alpha(0.1),
            inner: WHITE.alpha(0.0),
            inner_size: 0.0,
            glow: WHITE,
            glow_size: 10.0,
            glow_strength: 0.3,
            spread: Spread::One,
            shadow,
        };
        let shapes = [Shape::Round { x: 12.0, y: 10.0, w: 60.0, h: 30.0, r: 12.0 }];
        let mut still = Still::default();
        let mut plain = vec![0u32; 96 * 64];
        render(&mut plain, 96, 96, 64, &shapes, 10.0, &st(0.8), None);
        for _ in 0..4 {
            let mut buf = vec![0u32; 96 * 64];
            still.render(&mut buf, 96, 96, 64, &shapes, 10.0, &st(0.8), None, false);
            assert!(buf == plain);
        }
        assert!(!still.pixels.is_empty());
        let mut buf = vec![0u32; 96 * 64];
        still.render(&mut buf, 96, 96, 64, &shapes, 10.0, &st(0.0), None, false);
        assert!(buf != plain && still.pixels.is_empty());
    }

    #[test]
    fn recolored_glow_matches_a_full_render() {
        use crate::theme::{BLACK, WHITE};
        let (red, blue) = (Color { r: 1.0, g: 0.2, b: 0.1, a: 1.0 }, Color { r: 0.1, g: 0.3, b: 1.0, a: 1.0 });
        let shapes = [Shape::Round { x: 24.0, y: 20.0, w: 60.0, h: 30.0, r: 12.0 }];
        for (before, after) in [((red, Spread::One), (blue, Spread::One)), ((red, Spread::Rainbow(0.0)), (red, Spread::Rainbow(0.37)))] {
            let st = |(glow, spread): (Color, Spread)| Style {
                top: BLACK,
                bottom: BLACK,
                rim: WHITE.alpha(0.2),
                inner: WHITE.alpha(0.1),
                inner_size: 6.0,
                glow,
                glow_size: 18.0,
                glow_strength: 0.6,
                spread,
                shadow: 0.8,
            };
            let mut still = Still::default();
            let mut buf = vec![0u32; 112 * 72];
            still.render(&mut buf, 112, 112, 72, &shapes, 10.0, &st(before), None, true);
            assert!(still.recolor(&mut buf, after.0, after.1));
            let mut full = vec![0u32; 112 * 72];
            render(&mut full, 112, 112, 72, &shapes, 10.0, &st(after), None);
            for (i, (a, b)) in buf.iter().zip(&full).enumerate() {
                let off = (0..4).map(|k| ((a >> (8 * k)) & 255).abs_diff((b >> (8 * k)) & 255)).max().unwrap();
                assert!(off <= 2, "ponto {i}: {a:08x} != {b:08x}");
            }
        }
    }

    #[test]
    fn tank_water_sways_and_keeps_its_volume() {
        let mut w = Water::tank();
        w.slosh(0.0, 120.0);
        w.stroke(0.3, 60.0, -90.0);
        let (mut peak, mut secs) = (0.0f32, 0.0);
        while w.step(1.0 / 160.0) {
            assert!(w.h.iter().sum::<f32>().abs() < 0.5, "o volume mudou");
            peak = w.h.iter().fold(peak, |a, h| a.max(h.abs()));
            secs += 1.0 / 160.0;
            assert!(secs < 6.0, "a agua precisa parar para nao gastar CPU");
        }
        assert!(peak > 2.0 && peak < 40.0, "pico {peak}");
    }

    #[test]
    fn water_settles_and_stays_small() {
        let mut w = Water::new();
        w.touch(0.5, 240.0);
        let (mut peak, mut secs) = (0.0f32, 0.0);
        while w.step(1.0 / 160.0) {
            peak = (0..=20).map(|i| w.at(i as f32 / 20.0).abs()).fold(peak, f32::max);
            secs += 1.0 / 160.0;
            assert!(secs < 2.5, "a onda precisa se apagar para nao gastar CPU");
        }
        assert!(peak > 0.5 && peak < 20.0, "pico {peak}");
        assert!(w.at(0.5) == 0.0);
    }
}
