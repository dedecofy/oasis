use std::collections::VecDeque;
use std::time::{Duration, Instant};

use crate::anim::{smooth, Feel, Spring};
use crate::config::*;
use crate::gfx::{Gfx, Painter, Surface, R};
use crate::liquid::{self, Shape, Spread, Style, Warp, Water};
use crate::media::{Cmd, Media, Meter};
use crate::metrics::M;
use crate::panel::{self, ArtSlot, Look, Pen};
use crate::plat::{self, cursor, monitor_at, pick, Item, Mon, Rect, Win};
use crate::sensors::Snapshot;
use crate::theme::{self, Color, Theme};

const ALERT_W: f32 = 350.0;
const ALERT_H: f32 = 58.0;
const OVER: f32 = 30.0;
const CENTER_PULL: f32 = 30.0;
const CENTER_LAND: f32 = 9.0;
const DRAG_START: i32 = 9;
const DRAG_START_BUTTON: i32 = 20;
const SWIPE: f32 = 40.0;
const DRIP: Duration = Duration::from_millis(480);
const POP: Duration = Duration::from_millis(480);

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum View {
    Peek,
    Notch,
    Open,
    Alert,
}

#[derive(Clone)]
pub struct Alert {
    pub kind: usize,
    pub icon: &'static str,
    pub title: String,
    pub detail: String,
    pub value: String,
    pub color: Color,
    pub progress: Option<f32>,
}

pub const NOTICE: usize = 100;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hit {
    Prev,
    Play,
    Next,
    Volume,
    Mute,
    App,
    Close,
    Pin,
    Fix,
    Tab(u8),
    Metric(M),
    Boost,
    Capture,
    Awake,
    Material,
    Layout,
    Tasks,
    Ghost,
    Fps,
}

pub enum Action {
    OpenApp,
    Metric(M),
    Media(Cmd),
    Boost,
    Capture,
    Awake,
    Tasks,
    Elevate,
    Changed,
}

#[derive(Default, Clone)]
pub struct Extra {
    pub awake: bool,
    pub cleaning: bool,
    pub elevated: bool,
    pub fps_on: bool,
    pub off_at: Option<Instant>,
    pub off_min: u32,
}

pub struct Ctx<'a> {
    pub cfg: &'a Config,
    pub theme: &'a Theme,
    pub snap: &'a Snapshot,
    pub media: &'a Media,
    pub gfx: &'a Gfx,
    pub extra: &'a Extra,
}

struct Press {
    sx: i32,
    sy: i32,
    ox: f32,
    oy: f32,
    hit: Option<(Hit, R)>,
    moved: bool,
    swiped: bool,
    grab: Option<(f32, f32)>,
}

fn pushed_edge(r: R, cur: (f32, f32), work: Rect, s: f32, pull: f32) -> Option<u8> {
    let (l, t, rr, b) = (work.left as f32, work.top as f32, work.right as f32, work.bottom as f32);
    let tall = r.h.min(70.0 * s) * pull;
    let wide = r.w.min(170.0 * s) * pull;
    let edges = [
        (EDGE_TOP, (t - r.y) / tall, cur.1 <= t + 1.0),
        (EDGE_BOTTOM, (r.bottom() - b) / tall, cur.1 >= b - 1.0),
        (EDGE_LEFT, (l - r.x) / wide, cur.0 <= l + 1.0),
        (EDGE_RIGHT, (r.right() - rr) / wide, cur.0 >= rr - 2.0),
    ];
    let force = |e: &(u8, f32, bool)| if e.2 { e.1.max(1.0) } else { e.1 };
    edges.iter().filter(|e| force(e) >= 1.0).max_by(|a, b| force(a).total_cmp(&force(b))).map(|e| e.0)
}

fn ease_to_center(v: f32, center: f32, reach: f32) -> f32 {
    let d = v - center;
    let k = (d.abs() / reach).min(1.0);
    center + d * (0.35 + 0.65 * k)
}

fn facing(e: u8, body: R) -> ((f32, f32), (f32, f32)) {
    match e {
        EDGE_LEFT => ((1.0, 0.0), (body.x, body.cy())),
        EDGE_RIGHT => ((-1.0, 0.0), (body.right(), body.cy())),
        _ => ((0.0, 1.0), (body.cx(), body.y)),
    }
}
fn is_side(edge: u8) -> bool {
    matches!(edge, EDGE_LEFT | EDGE_RIGHT)
}

pub struct Island {
    pub win: Win,
    pub surf: Surface,
    x: Spring,
    y: Spring,
    w: Spring,
    h: Spring,
    r: Spring,
    tail: (Spring, Spring),
    flip: Spring,
    still: liquid::Still,
    pub view: View,
    content: Spring,
    tab_s: Spring,
    page: Spring,
    glow: Spring,
    glow_color: Color,
    water: Water,
    hover: bool,
    hover_since: Option<Instant>,
    opened_by_hover: bool,
    last_inside: Instant,
    press: Option<Press>,
    pub dragging: bool,
    from_dock: u8,
    neck_broken: bool,
    droplet: Option<(f32, f32, Instant)>,
    drip_in: bool,
    alert: Option<(Alert, Instant)>,
    queue: VecDeque<Alert>,
    hits: Vec<(R, Hit)>,
    content_at: (f32, f32, f32),
    shown: bool,
    pub dirty: bool,
    last_top: Instant,
    placed: bool,
    mouse_was_down: bool,
    spin: f32,
    beat: f32,
    loud: f32,
    meter: Meter,
    art_at: Instant,
    art: Option<ArtCache>,
    art_step: bool,
    art_full: Instant,
    glow_step: bool,
    spot: (i32, i32, i32, i32),
    pop: Option<(Hit, Instant, Option<bool>)>,
    pub pace: Option<Duration>,
    hue: f32,
    hue_at: Instant,
}

impl Island {
    pub fn new(gfx: &Gfx, win: Win) -> crate::Result<Island> {
        let zero = Spring::new(0.0);
        Ok(Island {
            win,
            surf: Surface::new(gfx, 704, 384)?,
            x: zero,
            y: zero,
            w: Spring::new(10.0),
            h: Spring::new(10.0),
            r: Spring::new(5.0),
            tail: (zero, zero),
            flip: zero,
            still: Default::default(),
            view: View::Peek,
            content: Spring::new(1.0),
            tab_s: zero,
            page: Spring::new(1.0),
            glow: zero,
            glow_color: theme::WHITE,
            water: Water::new(),
            hover: false,
            hover_since: None,
            opened_by_hover: false,
            last_inside: Instant::now(),
            press: None,
            dragging: false,
            from_dock: EDGE_TOP,
            neck_broken: false,
            droplet: None,
            drip_in: true,
            alert: None,
            queue: VecDeque::new(),
            hits: Vec::new(),
            content_at: (0.0, 0.0, 1.0),
            shown: false,
            dirty: true,
            last_top: Instant::now(),
            placed: false,
            mouse_was_down: false,
            spin: 0.0,
            beat: 0.0,
            loud: 0.0,
            meter: Meter::default(),
            art_at: Instant::now(),
            art: None,
            art_step: false,
            art_full: Instant::now(),
            glow_step: false,
            spot: (0, 0, 0, 0),
            pop: None,
            pace: None,
            hue: 0.0,
            hue_at: Instant::now(),
        })
    }

    fn mon(&self, cfg: &Config) -> Mon {
        if self.dragging {
            let (x, y) = cursor();
            monitor_at(x, y)
        } else {
            monitor_at(cfg.float_x, cfg.float_y)
        }
    }

    fn scale(&self, cfg: &Config, mon: &Mon) -> f32 {
        mon.dpi * cfg.island_scale
    }

    fn set_view(&mut self, v: View) {
        if self.view != v {
            self.view = v;
            if v == View::Open {
                self.page.snap(0.0);
                self.page.t = 1.0;
            }
            self.content.snap(0.0);
            self.content.t = 1.0;
            self.opened_by_hover = false;
            self.last_inside = Instant::now();
            self.dirty = true;
        }
    }

    fn rest(cfg: &Config) -> View {
        if cfg.pinned && cfg.dock != FLOATING {
            View::Notch
        } else {
            View::Peek
        }
    }

    pub fn toggle_open(&mut self, c: &mut Config) {
        if self.view == View::Open {
            self.collapse(c);
        } else {
            c.tab = 0;
            self.tab_s.snap(0.0);
            self.set_view(View::Open);
        }
    }

    fn collapse(&mut self, c: &Config) {
        self.drop_media_alerts();
        self.set_view(Self::rest(c));
    }

    fn drop_media_alerts(&mut self) {
        self.queue.retain(|a| a.kind != EV_MEDIA);
        if self.alert.as_ref().is_some_and(|a| a.0.kind == EV_MEDIA) {
            self.alert = None;
        }
        self.dirty = true;
    }

    pub fn clear_alerts(&mut self) {
        self.alert = None;
        self.queue.clear();
        self.dirty = true;
    }

    pub fn push_alert(&mut self, a: Alert, secs: f32, player: bool) {
        if a.kind == EV_MEDIA && player && self.view == View::Notch {
            return;
        }
        let until = Instant::now() + Duration::from_secs_f32(secs);
        match &mut self.alert {
            Some((cur, end)) if cur.kind == a.kind => {
                *cur = a;
                *end = until;
            }
            Some(_) => {
                self.queue.retain(|q| q.kind != a.kind);
                if self.queue.len() < 4 {
                    self.queue.push_back(a);
                }
                return;
            }
            None => self.alert = Some((a, until)),
        }
        if matches!(self.view, View::Peek | View::Notch) && !self.dragging && self.press.is_none() {
            self.set_view(View::Alert);
        }
        self.dirty = true;
    }

    fn touch(&mut self, c: &Config, power: f32) {
        if !c.water {
            return;
        }
        let (mx, my) = cursor();
        let r = self.rect();
        let at = if is_side(c.dock) && !self.dragging {
            (my as f32 - r.y) / r.h
        } else {
            (mx as f32 - r.x) / r.w
        };
        self.water.touch(at.clamp(0.1, 0.9), power);
    }

    fn wants_vertical(&self, c: &Ctx, mon: &Mon) -> bool {
        if !self.dragging {
            is_side(c.cfg.dock)
        } else if is_side(self.from_dock) && !self.neck_broken {
            true
        } else {
            self.neck_broken && self.catching(c, mon).is_some_and(is_side)
        }
    }

    fn size_at(&self, c: &Ctx, flip: f32) -> (f32, f32) {
        match self.view {
            View::Open => (panel::OPEN_W, panel::open_height(c.cfg)),
            View::Alert if c.media.has && self.alert.as_ref().is_some_and(|a| a.0.kind == EV_MEDIA) => (panel::MEDIA_W, panel::MEDIA_H),
            View::Alert if self.game_alert().is_some() => {
                let a = self.game_alert().map_or((0.0, 0.0), |a| (panel::game_alert_width(c.gfx, &a.detail, &a.value), panel::GAME_H));
                a
            }
            View::Alert => (ALERT_W, ALERT_H),
            View::Notch if c.cfg.notch_player && c.cfg.dock != FLOATING => panel::player_size(flip),
            _ if self.view == View::Notch || c.cfg.dock == FLOATING || self.dragging => panel::overlay_size(c, flip),
            _ => {
                let grow = if self.hover { 1.0 } else { 0.0 };
                let rim = if Look::of(c.cfg, c.theme).rim.a >= 0.35 { 4.0 } else { 0.0 };
                (c.cfg.peek_width + grow * 18.0 + rim * 2.0, c.cfg.peek + rim + grow * 7.0)
            }
        }
    }

    fn game_alert(&self) -> Option<&Alert> {
        self.alert.as_ref().map(|a| &a.0).filter(|a| a.kind == EV_GAME)
    }

    fn size(&self, c: &Ctx) -> (f32, f32) {
        self.size_at(c, self.flip.t)
    }

    fn drag_center(&self, w: f32, h: f32, flat: (f32, f32)) -> (f32, f32) {
        let (cx, cy) = cursor();
        match (&self.press, self.from_dock) {
            (Some(p), FLOATING) => {
                let from = p.grab.unwrap_or(flat);
                (cx as f32 - p.ox * w / from.0, cy as f32 - p.oy * h / from.1)
            }
            _ => (cx as f32, cy as f32),
        }
    }

    fn target(&self, c: &Ctx, mon: &Mon) -> [f32; 5] {
        let s = self.scale(c.cfg, mon);
        let (lw, lh) = self.size(c);
        let (w, h) = (lw * s, lh * s);
        let work = mon.work;
        let (l, t, rr, b) = (work.left as f32, work.top as f32, work.right as f32, work.bottom as f32);
        let radius = match self.view {
            View::Open => 30.0 * s,
            View::Alert if self.game_alert().is_none() => 29.0 * s,
            _ => (w.min(h) / 2.0).min(19.0 * s),
        };
        let clampx = |x: f32, w: f32| x.min(rr - w).max(l);
        let clampy = |y: f32, h: f32| y.min(b - h).max(t);

        if self.dragging {
            let flat = panel::overlay_size(c, 0.0);
            let (mut x, mut y) = self.drag_center(w, h, (flat.0 * s, flat.1 * s));
            if self.neck_broken {
                x = ease_to_center(x, (l + rr) / 2.0, CENTER_PULL * s);
                y = ease_to_center(y, (t + b) / 2.0, CENTER_PULL * s);
            }
            let past = y + h / 2.0 - b;
            if past > 0.0 {
                y -= past * 0.8;
            }
            return [x - w / 2.0, y - h / 2.0, w, h, radius];
        }

        if c.cfg.dock == FLOATING {
            let (cx, cy) = (c.cfg.float_x as f32, c.cfg.float_y as f32);
            let (_, ph) = panel::overlay_size(c, 0.0);
            let y = match self.view {
                View::Peek => cy - h / 2.0,
                _ => cy - ph * s / 2.0,
            };
            return [clampx(cx - w / 2.0, w), clampy(y, h), w, h, radius];
        }

        let vertical = is_side(c.cfg.dock);
        let pos = c.cfg.dock_pos;
        if self.view == View::Peek {
            let (along, vis) = (w, h);
            let thick = (vis * 2.0).max(34.0 * s);
            let rad = (vis + 7.0 * s).min(thick / 2.0);
            return if vertical {
                let ay = (t + pos * (b - t) - along / 2.0).min(b - along - 8.0).max(t + 8.0);
                let x = if c.cfg.dock == EDGE_LEFT { l - (thick - vis) } else { rr - vis };
                [x, ay, thick, along, rad]
            } else {
                let ax = (l + pos * (rr - l) - along / 2.0).min(rr - along - 8.0).max(l + 8.0);
                [ax, t - (thick - vis), along, thick, rad]
            };
        }
        let over = OVER * s;
        let clampx = |x: f32, w: f32| clampx(x, w).min(rr - w - 4.0).max(l + 4.0);
        let clampy = |y: f32, h: f32| clampy(y, h).min(b - h - 4.0).max(t + 4.0);
        match c.cfg.dock {
            EDGE_LEFT => [l - over, clampy(t + pos * (b - t) - h / 2.0, h), w + over, h, radius],
            EDGE_RIGHT => [rr - w, clampy(t + pos * (b - t) - h / 2.0, h), w + over, h, radius],
            _ => [clampx(l + pos * (rr - l) - w / 2.0, w), t - over, w, h + over, radius],
        }
    }

    fn rect(&self) -> R {
        R::new(self.x.x, self.y.x, self.w.x.max(2.0), self.h.x.max(2.0))
    }

    fn catching(&self, c: &Ctx, mon: &Mon) -> Option<u8> {
        let (cx, cy) = cursor();
        let s = self.scale(c.cfg, mon);
        let (w, h) = panel::overlay_size(c, 0.0);
        let (w, h) = (w * s, h * s);
        let (x, y) = self.drag_center(w, h, (w, h));
        let r = R::new(x - w / 2.0, y - h / 2.0, w, h);
        pushed_edge(r, (cx as f32, cy as f32), mon.work, s, c.cfg.edge_pull)
    }

    pub fn mouse_down(&mut self, c: &Ctx) -> Option<Action> {
        let (sx, sy) = cursor();
        let r = self.rect();
        let hit = self.hits.iter().rev().find(|(b, _)| b.has(sx as f32, sy as f32)).map(|h| (h.1, h.0));
        self.press = Some(Press { sx, sy, ox: sx as f32 - r.cx(), oy: sy as f32 - r.cy(), hit, moved: false, swiped: false, grab: None });
        plat::capture(self.win);
        self.dirty = true;
        if hit.is_none() {
            self.touch(c.cfg, -170.0);
        }
        self.slide()
    }

    fn slide(&self) -> Option<Action> {
        let (hit, r) = self.press.as_ref()?.hit?;
        (hit == Hit::Volume).then(|| {
            let x = cursor().0 as f32;
            Action::Media(Cmd::Volume(((x - r.x) / r.w.max(1.0)).clamp(0.0, 1.0)))
        })
    }

    pub fn mouse_move(&mut self, c: &mut Config) -> Option<Action> {
        self.dirty = true;
        let (view, dragging, swipe) = (self.view, self.dragging, SWIPE * self.content_at.2.max(1.0));
        let p = self.press.as_mut()?;
        if p.hit.is_some_and(|h| h.0 == Hit::Volume) {
            return self.slide();
        }
        let start = if p.hit.is_some() { DRAG_START_BUTTON } else { DRAG_START };
        let (x, y) = cursor();
        let (dx, dy) = (x - p.sx, y - p.sy);
        p.moved |= dx.abs() > start || dy.abs() > start;
        if dragging || p.swiped || !p.moved {
            return None;
        }
        if view == View::Notch && c.dock != FLOATING {
            let (along, across) = if is_side(c.dock) { (dy, dx) } else { (dx, dy) };
            if along.abs() > across.abs() {
                if along.abs() as f32 > swipe {
                    p.swiped = true;
                    c.notch_player = !c.notch_player;
                    self.content.snap(0.0);
                    self.content.t = 1.0;
                    self.last_inside = Instant::now();
                    return Some(Action::Changed);
                }
                return None;
            }
        }
        if !c.fixed {
            self.dragging = true;
            self.from_dock = c.dock;
            self.neck_broken = c.dock == FLOATING;
            if self.view == View::Open {
                let r = self.rect();
                if let Some(p) = &mut self.press {
                    p.grab = Some((r.w, r.h));
                }
                self.collapse(c);
            } else {
                self.drop_media_alerts();
            }
            self.set_view(View::Peek);
            self.alert = None;
            let r = self.rect();
            self.tail.0.snap(r.cx());
            self.tail.1.snap(r.cy());
        }
        None
    }

    pub fn mouse_up(&mut self, c: &Ctx, cfg: &mut Config) -> Option<Action> {
        let goal = self.dragging.then(|| {
            let (x, y) = cursor();
            let mon = monitor_at(x, y);
            (self.target(c, &mon), self.catching(c, &mon))
        });
        let press = self.press.take()?;
        plat::release_capture();
        self.dirty = true;
        if let Some((goal, edge)) = goal {
            self.drop_here(cfg, goal, edge);
            return Some(Action::Changed);
        }
        if press.swiped || press.moved && press.hit.is_none() {
            return None;
        }
        let Some((hit, area)) = press.hit else {
            self.touch(c.cfg, 300.0);
            match self.view {
                View::Open if c.cfg.dock != FLOATING && c.cfg.two_step => {
                    self.drop_media_alerts();
                    self.set_view(View::Notch);
                }
                View::Open => self.collapse(c.cfg),
                View::Peek if c.cfg.dock != FLOATING && c.cfg.two_step => self.set_view(View::Notch),
                _ => {
                    let player = self.view == View::Notch && c.cfg.notch_player;
                    if self.alert.take().is_some_and(|a| a.0.kind == EV_MEDIA) || player {
                        self.go_tab(cfg, 2);
                    } else {
                        cfg.tab = 0;
                    }
                    self.tab_s.snap(cfg.tab as f32);
                    self.set_view(View::Open);
                }
            }
            return Some(Action::Changed);
        };
        let (x, y) = cursor();
        if !area.has(x as f32, y as f32) {
            return None;
        }
        match hit {
            Hit::Prev => Some(Action::Media(Cmd::Prev)),
            Hit::Play => Some(Action::Media(Cmd::PlayPause)),
            Hit::Next => Some(Action::Media(Cmd::Next)),
            Hit::Mute => Some(Action::Media(Cmd::Mute)),
            Hit::Volume => None,
            Hit::App => {
                self.pop = Some((hit, Instant::now(), None));
                Some(Action::OpenApp)
            }
            Hit::Metric(m) => Some(Action::Metric(m)),
            Hit::Boost => Some(Action::Boost),
            Hit::Capture => {
                self.collapse(c.cfg);
                Some(Action::Capture)
            }
            Hit::Awake => Some(Action::Awake),
            Hit::Tasks => Some(Action::Tasks),
            Hit::Fps => Some(Action::Elevate),
            Hit::Close => {
                self.collapse(c.cfg);
                None
            }
            other => {
                match other {
                    Hit::Tab(t) => self.go_tab(cfg, t),
                    Hit::Pin => {
                        cfg.pinned = !cfg.pinned;
                        self.pop = Some((hit, Instant::now(), Some(cfg.pinned)));
                    }
                    Hit::Fix => {
                        cfg.fixed = !cfg.fixed;
                        self.pop = Some((hit, Instant::now(), Some(cfg.fixed)));
                    }
                    Hit::Material => cfg.material = (cfg.material + 1) % MATERIALS.len() as u8,
                    Hit::Layout => cfg.layout = (cfg.layout + 1) % LAYOUTS.len() as u8,
                    Hit::Ghost => {
                        cfg.locked = true;
                        self.collapse(c.cfg);
                    }
                    _ => {}
                }
                Some(Action::Changed)
            }
        }
    }

    fn go_tab(&mut self, cfg: &mut Config, tab: u8) {
        if cfg.tab != tab {
            cfg.tab = tab;
            self.page.snap(0.0);
            self.page.t = 1.0;
        }
    }

    pub fn capture_lost(&mut self) {
        self.press = None;
        self.dragging = false;
        self.dirty = true;
    }

    fn drop_here(&mut self, cfg: &mut Config, goal: [f32; 5], edge: Option<u8>) {
        let (cx, cy) = cursor();
        let mon = monitor_at(cx, cy);
        let r = R::new(goal[0], goal[1], goal[2], goal[3]);
        let w = mon.work;
        self.dragging = false;
        let back = (self.from_dock != FLOATING && !self.neck_broken).then_some(self.from_dock);
        if back.is_none() && edge == Some(EDGE_BOTTOM) {
            if cfg.water {
                self.water.touch(0.5, 420.0);
            }
        } else if let Some(e) = back.or(edge) {
            cfg.float_x = r.cx() as i32;
            cfg.float_y = r.cy() as i32;
            cfg.dock = e;
            cfg.dock_pos = if e == EDGE_LEFT || e == EDGE_RIGHT {
                ((r.cy() - w.top as f32) / (w.bottom - w.top).max(1) as f32).clamp(0.0, 1.0)
            } else {
                ((r.cx() - w.left as f32) / (w.right - w.left).max(1) as f32).clamp(0.0, 1.0)
            };
            if (cfg.dock_pos - 0.5).abs() < 0.015 {
                cfg.dock_pos = 0.5;
            }
            if cfg.water {
                self.water.touch(0.5, 520.0);
            }
        } else {
            let land = |v: f32, mid: f32| if (v - mid).abs() < CENTER_LAND * mon.dpi { mid } else { v };
            let x = r.x.min(w.right as f32 - r.w).max(w.left as f32) + r.w / 2.0;
            let y = r.y.min(w.bottom as f32 - r.h).max(w.top as f32) + r.h / 2.0;
            cfg.dock = FLOATING;
            cfg.float_x = land(x, (w.left + w.right) as f32 / 2.0) as i32;
            cfg.float_y = land(y, (w.top + w.bottom) as f32 / 2.0) as i32;
        }
        self.dirty = true;
    }

    pub fn menu(&mut self, c: &Ctx, cfg: &mut Config) -> Option<Action> {
        let list = |first: usize, names: &[&'static str], now: u8| {
            names.iter().enumerate().map(|(i, name)| pick(first + i, name, now as usize == i)).collect::<Vec<_>>()
        };
        let items = [
            pick(1, "Abrir o Oásis", false),
            Item::Line,
            pick(5, "Notch sempre à vista", cfg.pinned),
            pick(6, "Prender posição", cfg.fixed),
            pick(2, "Cliques atravessam\tCtrl+Shift+L", cfg.locked),
            Item::Sub { text: "Material", items: list(30, &MATERIALS, cfg.material) },
            Item::Sub { text: "Formato da overlay", items: list(10, &LAYOUTS, cfg.layout) },
            Item::Line,
            pick(3, "Levar para o topo", cfg.dock == EDGE_TOP),
            pick(4, "Ocultar a ilha\tCtrl+Shift+G", false),
        ];
        let leave = [Item::Line, pick(9, "Sair do Oásis", false)];
        let items: Vec<Item> = items.into_iter().chain(leave.into_iter().filter(|_| !plat::has_tray())).collect();
        let id = plat::menu(c.gfx, self.win, &items);
        self.dirty = true;
        match id {
            1 => return Some(Action::OpenApp),
            2 => cfg.locked = !cfg.locked,
            3 => {
                cfg.dock = EDGE_TOP;
                cfg.dock_pos = 0.5;
            }
            4 => cfg.island_on = false,
            5 => cfg.pinned = !cfg.pinned,
            6 => cfg.fixed = !cfg.fixed,
            9 => crate::quit(),
            10..=13 => cfg.layout = (id - 10) as u8,
            30..=36 => cfg.material = (id - 30) as u8,
            _ => return None,
        }
        Some(Action::Changed)
    }

    pub fn tick(&mut self, c: &Ctx, dt: f32) -> bool {
        let now = Instant::now();
        self.pace = None;
        if !c.cfg.island_on {
            self.show(false);
            return false;
        }

        if let Some((_, until)) = &self.alert {
            if now > *until {
                self.alert = self.queue.pop_front().map(|a| (a, now + Duration::from_secs_f32(c.cfg.ev_secs)));
                if self.view == View::Alert {
                    if self.alert.is_none() {
                        self.set_view(Self::rest(c.cfg));
                    } else {
                        self.content.snap(0.0);
                        self.content.t = 1.0;
                    }
                }
                self.dirty = true;
            }
        }
        if self.view == View::Peek && !self.dragging && Self::rest(c.cfg) == View::Notch {
            self.set_view(View::Notch);
        }
        if self.view == View::Notch && c.cfg.dock == FLOATING {
            self.set_view(View::Peek);
        }

        let (mx, my) = cursor();
        let inside = self.rect().inset(-6.0).has(mx as f32, my as f32);
        if inside != self.hover {
            self.hover = inside;
            self.hover_since = inside.then_some(now);
            self.dirty = true;
            if inside && self.press.is_none() && !c.cfg.locked {
                self.touch(c.cfg, 90.0);
            }
        }
        if inside {
            self.last_inside = now;
            if let Some((_, until)) = &mut self.alert {
                if self.view == View::Alert {
                    *until = (*until).max(now + Duration::from_millis(900));
                }
            }
        }
        if self.view == View::Peek
            && inside
            && c.cfg.hover_open
            && self.press.is_none()
            && self.hover_since.is_some_and(|t| now - t > Duration::from_millis(140))
        {
            let stage = if c.cfg.two_step && c.cfg.dock != FLOATING { View::Notch } else { View::Open };
            self.set_view(stage);
            self.opened_by_hover = true;
        }
        let down = plat::left_down();
        let clicked_outside = down && !self.mouse_was_down && !inside && self.press.is_none();
        self.mouse_was_down = down;
        let temporary = self.view == View::Open || (self.view == View::Notch && !c.cfg.pinned);
        if temporary && !inside && self.press.is_none() {
            let timeout = if self.opened_by_hover { 0.6 } else { c.cfg.auto_close };
            if clicked_outside {
                self.collapse(c.cfg);
            } else if timeout > 0.0 && (now - self.last_inside).as_secs_f32() > timeout {
                self.set_view(Self::rest(c.cfg));
            }
        }
        if clicked_outside && self.view == View::Alert && self.alert.as_ref().is_some_and(|a| a.0.kind == EV_MEDIA) {
            self.collapse(c.cfg);
        }

        if !self.dragging && crate::fps::capture_overlay() {
            self.show(false);
            return false;
        }

        let hidden = c.cfg.hide_fullscreen
            && !self.dragging
            && matches!(self.view, View::Peek | View::Notch)
            && crate::fps::foreground_fullscreen().is_some();
        if hidden {
            self.show(false);
            return false;
        }

        let mon = self.mon(c.cfg);
        let s = self.scale(c.cfg, &mon);
        self.flip.t = if self.wants_vertical(c, &mon) { 1.0 } else { 0.0 };
        let t = self.target(c, &mon);
        if !self.placed {
            self.placed = true;
            self.flip.snap(self.flip.t);
            for (s, v) in [&mut self.x, &mut self.y, &mut self.w, &mut self.h, &mut self.r].into_iter().zip(t) {
                s.snap(v);
            }
        }
        let (speed, bounce) = (c.cfg.speed, c.cfg.bounce);
        let lead = Feel { response: 0.26 / speed, damping: 1.0 - bounce * 0.42 };
        let drip = Feel { response: 0.33 / speed, damping: 1.0 - bounce * 0.62 };
        let vertical = is_side(c.cfg.dock) && !self.dragging;
        let (feel_w, feel_h) = if vertical { (drip, lead) } else { (lead, drip) };
        let hold = Feel { response: 0.10, damping: 0.86 };
        let (feel_x, feel_y) = if self.dragging { (hold, hold) } else { (feel_w, feel_h) };
        for (spring, v) in [&mut self.x, &mut self.y, &mut self.w, &mut self.h, &mut self.r].into_iter().zip(t) {
            spring.t = v;
        }
        let before = (self.x.v, self.y.v, self.w.v, self.h.v);
        let mut moving = false;
        moving |= self.x.step(dt, feel_x);
        moving |= self.y.step(dt, feel_y);
        moving |= self.w.step(dt, feel_w);
        moving |= self.h.step(dt, feel_h);
        moving |= self.r.step(dt, lead);
        moving |= self.flip.step(dt, Feel { response: 0.30 / speed, damping: 0.95 });
        moving |= self.content.step(dt, Feel { response: 0.24 / speed, damping: 1.0 });
        moving |= self.page.step(dt, Feel { response: 0.30 / speed, damping: 1.0 });
        self.tab_s.t = c.cfg.tab as f32;
        moving |= self.tab_s.step(dt, Feel { response: 0.24 / speed, damping: 0.78 });
        if self.dragging {
            self.tail.0.t = self.x.x + self.w.x / 2.0;
            self.tail.1.t = self.y.x + self.h.x / 2.0;
            let lag = Feel { response: 0.24, damping: 0.9 };
            self.tail.0.step(dt, lag);
            self.tail.1.step(dt, lag);
        }

        if c.cfg.water {
            let (push, skew) = if self.dragging || c.cfg.dock == FLOATING {
                (-(self.y.v - before.1) * 0.05, -(self.x.v - before.0) * 0.05)
            } else if vertical {
                (-(self.w.v - before.2) * 0.12, 0.0)
            } else {
                (-(self.h.v - before.3) * 0.12, 0.0)
            };
            let cap = 90.0 * s;
            self.water.slosh(push.clamp(-cap, cap), skew.clamp(-cap, cap));
            moving |= self.water.step(dt);
        }

        let catching = self.dragging && self.catching(c, &mon).is_some_and(|e| e != EDGE_BOTTOM);
        let (glow_to, color) = match (&self.alert, self.view) {
            (Some((a, _)), _) if a.kind == EV_MEDIA => (1.0, Some(panel::media_color(c.cfg, c.media))),
            (Some((a, _)), _) if a.kind == EV_GAME && !c.cfg.game_color => (0.0, None),
            (Some((a, _)), _) => (1.0, Some(a.color)),
            _ if catching => (0.9, Some(c.theme.accent)),
            _ if self.hover && self.view == View::Peek => (0.35, Some(c.theme.accent)),
            _ if c.cfg.game_color && c.snap.fps.in_game && self.view != View::Peek => (0.55, Some(theme::palette(c.cfg.ev_color[EV_GAME]))),
            _ => (0.0, None),
        };
        if let Some(col) = color {
            self.glow_color = col;
        }
        self.glow.t = f32::max(glow_to, steady_glow(c.cfg));
        moving |= self.glow.step(dt, Feel { response: 0.4, damping: 1.0 });
        if !self.drip_in && self.droplet.is_some_and(|d| d.2.elapsed() > DRIP * 7 / 10) {
            self.drip_in = true;
            if c.cfg.water {
                self.water.touch(0.5, -300.0);
            }
        }
        if self.droplet.is_some_and(|d| d.2.elapsed() > DRIP) {
            self.droplet = None;
            self.dirty = true;
        }
        moving |= self.droplet.is_some() || self.dragging;
        if self.pop.is_some_and(|p| p.1.elapsed() < POP) {
            moving = true;
        } else if self.pop.take().is_some() {
            self.dirty = true;
        }

        self.show(true);
        self.animate_art(c, now);
        self.animate_glow(c, now);
        let art = std::mem::take(&mut self.art_step);
        let shine = std::mem::take(&mut self.glow_step);
        let mut full = moving || self.dirty;
        if !full && (art || shine) {
            full = (art && !self.redraw_art(c)) || (!self.recolor(c) && shine);
            if !full {
                let (x, y, w, h) = self.spot;
                self.surf.present(self.win, x, y, w, h, c.cfg.opacity);
            }
        }
        if full {
            self.dirty = false;
            let (x, y, w, h) = self.draw(c, &mon);
            self.spot = (x, y, w, h);
            self.surf.present(self.win, x, y, w, h, c.cfg.opacity);
        }
        if now - self.last_top > Duration::from_millis(1500) {
            self.last_top = now;
            plat::keep_on_top(self.win);
        }
        moving
    }

    fn animate_glow(&mut self, c: &Ctx, now: Instant) {
        let lit = self.glow.x > 0.01 || Look::of(c.cfg, c.theme).neon;
        if !matches!(c.cfg.glow_mode, 2 | 4) || !lit || c.cfg.glow <= 0.0 {
            self.hue_at = now;
            return;
        }
        let pace = Duration::from_millis(33);
        self.pace = Some(self.pace.map_or(pace, |p| p.min(pace)));
        let gone = now - self.hue_at;
        if gone + Duration::from_millis(3) < pace {
            return;
        }
        self.hue_at = now;
        self.hue += gone.as_secs_f32().min(0.1);
        self.glow_step = true;
    }

    fn glow_paint(&self, c: &Ctx, look: &Look) -> (Color, Spread) {
        let base = if look.neon && self.alert.is_none() { look.rim } else { self.glow_color };
        let (first, second) = (theme::palette(c.cfg.glow_a), theme::palette(c.cfg.glow_b));
        match c.cfg.glow_mode {
            1 => (first, Spread::One),
            2 => {
                let k = ((self.hue / 2.4 * std::f32::consts::TAU).sin() * 1.6).clamp(-1.0, 1.0) * 0.5 + 0.5;
                (first.mix(second, k), Spread::One)
            }
            3 => (first, Spread::Two(second)),
            4 => (base, Spread::Rainbow(self.hue / 3.5)),
            _ => (base, Spread::One),
        }
    }

    fn recolor(&mut self, c: &Ctx) -> bool {
        if !matches!(c.cfg.glow_mode, 2 | 4) {
            return false;
        }
        let (color, spread) = self.glow_paint(c, &Look::of(c.cfg, c.theme));
        self.still.recolor(self.surf.pixels(), color, spread)
    }

    fn animate_art(&mut self, c: &Ctx, now: Instant) {
        let visible = match self.view {
            View::Alert => self.alert.as_ref().is_some_and(|a| a.0.kind == EV_MEDIA),
            View::Notch => c.cfg.notch_player,
            View::Open => matches!(c.cfg.tab, 0 | 2),
            View::Peek => false,
        };
        if !visible || !c.media.has || !c.media.playing {
            self.beat = 0.0;
            return;
        }
        let pace = Duration::from_millis(if c.cfg.art_style == 0 { 250 } else { 33 });
        self.pace = Some(pace);
        let gone = now - self.art_at;
        if gone + Duration::from_millis(4) < pace {
            return;
        }
        self.art_at = now;
        match c.cfg.art_style {
            1 => self.spin = (self.spin + gone.as_secs_f32().min(0.1) * 60.0) % 360.0,
            2 => {
                let peak = self.meter.peak();
                self.loud += (peak - self.loud) * 0.06;
                let hit = ((peak - self.loud * 0.85) * 3.0).clamp(0.0, 1.0);
                self.beat = hit.max(self.beat * 0.78);
            }
            _ => {}
        }
        if c.cfg.art_style == 0 || now - self.art_full >= Duration::from_millis(250) {
            self.art_full = now;
            self.dirty = true;
        } else {
            self.art_step = true;
        }
    }

    fn redraw_art(&mut self, c: &Ctx) -> bool {
        let Some(cache) = self.art.take() else { return false };
        let stride = self.surf.w as usize;
        let px = self.surf.pixels();
        for (x, y, w, keep) in &cache.under {
            for (i, row) in keep.chunks_exact(*w).enumerate() {
                let at = (y + i) * stride + x;
                px[at..at + w].copy_from_slice(row);
            }
        }
        let pen = Pen {
            c,
            defer_art: false,
            art: Vec::new(),
            look: Look::of(c.cfg, c.theme),
            hits: Vec::new(),
            mouse: (-1.0, -1.0),
            held: None,
            base: 1.0,
            page: 1.0,
            tab: 0.0,
            spin: self.spin,
            beat: self.beat,
            pop: None,
        };
        paint_covers(&mut self.surf, c.gfx, &cache, &pen);
        self.art = Some(cache);
        true
    }

    fn show(&mut self, on: bool) {
        if on != self.shown {
            self.shown = on;
            if on {
                plat::show_quiet(self.win);
            } else {
                plat::hide(self.win);
            }
            self.dirty = on;
        }
    }

    pub fn set_locked(&self, locked: bool) {
        plat::click_through(self.win, locked);
    }

    pub fn settle(&mut self, c: &Ctx) {
        let mon = self.mon(c.cfg);
        self.flip.snap(if is_side(c.cfg.dock) { 1.0 } else { 0.0 });
        let t = self.target(c, &mon);
        for (s, v) in [&mut self.x, &mut self.y, &mut self.w, &mut self.h, &mut self.r].into_iter().zip(t) {
            s.snap(v);
        }
        self.placed = true;
        self.content.snap(1.0);
        self.page.snap(1.0);
        self.tab_s.snap(c.cfg.tab as f32);
        self.water = Water::new();
        let glow: f32 = if self.alert.as_ref().is_some_and(|a| a.0.kind != EV_GAME || c.cfg.game_color) { 1.0 } else { 0.0 };
        self.glow.snap(glow.max(steady_glow(c.cfg)));
        if let Some((a, _)) = &self.alert {
            self.glow_color = if a.kind == EV_MEDIA { panel::media_color(c.cfg, c.media) } else { a.color };
        }
    }

    pub fn pose_wave(&mut self, power: f32, frames: u32) {
        self.water.touch(0.5, power);
        for _ in 0..frames {
            self.water.step(1.0 / 160.0);
        }
    }

    pub fn pose_flip(&mut self, c: &Ctx, k: f32) {
        self.flip.x = k;
        let s = self.scale(c.cfg, &self.mon(c.cfg));
        let (cx, cy) = (self.rect().cx(), self.rect().cy());
        let (w, h) = self.size_at(c, k);
        self.w.snap(w * s);
        self.h.snap(h * s);
        self.x.snap(cx - w * s / 2.0);
        self.y.snap(cy - h * s / 2.0);
    }

    pub fn pose_drag(&mut self, c: &Ctx, dx: f32, dy: f32) {
        let (cx, cy) = (self.rect().cx(), self.rect().cy());
        self.from_dock = EDGE_TOP;
        self.neck_broken = false;
        self.dragging = true;
        let s = self.scale(c.cfg, &self.mon(c.cfg));
        let (w, h) = self.size(c);
        self.w.snap(w * s);
        self.h.snap(h * s);
        self.r.snap(h * s / 2.0);
        self.x.snap(cx - w * s / 2.0 + dx);
        self.y.snap(cy - h * s / 2.0 + dy);
        self.tail.0.snap(cx);
        self.tail.1.snap(cy + dy * 0.5);
    }

    pub fn pose_drip(&mut self, age: f32) {
        if let Some(d) = &mut self.droplet {
            d.2 = Instant::now() - Duration::from_secs_f32(age);
        }
    }

    pub fn end_pose(&mut self) {
        self.dragging = false;
        self.droplet = None;
    }

    pub fn render_now(&mut self, c: &Ctx) -> (i32, i32, i32, i32) {
        let mon = self.mon(c.cfg);
        self.draw(c, &mon)
    }

    fn draw(&mut self, c: &Ctx, mon: &Mon) -> (i32, i32, i32, i32) {
        let cfg = c.cfg;
        let s = self.scale(cfg, mon);
        let cur = self.rect();
        let work = mon.work;
        let docked = cfg.dock != FLOATING && !self.dragging;
        let vertical = docked && is_side(cfg.dock);

        let mut shapes: Vec<Shape> = Vec::with_capacity(6);
        shapes.push(Shape::Round { x: cur.x, y: cur.y, w: cur.w, h: cur.h, r: self.r.x });
        let edge_shape = |e: u8| match e {
            EDGE_LEFT => Shape::Edge { nx: 1.0, ny: 0.0, c: -(work.left as f32) + 1.0 },
            EDGE_RIGHT => Shape::Edge { nx: -1.0, ny: 0.0, c: work.right as f32 + 1.0 },
            _ => Shape::Edge { nx: 0.0, ny: 1.0, c: -(work.top as f32) + 1.0 },
        };
        let mut blend = 1.0;
        if docked {
            let vis = match cfg.dock {
                EDGE_LEFT => cur.right() - work.left as f32,
                EDGE_RIGHT => work.right as f32 - cur.x,
                _ => cur.bottom() - work.top as f32,
            };
            shapes.push(edge_shape(cfg.dock));
            blend = (vis * 1.3).clamp(4.0, 24.0 * s);
        }

        let mut neck_anchor = None;
        if self.dragging {
            let small = cur.w.min(cur.h) / 2.0;
            let tied = self.from_dock != FLOATING && !self.neck_broken;
            let dripping = self.droplet.is_some();
            if cfg.water && !tied && !dripping {
                let (tx, ty) = (self.tail.0.x, self.tail.1.x);
                let (dx, dy) = (tx - cur.cx(), ty - cur.cy());
                let far = (dx * dx + dy * dy).sqrt();
                if far > 4.0 {
                    let (nx, ny) = (dx / far, dy / far);
                    let ex = (nx.abs() * cur.w / 2.0).min(cur.w / 2.0 - small) * nx.signum();
                    let ey = (ny.abs() * cur.h / 2.0).min(cur.h / 2.0 - small) * ny.signum();
                    let reach = far.min(72.0 * s);
                    for (k, size) in [(0.55, 0.74), (1.0, 0.46)] {
                        let r = small * size * (1.0 - 0.25 * (reach / (72.0 * s)));
                        let d = small * 0.35 + reach * k;
                        shapes.push(Shape::Circle { x: cur.cx() + ex + nx * d, y: cur.cy() + ey + ny * d, r });
                    }
                    blend = blend.max(22.0 * s);
                }
            }
            if self.from_dock != FLOATING && !self.neck_broken {
                let e = self.from_dock;
                let (ax, ay, gap) = match e {
                    EDGE_LEFT => (work.left as f32, cur.cy(), cur.x - work.left as f32),
                    EDGE_RIGHT => (work.right as f32, cur.cy(), work.right as f32 - cur.right()),
                    _ => (cur.cx(), work.top as f32, cur.y - work.top as f32),
                };
                let limit = 96.0 * s;
                if gap < limit {
                    let t = (gap / limit).clamp(0.0, 1.0);
                    let (dir, face) = facing(e, cur);
                    let (ra, rb) = ((20.0 - 13.0 * t) * s, (17.0 - 10.0 * t) * s);
                    shapes.push(edge_shape(e));
                    shapes.push(Shape::Neck {
                        ax,
                        ay,
                        bx: face.0 + dir.0 * rb * 0.9,
                        by: face.1 + dir.1 * rb * 0.9,
                        ra,
                        rb,
                        pinch: 0.92 * t * t.sqrt(),
                    });
                    blend = blend.max((22.0 - 9.0 * t) * s);
                    neck_anchor = Some((ax, ay));
                } else {
                    self.neck_broken = true;
                    self.droplet = Some((ax, ay, Instant::now()));
                    self.drip_in = false;
                    if cfg.water {
                        self.water.touch(0.5, 420.0);
                    }
                }
            }
            if self.neck_broken {
                if let Some(e) = self.catching(c, mon).filter(|e| *e != EDGE_BOTTOM) {
                    shapes.push(edge_shape(e));
                    blend = blend.max(46.0 * s);
                }
            }
        }
        if let Some((ax, ay, at)) = self.droplet {
            let u = (at.elapsed().as_secs_f32() / DRIP.as_secs_f32()).clamp(0.0, 1.0);
            let e = if self.from_dock == FLOATING { EDGE_TOP } else { self.from_dock };
            let (dir, face) = facing(e, cur);
            let len = ((face.0 - ax) * dir.0 + (face.1 - ay) * dir.1).clamp(20.0 * s, 110.0 * s);
            let keep = (1.0 - (u / 0.45).min(1.0)).powi(3);
            if keep > 0.03 {
                let up = len * 0.42 * keep;
                shapes.push(Shape::Neck {
                    ax,
                    ay,
                    bx: ax + dir.0 * up,
                    by: ay + dir.1 * up,
                    ra: (1.0 + 8.0 * keep) * s,
                    rb: 2.6 * keep * s,
                    pinch: 0.0,
                });
                let down = len * 0.36 * keep;
                shapes.push(Shape::Neck {
                    ax: face.0 + dir.0 * 6.0 * s,
                    ay: face.1 + dir.1 * 6.0 * s,
                    bx: face.0 - dir.0 * down,
                    by: face.1 - dir.1 * down,
                    ra: (1.0 + 9.0 * keep) * s,
                    rb: 2.6 * keep * s,
                    pinch: 0.0,
                });
            }
            let fall = ((u - 0.04) / 0.7).clamp(0.0, 1.0);
            if fall < 1.0 {
                let k = fall * fall;
                let start = (ax + dir.0 * len * 0.52, ay + dir.1 * len * 0.52);
                let end = (face.0 + dir.0 * 4.0 * s, face.1 + dir.1 * 4.0 * s);
                let drop = (start.0 + (end.0 - start.0) * k, start.1 + (end.1 - start.1) * k);
                let r = (6.5 - 1.5 * k) * s;
                shapes.push(Shape::Circle { x: drop.0, y: drop.1, r });
                let tail = 10.0 * fall * (1.0 - k) * s;
                shapes.push(Shape::Circle { x: drop.0 - dir.0 * tail, y: drop.1 - dir.1 * tail, r: r * 0.55 });
            }
            shapes.push(edge_shape(e));
            blend = blend.max(11.0 * s);
        }
        let swell = if self.water.awake() { 16.0 * s } else { 0.0 };
        let margin = 30.0 * s + 8.0 + swell;
        let mut bb = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for sh in &shapes {
            if let Some(b) = sh.bounds() {
                bb = (bb.0.min(b.0), bb.1.min(b.1), bb.2.max(b.2), bb.3.max(b.3));
            }
        }
        if let Some((ax, ay)) = neck_anchor {
            bb = (bb.0.min(ax - 50.0 * s), bb.1.min(ay - 4.0), bb.2.max(ax + 50.0 * s), bb.3.max(ay + 4.0));
        }
        let clip = if docked { mon.work } else { mon.full };
        let wx = (bb.0 - margin).floor().max(clip.left as f32) as i32;
        let wy = (bb.1 - margin).floor().max(clip.top as f32) as i32;
        let ww = ((bb.2 + margin).ceil().min(clip.right as f32) as i32 - wx).clamp(1, 2048);
        let wh = ((bb.3 + margin).ceil().min(clip.bottom as f32) as i32 - wy).clamp(1, 2048);

        let (ox, oy) = (wx as f32, wy as f32);
        for sh in &mut shapes {
            match sh {
                Shape::Round { x, y, .. } | Shape::Circle { x, y, .. } => {
                    *x -= ox;
                    *y -= oy;
                }
                Shape::Neck { ax, ay, bx, by, .. } => {
                    *ax -= ox;
                    *ay -= oy;
                    *bx -= ox;
                    *by -= oy;
                }
                Shape::Edge { nx, ny, c } => *c += *nx * ox + *ny * oy,
            }
        }

        let warp = self.water.awake().then(|| {
            let (len, start, span) = if vertical { (wh, cur.y - oy, cur.h) } else { (ww, cur.x - ox, cur.w) };
            let cap = if self.view == View::Peek && docked { 4.0 * s } else { 13.0 * s };
            let amount = (0..len).map(|i| {
                let v = self.water.at((i as f32 + 0.5 - start) / span.max(1.0));
                v / (1.0 + (v / cap).powi(2)).sqrt()
            }).collect();
            let (low, high) = match cfg.dock {
                _ if !docked => (0.6, 1.0),
                EDGE_RIGHT => (1.0, 0.0),
                _ => (0.0, 1.0),
            };
            Warp { amount, vertical: !vertical, low, high }
        });

        let look = Look::of(cfg, c.theme);
        let glow = if look.neon { self.glow.x.max(0.45) } else { self.glow.x };
        let music = match self.view {
            View::Alert => c.media.has && self.alert.as_ref().is_some_and(|a| a.0.kind == EV_MEDIA),
            View::Notch => cfg.notch_player,
            _ => false,
        };
        let dye = match panel::music_paint(cfg, c.media) {
            Some(t) if music => (t, 0.15 * self.content.x.clamp(0.0, 1.0)),
            _ => (theme::BLACK, 0.0),
        };
        let dyed = |base: Color| base.mix(dye.0.alpha(base.a), dye.1);
        let (glow_color, spread) = self.glow_paint(c, &look);
        let style = Style {
            top: dyed(look.top),
            bottom: dyed(look.bottom),
            rim: look.rim.alpha((look.rim.a * if self.hover { 1.6 } else { 1.0 }).min(1.0)),
            inner: look.inner,
            inner_size: look.inner_size * s,
            glow: glow_color,
            spread,
            glow_size: 26.0 * s,
            glow_strength: (glow * cfg.glow * 0.75).clamp(0.0, 1.0),
            shadow: if cfg.shadow && !(docked && self.view == View::Peek) { 0.8 } else { 0.0 },
        };

        self.surf.ensure(c.gfx, ww, wh);
        self.surf.clear();
        let stride = self.surf.w as usize;
        if docked && self.view == View::Peek {
            self.still.forget();
        }
        self.still.render(self.surf.pixels(), stride, ww as usize, wh as usize, &shapes, blend, &style, warp.as_ref(), matches!(cfg.glow_mode, 2 | 4));

        let flip = self.flip.x.clamp(0.0, 1.0);
        let (lw, lh) = self.size_at(c, flip);
        let inside = if docked {
            let w = mon.work;
            let x0 = cur.x.max(w.left as f32);
            let y0 = cur.y.max(w.top as f32);
            let x1 = cur.right().min(w.right as f32);
            let y1 = cur.bottom().min(w.bottom as f32);
            R::new(x0, y0, (x1 - x0).max(0.0), (y1 - y0).max(0.0))
        } else {
            cur
        };
        let mut cx = inside.cx() - lw * s / 2.0;
        let mut cy = inside.cy() - lh * s / 2.0;
        if docked {
            match cfg.dock {
                EDGE_LEFT => cx = inside.x,
                EDGE_RIGHT => cx = inside.right() - lw * s,
                _ => cy = inside.y,
            }
        }
        let origin = (cx - ox, cy - oy);
        let clip_local = R::new((inside.x - cx) / s, (inside.y - cy) / s, inside.w / s, inside.h / s);
        let radius = self.r.x / s;
        let alpha = smooth(self.content.x);
        self.content_at = (cx, cy, s);
        let (mx, my) = cursor();
        let defer_art = cfg.art_style != 0 && c.media.playing && !(self.view == View::Open && self.alert.is_some());
        let mut pen = Pen {
            c,
            defer_art,
            art: Vec::new(),
            look,
            hits: Vec::new(),
            mouse: if self.dragging { (-1.0, -1.0) } else { ((mx as f32 - cx) / s, (my as f32 - cy) / s) },
            held: self.press.as_ref().and_then(|p| p.hit).map(|h| h.0),
            base: alpha,
            page: self.page.x,
            tab: self.tab_s.x,
            spin: self.spin,
            beat: self.beat,
            pop: self.pop.map(|p| (p.0, (p.1.elapsed().as_secs_f32() / POP.as_secs_f32()).min(1.0), p.2)),
        };
        let view = self.view;
        let alert = self.alert.as_ref().map(|a| a.0.clone());
        let hover = self.hover;
        let floating = cfg.dock == FLOATING || self.dragging;

        let dock = cfg.dock;
        self.surf.paint(c.gfx, s, origin, |p| {
            p.clip_round(clip_local.inset(1.0), (radius - 1.0).max(0.0));
            p.alpha = alpha;
            match view {
                View::Notch if cfg.notch_player => pen.player(p, lw, lh, flip),
                View::Notch => pen.overlay(p, lw, lh, flip),
                View::Peek if floating => pen.overlay(p, lw, lh, flip),
                View::Peek => {
                    p.alpha = 1.0;
                    let col = if cfg.game_color && c.snap.fps.in_game { theme::palette(cfg.ev_color[EV_GAME]) } else { pen.look.fg.alpha(if cfg.grip == 0 { 0.42 } else { 0.6 }) };
                    let room = if vertical { clip_local.w } else { clip_local.h };
                    if room >= 5.0 {
                        grip(p, cfg.grip, dock, (clip_local.cx(), clip_local.cy()), hover, col);
                    }
                }
                View::Open => pen.open(p, lw, lh, alert.as_ref()),
                View::Alert => {
                    if let Some(a) = &alert {
                        pen.alert(p, a, lw);
                    }
                }
            }
            p.alpha = 1.0;
            p.unclip_round();
        });
        self.art = None;
        if !pen.art.is_empty() {
            let slots = std::mem::take(&mut pen.art);
            pen.defer_art = false;
            let px = self.surf.pixels();
            let under = slots
                .iter()
                .filter_map(|a| {
                    let (x0, y0, x1, y1) = art_box(a, ww, wh);
                    (x1 > x0 && y1 > y0).then(|| {
                        let mut keep = Vec::with_capacity((x1 - x0) * (y1 - y0));
                        for y in y0..y1 {
                            keep.extend_from_slice(&px[y * stride + x0..y * stride + x1]);
                        }
                        (x0, y0, x1 - x0, keep)
                    })
                })
                .collect();
            let cache = ArtCache { slots, under, scale: s, origin };
            paint_covers(&mut self.surf, c.gfx, &cache, &pen);
            self.art = Some(cache);
        }
        self.hits = pen
            .hits
            .into_iter()
            .map(|(r, h)| (R::new(cx + r.x * s, cy + r.y * s, r.w * s, r.h * s), h))
            .collect();
        (wx, wy, ww, wh)
    }
}

fn steady_glow(c: &Config) -> f32 {
    if c.glow_mode != 0 && c.glow_always {
        0.9
    } else {
        0.0
    }
}

struct ArtCache {
    slots: Vec<ArtSlot>,
    under: Vec<(usize, usize, usize, Vec<u32>)>,
    scale: f32,
    origin: (f32, f32),
}

fn art_box(a: &ArtSlot, w: i32, h: i32) -> (usize, usize, usize, usize) {
    let r = a.r.inset(-12.0);
    let px = |v: f32, max: i32| v.clamp(0.0, max as f32) as usize;
    (
        px((r.x * a.m.M11 + a.m.M31).floor(), w),
        px((r.y * a.m.M22 + a.m.M32).floor(), h),
        px((r.right() * a.m.M11 + a.m.M31).ceil(), w),
        px((r.bottom() * a.m.M22 + a.m.M32).ceil(), h),
    )
}

fn paint_covers(surf: &mut Surface, gfx: &Gfx, cache: &ArtCache, pen: &Pen) {
    surf.paint(gfx, cache.scale, cache.origin, |p| {
        for a in &cache.slots {
            p.set_transform(a.m);
            p.alpha = a.alpha;
            pen.paint_cover(p, a.r, a.rad);
        }
    });
}

pub fn grip(p: &mut Painter, kind: u8, dock: u8, (x, y): (f32, f32), hover: bool, col: Color) {
    let side = is_side(dock);
    let grow = if hover { 1.25 } else { 1.0 };
    let mut bar = |long: f32, thick: f32| {
        let (w, h) = if side { (thick, long) } else { (long, thick) };
        p.rrect(R::new(x - w / 2.0, y - h / 2.0, w, h), thick / 2.0, col);
    };
    match kind {
        1 => {
            for i in [-1.0f32, 0.0, 1.0] {
                let (dx, dy) = if side { (0.0, i * 9.0 * grow) } else { (i * 9.0 * grow, 0.0) };
                p.circle(x + dx, y + dy, 2.3 * grow, col);
            }
        }
        2 => {
            let (wide, deep) = (7.5 * grow, 1.8 * grow);
            let [a, tip, b] = match dock {
                EDGE_LEFT => [(-deep, -wide), (deep, 0.0), (-deep, wide)],
                EDGE_RIGHT => [(deep, -wide), (-deep, 0.0), (deep, wide)],
                _ => [(-wide, -deep), (0.0, deep), (wide, -deep)],
            };
            p.path(&[a, tip, b].map(|q| (x + q.0, y + q.1)), false, None, Some((2.0, col)));
        }
        3 => bar(88.0 * grow, 2.0),
        4 => p.circle(x, y, 3.0 * grow, col),
        5 => {}
        _ => bar(36.0 * grow, 3.0 * grow),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORK: Rect = Rect { left: 0, top: 0, right: 1920, bottom: 1040 };

    #[test]
    fn center_attracts_softly() {
        assert_eq!(ease_to_center(1100.0, 960.0, 30.0), 1100.0);
        let mut last = ease_to_center(920.0, 960.0, 30.0);
        for i in 1..=80 {
            let v = ease_to_center(920.0 + i as f32, 960.0, 30.0);
            assert!(v > last && v - last < 1.8, "salto de {}", v - last);
            last = v;
        }
    }

    #[test]
    fn overlay_only_hides_when_pushed_past_the_edge() {
        let pill = |x: f32, y: f32| R::new(x, y, 360.0, 36.0);
        let mid = (900.0, 300.0);
        assert_eq!(pushed_edge(pill(700.0, 0.0), (880.0, 18.0), WORK, 1.0, 0.6), None);
        assert_eq!(pushed_edge(pill(700.0, -12.0), (880.0, 6.0), WORK, 1.0, 0.6), None);
        assert_eq!(pushed_edge(pill(-60.0, 300.0), (120.0, 318.0), WORK, 1.0, 0.6), None);
        assert_eq!(pushed_edge(pill(700.0, 300.0), mid, WORK, 1.0, 0.6), None);
        assert_eq!(pushed_edge(pill(700.0, -24.0), (880.0, 6.0), WORK, 1.0, 0.6), Some(EDGE_TOP));
        assert_eq!(pushed_edge(pill(700.0, -4.0), (880.0, 0.0), WORK, 1.0, 0.6), Some(EDGE_TOP));
        assert_eq!(pushed_edge(pill(-120.0, 300.0), (60.0, 318.0), WORK, 1.0, 0.6), Some(EDGE_LEFT));
        assert_eq!(pushed_edge(pill(700.0, 1030.0), (880.0, 1039.0), WORK, 1.0, 0.6), Some(EDGE_BOTTOM));
        assert_eq!(pushed_edge(pill(700.0, -24.0), (880.0, 6.0), WORK, 1.0, 1.0), None);
    }
}
