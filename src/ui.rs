use std::collections::HashMap;

use crate::anim::{Feel, Spring};
use crate::gfx::{Align, Painter, R};
use crate::theme::{self, Color, Theme};

#[derive(Default, Clone, Copy)]
pub struct Input {
    pub x: f32,
    pub y: f32,
    pub down: bool,
    pub pressed: bool,
    pub released: bool,
}

#[derive(Default)]
pub struct UiState {
    springs: HashMap<u64, Spring>,
    pub active: Option<u64>,
    pub dragged: bool,
    pub slider_held: bool,
    pub animating: bool,
    pub drifting: bool,
    pub ambient: bool,
    pub spot: Option<R>,
}

impl UiState {
    pub fn clear_springs(&mut self) {
        self.springs.clear();
    }
}

pub fn id(name: &str, i: usize) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64 ^ i as u64;
    for b in name.bytes() {
        h = (h ^ b as u64).wrapping_mul(0x100_0000_01b3);
    }
    h
}

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Primary,
    Plain,
    Danger,
}

pub struct Ui<'u, 'p> {
    pub p: &'u mut Painter<'p>,
    pub st: &'u mut UiState,
    pub t: Theme,
    pub input: Input,
    pub view: R,
    pub enabled: bool,
    pub dt: f32,
    pub feel: Feel,
    pub calm: bool,
}

impl Ui<'_, '_> {
    pub fn value(&mut self, key: u64, from: f32, target: f32) -> f32 {
        let first = if self.calm { target } else { from };
        let s = self.st.springs.entry(key).or_insert_with(|| Spring::new(first));
        s.t = target;
        let eps = (target.abs() * 0.01).max(0.008);
        if self.calm || ((s.x - s.t).abs() < eps && s.v.abs() < eps * 8.0) {
            s.snap(target);
        } else if s.step(self.dt, Feel { response: 0.2, damping: 1.0 }) {
            self.st.drifting = true;
        }
        s.x
    }

    pub fn anim_from(&mut self, key: u64, from: f32, target: f32, feel: Feel) -> f32 {
        let s = self.st.springs.entry(key).or_insert_with(|| Spring::new(from));
        s.t = target;
        if s.step(self.dt, feel) {
            self.st.animating = true;
        }
        s.x
    }

    pub fn anim(&mut self, key: u64, target: f32) -> f32 {
        let feel = self.feel;
        self.anim_from(key, target, target, feel)
    }

    pub fn hover(&self, r: R) -> bool {
        self.enabled && r.has(self.input.x, self.input.y) && self.view.has(self.input.x, self.input.y)
    }

    pub fn press(&mut self, key: u64, r: R) -> (bool, f32) {
        let over = self.hover(r);
        if over && self.input.pressed {
            self.st.active = Some(key);
        }
        let held = self.st.active == Some(key) && self.input.down && !self.st.dragged;
        let feel = Feel { response: 0.16, damping: 0.6 };
        let k = self.anim_from(key ^ 0x5151, 1.0, if held { 0.95 } else { 1.0 }, feel);
        let clicked = over && self.input.released && self.st.active == Some(key) && !self.st.dragged;
        (clicked, k)
    }

    pub fn card(&mut self, r: R) {
        let t = self.t;
        self.p.rrect(r, 10.0, t.card);
        self.p.stroke(r.inset(0.5), 9.5, 1.0, t.line.alpha(if t.dark { 0.7 } else { 1.0 }));
    }

    pub fn card_button(&mut self, key: u64, r: R) -> bool {
        let (clicked, k) = self.press(key, r);
        let over = if self.hover(r) { 1.0 } else { 0.0 };
        let lift = self.anim_from(key ^ 0x3131, 0.0, over, Feel { response: 0.16, damping: 1.0 }).clamp(0.0, 1.0);
        let t = self.t;
        self.p.push(r.cx(), r.cy(), 1.0 - (1.0 - k) * 0.2, 0.0);
        self.p.rrect(r, 8.0, t.card.mix(t.card2, lift * 0.7));
        self.p.stroke(r.inset(0.5), 7.5, 1.0, t.line.mix(t.text2, 0.25 * lift));
        clicked
    }

    pub fn lit(&self) -> Color {
        if (self.t.accent.luma() - self.t.card.luma()).abs() < 0.2 {
            self.t.text
        } else {
            self.t.accent
        }
    }

    fn held(&self, key: u64) -> bool {
        self.st.active == Some(key) && self.input.down && !self.st.dragged
    }

    pub fn button(&mut self, key: u64, r: R, label: &str, icon: &str, kind: Kind) -> bool {
        let (clicked, _) = self.press(key, r);
        let t = self.t;
        let (bg, mut fg) = match kind {
            Kind::Primary => (t.accent, if t.accent.luma() > 0.6 { theme::BLACK } else { theme::WHITE }),
            Kind::Plain => (t.card.mix(t.card2, 0.7), t.text),
            Kind::Danger => (theme::RED, theme::WHITE),
        };
        let over = if self.hover(r) { 1.0 } else { 0.0 };
        let lift = self.anim_from(key ^ 0x7171, over, over, Feel { response: 0.12, damping: 1.0 }).clamp(0.0, 1.0);
        let toward = if bg.luma() > 0.6 { theme::BLACK } else { theme::WHITE };
        let mut bg = bg.mix(toward, 0.09 * lift);
        if self.held(key) {
            bg = bg.mix(theme::BLACK, 0.16);
        }
        if !self.enabled {
            fg = fg.alpha(0.6);
        }
        self.p.rrect(r, 6.0, bg);
        let rim = match kind {
            Kind::Plain => t.line.mix(t.text2, 0.18 + 0.3 * lift),
            _ => toward.alpha(0.14),
        };
        self.p.stroke(r.inset(0.5), 5.5, 1.0, rim);
        let tw = self.p.gfx.text_width(label, 12.5, 600);
        if icon.is_empty() {
            self.p.text(label, r, 12.5, 600, fg, Align::Center);
        } else if label.is_empty() {
            self.p.icon(icon, r.cx(), r.cy(), (r.h * 0.54).min(20.0), fg);
        } else {
            let total = tw + 24.0;
            let x = r.cx() - total / 2.0;
            self.p.icon(icon, x + 8.0, r.cy(), 16.0, fg);
            self.p.text(label, R::new(x + 24.0, r.y, tw + 8.0, r.h), 12.5, 600, fg, Align::Left);
        }
        clicked
    }

    pub fn toggle(&mut self, key: u64, x: f32, y: f32, on: bool) -> bool {
        let r = R::new(x, y, 42.0, 22.0);
        let (clicked, _) = self.press(key, r.inset(-6.0));
        let target = if on != clicked { 1.0 } else { 0.0 };
        let v = self.anim_from(key, target, target, Feel { response: 0.18, damping: 0.95 });
        let k = v.clamp(0.0, 1.0);
        let t = self.t;
        let lit = self.lit();
        let over = self.hover(r.inset(-6.0));
        let off = t.card2.mix(t.text2, if over { 0.42 } else { 0.3 });
        self.p.rrect(r, 11.0, off.mix(lit, k));
        let ink = if lit.luma() > 0.6 { theme::BLACK } else { theme::WHITE };
        let grow = if self.held(key) { 3.0 } else { 0.0 };
        let kx = x + 3.0 + v * (20.0 - grow);
        self.p.rrect(R::new(kx, y + 3.0, 16.0 + grow, 16.0), 8.0, theme::WHITE.mix(ink, k));
        clicked
    }

    pub fn slider(&mut self, key: u64, r: R, value: f32) -> Option<f32> {
        let over = self.hover(r.inset(-6.0));
        if over && self.input.pressed {
            self.st.active = Some(key);
            self.st.slider_held = true;
        }
        let held = self.st.active == Some(key) && (self.input.down || self.input.released);
        let mut out = None;
        let mut v = value.clamp(0.0, 1.0);
        if held {
            v = ((self.input.x - r.x - 8.0) / (r.w - 16.0)).clamp(0.0, 1.0);
            out = Some(v);
        }
        let t = self.t;
        let target = if held { 1.0 } else if over { 0.6 } else { 0.0 };
        let grow = self.anim_from(key ^ 0x99, 0.0, target, Feel { response: 0.14, damping: 1.0 });
        let lit = self.lit();
        let track = R::new(r.x, r.cy() - 1.5, r.w, 3.0);
        self.p.rrect(track, 1.5, t.card2.mix(t.text2, 0.3));
        let kx = r.x + 8.0 + v * (r.w - 16.0);
        self.p.rrect(R::new(track.x, track.y, kx - r.x, 3.0), 1.5, lit);
        self.p.circle(kx, r.cy(), 9.0 + grow, t.card);
        self.p.circle(kx, r.cy(), 6.5 + grow, lit);
        out
    }

    pub fn segmented(&mut self, key: u64, r: R, labels: &[&str], selected: usize) -> Option<usize> {
        let t = self.t;
        let w = r.w / labels.len() as f32;
        self.p.rrect(r, 6.0, t.bg.mix(t.card, 0.35));
        self.p.stroke(r.inset(0.5), 5.5, 1.0, t.line);
        let pos = self.anim_from(key, selected as f32, selected as f32, Feel { response: 0.18, damping: 1.0 });
        let knob = if t.dark { t.card2.mix(theme::WHITE, 0.1) } else { theme::WHITE };
        let chosen = R::new(r.x + pos * w, r.y, w, r.h).inset(2.0);
        self.p.rrect(chosen, 4.5, knob);
        self.p.stroke(chosen.inset(0.5), 4.0, 1.0, t.line.mix(t.text2, 0.35));
        let mut out = None;
        for (i, label) in labels.iter().enumerate() {
            let cell = R::new(r.x + i as f32 * w, r.y, w, r.h);
            if self.press(key ^ (i as u64 + 1), cell).0 {
                out = Some(i);
            }
            if i > 0 && (pos - i as f32).abs() > 0.6 && (pos - i as f32 + 1.0).abs() > 0.6 {
                self.p.line(cell.x, r.y + 9.0, cell.x, r.bottom() - 9.0, 1.0, t.line);
            }
            let ink = if i == selected || self.hover(cell) { t.text } else { t.text2 };
            self.p.text(label, cell, 11.5, if i == selected { 600 } else { 500 }, ink, Align::Center);
        }
        out
    }

    pub fn tabs(&mut self, key: u64, r: R, labels: &[&str], selected: usize) -> Option<usize> {
        let t = self.t;
        self.p.line(r.x, r.bottom() - 0.5, r.right(), r.bottom() - 0.5, 1.0, t.line);
        let mut out = None;
        let mut x = r.x + 2.0;
        let mut mark = (x, 0.0);
        for (i, label) in labels.iter().enumerate() {
            let w = self.p.gfx.text_width(label, 13.0, 600).ceil() + 2.0;
            let cell = R::new(x - 12.0, r.y, w + 24.0, r.h);
            if self.press(key ^ (i as u64 + 1), cell).0 {
                out = Some(i);
            }
            let on = i == selected;
            if on {
                mark = (x, w);
            }
            let ink = if on || self.hover(cell) { t.text } else { t.text2 };
            self.p.text(label, R::new(x, r.y, w + 4.0, r.h - 4.0), 13.0, if on { 600 } else { 500 }, ink, Align::Left);
            x += w + 28.0;
        }
        let feel = Feel { response: 0.2, damping: 1.0 };
        let mx = self.anim_from(key ^ 0x4141, mark.0 - r.x, mark.0 - r.x, feel);
        let mw = self.anim_from(key ^ 0x4242, mark.1, mark.1, feel);
        let lit = self.lit();
        self.p.rrect(R::new(r.x + mx, r.bottom() - 2.5, mw, 2.5), 1.2, lit);
        out
    }
    pub fn check(&mut self, cx: f32, cy: f32, on: bool, color: Color) {
        let r = R::new(cx - 9.0, cy - 9.0, 18.0, 18.0);
        if on {
            self.p.rrect(r, 4.0, color);
            let ink = if color.luma() > 0.6 { theme::BLACK } else { theme::WHITE };
            self.p.path(&[(cx - 4.2, cy + 0.2), (cx - 1.2, cy + 3.2), (cx + 4.4, cy - 3.2)], false, None, Some((2.0, ink)));
        } else {
            self.p.stroke(r.inset(0.6), 3.4, 1.2, self.t.text2);
        }
    }
}
