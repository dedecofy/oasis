#![cfg_attr(windows, windows_subsystem = "windows")]

mod anim;
mod app;
mod config;
mod diary;
mod fmt;
mod fps;
#[cfg_attr(target_os = "linux", path = "linux/frame.rs")]
mod frame;
#[cfg_attr(target_os = "linux", path = "linux/gfx.rs")]
mod gfx;
#[cfg_attr(target_os = "linux", path = "linux/icon.rs")]
mod icon;
#[cfg_attr(target_os = "linux", path = "linux/install.rs")]
mod install;
mod island;
mod liquid;
#[cfg(target_os = "linux")]
mod linux;
mod media;
mod metrics;
mod panel;
mod plat;
mod sensors;
#[cfg(windows)]
mod setup;
mod snapshot;
mod svg;
mod theme;
mod tools;
mod tween;
mod ui;
#[cfg_attr(target_os = "linux", path = "linux/win.rs")]
mod win;

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use app::{AppWindow, Do, Motion};
use config::*;
use gfx::Gfx;
use island::{Action, Alert, Ctx, Extra, Island, NOTICE};
use media::{Cmd, Media};
use plat::{os, pick, Event, Item, Key, Win};
use sensors::{PowerCfg, Shared, Snapshot};
use theme::Theme;
use tools::{Job, ToolState, Tools};

pub type Result<T> = std::result::Result<T, plat::Error>;

static QUIT: AtomicBool = AtomicBool::new(false);
static PICKED: Mutex<Option<String>> = Mutex::new(None);
static PICKING: AtomicBool = AtomicBool::new(false);

pub fn quit() {
    QUIT.store(true, Ordering::Relaxed);
}

pub fn quitting() -> bool {
    QUIT.load(Ordering::Relaxed)
}

macro_rules! ctx {
    ($s:ident, $theme:expr) => {
        ctx!($s, $theme, &$s.cfg)
    };
    ($s:ident, $theme:expr, $cfg:expr) => {
        Ctx { cfg: $cfg, theme: $theme, snap: &$s.ticker.shown, media: &$s.media_now, gfx: &$s.gfx, extra: &$s.extra }
    };
}

struct Watch {
    temp_hot: bool,
    ram_hot: bool,
    game_pid: u32,
    net_up: Option<bool>,
    on_ac: Option<bool>,
    battery_low: bool,
    volume_seq: u32,
    track_seq: u32,
    done_seq: u32,
    last_auto: Option<Instant>,
    test: usize,
}

pub struct Oásis {
    pub gfx: Gfx,
    pub cfg: Config,
    saved: Config,
    changed_at: Option<Instant>,
    system_light: bool,
    pub shared: Arc<Shared>,
    pub snap: Snapshot,
    media: Arc<Mutex<Media>>,
    pub media_now: Media,
    media_tx: Sender<Cmd>,
    pub tools: Tools,
    pub tool_view: ToolState,
    fps: Arc<fps::FpsState>,
    fps_msg: String,
    pub window: AppWindow,
    pub island: Island,
    main: Win,
    elevated: bool,
    pub extra: Extra,
    watch: Watch,
    hotkeys_on: bool,
    locked_applied: Option<bool>,
    was_locked: bool,
    frame_look: Option<(bool, u32)>,
    motion: Motion,
    last_draw: Option<Instant>,
    island_moving: bool,
    ticker: tween::Ticker,
    pub diary: diary::Diary,
    turning_off: bool,
    last_island: Instant,
    screen_hz: u32,
}

pub enum Wait {
    Idle,
    Timer(Duration),
    VSync,
}

fn power_cfg(c: &Config) -> PowerCfg {
    PowerCfg { tdp: c.cpu_tdp, base: c.base_watts, psu_eff: c.psu_eff, fps_window: c.fps_window }
}

impl Oásis {
    fn theme(&self) -> Theme {
        theme::make(self.cfg.theme, self.cfg.accent, self.system_light, self.cfg.color_metrics)
    }

    pub fn refresh(&mut self) {
        self.snap = self.shared.snap.lock().unwrap().clone();
        if self.snap.clock.is_empty() {
            self.snap.clock = sensors::clock();
        }
        let animate = self.cfg.contando && self.values_on_screen();
        self.ticker.retarget(&self.snap, animate && self.cfg.interval_ms >= 400);
        self.fps_msg = self.fps.error.lock().unwrap().clone();
        self.extra.fps_on = self.fps.active.load(Ordering::Relaxed);
    }

    pub fn draw_window(&mut self, dt: f32) {
        self.last_draw = Some(Instant::now());
        self.window.dirty = false;
        let theme = self.theme();
        let mut data = app::Data {
            theme,
            snap: &self.snap,
            media: &self.media_now,
            tools: &self.tool_view,
            tool_handle: &self.tools,
            fps_on: self.fps.active.load(Ordering::Relaxed),
            fps_msg: &self.fps_msg,
            elevated: self.elevated,
            extra: &self.extra,
            diary: &self.diary,
            cfg: &mut self.cfg,
        };
        let (motion, actions) = self.window.frame(&self.gfx, &mut data, dt);
        self.motion = motion;
        let acted = !actions.is_empty();
        for a in actions {
            self.perform(a);
        }
        self.tool_view = self.tools.lock().unwrap().clone();
        if acted {
            self.window.dirty = true;
        }
    }

    fn remember_window(&mut self) {
        if !self.window.on_screen() {
            return;
        }
        self.cfg.win_max = self.window.maximized();
        if let Some((x, y, w, h)) = self.window.geometry() {
            (self.cfg.win_x, self.cfg.win_y, self.cfg.win_w, self.cfg.win_h) = (x, y, w, h);
        }
    }

    pub fn island_settle(&mut self) {
        let theme = self.theme();
        self.island.settle(&ctx!(self, &theme));
    }

    pub fn island_flip(&mut self, k: f32) {
        let theme = self.theme();
        self.island.pose_flip(&ctx!(self, &theme), k);
    }

    pub fn island_drag(&mut self, dx: f32, dy: f32) {
        let theme = self.theme();
        self.island.pose_drag(&ctx!(self, &theme), dx, dy);
    }

    fn values_on_screen(&self) -> bool {
        self.cfg.island_on && (self.island.view != island::View::Peek || self.cfg.dock == FLOATING || self.island.dragging)
    }

    fn count_values(&mut self) -> bool {
        if !self.ticker.step() {
            return false;
        }
        let list = if self.island.view == island::View::Open { &self.cfg.island_metrics } else { &self.cfg.overlay_metrics };
        if self.ticker.changed(list) {
            self.island.dirty = true;
        }
        true
    }

    pub fn island_render(&mut self) -> (i32, i32, i32, i32) {
        let theme = self.theme();
        self.island.render_now(&ctx!(self, &theme))
    }

    fn island_tick(&mut self, dt: f32) -> bool {
        let theme = self.theme();
        self.island.tick(&ctx!(self, &theme), dt)
    }

    fn alert(&mut self, kind: usize, icon: &'static str, title: &str, detail: &str, value: String, progress: Option<f32>) {
        if !self.cfg.ev_on[kind] || !self.cfg.island_on {
            return;
        }
        if self.cfg.game_quiet && self.diary.playing() && !matches!(kind, EV_TEMP | EV_GAME) {
            return;
        }
        let a = Alert {
            kind,
            icon,
            title: title.to_string(),
            detail: detail.to_string(),
            value,
            color: theme::palette(self.cfg.ev_color[kind]),
            progress,
        };
        let secs = if kind == EV_MEDIA { self.cfg.ev_secs.max(4.5) } else { self.cfg.ev_secs };
        self.island.push_alert(a, secs, self.cfg.notch_player && self.cfg.dock != FLOATING);
    }

    fn notice(&mut self, icon: &'static str, title: &str, detail: &str, color: theme::Color) {
        if !self.cfg.island_on {
            return;
        }
        let a = Alert {
            kind: NOTICE,
            icon,
            title: title.to_string(),
            detail: detail.to_string(),
            value: String::new(),
            color,
            progress: None,
        };
        self.island.push_alert(a, self.cfg.ev_secs.max(4.0), false);
    }

    pub fn test_alert(&mut self) {
        let i = self.watch.test;
        self.watch.test += 1;
        let samples: [(usize, &'static str, &str, &str, &str, Option<f32>); 5] = [
            (EV_TEMP, "thermometer", "GPU quente", "Verifique a ventilação", "86 °C", None),
            (EV_GAME, "gamepad", "Jogo detectado", "exemplo.exe", "144 FPS", None),
            (EV_VOLUME, "volume", "Volume", "", "45%", Some(0.45)),
            (EV_CLEAN, "sparkle", "Memória liberada", "134 programas", "+1,2 GB", None),
            (EV_NET, "wifi-off", "Sem conexão", "Verifique a rede", "off", None),
        ];
        let (kind, icon, title, detail, value, progress) = samples[i % samples.len()];
        let keep = self.cfg.ev_on[kind];
        self.cfg.ev_on[kind] = true;
        self.alert(kind, icon, title, detail, value.to_string(), progress);
        self.cfg.ev_on[kind] = keep;
    }

    fn watch_data(&mut self) {
        let s = self.snap.clone();
        let limit = self.cfg.temp_limit;
        let gpu = s.gpu.temp.unwrap_or(0.0);
        let cpu = s.cpu.temp.unwrap_or(0.0);
        let hottest = gpu.max(cpu);
        if !self.watch.temp_hot && hottest >= limit {
            self.watch.temp_hot = true;
            let who = if gpu >= cpu { "GPU quente" } else { "CPU quente" };
            self.alert(EV_TEMP, "thermometer", who, "Verifique a ventilação", format!("{hottest:.0} °C"), None);
        } else if hottest < limit - 5.0 {
            self.watch.temp_hot = false;
        }
        if !self.watch.ram_hot && s.ram.load >= self.cfg.ram_limit {
            self.watch.ram_hot = true;
            self.alert(EV_RAM, "memory", "Memória quase cheia", &win::bytes(s.ram.used), format!("{:.0}%", s.ram.load), Some(s.ram.load / 100.0));
        } else if s.ram.load < self.cfg.ram_limit - 4.0 {
            self.watch.ram_hot = false;
        }
        if self.cfg.auto_ram
            && s.ram.load >= self.cfg.ram_limit
            && self.watch.last_auto.map_or(true, |t| t.elapsed() > Duration::from_secs(300))
        {
            self.watch.last_auto = Some(Instant::now());
            tools::boost(&self.tools, self.main.0);
        }
        if s.fps.in_game && s.fps.pid != self.watch.game_pid {
            self.watch.game_pid = s.fps.pid;
            let name = s.fps.process.trim_end_matches(".exe").to_string();
            self.alert(EV_GAME, "gamepad", "Jogo detectado", &name, format!("{:.0} FPS", s.fps.fps), None);
        }
        let net_before = self.watch.net_up.filter(|_| s.net.ready);
        if let Some(before) = net_before {
            if before && !s.net.up {
                self.alert(EV_NET, "wifi-off", "Sem conexão", "Verifique a rede", "off".into(), None);
            } else if !before && s.net.up {
                let name = s.net.name.clone();
                self.alert(EV_NET, "wifi", "Conectado", &name, "on".into(), None);
            }
        }
        if s.net.ready {
            self.watch.net_up = Some(s.net.up);
        }
        if let Some(b) = &s.battery {
            if self.watch.on_ac.is_some_and(|v| v != b.on_ac) {
                let title = if b.on_ac { "Carregando" } else { "Na bateria" };
                self.alert(EV_POWER, "battery", title, "", format!("{}%", b.percent), Some(b.percent as f32 / 100.0));
            }
            self.watch.on_ac = Some(b.on_ac);
            if !b.on_ac && b.percent <= 20 && !self.watch.battery_low {
                self.watch.battery_low = true;
                self.alert(EV_POWER, "warning", "Bateria fraca", "Conecte o carregador", format!("{}%", b.percent), Some(b.percent as f32 / 100.0));
            } else if b.on_ac || b.percent > 25 {
                self.watch.battery_low = false;
            }
        }
    }

    fn keep_diary(&mut self) {
        let was = self.diary.playing();
        self.diary.step(&self.snap, sensors::today(), sensors::minute(), self.cfg.game_log);
        let playing = self.diary.playing();
        if playing && !was {
            if self.cfg.game_boost && self.tool_view.job == Job::Idle {
                self.boost();
            }
            if self.cfg.game_power && self.cfg.plan_before == 0 {
                self.cfg.plan_before = tools::fast_plan().unwrap_or(0);
                self.window.dirty = true;
            }
        }
        if self.cfg.plan_before != 0 && (!playing || !self.cfg.game_power) {
            self.restore_plan();
        }
        if self.extra.off_at.is_some_and(|t| Instant::now() >= t) {
            self.extra.off_at = None;
            self.turning_off = tools::shutdown(true);
            self.notice("power", "Desligando em 1 minuto", "Energia > \"Não\" cancela", theme::ORANGE);
        }
    }

    fn restore_plan(&mut self) {
        if self.cfg.plan_before != 0 {
            tools::set_power_plan(self.cfg.plan_before);
            self.cfg.plan_before = 0;
        }
    }

    fn media_changed(&mut self) {
        self.media_now = self.media.lock().unwrap().clone();
        let m = self.media_now.clone();
        if m.volume_seq != self.watch.volume_seq {
            self.watch.volume_seq = m.volume_seq;
            let value = if m.muted { "mudo".to_string() } else { format!("{:.0}%", m.volume * 100.0) };
            self.alert(EV_VOLUME, if m.muted { "muted" } else { "volume" }, "Volume", "", value, Some(if m.muted { 0.0 } else { m.volume }));
        }
        if m.track_seq != self.watch.track_seq {
            self.watch.track_seq = m.track_seq;
            self.alert(EV_MEDIA, "music", &m.title, &m.artist, "♪".into(), None);
        }
    }

    fn tools_changed(&mut self) {
        self.tool_view = self.tools.lock().unwrap().clone();
        self.extra.cleaning = self.tool_view.job == Job::Boost;
        self.island.dirty = true;
        if self.tool_view.done_seq == self.watch.done_seq {
            return;
        }
        self.watch.done_seq = self.tool_view.done_seq;
        let (freed, count) = (self.tool_view.freed, self.tool_view.count);
        match self.tool_view.done_job {
            Job::Boost => {
                let text = format!("+{} liberados de {count} programas", win::bytes(freed));
                self.window.local.result = Some((text, Instant::now()));
                self.alert(EV_CLEAN, "sparkle", "Memória liberada", &format!("{count} programas"), format!("+{}", win::bytes(freed)), None);
            }
            Job::Clean => {
                self.window.toast(format!("{} apagados ({count} arquivos)", win::bytes(freed)), theme::GREEN);
                self.alert(EV_CLEAN, "broom", "Arquivos limpos", &format!("{count} arquivos"), win::bytes(freed), None);
                tools::scan(&self.tools, self.main.0);
            }
            _ => {}
        }
        self.window.dirty = true;
        self.island.dirty = true;
    }

    fn perform(&mut self, a: Do) {
        let main = self.main.0;
        match a {
            Do::Boost => self.boost(),
            Do::Scan => tools::scan(&self.tools, main),
            Do::Clean => tools::clean(&self.tools, main),
            Do::Kill(pids, name) => {
                let n = tools::kill(&pids);
                if n > 0 {
                    self.window.toast(format!("{name} encerrado"), theme::GREEN);
                } else {
                    self.window.toast(format!("Sem permissão para encerrar {name}"), theme::RED);
                }
            }
            Do::Elevate => self.elevate(),
            Do::TestAlert => self.test_alert(),
            Do::ShowGlow => {
                let color = self.theme().accent;
                self.notice("sparkle", "Sua ilha", "Assim está o visual", color);
            }
            Do::PickGame => {
                if !PICKING.swap(true, Ordering::SeqCst) {
                    std::thread::spawn(|| {
                        let out = std::process::Command::new(win::exe_path()).arg("--pick").output();
                        let name = out.ok().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string());
                        *PICKED.lock().unwrap() = name.filter(|n| !n.is_empty());
                        PICKING.store(false, Ordering::SeqCst);
                    });
                }
            }
            Do::ToggleIsland => {
                self.cfg.island_on = true;
                self.island.toggle_open(&mut self.cfg);
            }
            Do::OffIn(min) => {
                if self.turning_off {
                    tools::shutdown(false);
                    self.turning_off = false;
                }
                self.extra.off_min = min;
                self.extra.off_at = (min > 0).then(|| Instant::now() + Duration::from_secs(min as u64 * 60));
                let text = if min == 0 {
                    "O PC não vai mais desligar sozinho".to_string()
                } else {
                    let end = (sensors::minute() + min) % 1440;
                    format!("O PC desliga às {:02}:{:02}", end / 60, end % 60)
                };
                self.window.toast(text, if min == 0 { theme::GRAY } else { theme::ORANGE });
            }
            Do::Forget => {
                self.diary.matches.clear();
                self.diary.save();
            }
            Do::Awake => self.toggle_awake(),
            Do::Install => self.install(),
            Do::Uninstall => {
                self.cfg.save();
                install::uninstall();
                quit();
            }
            Do::Media(c) => {
                let _ = self.media_tx.send(c);
            }
            Do::Autostart(on) => {
                tools::set_autostart(on, &win::exe_path());
                self.window.local.cache.autostart = tools::autostart_enabled();
            }
            Do::Minimize => plat::minimize(self.window.win),
            Do::Maximize => plat::toggle_maximize(self.window.win),
            Do::Close => {
                self.remember_window();
                if self.cfg.close_to_tray {
                    self.window.hide(&self.gfx);
                } else {
                    quit();
                }
            }
            Do::Reset => {
                self.cfg = Config { toured: true, plan_before: self.cfg.plan_before, ..Config::default() };
                self.window.layout(&self.cfg, true);
            }
        }
    }

    fn island_action(&mut self, a: Action) {
        match a {
            Action::OpenApp => self.window.show(&self.cfg),
            Action::Metric(m) => {
                let (tab, part) = app::place(m);
                self.window.show(&self.cfg);
                self.window.local.open_part = Some(part);
                self.window.enter_tab(tab);
            }
            Action::Media(c) => {
                let _ = self.media_tx.send(c);
            }
            Action::Boost => self.boost(),
            Action::Capture => {
                win::shell_open(win::SCREENSHOT, "", "open");
            }
            Action::Awake => self.toggle_awake(),
            Action::Tasks => {
                win::shell_open(win::TASKS, "", "open");
            }
            Action::Elevate => self.elevate(),
            Action::Changed => {}
        }
        self.window.dirty = true;
    }

    fn boost(&mut self) {
        tools::boost(&self.tools, self.main.0);
        self.extra.cleaning = true;
        self.island.dirty = true;
    }

    fn toggle_awake(&mut self) {
        self.extra.awake = !self.extra.awake;
        let on = self.extra.awake;
        plat::keep_awake(on);
        self.island.dirty = true;
    }

    fn install(&mut self) {
        self.cfg.save();
        match install::install() {
            Ok(exe) if plat::reopen(&exe.display().to_string()) => quit(),
            Ok(_) => self.window.toast(os("Instalado. Abra pelo menu Iniciar", "Instalado. Abra pelo menu de aplicativos"), theme::GREEN),
            Err(e) => self.window.toast(format!("Não foi possível instalar ({e})"), theme::RED),
        }
    }

    fn elevate(&mut self) {
        self.cfg.save();
        if plat::elevate() {
            quit();
        } else {
            self.window.toast("Permissão de administrador negada", theme::ORANGE);
        }
    }

    fn mouse(&mut self, f: impl FnOnce(&mut Island, &Ctx, &mut Config) -> Option<Action>) {
        let theme = self.theme();
        let frozen = self.cfg.clone();
        let ctx = ctx!(self, &theme, &frozen);
        let action = f(&mut self.island, &ctx, &mut self.cfg);
        if let Some(a) = action {
            self.island_action(a);
        }
    }

    fn handle(&mut self, w: Win, e: Event) {
        let is_island = w == self.island.win;
        let is_app = w == self.window.win;
        match e {
            Event::TrayLost if is_app => plat::tray(self.window.win, true),
            Event::LeftDown if is_island => self.mouse(|i, c, _| i.mouse_down(c)),
            Event::LeftUp if is_island => self.mouse(|i, c, cfg| i.mouse_up(c, cfg)),
            Event::Move if is_island => {
                if let Some(a) = self.island.mouse_move(&mut self.cfg) {
                    self.island_action(a);
                }
            }
            Event::RightUp if is_island => self.mouse(|i, c, cfg| i.menu(c, cfg)),
            Event::CaptureLost if is_island => {
                if !plat::has_capture(self.island.win) {
                    self.island.capture_lost();
                }
            }
            Event::Wheel(steps) if is_island => {
                if plat::ctrl_down() {
                    self.cfg.opacity = (self.cfg.opacity + steps * 0.05).clamp(0.2, 1.0);
                    self.island.dirty = true;
                }
            }
            Event::LeftDown if is_app => {
                plat::capture(self.window.win);
                self.window.mouse_down();
                self.draw_window(0.008);
            }
            Event::LeftUp if is_app => {
                plat::release_capture();
                self.window.mouse_up();
                self.draw_window(0.008);
            }
            Event::Move if is_app => {
                self.window.mouse_move();
                plat::track_leave(self.window.win);
            }
            Event::Leave if is_app => self.window.mouse_leave(),
            Event::Wheel(steps) if is_app => self.window.wheel(steps),
            Event::Size if is_app => {
                self.window.sync_size();
                self.remember_window();
            }
            Event::SizeDone if is_app => self.remember_window(),
            Event::DpiChanged if is_app => self.window.rescale(&self.cfg),
            Event::Paint if is_app => self.window.dirty = true,
            Event::Key(k) if is_app => {
                if self.window.tour_key(k, &mut self.cfg) {
                } else if k == Key::Esc && self.window.local.sheet.take().is_some() {
                    self.window.dirty = true;
                }
            }
            Event::Close => self.perform(Do::Close),
            Event::HotIsland | Event::HotLock => {
                if e == Event::HotIsland {
                    self.cfg.island_on = !self.cfg.island_on;
                } else {
                    self.cfg.locked = !self.cfg.locked;
                }
                self.island.dirty = true;
                self.window.dirty = true;
            }
            Event::ShowApp | Event::TrayClick => self.window.show(&self.cfg),
            Event::ShowTour => {
                self.window.local.tour = Some(0);
                self.window.show(&self.cfg);
            }
            Event::Quit => quit(),
            Event::TrayMenu => self.tray_menu(),
            #[cfg(target_os = "linux")]
            Event::TrayPick(id) => self.tray_pick(id),
            Event::Display => {
                self.system_light = plat::system_light();
                self.screen_hz = plat::refresh_rate();
                self.window.dirty = true;
                self.island.dirty = true;
            }
            Event::Data => {
                self.refresh();
                self.keep_diary();
                self.watch_data();
                self.window.dirty = true;
                if self.island.view != island::View::Peek || self.cfg.dock == FLOATING || self.island.dragging {
                    self.island.dirty = true;
                }
            }
            Event::Media => {
                self.media_changed();
                self.window.dirty = true;
                self.island.dirty = true;
            }
            Event::Tools => self.tools_changed(),
            _ => {}
        }
    }

    fn tray_menu(&mut self) {
        let items = [
            pick(1, "Abrir o Oásis", false),
            pick(2, "Mostrar ilha\tCtrl+Shift+G", self.cfg.island_on),
            pick(3, "Cliques atravessam a ilha\tCtrl+Shift+L", self.cfg.locked),
            pick(4, "Liberar memória", false),
            Item::Line,
            pick(9, "Sair", false),
        ];
        let id = plat::menu(&self.gfx, self.window.win, &items);
        self.tray_pick(id);
    }

    fn tray_pick(&mut self, id: usize) {
        match id {
            1 => self.window.show(&self.cfg),
            2 => self.cfg.island_on = !self.cfg.island_on,
            3 => self.cfg.locked = !self.cfg.locked,
            4 => self.boost(),
            9 => quit(),
            _ => {}
        }
        self.island.dirty = true;
        self.window.dirty = true;
    }

    fn sync(&mut self) {
        let picked = PICKED.lock().ok().and_then(|mut p| p.take());
        if let Some(name) = picked {
            self.cfg.game_no.retain(|n| !n.eq_ignore_ascii_case(&name));
            if !self.cfg.game_yes.iter().any(|n| n.eq_ignore_ascii_case(&name)) {
                self.cfg.game_yes.push(name);
            }
            self.window.dirty = true;
        }
        let c = &self.cfg;
        win::BITS.store(c.net_bits, Ordering::Relaxed);
        fps::set_rules(c.game_list_only, c.game_fullscreen, &c.game_yes, &c.game_no);
        self.shared.interval_ms.store(self.cfg.interval_ms, Ordering::Relaxed);
        *self.shared.cfg.lock().unwrap() = power_cfg(&self.cfg);
        let lists = matches!(self.window.tab, app::HOME | app::PROGRAMS);
        self.shared.want_procs.store(self.window.on_screen() && lists, Ordering::Relaxed);
        let th = self.theme();
        let look = (th.dark, frame::colorref(th.line));
        if self.frame_look != Some(look) {
            self.frame_look = Some(look);
            frame::apply_theme(self.window.win, th.dark, th.line);
        }
        let through = self.cfg.locked && !plat::ctrl_down();
        if self.locked_applied != Some(through) {
            self.locked_applied = Some(through);
            self.island.set_locked(through);
        }
        if self.was_locked != self.cfg.locked {
            self.was_locked = self.cfg.locked;
            if self.cfg.locked {
                self.notice("ghost", "Cliques atravessam", "Ctrl+Shift+L desfaz", theme::ORANGE);
            } else {
                self.notice("cursor", "Ilha clicável de novo", "", theme::GREEN);
            }
        }
        if self.hotkeys_on != self.cfg.hotkeys {
            self.hotkeys_on = self.cfg.hotkeys;
            plat::hotkeys(self.window.win, self.hotkeys_on);
        }
        if self.cfg != self.saved {
            self.saved = self.cfg.clone();
            self.changed_at = Some(Instant::now());
            self.island.dirty = true;
            plat::tray_state(self.cfg.island_on, self.cfg.locked);
        }
        if self.changed_at.is_some_and(|t| t.elapsed() > Duration::from_millis(800)) {
            self.changed_at = None;
            self.cfg.save();
        }
    }

    fn rate(&self) -> u32 {
        let hz = if self.cfg.anim_fps == 0 { self.screen_hz } else { self.cfg.anim_fps };
        hz.clamp(self.screen_hz.clamp(30, 120), 200)
    }

    fn tick(&mut self) -> Wait {
        const SLACK: Duration = Duration::from_micros(800);
        self.sync();
        let hz = self.rate();
        let frame = Duration::from_secs_f64(1.0 / hz as f64);
        let vsync = hz.abs_diff(self.screen_hz) <= 1;
        let early = if vsync { frame / 2 } else { SLACK.min(frame / 4) };

        let since = self.last_island.elapsed();
        let counting = self.count_values();
        if !self.island_moving || since + early >= frame {
            let dt = if self.island_moving { since.as_secs_f32().min(0.05) } else { frame.as_secs_f32() };
            self.last_island = Instant::now();
            self.island_moving = self.island_tick(dt);
        }
        let mut full = self.island_moving;
        let mut next = self.island_moving.then(|| frame.saturating_sub(self.last_island.elapsed()));
        if let Some(pace) = self.island.pace {
            next = Some(next.map_or(pace, |n| n.min(pace)));
        }
        if counting {
            let pace = Duration::from_micros(if self.island.view == island::View::Open { 33_000 } else { 16_600 });
            next = Some(next.map_or(pace, |n| n.min(pace)));
        }

        if self.window.on_screen() {
            if let Some(period) = self.window_period(frame) {
                let since = self.last_draw.map_or(Duration::from_secs(1), |t| t.elapsed());
                if since + early >= period {
                    let idle = since > Duration::from_millis(100);
                    let dt = if idle { period } else { since };
                    self.draw_window(dt.as_secs_f32().min(0.05));
                }
            }
            if let Some(period) = self.window_period(frame) {
                full |= period == frame;
                let rest = period.saturating_sub(self.last_draw.map_or(period, |t| t.elapsed()));
                next = Some(next.map_or(rest, |n| n.min(rest)));
            }
        }
        match next {
            None => Wait::Idle,
            Some(_) if vsync && full => Wait::VSync,
            Some(rest) => Wait::Timer(rest),
        }
    }

    fn window_period(&self, frame: Duration) -> Option<Duration> {
        if self.window.dirty || self.motion == Motion::Fast {
            Some(frame)
        } else if self.motion == Motion::Smooth {
            Some(Duration::from_micros(15_500).max(frame))
        } else if self.motion == Motion::Slow {
            Some(Duration::from_micros(33_000).max(frame))
        } else {
            None
        }
    }
    fn live(&mut self) {
        if self.window.sync_size() {
            self.last_draw = None;
        }
        self.tick();
    }
}

unsafe fn live_frame(data: *mut ()) {
    (*(data as *mut Oásis)).live();
}
fn run() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let flag = |f: &str| args.iter().position(|a| a == f);
    let value = |f: &str, n: usize| flag(f).and_then(|i| args.get(i + n)).cloned();

    plat::init()?;
    if let (Some(secs), Some(path)) = (value("--fps-test", 1), value("--fps-test", 2)) {
        fps::selftest(secs.parse().unwrap_or(8), &path);
        return Ok(());
    }
    if let (Some(n), Some(path)) = (value("--sensores", 1), value("--sensores", 2)) {
        sensors::dump(n.parse().unwrap_or(5), &path);
        return Ok(());
    }
    if flag("--uninstall").is_some() {
        install::uninstall_dialog();
        return Ok(());
    }
    if flag("--install").is_some() {
        let quiet = flag("--quiet").is_some();
        let (text, failed) = match install::install() {
            Ok(exe) => {
                plat::close_running();
                if !quiet {
                    plat::reopen(&exe.display().to_string());
                    return Ok(());
                }
                ("Oásis instalado.".to_string(), false)
            }
            Err(e) => (format!("Não foi possível instalar: {e}"), true),
        };
        if !quiet {
            plat::message(&text, failed);
        }
        return Ok(());
    }
    if flag("--pick").is_some() {
        if let Some(name) = win::pick_program() {
            use std::io::Write;
            let _ = std::io::stdout().write_all(name.as_bytes());
        }
        return Ok(());
    }
    #[cfg(windows)]
    if flag("--setup").is_some() || args.is_empty() && setup::wanted(&win::exe_path()) {
        return setup::run();
    }
    install::set_identity();
    let gfx = Gfx::new()?;
    if let Some(exe) = value("--stamp", 1) {
        return icon::stamp(&gfx, &exe);
    }
    let snapshot_dir = value("--snapshot", 1);
    let replace = flag("--replace").is_some();
    if replace {
        plat::replace_running();
    }
    if snapshot_dir.is_none() && !plat::single_instance(replace || flag("--wait").is_some(), flag("--hidden").is_some(), flag("--tour").is_some()) {
        return Ok(());
    }

    let mut cfg = if snapshot_dir.is_some() { Config::default() } else { Config::load() };
    let (app_win, island_win) = plat::windows(&gfx)?;

    let shared = Arc::new(Shared {
        snap: Mutex::new(Snapshot::default()),
        interval_ms: AtomicU32::new(cfg.interval_ms),
        want_procs: AtomicBool::new(false),
        cfg: Mutex::new(power_cfg(&cfg)),
    });
    let fps_state = fps::FpsState::new();
    let elevated = win::is_elevated();
    if snapshot_dir.is_none() {
        if elevated || cfg!(target_os = "linux") {
            fps::start(fps_state.clone());
        }
        #[cfg(windows)]
        install::tidy();
        if elevated {
            plat::adopt_install();
        }
    }
    let notify = app_win.0;
    sensors::start(shared.clone(), fps_state.clone(), notify);
    let media_state = Arc::new(Mutex::new(Media::default()));
    let media_tx = media::start(media_state.clone(), notify);

    if cfg.float_x == 300 && cfg.float_y == 200 {
        cfg.float_x = plat::primary_width() / 2;
    }

    let mut app_window = AppWindow::new(&gfx, app_win)?;
    app_window.layout(&cfg, cfg.win_x == -1);
    let island = Island::new(&gfx, island_win)?;
    let mut g = Oásis {
        saved: cfg.clone(),
        changed_at: None,
        system_light: plat::system_light(),
        shared,
        snap: Snapshot::default(),
        media: media_state,
        media_now: Media::default(),
        media_tx,
        tools: Arc::new(Mutex::new(ToolState::default())),
        tool_view: ToolState::default(),
        fps: fps_state,
        fps_msg: String::new(),
        window: app_window,
        island,
        main: app_win,
        elevated,
        extra: Extra { elevated, ..Default::default() },
        was_locked: cfg.locked,
        watch: Watch {
            temp_hot: false,
            ram_hot: false,
            game_pid: 0,
            net_up: None,
            on_ac: None,
            battery_low: false,
            volume_seq: 0,
            track_seq: 0,
            done_seq: 0,
            last_auto: None,
            test: 0,
        },
        hotkeys_on: false,
        locked_applied: None,
        frame_look: None,
        motion: Motion::Still,
        last_draw: None,
        island_moving: false,
        ticker: Default::default(),
        diary: if snapshot_dir.is_some() { diary::sample(sensors::today()) } else { diary::Diary::load() },
        turning_off: false,
        last_island: Instant::now(),
        screen_hz: plat::refresh_rate(),
        cfg,
        gfx,
    };
    g.refresh();

    if let Some(dir) = snapshot_dir {
        return snapshot::run(&mut g, &dir);
    }

    plat::tray(g.window.win, true);
    plat::tray_state(g.cfg.island_on, g.cfg.locked);
    let tour = flag("--tour").is_some();
    if tour {
        g.window.local.tour = Some(0);
    }
    if tour || flag("--hidden").is_none() && !g.cfg.start_hidden {
        g.window.show(&g.cfg);
    }
    plat::run_loop(&mut g, live_frame, Oásis::handle, Oásis::tick, Oásis::rate);
    g.remember_window();
    g.restore_plan();
    g.diary.close(g.cfg.game_log);
    g.cfg.save();
    plat::tray(g.window.win, false);
    fps::stop_if_owner(&g.fps);
    Ok(())
}

fn main() {
    if let Err(e) = run() {
        plat::message(&format!("O Oásis não conseguiu iniciar:\n{e}"), true);
    }
}
