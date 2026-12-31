use crate::anim::smooth;
use crate::config::*;
use crate::gfx::{Align, Painter, R};
use crate::island::{Alert, Ctx, Hit};
use crate::media::{Media, ART};
use crate::plat::os;
use crate::metrics::M;
use crate::sensors::HISTORY;
use crate::theme::{self, Color, Theme};

pub const OPEN_W: f32 = 548.0;
pub const MEDIA_W: f32 = 372.0;
pub const MEDIA_H: f32 = 86.0;
const PAD: f32 = 14.0;
const HEAD: f32 = 56.0;
const STRIP: f32 = 54.0;
const GAP: f32 = 8.0;
const PILL_GAP: f32 = 12.0;
const PILL_PAD: f32 = 13.0;
pub const GAME_H: f32 = 36.0;
const GAME_NAME: f32 = 130.0;

const TABS: [(&str, &str); 4] = [("Resumo", "chart"), ("Jogo", "gamepad"), ("Mídia", "music"), ("Ações", "apps")];

#[derive(Clone, Copy)]
pub struct Look {
    pub top: Color,
    pub bottom: Color,
    pub rim: Color,
    pub inner: Color,
    pub inner_size: f32,
    pub fg: Color,
    pub neon: bool,
}

impl Look {
    pub fn of(cfg: &Config, t: &Theme) -> Look {
        Self::material(cfg.material, cfg.bg_opacity, t)
    }

    pub fn material(kind: u8, opacity: f32, t: &Theme) -> Look {
        let w = theme::WHITE;
        let none = w.alpha(0.0);
        let base = Look {
            top: theme::BLACK,
            bottom: theme::BLACK,
            rim: w.alpha(0.12),
            inner: none,
            inner_size: 0.0,
            fg: w,
            neon: false,
        };
        let look = match kind {
            1 => Look { top: theme::hex(0x2E3035), bottom: theme::hex(0x1A1B1E), rim: w.alpha(0.16), ..base },
            2 => Look {
                top: theme::hex(0x6A7079),
                bottom: theme::hex(0x25282D),
                rim: w.alpha(0.42),
                inner: w.alpha(0.20),
                inner_size: 9.0,
                ..base
            },
            3 => Look {
                top: theme::hex(0x232833).alpha(0.62),
                bottom: theme::hex(0x0C0E13).alpha(0.74),
                rim: w.alpha(0.38),
                inner: w.alpha(0.20),
                inner_size: 15.0,
                ..base
            },
            4 => Look {
                top: w.alpha(0.86),
                bottom: theme::hex(0xDDE3EC).alpha(0.74),
                rim: w.alpha(0.95),
                inner: w.alpha(0.55),
                inner_size: 15.0,
                fg: theme::hex(0x0B0B0D),
                neon: false,
            },
            5 => {
                let a = t.accent;
                let gray = (a.r - a.g).abs().max((a.g - a.b).abs()) < 0.08;
                let a = if gray { theme::CYAN } else { a };
                Look {
                    top: theme::hex(0x0B0B13),
                    bottom: theme::hex(0x050508),
                    rim: a.alpha(0.95),
                    inner: a.alpha(0.30),
                    inner_size: 16.0,
                    fg: w,
                    neon: true,
                }
            }
            6 => Look { top: t.card2.mix(t.card, 0.6), bottom: t.card, rim: t.text.alpha(0.14), fg: t.text, ..base },
            _ => base,
        };
        let o = opacity;
        Look { top: look.top.alpha(look.top.a * o), bottom: look.bottom.alpha(look.bottom.a * o), ..look }
    }
}

pub fn player_size(flip: f32) -> (f32, f32) {
    (lerp(384.0, 76.0, flip), lerp(70.0, 236.0, flip))
}

pub fn music_paint(cfg: &Config, media: &Media) -> Option<Color> {
    match cfg.music_color {
        0 => media.tint.map(theme::hex),
        2 => Some(theme::palette(cfg.music_pick)),
        _ => None,
    }
}

pub fn media_color(cfg: &Config, media: &Media) -> Color {
    let other = if cfg.music_color == 1 { cfg.accent } else { cfg.ev_color[EV_MEDIA] };
    music_paint(cfg, media).unwrap_or_else(|| theme::palette(other))
}

fn shut(dock: u8) -> &'static str {
    match dock {
        EDGE_LEFT => "shut-left",
        EDGE_RIGHT => "shut-right",
        _ => "shut-up",
    }
}

pub fn open_height(cfg: &Config) -> f32 {
    HEAD + body_height(cfg) + PAD
}

fn body_height(cfg: &Config) -> f32 {
    let rows = cfg.island_metrics.len().div_ceil(4).max(1) as f32;
    (rows * (66.0 + GAP) + STRIP).max(202.0)
}

pub fn game_alert_width(gfx: &crate::gfx::Gfx, name: &str, value: &str) -> f32 {
    let name = gfx.text_width(name, 13.0, 600).ceil().min(GAME_NAME);
    2.0 * PILL_PAD + 22.0 + name + 16.0 + gfx.text_width(value, 13.0, 700).ceil() + 4.0
}

fn widths(c: &Ctx, layout: u8) -> Vec<f32> {
    let width = |m: &M| {
        let text = if layout == 1 {
            c.gfx.text_width(m.widest(), 14.0, 700).max(c.gfx.text_width(m.short(), 9.0, 700))
        } else {
            let spare = matches!(m, M::Fps | M::Low1 | M::Low01 | M::Watts | M::CpuW | M::GpuW);
            c.gfx.text_width(m.widest(), 13.0, 600) - if spare { c.gfx.text_width("0", 13.0, 600) * 0.5 } else { 0.0 }
        };
        text.ceil()
    };
    c.cfg.overlay_metrics.iter().map(width).collect()
}

fn lead(c: &Ctx, m: M) -> f32 {
    if c.cfg.siglas {
        c.gfx.text_width(m.mark(), 10.5, 700).ceil() + 4.0
    } else {
        20.0
    }
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

const CELL: f32 = 42.0;

pub fn overlay_size(c: &Ctx, flip: f32) -> (f32, f32) {
    let list = &c.cfg.overlay_metrics;
    let n = list.len().max(1) as f32;
    if list.is_empty() {
        return (210.0, 36.0);
    }
    let layout = c.cfg.layout;
    let flat = match layout {
        0 => {
            let items: f32 = widths(c, 0).into_iter().zip(list).map(|(w, &m)| lead(c, m) + w).sum();
            let gaps = PILL_GAP * (list.len() - 1) as f32;
            ((items + gaps).max(80.0) + 2.0 * PILL_PAD, 36.0)
        }
        1 => (widths(c, 1).iter().map(|w| w + 14.0).sum::<f32>().max(80.0) + 16.0, 52.0),
        2 => return (204.0, n * 23.0 + 20.0),
        _ => return (244.0, n * 23.0 + 20.0 + 86.0),
    };
    let widest = widths(c, layout).into_iter().fold(34.0f32, f32::max);
    let tall = (widest + 22.0, n * CELL + 14.0);
    (lerp(flat.0, tall.0, flip), lerp(flat.1, tall.1, flip))
}

fn clock(secs: f32) -> String {
    let s = secs.max(0.0) as u32;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s % 3600 / 60, s % 60)
    } else {
        format!("{:02}:{:02}", s / 60, s % 60)
    }
}

#[derive(Clone, Copy)]
pub struct ArtSlot {
    pub r: R,
    pub rad: f32,
    pub m: crate::gfx::Matrix3x2,
    pub alpha: f32,
}

pub struct Pen<'a> {
    pub c: &'a Ctx<'a>,
    pub defer_art: bool,
    pub art: Vec<ArtSlot>,
    pub look: Look,
    pub hits: Vec<(R, Hit)>,
    pub mouse: (f32, f32),
    pub held: Option<Hit>,
    pub base: f32,
    pub page: f32,
    pub tab: f32,
    pub spin: f32,
    pub beat: f32,
    pub pop: Option<(Hit, f32, Option<bool>)>,
}

impl Pen<'_> {
    fn over(&self, r: R) -> bool {
        r.has(self.mouse.0, self.mouse.1)
    }

    fn soft(&self) -> Color {
        self.look.fg.alpha(0.62)
    }

    fn tint(&self, m: M, hot: bool) -> Color {
        let fg = self.look.fg;
        if hot {
            return theme::palette(self.c.cfg.ev_color[EV_TEMP]);
        }
        if self.c.theme.color_metrics {
            return m.color();
        }
        let a = self.c.theme.accent;
        if (a.luma() - fg.luma()).abs() < 0.35 || fg.luma() > 0.5 && a.luma() > 0.3 {
            a
        } else {
            fg
        }
    }

    fn event(&self, i: usize) -> Color {
        theme::palette(self.c.cfg.ev_color[i])
    }

    fn enter(&self, p: &mut Painter, i: usize) {
        let k = smooth((self.page * 1.55 - i as f32 * 0.06).clamp(0.0, 1.0));
        p.alpha = self.base * k;
        p.translate(0.0, (1.0 - k) * 12.0);
    }

    fn leave(&self, p: &mut Painter) {
        p.pop();
        p.alpha = self.base;
    }

    fn card(&mut self, p: &mut Painter, r: R, hit: Option<Hit>) -> bool {
        let over = hit.is_some() && self.over(r);
        let held = hit.is_some() && self.held == hit;
        let a = if held { 0.18 } else if over { 0.13 } else { 0.075 };
        p.rrect(r, 13.0, self.look.fg.alpha(a));
        if let Some(h) = hit {
            self.hits.push((r, h));
        }
        over
    }

    fn round(&mut self, p: &mut Painter, r: R, icon: &str, size: f32, hit: Hit, on: bool) -> bool {
        let over = self.over(r);
        let held = self.held == Some(hit);
        let fg = self.look.fg;
        let k = if held { 0.9 } else { 1.0 };
        let rad = r.w.min(r.h) / 2.0 * k;
        let (cx, cy) = (r.cx(), r.cy());
        let pop = self.pop.filter(|v| v.0 == hit).map(|v| (v.1, v.2));
        let mut fill = f32::from(u8::from(on));
        let (mut scale, mut turn) = (1.0, 0.0);
        if let Some((t, switch)) = pop {
            let out = 1.0 - (1.0 - t).powi(3);
            scale = 1.0 + 0.4 * (t * std::f32::consts::PI).sin() * (1.0 - t * 0.4);
            if let Some(now_on) = switch {
                let back = 1.0 + 2.7 * (t - 1.0).powi(3) + 1.7 * (t - 1.0).powi(2);
                fill = if now_on { back.max(0.0) } else { 1.0 - out };
                turn = match hit {
                    Hit::Pin => (1.0 - out) * if now_on { -45.0 } else { 45.0 },
                    Hit::Fix => (t * std::f32::consts::PI * 5.0).sin() * 18.0 * (1.0 - t),
                    _ => 0.0,
                };
            }
        }
        if fill < 1.0 && (over || held) {
            p.circle(cx, cy, rad, fg.alpha(if held { 0.24 } else { 0.16 }));
        }
        if fill > 0.01 {
            p.circle(cx, cy, (rad - 2.5) * fill, fg.alpha(0.94));
        }
        let ink = if fill < 0.6 {
            fg
        } else if fg.luma() > 0.5 {
            theme::BLACK
        } else {
            theme::WHITE
        };
        p.push(cx, cy, scale, turn);
        p.icon(icon, cx, cy, size * k, ink);
        p.pop();
        self.hits.push((r, hit));
        over
    }

    fn slider(&mut self, p: &mut Painter, r: R, v: f32, hit: Hit) {
        let hot = self.over(r) || self.held == Some(hit);
        let h = if hot { 7.0 } else { 5.0 };
        let bar = R::new(r.x, r.cy() - h / 2.0, r.w, h);
        let fg = self.look.fg;
        p.rrect(bar, h / 2.0, fg.alpha(0.18));
        p.rrect(R::new(bar.x, bar.y, (bar.w * v.clamp(0.0, 1.0)).max(h), h), h / 2.0, fg);
        if hot {
            p.circle(bar.x + bar.w * v.clamp(0.0, 1.0), r.cy(), 6.5, fg);
        }
        self.hits.push((r, hit));
    }

    fn tone(&self) -> Color {
        let col = media_color(self.c.cfg, self.c.media);
        if self.look.fg.luma() > 0.5 {
            col
        } else {
            col.mix(theme::BLACK, 0.4)
        }
    }

    fn cover(&mut self, p: &mut Painter, r: R, rad: f32) {
        if self.defer_art {
            self.art.push(ArtSlot { r, rad, m: p.transform(), alpha: p.alpha });
        } else {
            self.paint_cover(p, r, rad);
        }
    }

    pub fn paint_cover(&self, p: &mut Painter, r: R, rad: f32) {
        let col = self.tone();
        let (cx, cy) = (r.cx(), r.cy());
        let disc = self.c.cfg.art_style == 1;
        let rad = if disc { r.w / 2.0 } else { rad };
        let pulse = self.c.cfg.art_style == 2;
        if pulse {
            let grow = 2.0 + self.beat * 7.0;
            p.rrect(r.inset(-grow), rad + grow, col.alpha(0.12 + self.beat * 0.3));
            p.push(cx, cy, 1.0 + self.beat * 0.08, 0.0);
        } else if disc {
            p.push(cx, cy, 1.0, self.spin);
        }
        match &self.c.media.art {
            Some(a) => p.image(r, rad, a, ART),
            None => {
                p.rrect(r, rad, col.alpha(0.24));
                p.icon("music", cx, cy, r.w * 0.5, col);
            }
        }
        if pulse || disc {
            p.pop();
        }
        if disc {
            p.ring(cx, cy, r.w / 2.0 - 0.6, 1.2, self.look.fg.alpha(0.3));
        }
    }

    fn wash(&self, p: &mut Painter, r: R, rad: f32) {
        if music_paint(self.c.cfg, self.c.media).is_some() {
            p.rrect(r, rad, self.tone().alpha(0.13));
        }
    }

    fn progress(&self, p: &mut Painter, r: R) {
        let soft = self.soft();
        let m = self.c.media;
        match m.position() {
            Some((pos, len)) => {
                let bar = R::new(r.x + 36.0, r.cy() - 2.0, r.w - 72.0, 4.0);
                p.rrect(bar, 2.0, self.look.fg.alpha(0.18));
                p.rrect(R::new(bar.x, bar.y, (bar.w * pos / len.max(1.0)).max(4.0), 4.0), 2.0, self.tone());
                p.text(&clock(pos), R::new(r.x, r.y, 36.0, r.h), 9.5, 600, soft, Align::Left);
                p.text(&clock(len), R::new(r.right() - 36.0, r.y, 36.0, r.h), 9.5, 600, soft, Align::Right);
            }
            None => {
                let text = if m.playing { "Tocando agora" } else { "Em pausa" };
                p.text(text, r, 10.0, 600, self.tone(), Align::Left);
            }
        }
    }

    pub fn player(&mut self, p: &mut Painter, w: f32, h: f32, flip: f32) {
        let fg = self.look.fg;
        let soft = self.soft();
        let m = self.c.media;
        let tall = flip > 0.5;
        if !m.has {
            if tall {
                p.icon("music", w / 2.0, h / 2.0, 30.0, soft);
            } else {
                p.icon("music", 34.0, h / 2.0, 30.0, soft);
                p.text("Nada tocando", R::new(64.0, h / 2.0 - 19.0, w - 76.0, 20.0), 13.0, 600, fg, Align::Left);
                p.text("Arraste de lado para voltar aos dados", R::new(64.0, h / 2.0 + 1.0, w - 76.0, 16.0), 10.5, 500, soft, Align::Left);
            }
            return;
        }
        if tall {
            self.cover(p, R::new(w / 2.0 - 26.0, 11.0, 52.0, 52.0), 11.0);
            let play = if m.playing { "pause" } else { "play" };
            for (i, (icon, hit, size)) in [("prev", Hit::Prev, 18.0), (play, Hit::Play, 24.0), ("next", Hit::Next, 18.0)].into_iter().enumerate() {
                self.round(p, R::new(w / 2.0 - 17.0, 72.0 + i as f32 * 36.0, 34.0, 34.0), icon, size, hit, false);
            }
            if let Some((pos, len)) = m.position() {
                let bar = R::new(w / 2.0 - 26.0, h - 30.0, 52.0, 4.0);
                p.text(&clock(pos), R::new(0.0, h - 48.0, w, 14.0), 10.0, 700, fg, Align::Center);
                p.rrect(bar, 2.0, fg.alpha(0.18));
                p.rrect(R::new(bar.x, bar.y, (bar.w * pos / len.max(1.0)).max(4.0), 4.0), 2.0, self.tone());
                p.text(&clock(len), R::new(0.0, h - 24.0, w, 14.0), 9.5, 600, soft, Align::Center);
            }
            return;
        }
        self.cover(p, R::new(11.0, h / 2.0 - 25.0, 50.0, 50.0), 11.0);
        let right = w - 104.0;
        p.text(&m.title, R::new(73.0, 9.0, right - 79.0, 18.0), 13.0, 700, fg, Align::Left);
        let sub = if m.artist.is_empty() { &m.app } else { &m.artist };
        p.text(sub, R::new(73.0, 27.0, right - 79.0, 15.0), 10.5, 500, soft, Align::Left);
        self.controls(p, right, 26.0, 0.85);
        self.progress(p, R::new(73.0, h - 23.0, w - 87.0, 15.0));
    }

    fn media_alert(&mut self, p: &mut Painter, w: f32) {
        let fg = self.look.fg;
        let m = self.c.media;
        self.cover(p, R::new(13.0, 12.0, 62.0, 62.0), 13.0);
        p.text(&m.title, R::new(90.0, 13.0, w - 138.0, 21.0), 14.0, 700, fg, Align::Left);
        let sub = if m.artist.is_empty() { &m.app } else { &m.artist };
        p.text(sub, R::new(90.0, 34.0, w - 138.0, 16.0), 11.0, 500, self.soft(), Align::Left);
        let icon = shut(self.c.cfg.dock);
        self.round(p, R::new(w - 40.0, 12.0, 28.0, 28.0), icon, 18.0, Hit::Close, false);
        self.progress(p, R::new(90.0, 57.0, w - 108.0, 15.0));
    }

    pub fn open(&mut self, p: &mut Painter, w: f32, h: f32, alert: Option<&Alert>) {
        self.header(p, w);
        let body = R::new(PAD, HEAD, w - PAD * 2.0, h - HEAD - PAD);
        match self.c.cfg.tab {
            1 => self.game(p, body),
            2 => self.media(p, body),
            3 => self.actions(p, body),
            _ => self.summary(p, body),
        }
        if let Some(a) = alert {
            let text = if a.value == "♪" { a.title.clone() } else { format!("{}  {}", a.title, a.value) };
            let tw = p.gfx.text_width(&text, 12.0, 600).min(w - 120.0);
            let r = R::new((w - tw - 52.0) / 2.0, h - 48.0, tw + 52.0, 34.0);
            let light = self.look.fg.luma() > 0.5;
            p.rrect(r, 17.0, if light { theme::hex(0x26272B) } else { theme::WHITE });
            p.stroke(r.inset(0.5), 16.5, 1.0, a.color.alpha(0.6));
            p.icon(a.icon, r.x + 20.0, r.cy(), 18.0, a.color);
            p.text(&text, R::new(r.x + 34.0, r.y, tw + 6.0, r.h), 12.0, 600, self.look.fg, Align::Left);
        }
    }

    fn header(&mut self, p: &mut Painter, w: f32) {
        let fg = self.look.fg;
        let cfg = self.c.cfg;
        let mut tip = None;
        let mut bx = w - PAD - 28.0;
        let items = [
            (Hit::App, "window", false, "Abrir o Oásis"),
            (Hit::Fix, if cfg.fixed { "lock" } else { "unlock" }, cfg.fixed, if cfg.fixed { "Soltar posição" } else { "Prender posição" }),
            (Hit::Pin, "pin", cfg.pinned, if cfg.pinned { "Voltar a esconder" } else { "Manter à vista" }),
        ];
        for (hit, icon, on, name) in items {
            if hit == Hit::Pin && cfg.dock == FLOATING {
                continue;
            }
            if self.round(p, R::new(bx, 13.0, 28.0, 28.0), icon, 16.0, hit, on) {
                tip = Some(name);
            }
            bx -= 31.0;
        }

        let tw = 71.0;
        let left = 126.0;
        let bar = R::new(left, 11.0, tw * TABS.len() as f32 + 4.0, 32.0);
        p.rrect(bar, 16.0, fg.alpha(0.09));
        p.rrect(R::new(bar.x + 2.0 + self.tab * tw, bar.y + 2.0, tw, 28.0), 14.0, fg.alpha(0.17));
        for (i, (name, icon)) in TABS.iter().enumerate() {
            let r = R::new(bar.x + 2.0 + i as f32 * tw, bar.y, tw, bar.h);
            let sel = cfg.tab as usize == i;
            let ink = if sel || self.over(r) { fg } else { self.soft() };
            let text = p.gfx.text_width(name, 11.0, 600);
            let x = r.cx() - (text + 19.0) / 2.0;
            p.icon(icon, x + 7.0, r.cy(), 15.0, ink);
            p.text(name, R::new(x + 19.0, r.y, text + 4.0, r.h), 11.0, 600, ink, Align::Left);
            self.hits.push((r, Hit::Tab(i as u8)));
        }

        p.text(&self.c.snap.clock, R::new(PAD + 4.0, 9.0, 104.0, 20.0), 16.0, 700, fg, Align::Left);
        let date = crate::sensors::date();
        p.text(tip.unwrap_or(&date), R::new(PAD + 4.0, 28.0, 106.0, 15.0), 10.5, 600, self.soft(), Align::Left);
    }

    fn summary(&mut self, p: &mut Painter, b: R) {
        let list = &self.c.cfg.island_metrics;
        let cols = 4;
        let rows = list.len().div_ceil(cols).max(1);
        let tw = (b.w - GAP * (cols - 1) as f32) / cols as f32;
        let th = (b.h - STRIP) / rows as f32 - GAP;
        for (i, &m) in list.iter().enumerate() {
            let r = R::new(b.x + (i % cols) as f32 * (tw + GAP), b.y + (i / cols) as f32 * (th + GAP), tw, th);
            self.enter(p, i);
            self.tile(p, r, m);
            self.leave(p);
        }
        if list.is_empty() {
            let r = R::new(b.x, b.y, b.w, th);
            p.text("Escolha o que mostrar aqui em Ilha, no programa", r, 12.0, 500, self.soft(), Align::Center);
        }
        self.enter(p, list.len());
        self.strip(p, R::new(b.x, b.bottom() - STRIP, b.w, STRIP));
        self.leave(p);
    }

    fn tile(&mut self, p: &mut Painter, r: R, m: M) {
        let fg = self.look.fg;
        let v = m.value(self.c.snap);
        let col = self.tint(m, v.hot);
        self.card(p, r, Some(Hit::Metric(m)));
        if self.c.cfg.siglas {
            let mw = p.gfx.text_width(m.mark(), 10.5, 800) + 6.0;
            p.text(m.mark(), R::new(r.x + 11.0, r.y + 8.0, mw, 16.0), 10.5, 800, col, Align::Left);
            p.text(m.detail(), R::new(r.x + 11.0 + mw, r.y + 8.0, r.w - 18.0 - mw, 16.0), 9.5, 600, self.soft(), Align::Left);
        } else {
            p.icon(m.icon(), r.x + 18.0, r.y + 16.0, 16.0, col);
            p.text(m.title(), R::new(r.x + 30.0, r.y + 8.0, r.w - 36.0, 16.0), 10.5, 600, self.soft(), Align::Left);
        }
        p.text(&v.text, R::new(r.x + 11.0, r.y + 25.0, r.w - 18.0, 24.0), 18.0, 700, fg, Align::Left);
        let foot = R::new(r.x + 11.0, r.bottom() - 11.0, r.w - 22.0, 3.0);
        if let Some(k) = v.ratio {
            p.rrect(foot, 1.5, fg.alpha(0.14));
            p.rrect(R::new(foot.x, foot.y, (foot.w * k.clamp(0.0, 1.0)).max(3.0), 3.0), 1.5, col);
        } else if let Some((data, max)) = m.history(self.c.snap) {
            let g = R::new(foot.x, r.bottom() - 18.0, foot.w, 11.0);
            p.curve(g, &data, HISTORY, max, col, 1.4, 0.0);
        }
    }

    fn strip(&mut self, p: &mut Painter, r: R) {
        let fg = self.look.fg;
        let m = self.c.media;
        p.rrect(r, 14.0, fg.alpha(0.075));
        let vol = 128.0;
        let art = R::new(r.x + 7.0, r.y + 7.0, 40.0, 40.0);
        if m.has {
            self.cover(p, art, 9.0);
            let tw = r.w - vol - 56.0 - 118.0;
            p.text(&m.title, R::new(r.x + 56.0, r.y + 9.0, tw, 19.0), 12.5, 600, fg, Align::Left);
            let sub = if m.artist.is_empty() { &m.app } else { &m.artist };
            p.text(sub, R::new(r.x + 56.0, r.y + 27.0, tw, 17.0), 10.5, 500, self.soft(), Align::Left);
            self.controls(p, r.right() - vol - 112.0, r.cy(), 0.9);
        } else {
            p.rrect(art, 9.0, fg.alpha(0.08));
            p.icon("music", art.cx(), art.cy(), 20.0, self.soft());
            p.text("Nada tocando", R::new(r.x + 56.0, r.y, 200.0, r.h), 12.0, 500, self.soft(), Align::Left);
        }
        self.volume(p, R::new(r.right() - vol, r.y, vol - 14.0, r.h));
    }

    fn volume(&mut self, p: &mut Painter, r: R) {
        let m = self.c.media;
        let quiet = m.muted || m.volume <= 0.005;
        let icon = if quiet { "muted" } else if m.volume < 0.45 { "volume-low" } else { "volume" };
        self.round(p, R::new(r.x, r.cy() - 14.0, 28.0, 28.0), icon, 17.0, Hit::Mute, false);
        let level = if m.muted { 0.0 } else { m.volume };
        self.slider(p, R::new(r.x + 35.0, r.cy() - 13.0, r.w - 41.0, 26.0), level, Hit::Volume);
    }

    fn controls(&mut self, p: &mut Painter, x: f32, cy: f32, k: f32) {
        let play = if self.c.media.playing { "pause" } else { "play" };
        let step = 37.0 * k;
        for (i, (icon, hit, size)) in [("prev", Hit::Prev, 18.0), (play, Hit::Play, 24.0), ("next", Hit::Next, 18.0)].into_iter().enumerate() {
            let r = R::new(x + i as f32 * step, cy - 17.0 * k, 34.0 * k, 34.0 * k);
            self.round(p, r, icon, size * k, hit, false);
        }
    }

    fn game(&mut self, p: &mut Painter, b: R) {
        let fg = self.look.fg;
        let soft = self.soft();
        let s = self.c.snap;
        let lit = self.event(EV_GAME);
        if s.fps.active {
            let top = 78.0;
            self.enter(p, 0);
            let r = R::new(b.x, b.y, 168.0, top);
            self.card(p, r, None);
            p.text(&format!("{:.0}", s.fps.fps), R::new(r.x + 14.0, r.y + 8.0, 104.0, 44.0), 38.0, 700, fg, Align::Left);
            p.text("FPS", R::new(r.right() - 48.0, r.y + 24.0, 36.0, 20.0), 12.0, 700, lit, Align::Right);
            p.text(s.fps.process.trim_end_matches(".exe"), R::new(r.x + 14.0, r.y + 53.0, r.w - 26.0, 16.0), 10.5, 600, soft, Align::Left);
            self.leave(p);
            let cells = [
                ("1% low", format!("{:.0}", s.fps.low1)),
                ("0,1% low", format!("{:.0}", s.fps.low01)),
                ("Frametime", format!("{} ms", crate::win::dec(s.fps.frametime, 1))),
                ("Média", format!("{:.0}", s.fps.average)),
            ];
            let cw = (b.w - 168.0 - GAP * 4.0) / 4.0;
            for (i, (name, value)) in cells.iter().enumerate() {
                self.enter(p, i + 1);
                let r = R::new(b.x + 168.0 + GAP + i as f32 * (cw + GAP), b.y, cw, top);
                self.card(p, r, None);
                p.text(value, R::new(r.x, r.y + 16.0, r.w, 26.0), 17.0, 700, fg, Align::Center);
                p.text(name, R::new(r.x, r.y + 44.0, r.w, 16.0), 10.0, 600, soft, Align::Center);
                self.leave(p);
            }
            self.enter(p, 5);
            let g = R::new(b.x, b.y + top + GAP, b.w, b.h - top - GAP);
            self.card(p, g, None);
            let max = s.fps.history.iter().fold(20.0f32, |a, &v| a.max(v)) * 1.1;
            p.text("Tempo de cada quadro", R::new(g.x + 14.0, g.y + 7.0, 200.0, 16.0), 10.0, 600, soft, Align::Left);
            p.text(&format!("pico {:.0} ms", max / 1.1), R::new(g.right() - 134.0, g.y + 7.0, 120.0, 16.0), 10.0, 600, soft, Align::Right);
            p.spark(R::new(g.x + 14.0, g.y + 28.0, g.w - 28.0, g.h - 38.0), &s.fps.history, 160, max, lit);
            self.leave(p);
            return;
        }
        let foot = 48.0;
        let cw = (b.w - GAP) / 2.0;
        for (i, (m, temp)) in [(M::Cpu, M::CpuTemp), (M::Gpu, M::GpuTemp)].into_iter().enumerate() {
            self.enter(p, i);
            let r = R::new(b.x + i as f32 * (cw + GAP), b.y, cw, b.h - foot - GAP);
            self.card(p, r, Some(Hit::Metric(m)));
            let v = m.value(s);
            let col = self.tint(m, v.hot);
            p.icon(m.icon(), r.x + 22.0, r.y + 21.0, 20.0, col);
            p.text(m.title(), R::new(r.x + 38.0, r.y + 11.0, 60.0, 20.0), 12.0, 600, soft, Align::Left);
            let t = temp.value(s).text;
            let text = if t == "—" { v.text } else { format!("{}  ·  {t}", v.text) };
            p.text(&text, R::new(r.x + 90.0, r.y + 11.0, r.w - 104.0, 20.0), 14.0, 700, fg, Align::Right);
            if let Some((data, max)) = m.history(s) {
                p.spark(R::new(r.x + 14.0, r.y + 42.0, r.w - 28.0, r.h - 54.0), &data, HISTORY, max, col);
            }
            self.leave(p);
        }
        self.enter(p, 2);
        let r = R::new(b.x, b.bottom() - foot, b.w, foot);
        p.rrect(r, 13.0, fg.alpha(0.075));
        p.icon("gamepad", r.x + 26.0, r.cy(), 24.0, lit);
        if self.c.extra.fps_on {
            p.text("Medindo. Abra um jogo para ver FPS, 1% low e frametime", R::new(r.x + 48.0, r.y, r.w - 60.0, r.h), 12.0, 500, fg, Align::Left);
        } else {
            p.text(os("O Windows só libera o FPS com permissão de administrador", if wayland_session() { "Sem FPS no jogo? Abra-o pelo XWayland" } else { "O FPS aparece quando um jogo estiver aberto" }), R::new(r.x + 48.0, r.y, r.w - 180.0, r.h), 11.5, 500, soft, Align::Left);
            if cfg!(windows) && !self.c.extra.elevated {
                self.pill(p, R::new(r.right() - 118.0, r.y + 9.0, 108.0, 30.0), "Ativar FPS", Hit::Fps);
            }
        }
        self.leave(p);
    }

    fn pill(&mut self, p: &mut Painter, r: R, label: &str, hit: Hit) {
        let fg = self.look.fg;
        let a = if self.held == Some(hit) { 0.7 } else if self.over(r) { 1.0 } else { 0.9 };
        p.rrect(r, r.h / 2.0, fg.alpha(a));
        let ink = if fg.luma() > 0.5 { theme::BLACK } else { theme::WHITE };
        p.text(label, r, 12.0, 700, ink, Align::Center);
        self.hits.push((r, hit));
    }

    fn media(&mut self, p: &mut Painter, b: R) {
        let fg = self.look.fg;
        let soft = self.soft();
        let m = self.c.media;
        let foot = 46.0;
        let top = R::new(b.x, b.y, b.w, b.h - foot - GAP);
        self.enter(p, 0);
        p.rrect(top, 14.0, fg.alpha(0.075));
        self.wash(p, top, 14.0);
        let side = (top.h - 20.0).min(150.0);
        let art = R::new(top.x + 10.0, top.y + (top.h - side) / 2.0, side, side);
        let x = art.right() + 18.0;
        let w = top.right() - x - 16.0;
        if m.has {
            self.cover(p, art, 12.0);
            let y = top.cy() - 64.0;
            p.text(&m.title, R::new(x, y, w, 24.0), 16.0, 700, fg, Align::Left);
            let sub = match (m.artist.is_empty(), m.app.is_empty()) {
                (true, _) => m.app.clone(),
                (false, true) => m.artist.clone(),
                _ => format!("{}  ·  {}", m.artist, m.app),
            };
            p.text(&sub, R::new(x, y + 24.0, w, 18.0), 11.5, 500, soft, Align::Left);
            match m.position() {
                Some((pos, len)) => {
                    let bar = R::new(x, y + 56.0, w, 4.0);
                    p.rrect(bar, 2.0, fg.alpha(0.18));
                    p.rrect(R::new(x, bar.y, (w * pos / len.max(1.0)).max(4.0), 4.0), 2.0, self.tone());
                    p.text(&clock(pos), R::new(x, y + 63.0, 60.0, 15.0), 10.0, 600, soft, Align::Left);
                    p.text(&clock(len), R::new(x + w - 60.0, y + 63.0, 60.0, 15.0), 10.0, 600, soft, Align::Right);
                }
                None => p.text(if m.playing { "Tocando agora" } else { "Em pausa" }, R::new(x, y + 50.0, w, 16.0), 11.0, 600, soft, Align::Left),
            }
            self.controls(p, x + w / 2.0 - 60.0, y + 106.0, 1.12);
        } else {
            p.rrect(art, 12.0, fg.alpha(0.08));
            p.icon("music", art.cx(), art.cy(), side * 0.42, soft);
            p.text("Nada tocando", R::new(x, top.cy() - 24.0, w, 24.0), 16.0, 700, fg, Align::Left);
            p.text("Música e vídeo do navegador ou de players aparecem aqui", R::new(x, top.cy() + 2.0, w, 18.0), 11.0, 500, soft, Align::Left);
        }
        self.leave(p);
        self.enter(p, 1);
        let r = R::new(b.x, b.bottom() - foot, b.w, foot);
        p.rrect(r, 13.0, fg.alpha(0.075));
        self.volume(p, R::new(r.x + 8.0, r.y, r.w - 68.0, r.h));
        let level = if m.muted { "mudo".to_string() } else { format!("{:02.0}%", m.volume * 100.0) };
        p.text(&level, R::new(r.right() - 58.0, r.y, 44.0, r.h), 12.0, 700, fg, Align::Right);
        self.leave(p);
    }

    fn actions(&mut self, p: &mut Painter, b: R) {
        let fg = self.look.fg;
        let c = self.c;
        let on = |v: bool| if v { "Ligado" } else { "Desligado" };
        let busy = c.extra.cleaning;
        let ram = format!("{:02.0}% em uso", c.snap.ram.load);
        let items: [(Hit, &str, &str, &str, bool); 8] = [
            (Hit::Boost, "rocket", "Liberar memória", if busy { "Liberando…" } else { &ram }, busy),
            (Hit::Capture, "capture", "Capturar tela", os("Recorte do Windows", "Recorte do sistema"), false),
            (Hit::Awake, "awake", "Não suspender", on(c.extra.awake), c.extra.awake),
            (Hit::Mute, "muted", "Sem som", on(c.media.muted), c.media.muted),
            (Hit::Material, "palette", "Material", MATERIALS[c.cfg.material as usize % MATERIALS.len()], false),
            (Hit::Layout, "layers", "Formato solta", LAYOUTS[c.cfg.layout as usize % LAYOUTS.len()], false),
            (Hit::Tasks, "list", "Tarefas", os("Gerenciador", "Monitor do sistema"), false),
            (Hit::Ghost, "ghost", "Atravessar cliques", "Ctrl+Shift+L desfaz", false),
        ];
        let tw = (b.w - GAP * 3.0) / 4.0;
        let th = (b.h - GAP) / 2.0;
        for (i, (hit, icon, name, sub, lit)) in items.into_iter().enumerate() {
            self.enter(p, i);
            let r = R::new(b.x + (i % 4) as f32 * (tw + GAP), b.y + (i / 4) as f32 * (th + GAP), tw, th);
            let over = self.over(r);
            let held = self.held == Some(hit);
            p.push(r.cx(), r.cy(), if held { 0.96 } else { 1.0 }, 0.0);
            let (bg, ink) = if lit {
                (fg.alpha(0.94), if fg.luma() > 0.5 { theme::BLACK } else { theme::WHITE })
            } else {
                (fg.alpha(if over { 0.14 } else { 0.075 }), fg)
            };
            p.rrect(r, 14.0, bg);
            let y = r.cy() - 38.0;
            p.icon(icon, r.cx(), y + 15.0, if over { 29.0 } else { 27.0 }, ink);
            p.text(name, R::new(r.x + 3.0, y + 36.0, r.w - 6.0, 18.0), 11.5, 600, ink, Align::Center);
            p.text(sub, R::new(r.x + 3.0, y + 53.0, r.w - 6.0, 15.0), 9.5, 500, ink.alpha(0.62), Align::Center);
            p.pop();
            self.hits.push((r, hit));
            self.leave(p);
        }
    }

    pub fn alert(&mut self, p: &mut Painter, a: &Alert, w: f32) {
        if a.kind == EV_MEDIA && self.c.media.has {
            return self.media_alert(p, w);
        }
        let fg = self.look.fg;
        if a.kind == EV_GAME {
            let col = if self.c.cfg.game_color { a.color } else { fg };
            let mid = GAME_H / 2.0;
            let vw = p.gfx.text_width(&a.value, 13.0, 700).ceil() + 4.0;
            p.icon(a.icon, PILL_PAD + 8.0, mid, 17.0, col);
            let name = R::new(PILL_PAD + 22.0, mid - 12.0, w - 2.0 * PILL_PAD - 22.0 - vw - 10.0, 24.0);
            p.text(&a.detail, name, 13.0, 600, fg, Align::Left);
            p.text(&a.value, R::new(w - PILL_PAD - vw, mid - 12.0, vw, 24.0), 13.0, 700, col, Align::Right);
            return;
        }
        p.circle(30.0, 29.0, 19.0, a.color.alpha(0.2));
        p.icon(a.icon, 30.0, 29.0, 23.0, a.color);
        let close = a.kind == EV_MEDIA;
        let vw = if close {
            28.0
        } else if a.value.is_empty() {
            0.0
        } else {
            p.gfx.text_width(&a.value, 17.0, 700) + 4.0
        };
        let tw = w - 58.0 - vw - 28.0;
        let lift = if a.progress.is_some() { 4.0 } else { 0.0 };
        if a.detail.is_empty() {
            p.text(&a.title, R::new(58.0, 17.0 - lift, tw, 24.0), 13.5, 600, fg, Align::Left);
        } else {
            p.text(&a.title, R::new(58.0, 10.0 - lift, tw, 20.0), 13.5, 600, fg, Align::Left);
            p.text(&a.detail, R::new(58.0, 29.0 - lift, tw, 18.0), 11.0, 500, self.soft(), Align::Left);
        }
        if close {
            let icon = shut(self.c.cfg.dock);
            self.round(p, R::new(w - 44.0, 15.0, 28.0, 28.0), icon, 18.0, Hit::Close, false);
        } else {
            p.text(&a.value, R::new(w - vw - 22.0, 17.0 - lift, vw, 24.0), 17.0, 700, a.color, Align::Right);
        }
        if let Some(v) = a.progress {
            let bar = R::new(58.0, 46.0, w - 80.0, 4.0);
            p.rrect(bar, 2.0, fg.alpha(0.14));
            p.rrect(R::new(bar.x, bar.y, bar.w * v.clamp(0.0, 1.0), bar.h), 2.0, a.color);
        }
    }

    pub fn overlay(&mut self, p: &mut Painter, w: f32, h: f32, flip: f32) {
        let c = self.c;
        let fg = self.look.fg;
        let gray = self.soft();
        let list = &c.cfg.overlay_metrics;
        let layout = c.cfg.layout;
        if list.is_empty() {
            p.text("Escolha métricas na aba Ilha", R::new(0.0, 0.0, w, h), 11.0, 500, gray, Align::Center);
            return;
        }
        let put = |p: &mut Painter, s: &str, flat: (f32, f32), tall: (f32, f32), size: f32, weight: u16, col: Color| {
            let (x, y) = (lerp(flat.0, tall.0, flip), lerp(flat.1, tall.1, flip));
            let tw = p.gfx.text_width(s, size, weight);
            p.text(s, R::new(x, y - 12.0, tw + 4.0, 24.0), size, weight, col, Align::Left);
        };
        match layout {
            0 => {
                let mid = overlay_size(c, 1.0).0 / 2.0;
                let mut x = PILL_PAD;
                for (i, (&m, vw)) in list.iter().zip(widths(c, 0)).enumerate() {
                    let v = m.value(c.snap);
                    let col = self.tint(m, v.hot);
                    let lead = lead(c, m);
                    let y = 7.0 + i as f32 * CELL;
                    if c.cfg.siglas {
                        let half = p.gfx.text_width(m.mark(), 10.5, 700) / 2.0;
                        put(p, m.mark(), (x, 18.0), (mid - half, y + 11.0), 10.5, 700, col);
                    } else {
                        p.icon(m.icon(), lerp(x + 8.0, mid, flip), lerp(18.0, y + 11.0, flip), lerp(16.0, 18.0, flip), col);
                    }
                    let tw = p.gfx.text_width(&v.text, 13.0, 600);
                    let start = if v.text == "—" { x + lead + (vw - tw) / 2.0 } else { x + lead };
                    put(p, &v.text, (start, 18.0), (mid - tw / 2.0, y + 29.0), 13.0, 600, fg);
                    x += lead + vw + PILL_GAP;
                }
            }
            1 => {
                let mid = overlay_size(c, 1.0).0 / 2.0;
                let mut x = 8.0;
                for (i, (&m, vw)) in list.iter().zip(widths(c, 1)).enumerate() {
                    let v = m.value(c.snap);
                    let col = self.tint(m, v.hot);
                    let center = x + (vw + 14.0) / 2.0;
                    let y = 7.0 + i as f32 * CELL;
                    let half = p.gfx.text_width(m.short(), 9.0, 700) / 2.0;
                    put(p, m.short(), (center - half, 15.0), (mid - half, y + 11.0), 9.0, 700, col.alpha(0.85));
                    let half = p.gfx.text_width(&v.text, 14.0, 700) / 2.0;
                    put(p, &v.text, (center - half, 34.0), (mid - half, y + 28.0), 14.0, 700, fg);
                    x += vw + 14.0;
                }
            }
            _ => {
                let mut y = 10.0;
                for &m in list {
                    let v = m.value(c.snap);
                    let col = self.tint(m, v.hot);
                    if c.cfg.siglas {
                        p.text(m.short(), R::new(14.0, y, 109.0, 22.0), 10.5, 700, col, Align::Left);
                    } else {
                        p.icon(m.icon(), 20.0, y + 10.0, 15.0, col);
                        p.text(m.short(), R::new(33.0, y, 90.0, 20.0), 10.5, 700, gray, Align::Left);
                    }
                    p.text(&v.text, R::new(w - 116.0, y, 102.0, 20.0), 13.0, 700, fg, Align::Right);
                    if let Some(r) = v.ratio {
                        p.rrect(R::new(33.0, y + 20.0, w - 47.0, 2.0), 1.0, fg.alpha(0.12));
                        p.rrect(R::new(33.0, y + 20.0, (w - 47.0) * r.clamp(0.0, 1.0), 2.0), 1.0, col);
                    }
                    y += 23.0;
                }
                if layout == 3 {
                    self.overlay_graph(p, R::new(14.0, y + 8.0, w - 28.0, 52.0));
                }
            }
        }
    }

    fn overlay_graph(&self, p: &mut Painter, g: R) {
        let s = self.c.snap;
        p.rrect(g.inset(-4.0), 10.0, self.look.fg.alpha(0.07));
        let foot = R::new(g.x - 4.0, g.bottom() + 6.0, g.w + 8.0, 16.0);
        if s.fps.active {
            let max = s.fps.history.iter().fold(20.0f32, |a, &b| a.max(b)) * 1.1;
            p.spark(g, &s.fps.history, 160, max, self.event(EV_GAME));
            let text = format!("frametime {} ms  ·  1% {:.0}", crate::win::dec(s.fps.frametime, 1), s.fps.low1);
            p.text(&text, foot, 10.0, 600, self.soft(), Align::Center);
            return;
        }
        for (m, col) in [(M::Cpu, theme::BLUE), (M::Gpu, theme::GREEN)] {
            if let Some((data, max)) = m.history(s) {
                p.spark(g, &data, HISTORY, max, col);
            }
        }
        for (i, (name, col)) in [("CPU", theme::BLUE), ("GPU", theme::GREEN)].into_iter().enumerate() {
            let x = foot.cx() - 44.0 + i as f32 * 52.0;
            p.circle(x, foot.cy(), 3.5, col);
            p.text(name, R::new(x + 8.0, foot.y, 36.0, foot.h), 10.0, 600, self.soft(), Align::Left);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_panel_size_ignores_data() {
        let mut c = Config::default();
        let h = open_height(&c);
        c.tab = 2;
        assert_eq!(open_height(&c), h);
        c.island_metrics = crate::metrics::ALL[..12].to_vec();
        assert!(open_height(&c) > h);
    }

    #[test]
    fn every_icon_used_exists() {
        let mut names: Vec<&str> = crate::metrics::ALL.iter().map(|m| m.icon()).collect();
        names.extend(TABS.iter().map(|t| t.1));
        let sources = [
            include_str!("panel.rs"),
            include_str!("main.rs"),
            include_str!("ui.rs"),
            include_str!("app.rs"),
            include_str!("app/home.rs"),
            include_str!("app/perf.rs"),
            include_str!("app/clean.rs"),
            include_str!("app/programs.rs"),
            include_str!("app/island_page.rs"),
            include_str!("app/settings.rs"),
        ];
        for src in sources {
            for part in src.split(".icon(\"").skip(1) {
                names.extend(part.split('"').next());
            }
        }
        for n in names {
            assert!(n == "palm" || crate::svg::shapes(n).next().is_some(), "icone {n} nao existe");
        }
        for dock in [EDGE_TOP, EDGE_LEFT, EDGE_RIGHT] {
            assert!(crate::svg::shapes(shut(dock)).next().is_some());
        }
    }
}

fn wayland_session() -> bool {
    cfg!(target_os = "linux") && std::env::var_os("WAYLAND_DISPLAY").is_some()
}
