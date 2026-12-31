use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};

use crate::anim::{smooth, Feel};
use crate::app;
use crate::frame;
use crate::gfx::{Align, Gfx, Painter, Surface, R};
use crate::plat::{self, Event, Key, Win};
use crate::theme::{self, Theme};
use crate::ui::{id, Input, Kind, Ui, UiState};
use crate::{install, tools, win, Result, Wait};

const W: f32 = 420.0;
const ART: f32 = 104.0;
const HEAD: f32 = ART + 62.0;
const ROW: f32 = 34.0;
const FOOT: f32 = 62.0;

pub fn wanted(exe: &str) -> bool {
    let name = Path::new(exe).file_stem().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    name.contains("setup") || name.contains("instala")
}

#[derive(Clone, Copy)]
struct Choice {
    desktop: bool,
    autostart: bool,
    tour: bool,
}

#[derive(Clone, PartialEq)]
enum Stage {
    Ready,
    Working,
    Done,
    Failed(String),
}

const STEPS: [&str; 3] = ["Fechando a versão aberta", "Copiando o programa", "Criando os atalhos"];

struct Setup {
    gfx: Gfx,
    win: Win,
    surf: Surface,
    scale: f32,
    ui: UiState,
    input: Input,
    theme: Theme,
    choice: Choice,
    update: bool,
    can_autostart: bool,
    stage: Stage,
    since: Instant,
    clock: f32,
    drawn: Instant,
    dirty: bool,
    step: Arc<AtomicU8>,
    outcome: Arc<Mutex<Option<std::result::Result<PathBuf, String>>>>,
}

impl Setup {
    fn new(gfx: Gfx, win: Win, scale: f32) -> Result<Setup> {
        let update = install::target().exists();
        let can_autostart = tools::autostart_movable();
        Ok(Setup {
            surf: Surface::new(&gfx, 64, 64)?,
            gfx,
            win,
            scale,
            ui: UiState::default(),
            input: Input { x: -100.0, y: -100.0, ..Default::default() },
            theme: theme::make(0, 0, false, false),
            choice: Choice { desktop: !update || install::has_desktop_link(), autostart: tools::autostart_enabled(), tour: true },
            update,
            can_autostart,
            stage: Stage::Ready,
            since: Instant::now(),
            clock: 0.0,
            drawn: Instant::now(),
            dirty: true,
            step: Arc::new(AtomicU8::new(0)),
            outcome: Arc::new(Mutex::new(None)),
        })
    }

    fn height(&self) -> f32 {
        let rows = 1 + u8::from(self.can_autostart) + u8::from(self.update);
        HEAD + rows.max(2) as f32 * ROW + FOOT
    }

    fn go(&mut self, stage: Stage) {
        self.stage = stage;
        self.since = Instant::now();
        self.dirty = true;
    }

    fn begin(&mut self) {
        if !matches!(self.stage, Stage::Ready | Stage::Failed(_)) {
            return;
        }
        self.go(Stage::Working);
        let (choice, step, outcome, set_start) = (self.choice, self.step.clone(), self.outcome.clone(), self.can_autostart);
        step.store(0, Ordering::Relaxed);
        std::thread::spawn(move || {
            let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
            let pause = || std::thread::sleep(Duration::from_millis(260));
            plat::close_running();
            pause();
            step.store(1, Ordering::Relaxed);
            let result = install::install().map(|exe| {
                pause();
                step.store(2, Ordering::Relaxed);
                install::desktop_link(choice.desktop);
                if set_start && choice.autostart != tools::autostart_enabled() {
                    tools::set_autostart(choice.autostart, &exe.display().to_string());
                }
                pause();
                exe
            });
            *outcome.lock().unwrap() = Some(result);
        });
    }

    fn launch(&self, exe: &Path) {
        let exe = exe.display().to_string();
        let mut args = if self.choice.tour { "--wait --tour" } else { "--wait" };
        if tools::start_by_task(&exe) && plat::wait_running(Duration::from_secs(5)) {
            args = if self.choice.tour { "--tour" } else { "" };
        }
        win::shell_open(&exe, args, "open");
    }

    fn draw(&mut self, dt: f32) {
        if plat::is_front(self.win) {
            self.clock += dt;
        }
        let time = self.clock;
        let since = self.since.elapsed().as_secs_f32();
        let (theme, stage, input, update, can_autostart) = (self.theme, self.stage.clone(), self.input, self.update, self.can_autostart);
        let step = self.step.load(Ordering::Relaxed) as usize;
        let tall = self.height();
        let choice = &mut self.choice;
        let state = &mut self.ui;
        state.animating = false;
        let (mut start, mut leave) = (false, false);
        let body = |p: &mut Painter| {
            p.rrect(R::new(0.0, 0.0, W, tall), 0.0, theme.bg);
            let feel = Feel { response: 0.25, damping: 0.9 };
            let mut ui = Ui { p, st: state, t: theme, input, view: R::new(0.0, 0.0, W, tall), enabled: true, dt, feel, calm: false };
            app::poster(&mut ui, R::new(0.0, 0.0, W, ART), time.max(0.01));

            if !matches!(stage, Stage::Working | Stage::Done) {
                let r = R::new(W - 42.0, 0.0, 42.0, 30.0);
                let (clicked, _) = ui.press(id("close", 0), r);
                if ui.hover(r) {
                    ui.p.rrect(r, 0.0, theme::hex(0xC42B1C));
                }
                let (cx, cy) = (r.cx(), r.cy());
                ui.p.line(cx - 4.5, cy - 4.5, cx + 4.5, cy + 4.5, 1.2, theme::WHITE);
                ui.p.line(cx + 4.5, cy - 4.5, cx - 4.5, cy + 4.5, 1.2, theme::WHITE);
                leave |= clicked;
            }

            let x = 22.0;
            let w = W - x * 2.0;
            let (title, sub) = match &stage {
                Stage::Ready if update => ("Atualizar o Oásis", "Seus ajustes continuam como estão."),
                Stage::Ready => ("Instalar o Oásis", "Monitor de desempenho com uma ilha no topo da tela."),
                Stage::Working => (if update { "Atualizando" } else { "Instalando" }, "Leva só um instante."),
                Stage::Done => ("Tudo pronto", if choice.tour { "Abrindo o Oásis com o tutorial." } else { "Abrindo o Oásis." }),
                Stage::Failed(_) => ("Não deu para instalar", "Nada foi mudado no seu computador."),
            };
            ui.p.text(title, R::new(x, ART + 13.0, w, 24.0), 17.0, 700, theme.text, Align::Left);
            ui.p.text(sub, R::new(x, ART + 36.0, w, 17.0), 12.0, 500, theme.text2, Align::Left);

            let top = HEAD;
            let foot = tall - 48.0;
            match &stage {
                Stage::Ready => {
                    let mut rows: Vec<(&str, &mut bool)> = vec![("Criar atalho na área de trabalho", &mut choice.desktop)];
                    if can_autostart {
                        rows.push(("Iniciar com o Windows", &mut choice.autostart));
                    }
                    if update {
                        rows.push(("Mostrar o tutorial ao abrir", &mut choice.tour));
                    }
                    for (i, (label, on)) in rows.into_iter().enumerate() {
                        let y = top + i as f32 * ROW;
                        if i > 0 {
                            ui.p.line(x, y, x + w, y, 1.0, theme.line);
                        }
                        ui.p.text(label, R::new(x, y, w - 60.0, ROW), 12.5, 500, theme.text, Align::Left);
                        if ui.toggle(id("opt", i), x + w - 42.0, y + 6.0, *on) {
                            *on = !*on;
                        }
                    }
                }
                Stage::Failed(why) => {
                    ui.p.text_wrap(why, R::new(x, top + 2.0, w, 60.0), 12.5, 500, theme.text, Align::Left);
                }
                Stage::Working | Stage::Done => {
                    let done = stage == Stage::Done;
                    let goal = if done { 1.0 } else { (step as f32 + 0.6) / STEPS.len() as f32 };
                    let k = ui.anim_from(id("bar", 0), 0.0, goal, Feel { response: 0.45, damping: 1.0 }).clamp(0.0, 1.0);
                    let bar = R::new(x, top + 32.0, w, 5.0);
                    ui.p.rrect(bar, 2.5, theme.card2);
                    ui.p.rrect(R::new(bar.x, bar.y, (bar.w * k).max(5.0), 5.0), 2.5, theme.text);
                    let text = if done { "Instalado" } else { STEPS[step.min(STEPS.len() - 1)] };
                    ui.p.text(text, R::new(x, top + 2.0, w - 60.0, 20.0), 13.0, 500, theme.text, Align::Left);
                    ui.p.text(&format!("{:.0}%", k * 100.0), R::new(x + w - 60.0, top + 2.0, 60.0, 20.0), 13.0, 600, theme.text2, Align::Right);
                }
            }

            if matches!(stage, Stage::Ready | Stage::Failed(_)) {
                let note = concat!("Versão ", env!("CARGO_PKG_VERSION"));
                ui.p.text(note, R::new(x, foot, 120.0, 30.0), 11.5, 500, theme.text2, Align::Left);
                if ui.button(id("no", 0), R::new(W - x - 204.0, foot, 88.0, 30.0), "Cancelar", "", Kind::Plain) {
                    leave = true;
                }
                let label = if stage != Stage::Ready { "Tentar de novo" } else if update { "Atualizar" } else { "Instalar" };
                start |= ui.button(id("yes", 0), R::new(W - x - 108.0, foot, 108.0, 30.0), label, "", Kind::Primary);
            }
            let veil = 1.0 - smooth(since * 6.0);
            if veil > 0.0 {
                ui.p.rrect(R::new(0.0, ART, W, tall - ART), 0.0, theme.bg.alpha(veil));
            }
            ui.p.stroke(R::new(0.5, 0.5, W - 1.0, tall - 1.0), 7.5, 1.0, theme::WHITE.alpha(0.12));
        };
        self.surf.paint(&self.gfx, self.scale, (0.0, 0.0), body);
        self.dirty = self.input.pressed || self.input.released;
        self.input.pressed = false;
        if self.input.released {
            self.input.released = false;
            self.ui.active = None;
        }
        if leave {
            crate::quit();
        }
        if start {
            self.begin();
        }
    }

    fn handle(&mut self, w: Win, e: Event) {
        if w != self.win {
            return;
        }
        let at = |s: &Setup| {
            let (x, y) = plat::cursor_in(s.win);
            (x as f32 / s.scale, y as f32 / s.scale)
        };
        match e {
            Event::Move => {
                (self.input.x, self.input.y) = at(self);
                plat::track_leave(self.win);
            }
            Event::Leave if !self.input.down => (self.input.x, self.input.y) = (-100.0, -100.0),
            Event::LeftDown => {
                let (x, y) = at(self);
                if y < ART && !(y < 30.0 && x > W - 42.0) {
                    plat::drag_window(self.win);
                    return;
                }
                self.input = Input { x, y, down: true, pressed: true, released: false };
                self.ui.active = None;
                plat::capture(self.win);
            }
            Event::LeftUp => {
                (self.input.x, self.input.y) = at(self);
                self.input.down = false;
                self.input.released = true;
                plat::release_capture();
            }
            Event::Key(Key::Enter) => self.begin(),
            Event::Key(Key::Esc) | Event::Close if !matches!(self.stage, Stage::Working | Stage::Done) => crate::quit(),
            Event::DpiChanged => self.place(false),
            _ => {}
        }
        self.dirty = true;
    }

    fn place(&mut self, center: bool) {
        let r = plat::window_rect(self.win);
        let p = if center { plat::cursor() } else { ((r.left + r.right) / 2, (r.top + r.bottom) / 2) };
        let mon = plat::monitor_at(p.0, p.1);
        let work = mon.work;
        self.scale = mon.dpi.min((work.bottom - work.top) as f32 / self.height()).max(0.5);
        let (w, h) = ((W * self.scale).round() as i32, (self.height() * self.scale).round() as i32);
        let (x, y) = if center { ((work.left + work.right - w) / 2, (work.top + work.bottom - h) / 2) } else { (r.left, r.top) };
        plat::place(self.win, x, y, w, h, true);
        self.surf.ensure(&self.gfx, w, h);
        self.dirty = true;
    }

    fn tick(&mut self) -> Wait {
        let outcome = self.outcome.lock().unwrap().take();
        match outcome {
            Some(Ok(exe)) => {
                self.go(Stage::Done);
                self.launch(&exe);
            }
            Some(Err(why)) => self.go(Stage::Failed(why)),
            None => {}
        }
        if self.stage == Stage::Done && self.since.elapsed() > Duration::from_millis(900) {
            crate::quit();
        }
        if plat::minimized(self.win) {
            return Wait::Idle;
        }
        let alive = plat::is_front(self.win) || self.ui.animating || self.stage != Stage::Ready;
        const FRAME: Duration = Duration::from_micros(15_500);
        let gone = self.drawn.elapsed();
        if (alive || self.dirty) && gone + Duration::from_millis(1) >= FRAME {
            self.drawn = Instant::now();
            self.draw(gone.as_secs_f32().min(0.05));
            let (w, h) = plat::client_size(self.win);
            frame::present(self.win, &mut self.surf, w, h, self.theme.bg);
        }
        if alive || self.dirty { Wait::Timer(FRAME.saturating_sub(self.drawn.elapsed())) } else { Wait::Idle }
    }
}

unsafe fn no_live(_: *mut ()) {}

pub fn run() -> Result<()> {
    let gfx = Gfx::new()?;
    let window = plat::setup_window(&gfx)?;
    let mut s = Setup::new(gfx, window, 1.0)?;
    s.place(true);
    s.draw(0.0);
    plat::show(s.win, false);
    plat::run_loop(&mut s, no_live, Setup::handle, Setup::tick, |_| 60);
    Ok(())
}

pub fn shots(gfx: Gfx, dir: &str) -> Result<()> {
    let mut s = Setup::new(gfx, Win(0), 1.0)?;
    s.choice = Choice { desktop: true, autostart: false, tour: true };
    s.can_autostart = true;
    let stages = [
        ("setup-novo", Stage::Ready, false, 0),
        ("setup-atualizar", Stage::Ready, true, 0),
        ("setup-copiando", Stage::Working, false, 1),
        ("setup-pronto", Stage::Done, false, 2),
        ("setup-falha", Stage::Failed("cópia: O arquivo está sendo usado por outro processo.".into()), false, 0),
    ];
    for (name, stage, update, step) in stages {
        s.go(stage);
        s.update = update;
        s.step.store(step, Ordering::Relaxed);
        s.clock = 4.0;
        s.since = Instant::now() - Duration::from_secs(4);
        s.ui.clear_springs();
        s.surf.ensure(&s.gfx, W as i32, s.height() as i32);
        for _ in 0..3 {
            s.draw(3.0);
        }
        s.surf.save_png(&s.gfx, &format!("{dir}/{name}.png"), W as i32, s.height() as i32, 0)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::wanted;

    #[test]
    fn only_the_downloaded_installer_opens_the_setup() {
        assert!(wanted(r"C:\Users\ana\Downloads\Oasis-setup.exe"));
        assert!(wanted(r"C:\Users\ana\Downloads\Oasis-setup (1).exe"));
        assert!(wanted(r"D:\Instalar Oásis.exe"));
        assert!(!wanted(r"C:\setup\Oasis.exe"));
        assert!(!wanted(r"C:\Users\ana\AppData\Local\Programs\Oasis\Oasis.exe"));
    }
}
