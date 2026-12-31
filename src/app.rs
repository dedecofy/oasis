use std::time::Instant;

use crate::anim::{smooth, Feel, Spring};
use crate::config::Config;
use crate::frame::{self, BUTTON_W, TITLE_H};
use crate::gfx::{Align, Gfx, Gpu, Painter, Surface, R};
use crate::island::Extra;
use crate::media::{Cmd, Media};
use crate::plat::{self, os, Key, Win};
use crate::sensors::Snapshot;
use crate::theme::{self, Color, Theme};
use crate::tools::{self, Startup, ToolState};
use crate::ui::{id, Input, Kind, Ui, UiState};
use crate::win;

mod clean;
mod games;
mod home;
mod island_page;
mod net;
mod parts;
mod perf;
mod power;
mod programs;
mod scene;
mod settings;
mod tour;

use parts::*;
#[cfg(target_os = "linux")]
pub use clean::Link;
pub use perf::{place, Part};
#[cfg(windows)]
pub use tour::poster;

const SIDE: f32 = 212.0;
const HEAD: f32 = 66.0;
const PAD: f32 = 22.0;
const MAX_CONTENT: f32 = 1240.0;

pub const HOME: usize = 0;
pub const PERF: usize = 1;
pub const GAMES: usize = 2;
pub const NET: usize = 3;
pub const CLEAN: usize = 4;
pub const PROGRAMS: usize = 5;
pub const POWER: usize = 6;
pub const ISLAND: usize = 7;
pub const SETTINGS: usize = 8;

pub const TABS: [(&str, &str); 9] = [
    ("Painel", "home"),
    ("Desempenho", "chart"),
    ("Jogos", "gamepad"),
    ("Rede", "globe"),
    ("Otimização", "rocket"),
    ("Programas", "apps"),
    ("Energia", "lightning"),
    ("Ilha", "drop"),
    ("Ajustes", "settings"),
];
const GROUPS: [(&str, usize); 3] = [("Monitor", 4), ("Manutenção", 3), ("Personalizar", 2)];
const GROUP_HEAD: f32 = 32.0;

fn item_step(h: f32) -> f32 {
    let free = h - 146.0 - GROUPS.len() as f32 * GROUP_HEAD;
    (free / TABS.len() as f32).clamp(30.0, 39.0)
}

fn item_y(n: usize, step: f32) -> f32 {
    let (mut heads, mut end) = (0, 0);
    for (_, count) in GROUPS {
        if n >= end {
            heads += 1;
        }
        end += count;
    }
    heads as f32 * GROUP_HEAD + n as f32 * step
}

pub enum Do {
    Boost,
    Scan,
    Clean,
    Kill(Vec<u32>, String),
    Elevate,
    TestAlert,
    ToggleIsland,
    Media(Cmd),
    Autostart(bool),
    Minimize,
    Maximize,
    Close,
    Reset,
    Install,
    Uninstall,
    Awake,
    OffIn(u32),
    Forget,
    PickGame,
    ShowGlow,
}

#[derive(Clone, Copy, PartialEq, PartialOrd)]
pub enum Motion {
    Still,
    Slow,
    Smooth,
    Fast,
}

#[derive(Clone)]
pub enum SheetAction {
    Clean,
    Kill(Vec<u32>, String),
    Reset,
    Uninstall,
    Forget,
}

pub struct Sheet {
    pub title: String,
    pub message: String,
    pub confirm: String,
    pub action: SheetAction,
}

pub struct Data<'a> {
    pub cfg: &'a mut Config,
    pub theme: Theme,
    pub snap: &'a Snapshot,
    pub media: &'a Media,
    pub tools: &'a ToolState,
    pub tool_handle: &'a tools::Tools,
    pub fps_on: bool,
    pub fps_msg: &'a str,
    pub elevated: bool,
    pub extra: &'a Extra,
    pub diary: &'a crate::diary::Diary,
}

#[derive(Default)]
pub struct Cache {
    pub startup: Vec<Startup>,
    pub plans: Vec<(u128, String, bool)>,
    pub autostart: bool,
}

pub struct Local {
    pub cache: Cache,
    pub sheet: Option<Sheet>,
    pub tour: Option<usize>,
    mouse: tour::Mouse,
    pub scene: f32,
    pub ripple: crate::liquid::Water,
    pub pointer: (f32, f32),
    pub level: f32,
    pub shove: f32,
    window_was: Option<(i32, f32)>,
    pub ping: net::Ping,
    pub toast: Option<(String, Color, Instant)>,
    pub phase: f32,
    pub result: Option<(String, Instant)>,
    pub scale_pending: Option<f32>,
    pub part: Part,
    pub open_part: Option<Part>,
    pub graph: usize,
    pub by_cpu: bool,
    pub island_tab: usize,
    pub settings_tab: usize,
    pub installed: bool,
}

pub struct AppWindow {
    pub win: Win,
    pub surf: Surface,
    gpu: Option<Gpu>,
    gpu_failed: bool,
    test: bool,
    pub visible: bool,
    pub tab: usize,
    scroll: [f32; TABS.len()],
    scroll_s: Spring,
    content_h: f32,
    ui: UiState,
    input: Input,
    thumb: Option<(f32, f32)>,
    tab_s: Spring,
    page_s: Spring,
    sheet_s: Spring,
    tour_s: Spring,
    tour_page: usize,
    scenery: bool,
    tour_time: f32,
    sheet_shown: Option<(String, String, String)>,
    pub dirty: bool,
    pub local: Local,
    scale: f32,
    pub size: (i32, i32),
}

impl AppWindow {
    pub fn new(gfx: &Gfx, win: Win) -> crate::Result<AppWindow> {
        Ok(AppWindow {
            win,
            surf: Surface::new(gfx, 64, 64)?,
            gpu: None,
            gpu_failed: false,
            test: false,
            visible: false,
            tab: 0,
            scroll: [0.0; TABS.len()],
            scroll_s: Spring::new(0.0),
            content_h: 0.0,
            ui: UiState::default(),
            input: Input::default(),
            thumb: None,
            tab_s: Spring::new(0.0),
            page_s: Spring::new(1.0),
            sheet_s: Spring::new(0.0),
            tour_s: Spring::new(0.0),
            tour_page: usize::MAX,
            scenery: false,
            tour_time: 0.0,
            sheet_shown: None,
            dirty: true,
            local: Local {
                cache: Cache::default(),
                sheet: None,
                tour: None,
                mouse: tour::Mouse::default(),
                scene: 0.0,
                ripple: crate::liquid::Water::tank(),
                pointer: (0.0, 0.0),
                level: 0.0,
                shove: 0.0,
                window_was: None,
                ping: net::Ping::default(),
                toast: None,
                phase: 0.0,
                result: None,
                scale_pending: None,
                part: Part::Cpu,
                open_part: None,
                graph: 0,
                by_cpu: false,
                island_tab: 0,
                settings_tab: 0,
                installed: crate::install::running_installed(),
            },
            scale: 1.0,
            size: (0, 0),
        })
    }

    pub fn layout(&mut self, cfg: &Config, center: bool) {
        let mut p = plat::cursor();
        let saved = cfg.win_x != -1 && !center;
        if saved {
            p = (cfg.win_x + 200, cfg.win_y + 20);
        }
        let plat::Mon { work, dpi, .. } = plat::monitor_at(p.0, p.1);
        let (ww, wh) = (work.right - work.left, work.bottom - work.top);
        self.scale = (dpi * cfg.ui_scale).min(ww as f32 / frame::MIN_W).min(wh as f32 / frame::MIN_H);
        frame::set_scale(self.scale);
        if self.maximized() {
            self.sync_size();
            return;
        }
        let want = |logical: f32, min: f32, max: i32| ((logical.max(min) * self.scale).round() as i32).min(max);
        let (cw, ch) = (want(cfg.win_w, frame::MIN_W, ww), want(cfg.win_h, frame::MIN_H, wh));
        let (x, y) = if saved {
            (cfg.win_x.min(work.right - cw).max(work.left - 8), cfg.win_y.min(work.bottom - ch).max(work.top))
        } else {
            (work.left + (ww - cw) / 2, work.top + (wh - ch) / 2)
        };
        plat::place(self.win, x, y, cw, ch, saved);
        self.sync_size();
    }

    pub fn sync_size(&mut self) -> bool {
        let size = plat::client_size(self.win);
        let changed = size != self.size;
        if changed {
            self.size = size;
            self.dirty = true;
        }
        changed
    }

    pub fn rescale(&mut self, cfg: &Config) {
        let r = plat::window_rect(self.win);
        let plat::Mon { work, dpi, .. } = plat::monitor_at((r.left + r.right) / 2, (r.top + r.bottom) / 2);
        let (ww, wh) = ((work.right - work.left) as f32, (work.bottom - work.top) as f32);
        self.scale = (dpi * cfg.ui_scale).min(ww / frame::MIN_W).min(wh / frame::MIN_H);
        frame::set_scale(self.scale);
        self.sync_size();
        self.dirty = true;
    }

    pub fn maximized(&self) -> bool {
        plat::maximized(self.win)
    }

    pub fn geometry(&self) -> Option<(i32, i32, f32, f32)> {
        if !self.on_screen() || self.maximized() {
            return None;
        }
        let r = plat::window_rect(self.win);
        let (cw, ch) = plat::client_size(self.win);
        Some((r.left, r.top, (cw as f32 / self.scale).round(), (ch as f32 / self.scale).round()))
    }

    pub fn tour_key(&mut self, key: Key, cfg: &mut Config) -> bool {
        let Some(page) = self.local.tour else { return false };
        let next = match key {
            Key::Esc => tour::PAGES,
            Key::Right | Key::Enter => page + 1,
            Key::Left => page.saturating_sub(1),
        };
        self.go_tour(next, cfg);
        true
    }

    fn go_tour(&mut self, page: usize, cfg: &mut Config) {
        if page >= tour::PAGES {
            self.local.tour = None;
            cfg.toured = true;
        } else {
            self.local.tour = Some(page);
        }
        self.dirty = true;
    }

    pub fn show(&mut self, cfg: &Config) {
        if !cfg.toured && self.local.tour.is_none() {
            self.local.tour = Some(0);
        }
        let fresh = !self.visible;
        if fresh {
            self.layout(cfg, false);
            self.visible = true;
            self.ui.clear_springs();
            self.enter_tab(HOME);
        }
        plat::show(self.win, fresh && cfg.win_max);
        self.sync_size();
        self.dirty = true;
    }

    pub fn hide(&mut self, gfx: &Gfx) {
        self.visible = false;
        plat::hide(self.win);
        self.gpu = None;
        frame::clear_frame();
        if let Ok(s) = Surface::new(gfx, 64, 64) {
            self.surf = s;
        }
    }

    pub fn on_screen(&self) -> bool {
        self.visible && !plat::minimized(self.win)
    }

    pub fn enter_tab(&mut self, tab: usize) {
        self.tab = tab.min(TABS.len() - 1);
        self.tab_s.t = self.tab as f32;
        self.scroll[self.tab] = 0.0;
        self.local.island_tab = 0;
        self.local.settings_tab = 0;
        self.local.part = self.local.open_part.take().unwrap_or(Part::Cpu);
        self.local.level = 0.0;
        self.scroll_s.snap(0.0);
        self.page_s.snap(0.0);
        self.page_s.t = 1.0;
        self.ui.clear_springs();
        if self.tab == PROGRAMS {
            self.local.cache.startup = tools::startup_list();
        }
        if self.tab == POWER {
            self.local.cache.plans = tools::power_plans();
        }
        if self.tab == SETTINGS {
            self.local.cache.autostart = tools::autostart_enabled();
        }
        self.dirty = true;
    }

    fn mouse_logical(&self) -> (f32, f32) {
        let p = plat::cursor_in(self.win);
        (p.0 as f32 / self.scale, p.1 as f32 / self.scale)
    }

    pub fn mouse_move(&mut self) {
        let (x, y) = self.mouse_logical();
        self.input.x = x;
        self.input.y = y;
        self.dirty = true;
    }

    pub fn mouse_leave(&mut self) {
        if !self.input.down {
            self.input.x = -100.0;
            self.input.y = -100.0;
            self.dirty = true;
        }
    }

    pub fn mouse_down(&mut self) {
        let (x, y) = self.mouse_logical();
        self.input = Input { x, y, down: true, pressed: true, released: false };
        self.ui.slider_held = false;
        self.ui.active = None;
        self.dirty = true;
    }

    pub fn mouse_up(&mut self) {
        let (x, y) = self.mouse_logical();
        self.input.x = x;
        self.input.y = y;
        self.input.down = false;
        self.input.released = true;
        self.thumb = None;
        self.dirty = true;
    }

    fn logical_size(&self) -> (f32, f32) {
        (self.size.0 as f32 / self.scale, self.size.1 as f32 / self.scale)
    }

    fn max_scroll(&self) -> f32 {
        let view = self.logical_size().1 - TITLE_H - HEAD;
        (self.content_h - view).max(0.0)
    }

    pub fn wheel(&mut self, steps: f32) {
        if self.local.sheet.is_none() && self.local.tour.is_none() {
            self.scroll[self.tab] = (self.scroll[self.tab] - steps * 76.0).clamp(0.0, self.max_scroll());
            self.dirty = true;
        }
    }

    pub fn set_scroll(&mut self, v: f32) {
        self.scroll[self.tab] = v.clamp(0.0, self.max_scroll());
        self.scroll_s.snap(self.scroll[self.tab]);
        self.dirty = true;
    }

    pub fn poke(&mut self, x: f32, y: f32, click: bool) {
        self.input = Input { x, y, down: click, pressed: click, released: false };
    }

    pub fn set_test_size(&mut self, w: i32, h: i32) {
        self.test = true;
        self.scale = 1.0;
        self.size = (w, h);
        self.visible = true;
    }

    pub fn frame(&mut self, gfx: &Gfx, d: &mut Data, dt: f32) -> (Motion, Vec<Do>) {
        let mut out = Vec::new();
        if !self.visible || self.size.0 < 100 || self.size.1 < 100 {
            return (Motion::Still, out);
        }
        if self.tab == CLEAN && !self.test {
            let r = plat::window_rect(self.win);
            let was = self.local.window_was.unwrap_or((r.left, 0.0));
            let speed = (r.left - was.0) as f32 / self.scale / dt.max(0.002);
            self.local.shove = speed - was.1;
            self.local.window_was = Some((r.left, speed));
        } else {
            self.local.window_was = None;
        }
        let theme = d.theme;
        let calm = !self.test && !plat::is_front(self.win);
        if !calm {
            self.local.scene += dt;
            self.tour_time += dt;
        }
        let maximized = self.maximized();
        let (lw, lh) = self.logical_size();
        let view = R::new(SIDE, TITLE_H + HEAD, lw - SIDE, lh - TITLE_H - HEAD);
        let feel = Feel { response: 0.25 / d.cfg.speed, damping: 1.0 - d.cfg.bounce * 0.4 };

        let max_scroll = (self.content_h - view.h).max(0.0);
        self.scroll[self.tab] = self.scroll[self.tab].clamp(0.0, max_scroll);

        let track = R::new(lw - 14.0, view.y, 14.0, view.h);
        if max_scroll > 1.0 {
            let th = (view.h * view.h / self.content_h).max(40.0);
            if self.input.pressed && self.local.sheet.is_none() && self.local.tour.is_none() && track.has(self.input.x, self.input.y) {
                let top = view.y + self.scroll[self.tab] / max_scroll * (view.h - th);
                if self.input.y < top || self.input.y > top + th {
                    let at = ((self.input.y - view.y - th / 2.0) / (view.h - th)).clamp(0.0, 1.0);
                    self.scroll[self.tab] = at * max_scroll;
                }
                self.thumb = Some((self.input.y, self.scroll[self.tab]));
            }
            if let Some((y0, s0)) = self.thumb {
                let v = (s0 + (self.input.y - y0) * max_scroll / (view.h - th).max(1.0)).clamp(0.0, max_scroll);
                self.scroll[self.tab] = v;
                self.scroll_s.snap(v);
            }
        }

        let mut fast = false;
        self.scroll_s.t = self.scroll[self.tab];
        fast |= self.scroll_s.step(dt, Feel { response: 0.19, damping: 1.0 });
        fast |= self.tab_s.step(dt, feel);
        fast |= self.page_s.step(dt, Feel { response: 0.21 / d.cfg.speed, damping: 0.9 });
        if let Some(s) = &self.local.sheet {
            self.sheet_shown = Some((s.title.clone(), s.message.clone(), s.confirm.clone()));
        }
        self.sheet_s.t = if self.local.sheet.is_some() { 1.0 } else { 0.0 };
        fast |= self.sheet_s.step(dt, Feel { response: 0.21 / d.cfg.speed, damping: 0.86 });
        let tour = self.local.tour;
        if tour.unwrap_or(usize::MAX) != self.tour_page {
            self.tour_page = tour.unwrap_or(usize::MAX);
            self.tour_time = 0.0;
            self.tour_s.snap(0.0);
        }
        self.tour_s.t = 1.0;
        if tour.is_some() {
            fast |= self.tour_s.step(dt, Feel { response: 0.34 / d.cfg.speed, damping: 0.85 });
        }
        let (tour_in, tour_time) = (self.tour_s.x, self.tour_time);

        let scroll = self.scroll_s.x;
        let s = self.scale;
        let (pw, ph) = self.size;
        if !d.cfg.gpu || self.test || self.gpu_failed {
            self.gpu = None;
        } else if self.gpu.is_none() {
            match Gpu::new(self.win, pw, ph) {
                Ok(g) => {
                    self.gpu = Some(g);
                    if let Ok(small) = Surface::new(gfx, 64, 64) {
                        self.surf = small;
                    }
                }
                Err(_) => self.gpu_failed = true,
            }
        }
        if self.gpu.is_none() {
            self.surf.ensure(gfx, pw, ph);
        }
        #[cfg(target_os = "linux")]
        self.surf.only(self.ui.spot.filter(|_| self.scenery && !self.dirty && !fast && !self.test), s);
        self.ui.spot = None;
        self.ui.animating = false;
        self.ui.drifting = false;
        self.ui.ambient = false;
        let mut content_h = self.content_h;
        let sub_before = (self.local.island_tab, self.local.settings_tab, self.local.part);
        let tab = self.tab;
        let tab_pos = self.tab_s.x;
        let page = self.page_s.x.clamp(0.0, 1.2);
        let sheet = self.sheet_s.x;
        let input = self.input;
        let modal = self.local.sheet.is_some() || tour.is_some();
        let ui_state = &mut self.ui;
        let local = &mut self.local;
        let shown = self.sheet_shown.clone();
        let mut goto_tab = None;
        let mut confirm = false;
        let mut cancel = false;
        let mut turn = None;

        let draw = |p: &mut Painter| {
            let window = R::new(0.0, 0.0, lw, lh);
            p.rrect(window, 0.0, theme.bg);
            let mut ui = Ui { p, st: ui_state, t: theme, input, view, enabled: !modal, dt, feel, calm };

            let cw = (view.w - PAD * 2.0).min(MAX_CONTENT);
            let cx = view.x + (view.w - cw) / 2.0;
            ui.p.clip(view);
            ui.p.alpha = page.min(1.0);
            let top = view.y - scroll + (1.0 - page) * 18.0;
            let end = match tab {
                HOME => home::draw(&mut ui, d, local, &mut out, &mut goto_tab, cx, top, cw),
                PERF => perf::draw(&mut ui, d, local, cx, top, cw),
                GAMES => games::draw(&mut ui, d, local, &mut out, cx, top, cw),
                NET => net::draw(&mut ui, d, local, cx, top, cw),
                POWER => power::draw(&mut ui, d, local, &mut out, cx, top, cw),
                CLEAN => clean::draw(&mut ui, d, local, &mut out, cx, top, cw),
                PROGRAMS => programs::draw(&mut ui, d, local, cx, top, cw),
                ISLAND => island_page::draw(&mut ui, d, local, &mut out, cx, top, cw),
                _ => settings::draw(&mut ui, d, local, &mut out, cx, top, cw),
            };
            content_h = end - top + PAD;
            ui.p.alpha = 1.0;
            ui.p.unclip();

            let (title, sub) = match tab {
                HOME => (greeting(), format!("{}  ·  ligado há {}", d.snap.sys.host, win::duration(d.snap.sys.uptime))),
                PERF => ("Desempenho", "Cada peça do computador em detalhe".to_string()),
                GAMES => ("Jogos", "FPS, partidas gravadas e o que muda enquanto você joga".to_string()),
                NET => ("Rede", "Velocidade, resposta e quanto você usou".to_string()),
                CLEAN => ("Otimização", os("Libere memória, espaço em disco e ajuste o Windows", "Libere memória, espaço em disco e ajuste o sistema").to_string()),
                POWER => ("Energia", "Watts, custo na conta de luz e desligamento".to_string()),
                PROGRAMS => ("Programas", os("O que está aberto e o que inicia com o Windows", "O que está aberto e o que inicia com o sistema").to_string()),
                ISLAND => ("Ilha", "Conteúdo, aparência e comportamento da ilha e da overlay".to_string()),
                _ => ("Ajustes", "Aparência, dados e sistema".to_string()),
            };
            ui.p.text(title, R::new(cx, TITLE_H + 8.0, cw, 30.0), 21.0, 700, theme.text, Align::Left);
            ui.p.text(&sub, R::new(cx, TITLE_H + 38.0, cw, 18.0), 12.0, 500, theme.text2, Align::Left);
            if tab == ISLAND {
                ui.view = R::new(view.x, TITLE_H, view.w, HEAD);
                let r = R::new(lw - 148.0, TITLE_H + 10.0, 132.0, 30.0);
                if ui.button(id("seeisland", 0), r, "Ver na ilha", "sparkle", Kind::Plain) {
                    out.push(Do::ShowGlow);
                }
                ui.view = view;
            }
            if scroll > 2.0 {
                ui.p.line(view.x, view.y - 0.5, lw, view.y - 0.5, 1.0, theme.line);
            }

            let max = (content_h - view.h).max(0.0);
            if max > 1.0 {
                let th = (view.h * view.h / content_h).max(40.0);
                let ty = view.y + (scroll / max).clamp(0.0, 1.0) * (view.h - th);
                ui.view = track;
                let wide = ui.hover(track);
                let w = if wide { 8.0 } else { 4.0 };
                ui.p.rrect(R::new(lw - w - 3.0, ty, w, th), w / 2.0, theme.text2.alpha(if wide { 0.6 } else { 0.35 }));
            }

            let side = R::new(0.0, TITLE_H, SIDE, lh - TITLE_H);
            ui.view = side;
            ui.enabled = !modal;
            let chrome = theme.bg.mix(theme.card, 0.55);
            ui.p.rrect(R::new(0.0, 0.0, lw, TITLE_H), 0.0, chrome);
            ui.p.rrect(side, 0.0, chrome);
            ui.p.line(SIDE, TITLE_H, SIDE, lh, 1.0, theme.line);
            ui.p.line(0.0, TITLE_H, lw, TITLE_H, 1.0, theme.line);
            let lit = ui.lit();
            let step = item_step(side.h);
            let item = |i: f32| {
                let (lo, hi) = (i.floor(), i.ceil());
                let at = |n: f32| TITLE_H + 2.0 + item_y(n as usize, step);
                R::new(10.0, at(lo) + (at(hi) - at(lo)) * (i - lo), SIDE - 20.0, step - 3.0)
            };
            let mut first = 0;
            for (name, count) in GROUPS {
                let r = R::new(20.0, item(first as f32).y - 21.0, SIDE - 40.0, 16.0);
                ui.p.text(name, r, 11.0, 600, theme.text2.alpha(0.8), Align::Left);
                first += count;
            }
            let pill = item(tab_pos.clamp(0.0, TABS.len() as f32 - 1.0));
            ui.p.rrect(pill, 7.0, theme.text.alpha(0.085));
            ui.p.rrect(R::new(pill.x, pill.cy() - 8.0, 3.0, 16.0), 1.5, lit);
            for (i, (name, icon)) in TABS.iter().enumerate() {
                let r = item(i as f32);
                let (clicked, k) = ui.press(id("tab", i), r);
                if clicked {
                    goto_tab = Some(i);
                }
                let over = ui.hover(r);
                if over && i != tab {
                    ui.p.rrect(r, 7.0, theme.text.alpha(0.045));
                }
                let c = if i == tab || over { theme.text } else { theme.text2 };
                ui.p.icon(icon, r.x + 23.0, r.cy(), 20.0 * k, if i == tab { lit } else { theme.text2.mix(theme.text, if over { 0.8 } else { 0.35 }) });
                ui.p.text(name, R::new(r.x + 43.0, r.y, r.w - 50.0, r.h), 13.0, if i == tab { 600 } else { 500 }, c, Align::Left);
            }
            side_foot(&mut ui, d, local, &mut out, R::new(10.0, lh - 10.0, SIDE - 20.0, 0.0));

            ui.view = R::new(0.0, 0.0, lw, TITLE_H);
            ui.enabled = true;
            ui.p.icon("palm", 24.0, TITLE_H / 2.0, 21.0, theme.text);
            ui.p.text("Oásis", R::new(40.0, 0.0, 80.0, TITLE_H), 12.5, 600, theme.text, Align::Left);
            for i in 0..3usize {
                let r = R::new(lw - BUTTON_W * (3 - i) as f32, 0.0, BUTTON_W, TITLE_H);
                let (clicked, _) = ui.press(id("win", i), r);
                let hover = ui.hover(r);
                if hover {
                    ui.p.rrect(r, 0.0, if i == 2 { theme::hex(0xC42B1C) } else { theme.text.alpha(0.09) });
                }
                let c = if hover && i == 2 { theme::WHITE } else { theme.text };
                window_glyph(ui.p, i, r.cx(), r.cy(), maximized, c);
                if clicked {
                    out.push(match i {
                        0 => Do::Minimize,
                        1 => Do::Maximize,
                        _ => Do::Close,
                    });
                }
            }

            if let Some(page) = tour {
                ui.view = R::new(0.0, TITLE_H, lw, lh - TITLE_H);
                ui.enabled = true;
                turn = tour::draw(&mut ui, &mut local.mouse, lw, lh, page, tour_in, tour_time);
            } else {
                local.mouse = tour::Mouse::default();
            }

            if let Some((text, color, at)) = &local.toast {
                let age = at.elapsed().as_secs_f32();
                if age < 3.2 {
                    let k = smooth(age * 6.0) * (1.0 - smooth((age - 2.8) * 5.0));
                    let tw = ui.p.gfx.text_width(text, 12.5, 600) + 46.0;
                    let r = R::new(lw - tw - 22.0, lh - 56.0 + (1.0 - k) * 16.0, tw, 38.0);
                    ui.p.alpha = k;
                    ui.p.rrect(r, 10.0, theme.card2);
                    ui.p.stroke(r.inset(0.5), 9.5, 1.0, theme.line);
                    ui.p.circle(r.x + 18.0, r.cy(), 5.0, *color);
                    ui.p.text(text, R::new(r.x + 31.0, r.y, tw - 38.0, r.h), 12.5, 600, theme.text, Align::Left);
                    ui.p.alpha = 1.0;
                }
            }

            if sheet > 0.01 {
                if let Some((title, message, label)) = &shown {
                    let a = sheet.clamp(0.0, 1.0);
                    ui.p.rrect(R::new(0.0, TITLE_H, lw, lh - TITLE_H), 0.0, theme::BLACK.alpha(0.6 * a));
                    let (dw, dh) = (460.0, 184.0);
                    let card = R::new((lw - dw) / 2.0, (lh - dh) / 2.0 + (1.0 - sheet) * 22.0, dw, dh);
                    ui.p.alpha = a;
                    ui.p.rrect(card, 12.0, theme.card);
                    ui.p.stroke(card.inset(0.5), 11.5, 1.0, theme.line);
                    ui.p.text(title, R::new(card.x + 22.0, card.y + 18.0, dw - 44.0, 26.0), 17.0, 700, theme.text, Align::Left);
                    ui.p.text_wrap(message, R::new(card.x + 22.0, card.y + 54.0, dw - 44.0, 58.0), 12.5, 400, theme.text2, Align::Left);
                    ui.view = card;
                    ui.enabled = modal;
                    let by = card.bottom() - 54.0;
                    if ui.button(id("sheet", 1), R::new(card.right() - 278.0, by, 124.0, 36.0), "Cancelar", "", Kind::Plain) {
                        cancel = true;
                    }
                    if ui.button(id("sheet", 0), R::new(card.right() - 146.0, by, 124.0, 36.0), label, "", Kind::Danger) {
                        confirm = true;
                    }
                    ui.p.alpha = 1.0;
                }
            }
        };
        let mut lost = false;
        match self.gpu.as_mut() {
            Some(g) => lost = !g.paint(gfx, pw, ph, s, draw),
            None => self.surf.paint(gfx, s, (0.0, 0.0), draw),
        }

        self.content_h = content_h;
        fast |= self.ui.animating;
        let mut slow = false;
        if let Some((_, _, at)) = &self.local.toast {
            let age = at.elapsed().as_secs_f32();
            fast |= age < 0.2 || (2.75..3.05).contains(&age);
            slow |= age < 3.3;
        }
        if self.tab == CLEAN {
            let busy = d.tools.job != tools::Job::Idle;
            if busy {
                self.local.phase += dt * 7.0;
                fast = true;
            }
        }
        if self.gpu.is_some() {
            frame::set_gpu();
        } else {
            frame::present(self.win, &mut self.surf, pw, ph, theme.bg);
        }
        if lost {
            self.gpu = None;
        }

        let had_edge = self.input.pressed || self.input.released;
        self.input.pressed = false;
        if self.input.released {
            self.input.released = false;
            self.ui.active = None;
            self.ui.slider_held = false;
            if let Some(v) = self.local.scale_pending.take() {
                d.cfg.ui_scale = v;
                self.layout(d.cfg, false);
            }
        }
        if sub_before != (self.local.island_tab, self.local.settings_tab, self.local.part) {
            self.scroll[self.tab] = 0.0;
        }
        self.dirty = lost || had_edge || goto_tab.is_some() || confirm || cancel || !out.is_empty();
        if let Some(page) = turn {
            self.go_tour(page, d.cfg);
        }
        let ambient = self.ui.drifting || (self.local.tour.is_some() || self.ui.ambient) && !calm;

        if let Some(t) = goto_tab {
            if t != self.tab {
                self.enter_tab(t);
            }
        }
        if confirm {
            if let Some(sheet) = self.local.sheet.take() {
                match sheet.action {
                    SheetAction::Clean => out.push(Do::Clean),
                    SheetAction::Kill(p, n) => out.push(Do::Kill(p, n)),
                    SheetAction::Reset => out.push(Do::Reset),
                    SheetAction::Uninstall => out.push(Do::Uninstall),
                    SheetAction::Forget => out.push(Do::Forget),
                }
            }
        }
        if cancel {
            self.local.sheet = None;
        }
        self.scenery = ambient && !(fast || self.dirty || slow || self.ui.drifting);
        let motion = if fast || self.dirty {
            Motion::Fast
        } else if ambient {
            Motion::Smooth
        } else if slow {
            Motion::Slow
        } else {
            Motion::Still
        };
        (motion, out)
    }

    pub fn toast(&mut self, text: impl Into<String>, color: Color) {
        self.local.toast = Some((text.into(), color, Instant::now()));
        self.dirty = true;
    }
}

fn window_glyph(p: &mut Painter, which: usize, cx: f32, cy: f32, maximized: bool, c: Color) {
    match which {
        0 => p.line(cx - 5.0, cy, cx + 5.0, cy, 1.1, c),
        1 if maximized => {
            p.stroke(R::new(cx - 5.0, cy - 2.5, 8.0, 8.0), 1.5, 1.1, c);
            p.line(cx - 2.5, cy - 5.0, cx + 5.5, cy - 5.0, 1.1, c);
            p.line(cx + 5.5, cy - 5.0, cx + 5.5, cy + 3.0, 1.1, c);
        }
        1 => p.stroke(R::new(cx - 5.0, cy - 5.0, 10.0, 10.0), 1.5, 1.1, c),
        _ => {
            p.line(cx - 5.0, cy - 5.0, cx + 5.0, cy + 5.0, 1.1, c);
            p.line(cx - 5.0, cy + 5.0, cx + 5.0, cy - 5.0, 1.1, c);
        }
    }
}

fn greeting() -> &'static str {
    match crate::sensors::hour() {
        5..=11 => "Bom dia",
        12..=17 => "Boa tarde",
        _ => "Boa noite",
    }
}

fn side_foot(ui: &mut Ui, d: &mut Data, local: &Local, out: &mut Vec<Do>, r: R) {
    let t = ui.t;
    let card = R::new(r.x, r.y - 86.0, r.w, 86.0);
    ui.card(card);
    ui.p.icon("drop", card.x + 22.0, card.y + 23.0, 20.0, ui.lit());
    ui.p.text("Ilha na tela", R::new(card.x + 39.0, card.y + 6.0, 90.0, 34.0), 12.5, 600, t.text, Align::Left);
    if ui.toggle(id("sidetoggle", 0), card.right() - 54.0, card.y + 12.0, d.cfg.island_on) {
        d.cfg.island_on = !d.cfg.island_on;
    }
    if ui.button(id("sideisland", 0), R::new(card.x + 10.0, card.bottom() - 42.0, card.w - 20.0, 32.0), "Expandir agora", "eye", Kind::Plain) {
        out.push(Do::ToggleIsland);
    }
    if !local.installed {
        let b = R::new(r.x, card.y - 42.0, r.w, 34.0);
        if ui.button(id("sideinstall", 0), b, os("Instalar no Windows", "Instalar no sistema"), "install", Kind::Primary) {
            out.push(Do::Install);
        }
    }
}
