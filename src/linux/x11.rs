use std::cell::{Cell, RefCell};
use std::ffi::{c_int, c_long, c_uint, c_ulong, c_void};
use std::io::{Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use super::{Event, Key, Mon, Rect, Wake, Win};
use crate::frame::{self, Area};
use crate::gfx::Gfx;
use crate::linux::c;
use crate::linux::image::Image;
use crate::linux::xlib::*;
use crate::linux::{bus, tray, wayland};
use crate::{icon, install, win, Result, Wait};

pub use crate::linux::menu::menu;
pub use crate::linux::single::{close_running, replace_running, single_instance};

pub struct Error(String);

impl From<&str> for Error {
    fn from(s: &str) -> Self {
        Error(s.to_string())
    }
}
impl From<String> for Error {
    fn from(s: String) -> Self {
        Error(s)
    }
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::fmt::Debug for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

macro_rules! atoms {
    ($($field:ident = $name:literal,)*) => {
        #[allow(non_snake_case)]
        pub struct Atoms { $(pub $field: Atom,)* }
        impl Atoms {
            unsafe fn load(d: *mut Display) -> Atoms {
                Atoms { $($field: XInternAtom(d, concat!($name, "\0").as_ptr() as *const _, 0),)* }
            }
        }
    };
}

atoms! {
    active = "_NET_ACTIVE_WINDOW",
    desktop = "_NET_CURRENT_DESKTOP",
    workarea = "_NET_WORKAREA",
    workareas = "_GTK_WORKAREAS_D0",
    state = "_NET_WM_STATE",
    max_h = "_NET_WM_STATE_MAXIMIZED_HORZ",
    max_v = "_NET_WM_STATE_MAXIMIZED_VERT",
    hidden = "_NET_WM_STATE_HIDDEN",
    fullscreen = "_NET_WM_STATE_FULLSCREEN",
    above = "_NET_WM_STATE_ABOVE",
    kind = "_NET_WM_WINDOW_TYPE",
    kind_normal = "_NET_WM_WINDOW_TYPE_NORMAL",
    kind_notice = "_NET_WM_WINDOW_TYPE_NOTIFICATION",
    kind_menu = "_NET_WM_WINDOW_TYPE_POPUP_MENU",
    kind_utility = "_NET_WM_WINDOW_TYPE_UTILITY",
    kind_desktop = "_NET_WM_WINDOW_TYPE_DESKTOP",
    pid = "_NET_WM_PID",
    name = "_NET_WM_NAME",
    icon = "_NET_WM_ICON",
    opaque = "_NET_WM_OPAQUE_REGION",
    ping = "_NET_WM_PING",
    user_time = "_NET_WM_USER_TIME",
    moveresize = "_NET_WM_MOVERESIZE",
    motif = "_MOTIF_WM_HINTS",
    protocols = "WM_PROTOCOLS",
    delete = "WM_DELETE_WINDOW",
    wm_state = "WM_STATE",
    utf8 = "UTF8_STRING",
    resources = "RESOURCE_MANAGER",
    compositor = "_NET_WM_CM_S0",
    no_shadow = "_COMPTON_SHADOW",
}
const ATOM: Atom = 4;
const CARDINAL: Atom = 6;
const ANY: Atom = 0;

static ATOMS: OnceLock<Atoms> = OnceLock::new();
pub static LAST_ERROR: AtomicI32 = AtomicI32::new(0);

unsafe extern "C" fn ignore(_: *mut Display, _: *mut c_void) -> c_int {
    LAST_ERROR.store(1, Ordering::Relaxed);
    0
}

thread_local! {
    static LINK: Cell<*mut Display> = const { Cell::new(std::ptr::null_mut()) };
    static UI: RefCell<Option<Ui>> = const { RefCell::new(None) };
}

pub fn link() -> *mut Display {
    LINK.with(|l| {
        if l.get().is_null() {
            unsafe {
                XInitThreads();
                let d = XOpenDisplay(std::ptr::null());
                if !d.is_null() {
                    XSetErrorHandler(Some(ignore));
                    ATOMS.get_or_init(|| Atoms::load(d));
                }
                l.set(d);
            }
        }
        l.get()
    })
}

pub fn atoms() -> &'static Atoms {
    ATOMS.get().expect("sem conexao com o servidor")
}

pub fn prop(d: *mut Display, w: Id, name: Atom) -> Vec<c_long> {
    unsafe {
        let (mut kind, mut format, mut n, mut left) = (0, 0, 0, 0);
        let mut data = std::ptr::null_mut();
        let r = XGetWindowProperty(d, w, name, 0, 4096, 0, ANY, &mut kind, &mut format, &mut n, &mut left, &mut data);
        if r != 0 || data.is_null() {
            return Vec::new();
        }
        let out = if format == 32 { std::slice::from_raw_parts(data as *const c_long, n as usize).to_vec() } else { Vec::new() };
        XFree(data as *mut _);
        out
    }
}

fn set_prop(d: *mut Display, w: Id, name: Atom, kind: Atom, v: &[c_long]) {
    unsafe {
        XChangeProperty(d, w, name, kind, 32, 0, v.as_ptr() as *const _, v.len() as c_int);
    }
}

fn ask_wm(d: *mut Display, w: Id, kind: Atom, data: [c_long; 5]) {
    unsafe {
        let mut e = XEvent::default();
        e.client = XClientMessageEvent { kind: CLIENT_MESSAGE, serial: 0, send_event: 1, display: d, window: w, message_type: kind, format: 32, data };
        XSendEvent(d, XDefaultRootWindow(d), 0, MASK_SUBSTRUCTURE, &mut e);
        XFlush(d);
    }
}

static INBOX: Mutex<Vec<Event>> = Mutex::new(Vec::new());
static BELL: OnceLock<(UnixStream, UnixStream)> = OnceLock::new();
static BELL_FD: AtomicI32 = AtomicI32::new(-1);

fn bell() -> &'static (UnixStream, UnixStream) {
    BELL.get_or_init(|| {
        let pair = UnixStream::pair().expect("sem descritores livres");
        let _ = (pair.0.set_nonblocking(true), pair.1.set_nonblocking(true));
        BELL_FD.store(pair.1.as_raw_fd(), Ordering::Relaxed);
        pair
    })
}

pub fn deliver(e: Event) {
    let mut inbox = INBOX.lock().unwrap();
    if !inbox.contains(&e) {
        inbox.push(e);
        let _ = (&bell().1).write(&[1]);
    }
}

pub fn post(_to: isize, what: Wake) {
    deliver(match what {
        Wake::Data => Event::Data,
        Wake::Media => Event::Media,
        Wake::Tools => Event::Tools,
    });
}

extern "C" fn on_signal(_: c_int) {
    crate::quit();
    let fd = BELL_FD.load(Ordering::Relaxed);
    if fd >= 0 {
        unsafe { c::write(fd, [1u8].as_ptr() as *const c_void, 1) };
    }
}

struct App {
    id: Id,
    size: (i32, i32),
    pos: (i32, i32),
    moved: bool,
    mapped: bool,
    maximized: bool,
    minimized: bool,
    focused: bool,
    image: Option<Image>,
    row: Vec<u32>,
    min: (i32, i32),
    title_press: Option<(i32, i32)>,
    last_title: Option<(Instant, i32, i32)>,
    cursor: Id,
}

struct Float {
    id: Id,
    at: (i32, i32, i32, i32),
    drawn: (i32, i32, i32, i32),
    image: Option<Image>,
    mapped: bool,
    through: bool,
    input: Vec<XRectangle>,
    bounds: Vec<XRectangle>,
    blank: bool,
    phase: Phase,
    layer: Option<Layer>,
    want: (i32, i32, i32, i32),
    dim: u32,
    anchor: (i32, i32, i32, i32),
    still: Option<Instant>,
    placed: Option<Instant>,
    left: Option<Instant>,
}

struct Layer {
    id: Id,
    at: (i32, i32, i32, i32),
    drawn: (i32, i32, i32, i32),
    image: Image,
}

#[derive(Clone, Copy, PartialEq)]
enum Phase {
    Rest,
    Warm(Instant, bool),
    Swap(Instant),
    Air(Instant),
    Out(Instant),
}

const WARM: Duration = Duration::from_millis(70);
const OVERLAP: Duration = Duration::from_millis(34);
const SETTLE: Duration = Duration::from_millis(180);
const SLACK: i32 = 64;

struct Ui {
    d: *mut Display,
    root: Id,
    visual: *mut Visual,
    depth: i32,
    colormap: Id,
    app: App,
    island: Float,
    queue: Vec<(Win, Event)>,
    pointer: Option<(i32, i32, c_uint)>,
    over: bool,
    captured: Option<Win>,
    mons: Vec<Mon>,
    primary: usize,
    dpi: f32,
    composited: bool,
    randr: c_int,
    keys: Option<(c_int, c_int)>,
    last_key: Option<Instant>,
    cursors: Vec<(c_uint, Id)>,
    awake: Option<Instant>,
}

fn with<R: Default>(f: impl FnOnce(&mut Ui) -> R) -> R {
    UI.with(|u| u.borrow_mut().as_mut().map(f).unwrap_or_default())
}

pub struct Kit {
    pub d: *mut Display,
    pub visual: *mut Visual,
    pub depth: i32,
    pub colormap: Id,
    pub composited: bool,
}

pub fn kit() -> Option<Kit> {
    UI.with(|u| u.borrow().as_ref().map(|u| Kit { d: u.d, visual: u.visual, depth: u.depth, colormap: u.colormap, composited: u.composited }))
}

pub fn menu_kind() -> Atom {
    atoms().kind_menu
}

impl Kit {
    pub unsafe fn loose(&self, x: i32, y: i32, w: i32, h: i32, mask: c_long, kind: Atom) -> Id {
        let mut a = XSetWindowAttributes {
            bit_gravity: 10,
            override_redirect: 1,
            event_mask: mask,
            colormap: self.colormap,
            ..Default::default()
        };
        let what = CW_BORDER_PIXEL | 1 << 1 | CW_BIT_GRAVITY | CW_OVERRIDE | CW_EVENT_MASK | CW_COLORMAP;
        let root = XDefaultRootWindow(self.d);
        let id = XCreateWindow(self.d, root, x, y, w.max(1) as c_uint, h.max(1) as c_uint, 0, self.depth, 1, self.visual, what, &mut a);
        let t = atoms();
        set_prop(self.d, id, t.kind, ATOM, &[kind as c_long]);
        set_prop(self.d, id, t.no_shadow, CARDINAL, &[0]);
        set_prop(self.d, id, t.pid, CARDINAL, &[std::process::id() as c_long]);
        id
    }
}

impl Ui {
    fn push(&mut self, w: Win, e: Event) {
        if e == Event::Move && self.queue.last() == Some(&(w, e)) {
            return;
        }
        self.queue.push((w, e));
    }

    fn app_win(&self) -> Win {
        Win(self.app.id as isize)
    }

    fn read_state(&mut self) {
        let t = atoms();
        let list = prop(self.d, self.app.id, t.state);
        let has = |a: Atom| list.contains(&(a as c_long));
        self.app.maximized = has(t.max_h) && has(t.max_v);
        let icon = prop(self.d, self.app.id, t.wm_state).first() == Some(&3);
        self.app.minimized = self.app.mapped && (has(t.hidden) || icon);
    }

    fn input(&mut self, e: &XInputEvent) {
        self.pointer = None;
        let w = Win(e.window as isize);
        let app = e.window == self.app.id;
        match e.kind {
            ENTER => {
                self.over = true;
                self.island.left = None;
            }
            LEAVE if !app && matches!(self.island.phase, Phase::Air(_)) => self.island.left = Some(Instant::now()),
            LEAVE => {
                if e.state == 0 && self.captured.is_none() {
                    self.over = false;
                    self.push(w, Event::Leave);
                }
            }
            MOTION => {
                self.over = true;
                self.island.left = None;
                if app {
                    self.app_motion(e);
                }
                self.push(w, Event::Move);
            }
            BUTTON_PRESS => match e.detail {
                1 if app && self.title_down(e) => {}
                1 => self.push(w, Event::LeftDown),
                4 => self.push(w, Event::Wheel(1.0)),
                5 => self.push(w, Event::Wheel(-1.0)),
                _ => {}
            },
            BUTTON_RELEASE => match e.detail {
                1 if self.app.title_press.take().is_some() && app => {}
                1 => self.push(w, Event::LeftUp),
                3 => self.push(w, Event::RightUp),
                _ => {}
            },
            KEY_PRESS => {
                let hot = self.keys.filter(|_| e.state & (CONTROL | SHIFT) == CONTROL | SHIFT);
                if let Some(k) = hot {
                    let code = e.detail as c_int;
                    if code == k.0 || code == k.1 {
                        let fresh = self.last_key.map_or(true, |t| t.elapsed() > Duration::from_millis(550));
                        self.last_key = Some(Instant::now());
                        if fresh {
                            let main = self.app_win();
                            self.push(main, if code == k.0 { Event::HotIsland } else { Event::HotLock });
                        }
                        return;
                    }
                }
                let mut copy = *e;
                let key = match unsafe { XLookupKeysym(&mut copy, 0) } {
                    0xff1b => Key::Esc,
                    0xff51 => Key::Left,
                    0xff53 => Key::Right,
                    0xff0d | 0xff8d => Key::Enter,
                    _ => return,
                };
                self.push(w, Event::Key(key));
            }
            _ => {}
        }
    }

    fn title_down(&mut self, e: &XInputEvent) -> bool {
        let (w, h) = self.app.size;
        match frame::area(e.x, e.y, w, h, self.app.maximized) {
            Area::Inside => false,
            Area::Edge(side) => {
                self.move_resize(e, side);
                true
            }
            Area::Title => {
                let near = |t: &(Instant, i32, i32)| {
                    t.0.elapsed() < Duration::from_millis(400) && (t.1 - e.x_root).abs() < 6 && (t.2 - e.y_root).abs() < 6
                };
                if self.app.last_title.take().is_some_and(|t| near(&t)) {
                    self.toggle_maximize();
                    return true;
                }
                self.app.last_title = Some((Instant::now(), e.x_root, e.y_root));
                self.app.title_press = Some((e.x_root, e.y_root));
                true
            }
        }
    }

    fn app_motion(&mut self, e: &XInputEvent) {
        if let Some((x, y)) = self.app.title_press {
            if (e.x_root - x).abs() > 3 || (e.y_root - y).abs() > 3 {
                self.app.title_press = None;
                self.app.last_title = None;
                self.move_resize(e, 8);
            }
            return;
        }
        if e.state & BUTTON1 != 0 {
            return;
        }
        let (w, h) = self.app.size;
        let shape = match frame::area(e.x, e.y, w, h, self.app.maximized) {
            Area::Edge(side) => [134, 138, 136, 96, 14, 16, 12, 70][side as usize & 7],
            _ => 68,
        };
        self.set_cursor(shape);
    }

    fn set_cursor(&mut self, shape: c_uint) {
        let id = match self.cursors.iter().find(|c| c.0 == shape) {
            Some(c) => c.1,
            None => {
                let id = unsafe { XCreateFontCursor(self.d, shape) };
                self.cursors.push((shape, id));
                id
            }
        };
        if self.app.cursor != id {
            self.app.cursor = id;
            unsafe { XDefineCursor(self.d, self.app.id, id) };
        }
    }

    fn move_resize(&mut self, e: &XInputEvent, side: i64) {
        unsafe { XUngrabPointer(self.d, e.time) };
        ask_wm(self.d, self.app.id, atoms().moveresize, [e.x_root as c_long, e.y_root as c_long, side as c_long, 1, 1]);
    }

    fn toggle_maximize(&mut self) {
        let t = atoms();
        ask_wm(self.d, self.app.id, t.state, [2, t.max_h as c_long, t.max_v as c_long, 1, 0]);
    }

    pub fn take(&mut self, e: &XEvent) {
        let t = atoms();
        let main = self.app_win();
        let kind = unsafe { e.kind };
        match kind {
            KEY_PRESS | BUTTON_PRESS | BUTTON_RELEASE | MOTION | ENTER | LEAVE => {
                let i = unsafe { e.input };
                self.input(&i);
            }
            FOCUS_IN | FOCUS_OUT => {
                self.app.focused = kind == FOCUS_IN;
                self.push(main, Event::Paint);
            }
            EXPOSE => {
                let x = unsafe { e.expose };
                if x.count > 0 {
                    return;
                }
                if x.window == self.app.id {
                    if let Some(i) = &mut self.app.image {
                        i.stale = true;
                    }
                    self.push(main, Event::Paint);
                } else if x.window == self.island.id {
                    let (_, _, w, h) = self.island.at;
                    if let Some(i) = &self.island.image {
                        i.put(self.island.id, (0, 0, w, h));
                    }
                }
            }
            CONFIGURE => {
                let x = unsafe { e.configure };
                if x.window == self.app.id {
                    self.app.moved = true;
                    if (x.width, x.height) != self.app.size {
                        self.app.size = (x.width, x.height);
                        self.push(main, Event::Size);
                    } else {
                        self.push(main, Event::SizeDone);
                    }
                }
            }
            MAP | UNMAP => {
                let w = unsafe { e.configure.window };
                if w == self.app.id {
                    self.read_state();
                    if kind == UNMAP && self.app.mapped {
                        self.app.minimized = true;
                    }
                    self.push(main, Event::Paint);
                }
            }
            PROPERTY => {
                let p = unsafe { e.property };
                if p.window == self.app.id {
                    if p.atom == t.state || p.atom == t.wm_state {
                        self.read_state();
                        self.push(main, Event::Size);
                    }
                } else if p.window == self.root {
                    if p.atom == t.workarea || p.atom == t.workareas {
                        self.read_monitors();
                        self.push(main, Event::Display);
                    } else if p.atom == t.resources && self.read_dpi() {
                        self.read_monitors();
                        self.push(main, Event::DpiChanged);
                        self.push(main, Event::Display);
                    }
                }
            }
            CLIENT_MESSAGE => {
                let m = unsafe { e.client };
                if m.message_type != t.protocols {
                    return;
                }
                if m.data[0] as Atom == t.delete {
                    self.push(main, Event::Close);
                } else if m.data[0] as Atom == t.ping {
                    let mut back = *e;
                    unsafe {
                        back.client.window = self.root;
                        XSendEvent(self.d, self.root, 0, MASK_SUBSTRUCTURE, &mut back);
                    }
                }
            }
            _ if self.randr >= 0 && (kind == self.randr || kind == self.randr + 1) => {
                self.read_monitors();
                self.push(main, Event::Display);
            }
            _ => {}
        }
    }

    fn read_dpi(&mut self) -> bool {
        let text = prop_text(self.d, self.root, atoms().resources);
        let dpi = text.lines().find_map(|l| l.strip_prefix("Xft.dpi:")).and_then(|v| v.trim().parse::<f32>().ok());
        let scale = std::env::var("GDK_SCALE").ok().and_then(|v| v.parse::<f32>().ok()).unwrap_or(1.0);
        let new = dpi.map_or(scale, |v| v / 96.0).clamp(1.0, 4.0);
        let changed = (new - self.dpi).abs() > 0.01;
        self.dpi = new;
        changed
    }

    fn read_monitors(&mut self) {
        let t = atoms();
        let mut full: Vec<(Rect, bool)> = Vec::new();
        unsafe {
            let mut n = 0;
            let list = if self.randr >= 0 { XRRGetMonitors(self.d, self.root, 1, &mut n) } else { std::ptr::null_mut() };
            if !list.is_null() {
                for m in std::slice::from_raw_parts(list, n.max(0) as usize) {
                    full.push((Rect { left: m.x, top: m.y, right: m.x + m.width, bottom: m.y + m.height }, m.primary != 0));
                }
                XRRFreeMonitors(list);
            }
            if full.is_empty() {
                let s = XDefaultScreen(self.d);
                full.push((Rect { left: 0, top: 0, right: XDisplayWidth(self.d, s), bottom: XDisplayHeight(self.d, s) }, true));
            }
        }
        let each = prop(self.d, self.root, t.workareas);
        let desk = prop(self.d, self.root, t.desktop).first().copied().unwrap_or(0).max(0) as usize;
        let whole = prop(self.d, self.root, t.workarea);
        let whole = whole.chunks_exact(4).nth(desk).or(whole.chunks_exact(4).next()).map(<[_]>::to_vec);
        let areas: Vec<Rect> = each.chunks_exact(4).chain(whole.as_deref()).map(area).collect();
        self.primary = full.iter().position(|m| m.1).unwrap_or(0);
        self.mons = full
            .iter()
            .map(|(m, _)| {
                let work = areas.iter().filter_map(|a| common(m, a)).max_by_key(|r| (r.right - r.left) as i64 * (r.bottom - r.top) as i64);
                Mon { full: *m, work: work.unwrap_or(*m), dpi: self.dpi }
            })
            .collect();
    }

    fn look(&mut self) -> (i32, i32, c_uint) {
        if let Some(p) = self.pointer {
            return p;
        }
        let p = unsafe {
            let (mut a, mut b, mut x, mut y, mut cx, mut cy, mut mask) = (0, 0, 0, 0, 0, 0, 0);
            XQueryPointer(self.d, self.root, &mut a, &mut b, &mut x, &mut y, &mut cx, &mut cy, &mut mask);
            (x, y, mask)
        };
        let p = if wayland() && !self.over && self.captured.is_none() { (FAR, FAR, p.2 & !BUTTON1) } else { p };
        self.pointer = Some(p);
        p
    }

    fn fit(&mut self, (x, y, w, h): (i32, i32, i32, i32), slack: i32) -> bool {
        let new = (x - slack, y - slack, w + 2 * slack, h + 2 * slack);
        if new == self.island.at {
            return false;
        }
        self.island.at = new;
        self.island.placed = Some(Instant::now());
        unsafe { XMoveResizeWindow(self.d, self.island.id, new.0, new.1, new.2 as c_uint, new.3 as c_uint) };
        true
    }

    fn fits(&self, r: (i32, i32, i32, i32)) -> bool {
        let at = self.island.at;
        holds(at, r) && at.2 as i64 * at.3 as i64 <= 4 * (r.2 as i64 + 64) * (r.3 as i64 + 64)
    }

    fn ready(&mut self) -> bool {
        let (_, _, w, h) = self.island.at;
        if self.island.image.as_ref().is_some_and(|i| i.w >= w && i.h >= h && i.w <= w + 512 && i.h <= h + 512) {
            return false;
        }
        self.island.image = None;
        self.island.image = Image::new(self.d, self.island.id, self.visual, self.depth, (w + 63) / 64 * 64, (h + 63) / 64 * 64);
        self.island.drawn = (0, 0, 0, 0);
        true
    }

    fn float(&mut self, src: &[u32], stride: usize, rect: (i32, i32, i32, i32), alpha: f32) {
        let k = (alpha.clamp(0.0, 1.0) * 256.0) as u32;
        let now = Instant::now();
        self.island.want = rect;
        self.island.dim = k;
        let first = std::mem::take(&mut self.island.blank);
        let moved = first || apart(rect, self.island.anchor) > 6;
        if moved {
            self.island.anchor = rect;
            self.island.still = Some(now);
        }
        if first || !self.composited || !self.island.mapped {
            self.ground();
            let mut fresh = !self.fits(rect) && self.fit(rect, SLACK);
            fresh |= self.ready();
            let Some(img) = &mut self.island.image else { return };
            if fresh || first {
                img.pixels().fill(0);
                self.island.drawn = (0, 0, 0, 0);
            }
            let area = paint(img, self.island.at, &mut self.island.drawn, src, stride, rect, k);
            self.shape(src, stride, rect, 24);
            if let Some(img) = &mut self.island.image {
                let (_, _, w, h) = self.island.at;
                img.put(self.island.id, if fresh || first { (0, 0, w, h) } else { area });
                img.busy = true;
            }
            unsafe { XFlush(self.d) };
            return;
        }
        let go = moved || !self.fits(rect);
        if go {
            self.island.phase = match self.island.phase {
                Phase::Rest => {
                    if self.lift(rect) {
                        Phase::Warm(now, true)
                    } else {
                        Phase::Rest
                    }
                }
                Phase::Warm(t, _) => Phase::Warm(t, true),
                Phase::Out(_) => Phase::Swap(now),
                p => p,
            };
        }
        if go && self.island.layer.is_none() {
            self.island.blank = true;
            return self.float(src, stride, rect, alpha);
        }
        let there = common(&rect_of(rect), &rect_of(self.desk()));
        if let (Some(l), Some(r)) = (&self.island.layer, there) {
            if !holds(l.at, (r.left, r.top, r.right - r.left, r.bottom - r.top)) {
                let shown = !matches!(self.island.phase, Phase::Warm(..));
                if !self.lift(rect) {
                    self.island.blank = true;
                    return self.float(src, stride, rect, alpha);
                } else if shown {
                    self.island.phase = Phase::Swap(now);
                }
            }
        }
        self.settle();
        let (phase, id) = (self.island.phase, self.island.id);
        if !matches!(phase, Phase::Air(_)) {
            self.ready();
            let whole = holds(self.island.at, rect);
            if let Some(img) = &mut self.island.image {
                let area = paint(img, self.island.at, &mut self.island.drawn, src, stride, rect, k);
                if whole {
                    self.shape(src, stride, rect, 24);
                }
                if let Some(img) = &mut self.island.image {
                    img.put(id, area);
                    img.busy = true;
                }
            }
        }
        if let Some(l) = &mut self.island.layer {
            let area = paint(&mut l.image, l.at, &mut l.drawn, src, stride, rect, k);
            if !matches!(phase, Phase::Warm(..)) {
                l.image.put(l.id, area);
                l.image.busy = true;
            }
        }
        unsafe { XFlush(self.d) };
    }

    fn desk(&self) -> (i32, i32, i32, i32) {
        self.mons.iter().map(|m| tuple(&m.full)).reduce(around).unwrap_or((0, 0, 1, 1))
    }

    fn lift(&mut self, rect: (i32, i32, i32, i32)) -> bool {
        self.drop_layer();
        let held = self.captured == Some(Win(self.island.id as isize));
        let near = self.mons.iter().filter(|m| held || common(&m.full, &rect_of(rect)).is_some()).map(|m| tuple(&m.full));
        let Some((x, y, w, h)) = near.reduce(around) else { return false };
        let at = (x, y, w, h - 2);
        let (d, t) = (self.d, atoms());
        let kit = Kit { d, visual: self.visual, depth: self.depth, colormap: self.colormap, composited: true };
        unsafe {
            let id = kit.loose(at.0, at.1, at.2, at.3, 0, t.kind_utility);
            set_prop(d, id, t.state, ATOM, &[t.above as c_long]);
            let mut class = XClassHint { name: c"oasis".as_ptr(), class: c"Oasis".as_ptr() };
            XSetClassHint(d, id, &mut class);
            XShapeCombineRectangles(d, id, 2, 0, 0, std::ptr::null(), 0, 0, 0);
            let Some(image) = Image::new(d, id, self.visual, self.depth, at.2, at.3) else {
                XDestroyWindow(d, id);
                return false;
            };
            XMapRaised(d, id);
            XFlush(d);
            self.island.layer = Some(Layer { id, at, drawn: (0, 0, 0, 0), image });
        }
        true
    }

    fn drop_layer(&mut self) {
        if let Some(l) = self.island.layer.take() {
            let id = l.id;
            drop(l);
            unsafe { XDestroyWindow(self.d, id) };
        }
    }

    fn ground(&mut self) {
        self.drop_layer();
        self.island.phase = Phase::Rest;
        self.island.left = None;
    }

    fn settle(&mut self) -> Option<Duration> {
        let now = Instant::now();
        let since = |t: Instant| now.saturating_duration_since(t);
        let held = self.captured == Some(Win(self.island.id as isize));
        let calm = !held && self.island.still.map_or(true, |t| since(t) >= SETTLE);
        match self.island.phase {
            Phase::Rest => return None,
            Phase::Warm(t, true) if since(t) >= WARM => {
                if let Some(l) = &mut self.island.layer {
                    l.image.put(l.id, l.drawn);
                    l.image.busy = true;
                }
                self.island.phase = Phase::Swap(now);
            }
            Phase::Warm(_, false) if calm => {
                self.ground();
            }
            Phase::Swap(t) if since(t) >= OVERLAP => {
                let old = std::mem::take(&mut self.island.drawn);
                if let Some(img) = &mut self.island.image {
                    let wide = img.w as usize;
                    wipe(img.pixels(), wide, old);
                    img.put(self.island.id, old);
                    img.busy = true;
                }
                self.island.phase = Phase::Air(now);
            }
            Phase::Air(t) if !held && since(t) >= OVERLAP => {
                let want = self.island.want;
                if !self.fits(want) {
                    self.fit(want, SLACK);
                    self.ready();
                }
                if let Some(l) = self.island.layer.take() {
                    let (x, y, w, h) = l.drawn;
                    let from = (l.at.0 + x, l.at.1 + y, w, h);
                    let src = &l.image.peek()[(y as usize * l.image.w as usize + x as usize).min((l.image.w * l.image.h) as usize)..];
                    self.shape(src, l.image.w as usize, from, (24 * self.island.dim) >> 8);
                    if calm && self.island.placed.map_or(true, |t| since(t) >= WARM) {
                        self.ready();
                        if let Some(img) = &mut self.island.image {
                            let area = paint(img, self.island.at, &mut self.island.drawn, src, l.image.w as usize, from, 256);
                            img.put(self.island.id, area);
                            img.busy = true;
                        }
                        self.island.phase = Phase::Out(now);
                    }
                    self.island.layer = Some(l);
                }
            }
            Phase::Out(t) if since(t) >= OVERLAP => self.ground(),
            _ => {}
        }
        if self.island.left.is_some_and(|t| since(t) > Duration::from_millis(300)) && self.captured.is_none() {
            self.island.left = None;
            self.over = false;
            let w = Win(self.island.id as isize);
            self.push(w, Event::Leave);
        }
        unsafe { XFlush(self.d) };
        match self.island.phase {
            Phase::Rest => None,
            Phase::Air(_) | Phase::Warm(_, false) => Some(Duration::from_millis(30)),
            _ => Some(Duration::from_millis(8)),
        }
    }
    fn shape(&mut self, src: &[u32], stride: usize, (x, y, w, h): (i32, i32, i32, i32), least: u32) {
        let (x, y) = (x - self.island.at.0, y - self.island.at.1);
        let spans = |step: usize, least: u32| {
            let mut out: Vec<XRectangle> = Vec::new();
            for row in (0..h as usize).step_by(step) {
                let line = &src[row * stride..][..w as usize];
                let Some(a) = line.iter().position(|p| p >> 24 > least) else { continue };
                let b = line.iter().rposition(|p| p >> 24 > least).unwrap_or(a);
                let r = XRectangle {
                    x: (x + a as i32) as i16,
                    y: (y + row as i32) as i16,
                    width: (b - a + 1) as u16,
                    height: step.min(h as usize - row) as u16,
                };
                match out.last_mut() {
                    Some(l) if l.x == r.x && l.width == r.width && l.y as i32 + l.height as i32 == r.y as i32 => l.height += r.height,
                    _ => out.push(r),
                }
            }
            out
        };
        let set = |kind: c_int, r: &[XRectangle]| unsafe {
            XShapeCombineRectangles(self.d, self.island.id, kind, 0, 0, r.as_ptr(), r.len() as c_int, 0, 0);
        };
        let input = if self.island.through { Vec::new() } else { spans(3, least) };
        if input != self.island.input {
            set(2, &input);
            self.island.input = input;
        }
        if !self.composited {
            let bounds = spans(1, 127);
            if bounds != self.island.bounds {
                set(0, &bounds);
                self.island.bounds = bounds;
            }
        } else if !self.island.bounds.is_empty() {
            unsafe { XShapeCombineMask(self.d, self.island.id, 0, 0, 0, 0, 0) };
            self.island.bounds.clear();
        }
    }

    fn blit(&mut self, src: &[u32], stride: usize, (pw, ph): (i32, i32), edge: Option<u32>, bg: u32, rows: (i32, i32)) {
        let (w, h) = self.app.size;
        if w < 1 || h < 1 {
            return;
        }
        if self.app.image.as_ref().map_or(true, |i| i.w != w || i.h != h) {
            self.app.image = None;
            self.app.image = Image::new(self.d, self.app.id, self.visual, self.depth, w, h);
            self.opaque_region(edge.is_some());
        }
        let round = if edge.is_some() && self.composited { (10.0 * self.dpi) as usize } else { 0 };
        let Some(img) = &mut self.app.image else { return };
        let all = std::mem::take(&mut img.stale);
        let px = img.pixels();
        let (w, h) = (w as usize, h as usize);
        self.app.row.resize(w, bg);
        let (mut first, mut last) = (h, 0);
        let (from, to) = if all { (0, h) } else { (rows.0.max(0) as usize, h.min(rows.1.max(0) as usize)) };
        for y in from..to {
            let line = &mut self.app.row;
            let have = if y < ph as usize { w.min(pw as usize) } else { 0 };
            line[..have].copy_from_slice(&src[y * stride..][..have]);
            line[have..].fill(bg);
            if let Some(c) = edge {
                if y == 0 || y + 1 == h {
                    line.fill(c);
                } else {
                    line[0] = c;
                    line[w - 1] = c;
                }
                let deep = y.min(h - 1 - y);
                if deep < round && w > 2 * round {
                    for i in 0..round {
                        let (dx, dy) = (round as f32 - i as f32 - 0.5, round as f32 - deep as f32 - 0.5);
                        let d = (dx * dx + dy * dy).sqrt();
                        let cover = (round as f32 - d + 0.5).clamp(0.0, 1.0);
                        let ring = (d - (round as f32 - 1.5)).clamp(0.0, 1.0);
                        for x in [i, w - 1 - i] {
                            line[x] = blend(line[x], c, ring, cover);
                        }
                    }
                }
            }
            let to = &mut px[y * w..][..w];
            if all || to != &line[..] {
                to.copy_from_slice(line);
                first = first.min(y);
                last = y + 1;
            }
        }
        if first < last {
            img.put(self.app.id, (0, first as i32, w as i32, (last - first) as i32));
            img.busy = true;
            unsafe { XFlush(self.d) };
        }
    }

    fn opaque_region(&self, framed: bool) {
        let (w, h) = (self.app.size.0 as c_long, self.app.size.1 as c_long);
        let r = if framed { (10.0 * self.dpi) as c_long } else { 0 };
        set_prop(self.d, self.app.id, atoms().opaque, CARDINAL, &[r, 0, w - 2 * r, h, 0, r, w, h - 2 * r]);
    }

    fn hints(&self, place: bool) {
        let (w, h) = self.app.size;
        let flags = 1 << 4 | if place { 1 | 1 << 2 | 1 << 3 } else { 0 };
        let mut s = XSizeHints {
            flags,
            x: self.app.pos.0,
            y: self.app.pos.1,
            width: w,
            height: h,
            min_width: self.app.min.0,
            min_height: self.app.min.1,
            ..Default::default()
        };
        unsafe { XSetWMNormalHints(self.d, self.app.id, &mut s) };
    }
}

type Quad = (i32, i32, i32, i32);

fn rect_of((x, y, w, h): Quad) -> Rect {
    Rect { left: x, top: y, right: x + w, bottom: y + h }
}

fn tuple(r: &Rect) -> Quad {
    (r.left, r.top, r.right - r.left, r.bottom - r.top)
}

fn holds(a: Quad, b: Quad) -> bool {
    b.0 >= a.0 && b.1 >= a.1 && b.0 + b.2 <= a.0 + a.2 && b.1 + b.3 <= a.1 + a.3
}

fn around(a: Quad, b: Quad) -> Quad {
    if a.2 <= 0 || a.3 <= 0 {
        return b;
    }
    if b.2 <= 0 || b.3 <= 0 {
        return a;
    }
    let (x, y) = (a.0.min(b.0), a.1.min(b.1));
    (x, y, (a.0 + a.2).max(b.0 + b.2) - x, (a.1 + a.3).max(b.1 + b.3) - y)
}

fn apart(a: Quad, b: Quad) -> i32 {
    let far = |p: i32, q: i32| (p - q).abs();
    far(a.0, b.0).max(far(a.1, b.1)).max(far(a.0 + a.2, b.0 + b.2)).max(far(a.1 + a.3, b.1 + b.3))
}

fn wipe(px: &mut [u32], wide: usize, (x, y, w, h): Quad) {
    for row in y..y + h {
        let at = row as usize * wide + x as usize;
        px[at..at + w as usize].fill(0);
    }
}

fn paint(img: &mut Image, at: Quad, drawn: &mut Quad, src: &[u32], stride: usize, rect: Quad, k: u32) -> Quad {
    let wide = img.w as usize;
    let px = img.pixels();
    let old = *drawn;
    wipe(px, wide, old);
    let seen = common(&rect_of(rect), &rect_of(at)).map_or((at.0, at.1, 0, 0), |r| tuple(&r));
    let (sx, sy) = ((seen.0 - rect.0).max(0) as usize, (seen.1 - rect.1).max(0) as usize);
    let new = (seen.0 - at.0, seen.1 - at.1, seen.2, seen.3);
    for row in 0..new.3 as usize {
        let from = &src[(sy + row) * stride + sx..][..new.2 as usize];
        let to = &mut px[(new.1 as usize + row) * wide + new.0 as usize..][..new.2 as usize];
        if k >= 256 {
            to.copy_from_slice(from);
        } else {
            for (d, &s) in to.iter_mut().zip(from) {
                let (rb, ag) = (s & 0x00FF_00FF, (s >> 8) & 0x00FF_00FF);
                *d = ((rb * k >> 8) & 0x00FF_00FF) | ((ag * k) & 0xFF00_FF00);
            }
        }
    }
    *drawn = new;
    around(old, new)
}

const FAR: i32 = -10_000;

fn blend(p: u32, ring: u32, k: f32, cover: f32) -> u32 {
    let ch = |s: u32| {
        let (a, b) = (((p >> s) & 255) as f32, ((ring >> s) & 255) as f32);
        (((a + (b - a) * k) * cover) as u32) << s
    };
    ((cover * 255.0) as u32) << 24 | ch(0) | ch(8) | ch(16)
}

fn area(v: &[c_long]) -> Rect {
    let v: Vec<i32> = v.iter().map(|&n| n as i32).collect();
    Rect { left: v[0], top: v[1], right: v[0] + v[2], bottom: v[1] + v[3] }
}

fn common(a: &Rect, b: &Rect) -> Option<Rect> {
    let r = Rect { left: a.left.max(b.left), top: a.top.max(b.top), right: a.right.min(b.right), bottom: a.bottom.min(b.bottom) };
    (r.right > r.left && r.bottom > r.top).then_some(r)
}

fn prop_text(d: *mut Display, w: Id, name: Atom) -> String {
    unsafe {
        let (mut kind, mut format, mut n, mut left) = (0, 0, 0, 0);
        let mut data = std::ptr::null_mut();
        XGetWindowProperty(d, w, name, 0, 16384, 0, ANY, &mut kind, &mut format, &mut n, &mut left, &mut data);
        if data.is_null() {
            return String::new();
        }
        let out = if format == 8 { String::from_utf8_lossy(std::slice::from_raw_parts(data, n as usize)).into_owned() } else { String::new() };
        XFree(data as *mut _);
        out
    }
}

fn drain() -> Vec<(Win, Event)> {
    let mut trash = [0u8; 64];
    while (&bell().0).read(&mut trash).is_ok_and(|n| n > 0) {}
    let mail = std::mem::take(&mut *INBOX.lock().unwrap());
    with(|u| {
        u.pointer = None;
        unsafe {
            while XPending(u.d) > 0 {
                let mut e = XEvent::default();
                XNextEvent(u.d, &mut e);
                u.take(&e);
            }
        }
        if let Some(w) = u.captured {
            if u.look().2 & BUTTON1 == 0 && !u.queue.contains(&(w, Event::LeftUp)) {
                let e = if w == u.app_win() { Event::LeftUp } else { Event::CaptureLost };
                u.captured = None;
                u.push(w, e);
            }
        }
        let main = u.app_win();
        u.queue.extend(mail.into_iter().map(|e| (main, e)));
        std::mem::take(&mut u.queue)
    })
}

pub fn forward(e: &XEvent) {
    with(|u| {
        if !matches!(unsafe { e.kind }, KEY_PRESS | BUTTON_PRESS | BUTTON_RELEASE | MOTION) {
            u.take(e);
        }
        u.pointer = None;
    })
}

pub fn run_loop<T>(g: &mut T, _live: frame::LiveFn, handle: fn(&mut T, Win, Event), tick: fn(&mut T) -> Wait, rate: fn(&T) -> u32) {
    let fds = [with(|u| unsafe { XConnectionNumber(u.d) }), bell().0.as_raw_fd()];
    let mut due = Instant::now();
    loop {
        for (w, e) in drain() {
            handle(g, w, e);
        }
        if crate::quitting() {
            return;
        }
        let rest = match tick(g) {
            Wait::Idle => Duration::from_millis(110),
            Wait::Timer(rest) => rest.max(Duration::from_micros(500)),
            Wait::VSync => {
                let frame = Duration::from_secs_f64(1.0 / rate(g) as f64);
                let now = Instant::now();
                if now >= due {
                    due += frame;
                    if due <= now {
                        due = now + frame;
                    }
                }
                due - now
            }
        };
        let rest = with(Ui::settle).map_or(rest, |t| rest.min(t));
        let ready = with(|u| unsafe { XPending(u.d) > 0 || !u.queue.is_empty() });
        if !ready {
            c::wait(&fds, rest);
        }
    }
}

pub fn cursor() -> (i32, i32) {
    with(|u| {
        let p = u.look();
        (p.0, p.1)
    })
}

pub fn cursor_in(w: Win) -> (i32, i32) {
    let (x, y) = cursor();
    let r = window_rect(w);
    (x - r.left, y - r.top)
}

pub fn left_down() -> bool {
    with(|u| u.look().2 & BUTTON1 != 0)
}

pub fn ctrl_down() -> bool {
    with(|u| u.look().2 & CONTROL != 0)
}

pub fn capture(w: Win) {
    with(|u| {
        u.captured = Some(w);
        if w.0 == u.island.id as isize && u.composited && u.island.phase == Phase::Rest && u.lift(u.island.want) {
            u.island.phase = Phase::Warm(Instant::now(), false);
        }
    })
}

pub fn release_capture() {
    with(|u| u.captured = None)
}

pub fn has_capture(w: Win) -> bool {
    with(|u| u.captured == Some(w))
}

pub fn track_leave(_w: Win) {}

pub fn hotkeys_everywhere() -> bool {
    !wayland()
}

pub fn hotkeys(_w: Win, on: bool) {
    with(|u| unsafe {
        let codes = (XKeysymToKeycode(u.d, 'g' as c_ulong) as c_int, XKeysymToKeycode(u.d, 'l' as c_ulong) as c_int);
        for extra in [0, LOCK, NUM_LOCK, LOCK | NUM_LOCK] {
            for code in [codes.0, codes.1] {
                if on {
                    XGrabKey(u.d, code, CONTROL | SHIFT | extra, u.root, 0, 1, 1);
                } else {
                    XUngrabKey(u.d, code, CONTROL | SHIFT | extra, u.root);
                }
            }
        }
        u.keys = on.then_some(codes);
    })
}

pub fn monitor_at(x: i32, y: i32) -> Mon {
    let none = Rect { left: 0, top: 0, right: 1920, bottom: 1080 };
    UI.with(|u| {
        let u = u.borrow();
        let Some(u) = u.as_ref() else { return Mon { full: none, work: none, dpi: 1.0 } };
        if x == FAR {
            return u.mons[u.primary];
        }
        let away = |m: &&Mon| {
            let f = m.full;
            let d = |v: i32, a: i32, b: i32| (a - v).max(v - b + 1).max(0) as i64;
            d(x, f.left, f.right).pow(2) + d(y, f.top, f.bottom).pow(2)
        };
        *u.mons.iter().min_by_key(away).unwrap_or(&u.mons[u.primary])
    })
}

pub fn primary_width() -> i32 {
    UI.with(|u| u.borrow().as_ref().map_or(1920, |u| u.mons[u.primary].full.left + u.mons[u.primary].full.right))
}

fn outputs(d: *mut Display) -> Vec<(i32, i32, i32, i32, f64)> {
    let mut out = Vec::new();
    unsafe {
        let (mut base, mut err) = (0, 0);
        if d.is_null() || XRRQueryExtension(d, &mut base, &mut err) == 0 {
            return out;
        }
        let res = XRRGetScreenResourcesCurrent(d, XDefaultRootWindow(d));
        if res.is_null() {
            return out;
        }
        let r = &*res;
        let modes = if r.nmode > 0 { std::slice::from_raw_parts(r.modes, r.nmode as usize) } else { &[] };
        for i in 0..r.ncrtc.max(0) as usize {
            let info = XRRGetCrtcInfo(d, res, *r.crtcs.add(i));
            if info.is_null() {
                continue;
            }
            let c = &*info;
            if let Some(m) = modes.iter().find(|m| m.id == c.mode && c.mode != 0) {
                let hz = m.dot_clock as f64 / (m.h_total as f64 * m.v_total as f64).max(1.0);
                out.push((c.x, c.y, c.width as i32, c.height as i32, hz));
            }
            XRRFreeCrtcInfo(info);
        }
        XRRFreeScreenResources(res);
    }
    out
}

pub fn screens() -> Vec<(i32, i32, u32)> {
    outputs(link()).into_iter().map(|(_, _, w, h, hz)| (w, h, hz.round() as u32)).collect()
}

pub fn refresh_rate() -> u32 {
    let hz = with(|u| {
        let home = u.mons[u.primary].full;
        let list = outputs(u.d);
        list.iter().find(|o| (o.0, o.1) == (home.left, home.top)).or(list.first()).map_or(0.0, |o| o.4)
    });
    if hz > 20.0 && hz < 1000.0 {
        hz.round() as u32
    } else {
        60
    }
}
pub fn system_light() -> bool {
    tray::light()
}

pub fn keep_awake(on: bool) {
    with(|u| u.awake = on.then(Instant::now));
    std::thread::spawn(move || bus::inhibit(on));
}

pub fn min_size(w: i32, h: i32) {
    with(|u| {
        u.app.min = (w, h);
        u.hints(false);
    })
}

pub fn client_size(_w: Win) -> (i32, i32) {
    with(|u| u.app.size)
}

pub fn window_rect(w: Win) -> Rect {
    with(|u| {
        if w == u.app_win() {
            if u.app.moved {
                u.app.moved = false;
                let (mut x, mut y, mut kid) = (0, 0, 0);
                if unsafe { XTranslateCoordinates(u.d, u.app.id, u.root, 0, 0, &mut x, &mut y, &mut kid) } != 0 {
                    u.app.pos = (x, y);
                }
            }
            let ((x, y), (cw, ch)) = (u.app.pos, u.app.size);
            return Rect { left: x, top: y, right: x + cw, bottom: y + ch };
        }
        let (x, y, cw, ch) = u.island.at;
        Rect { left: x, top: y, right: x + cw, bottom: y + ch }
    })
}

pub fn place(_w: Win, x: i32, y: i32, cw: i32, ch: i32, _outer: bool) {
    with(|u| {
        u.app.pos = (x, y);
        u.app.size = (cw, ch);
        u.hints(true);
        unsafe { XMoveResizeWindow(u.d, u.app.id, x, y, cw as c_uint, ch as c_uint) };
    })
}

pub fn maximized(_w: Win) -> bool {
    with(|u| u.app.maximized)
}

pub fn minimized(_w: Win) -> bool {
    with(|u| u.app.minimized)
}

pub fn minimize(_w: Win) {
    with(|u| unsafe {
        XIconifyWindow(u.d, u.app.id, XDefaultScreen(u.d));
    })
}

pub fn toggle_maximize(_w: Win) {
    with(Ui::toggle_maximize)
}

pub fn show(_w: Win, maximize: bool) {
    with(|u| unsafe {
        let t = atoms();
        if !u.app.mapped {
            u.app.mapped = true;
            if maximize {
                set_prop(u.d, u.app.id, t.state, ATOM, &[t.max_h as c_long, t.max_v as c_long]);
            } else {
                XDeleteProperty(u.d, u.app.id, t.state);
            }
            XDeleteProperty(u.d, u.app.id, t.user_time);
        }
        u.app.minimized = false;
        XMapRaised(u.d, u.app.id);
        ask_wm(u.d, u.app.id, t.active, [2, 0, 0, 0, 0]);
    })
}

pub fn hide(w: Win) {
    with(|u| unsafe {
        if w == u.app_win() {
            u.app.mapped = false;
            u.app.focused = false;
            u.app.maximized = false;
            u.app.minimized = false;
            u.app.image = None;
            XWithdrawWindow(u.d, u.app.id, XDefaultScreen(u.d));
        } else {
            u.island.mapped = false;
            u.ground();
            XUnmapWindow(u.d, u.island.id);
        }
        XFlush(u.d);
    });
    unsafe { c::malloc_trim(0) };
}

pub fn show_quiet(_w: Win) {
    with(|u| unsafe {
        u.island.blank |= !u.island.mapped;
        u.island.mapped = true;
        XMapRaised(u.d, u.island.id);
    })
}

pub fn keep_on_top(_w: Win) {
    with(|u| unsafe {
        let there = u.depth == 32 && (wayland() || XGetSelectionOwner(u.d, atoms().compositor) != 0);
        if there != u.composited {
            u.composited = there;
            u.ground();
            u.island.image = None;
            u.island.blank = true;
            let main = u.app_win();
            if let Some(i) = &mut u.app.image {
                i.stale = true;
            }
            u.push(main, Event::Display);
        }
        if u.awake.is_some_and(|t| t.elapsed() > Duration::from_secs(40)) {
            u.awake = Some(Instant::now());
            XResetScreenSaver(u.d);
        }
        if !covered(u) {
            if let Some(l) = &u.island.layer {
                XRaiseWindow(u.d, l.id);
            }
            XRaiseWindow(u.d, u.island.id);
        }
        XFlush(u.d);
    })
}

unsafe fn covered(u: &Ui) -> bool {
    let (mut root, mut parent, mut kids, mut n) = (0, 0, std::ptr::null_mut(), 0);
    if XQueryTree(u.d, u.root, &mut root, &mut parent, &mut kids, &mut n) == 0 || kids.is_null() {
        return false;
    }
    let list = std::slice::from_raw_parts(kids, n as usize);
    let mut found = false;
    for &k in list.iter().rev().take(12) {
        if k == u.island.id {
            break;
        }
        if u.island.layer.as_ref().is_some_and(|l| l.id == k) {
            continue;
        }
        let mut a: XWindowAttributes = std::mem::zeroed();
        if XGetWindowAttributes(u.d, k, &mut a) == 0 || a.map_state != 2 || a.override_redirect == 0 || a.class == 2 {
            continue;
        }
        let r = Rect { left: a.x, top: a.y, right: a.x + a.width, bottom: a.y + a.height };
        if u.mons.iter().any(|m| covers(&r, &m.full)) {
            found = true;
            break;
        }
    }
    XFree(kids as *mut _);
    found
}

fn covers(r: &Rect, m: &Rect) -> bool {
    r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom
}

pub fn click_through(_w: Win, on: bool) {
    with(|u| {
        u.island.through = on;
        if on && !u.island.input.is_empty() {
            u.island.input.clear();
            unsafe {
                XShapeCombineRectangles(u.d, u.island.id, 2, 0, 0, std::ptr::null(), 0, 0, 0);
                XFlush(u.d);
            }
        } else if !on {
            let ((x, y, w, h), at) = (u.island.want, u.island.at);
            let (x, y) = (x - at.0, y - at.1);
            let r = XRectangle { x: x as i16, y: y as i16, width: w as u16, height: h as u16 };
            unsafe {
                XShapeCombineRectangles(u.d, u.island.id, 2, 0, 0, &r, 1, 0, 0);
                XFlush(u.d);
            }
            u.island.input = vec![r];
        }
    })
}

pub fn float(_w: Win, src: &[u32], stride: usize, at: (i32, i32, i32, i32), alpha: f32) {
    with(|u| u.float(src, stride, at, alpha))
}

pub fn blit(_w: Win, src: &[u32], stride: usize, size: (i32, i32), edge: Option<u32>, bg: u32, rows: (i32, i32)) {
    with(|u| u.blit(src, stride, size, edge, bg, rows))
}

pub fn is_front(_w: Win) -> bool {
    with(|u| u.app.focused)
}

pub fn foreground() -> (Win, u32) {
    let d = link();
    if d.is_null() {
        return (Win(0), 0);
    }
    let w = prop(d, unsafe { XDefaultRootWindow(d) }, atoms().active).first().copied().unwrap_or(0) as Id;
    if w == 0 {
        return (Win(0), 0);
    }
    (Win(w as isize), owner(d, w))
}

fn owner(d: *mut Display, w: Id) -> u32 {
    crate::linux::owner::of(w as u32).unwrap_or_else(|| prop(d, w, atoms().pid).first().copied().unwrap_or(0) as u32)
}

pub fn is_fullscreen(w: Win) -> bool {
    let d = link();
    if d.is_null() || w.0 == 0 {
        return false;
    }
    let (t, id) = (atoms(), w.0 as Id);
    if prop(d, id, t.kind).contains(&(t.kind_desktop as c_long)) {
        return false;
    }
    if prop(d, id, t.state).contains(&(t.fullscreen as c_long)) {
        return true;
    }
    unsafe {
        let mut a: XWindowAttributes = std::mem::zeroed();
        if XGetWindowAttributes(d, id, &mut a) == 0 {
            return false;
        }
        let (mut x, mut y, mut kid) = (0, 0, 0);
        XTranslateCoordinates(d, id, a.root, 0, 0, &mut x, &mut y, &mut kid);
        let r = Rect { left: x, top: y, right: x + a.width, bottom: y + a.height };
        let mut n = 0;
        let list = XRRGetMonitors(d, a.root, 1, &mut n);
        if list.is_null() {
            return false;
        }
        let hit = std::slice::from_raw_parts(list, n.max(0) as usize)
            .iter()
            .any(|m| covers(&r, &Rect { left: m.x, top: m.y, right: m.x + m.width, bottom: m.y + m.height }));
        XRRFreeMonitors(list);
        hit
    }
}

pub fn tray(_w: Win, on: bool) {
    tray::show(on)
}

pub fn tray_state(island: bool, locked: bool) {
    tray::state(island, locked)
}

pub fn has_tray() -> bool {
    tray::working()
}

pub fn windows(gfx: &Gfx) -> Result<(Win, Win)> {
    let d = link();
    if d.is_null() {
        return Err("não há um servidor gráfico X11. Em sessões Wayland instale o pacote do XWayland.".into());
    }
    unsafe {
        let (screen, root) = (XDefaultScreen(d), XDefaultRootWindow(d));
        let mut v: XVisualInfo = std::mem::zeroed();
        let (visual, depth) = if XMatchVisualInfo(d, screen, 32, 4, &mut v) != 0 {
            (v.visual, 32)
        } else {
            (XDefaultVisual(d, screen), XDefaultDepth(d, screen))
        };
        let colormap = XCreateColormap(d, root, visual, 0);
        let t = atoms();
        let composited = depth == 32 && (wayland() || XGetSelectionOwner(d, t.compositor) != 0);
        let mouse = MASK_BUTTONS | MASK_CROSSING | MASK_MOTION | MASK_EXPOSURE;

        let mut a = XSetWindowAttributes {
            bit_gravity: 1,
            event_mask: mouse | MASK_KEYS | MASK_STRUCTURE | MASK_FOCUS | MASK_PROPERTY,
            colormap,
            ..Default::default()
        };
        let what = CW_BACK_PIXMAP | CW_BORDER_PIXEL | CW_BIT_GRAVITY | CW_EVENT_MASK | CW_COLORMAP;
        let app = XCreateWindow(d, root, 0, 0, 10, 10, 0, depth, 1, visual, what, &mut a);
        let mut class = XClassHint { name: c"oasis".as_ptr(), class: c"Oasis".as_ptr() };
        XSetClassHint(d, app, &mut class);
        XStoreName(d, app, c"Oasis".as_ptr());
        let title = "Oásis";
        XChangeProperty(d, app, t.name, t.utf8, 8, 0, title.as_ptr(), title.len() as c_int);
        set_prop(d, app, t.motif, t.motif, &[2, 0, 0, 0, 0]);
        set_prop(d, app, t.kind, ATOM, &[t.kind_normal as c_long]);
        set_prop(d, app, t.protocols, ATOM, &[t.delete as c_long, t.ping as c_long]);
        set_prop(d, app, t.pid, CARDINAL, &[std::process::id() as c_long]);
        let mut icon = Vec::new();
        for size in [48, 128] {
            let px = icon::pixels(gfx, size);
            icon.extend([size as c_long, size as c_long]);
            icon.extend(px.iter().map(|&p| p as c_long));
        }
        set_prop(d, app, t.icon, CARDINAL, &icon);
        let size = 48;
        tray::set_icon(size, &icon::pixels(gfx, size));

        let kit = Kit { d, visual, depth, colormap, composited };
        let island = kit.loose(0, 0, 10, 10, mouse, t.kind_notice);
        XStoreName(d, island, c"Oasis (ilha)".as_ptr());
        set_prop(d, island, t.state, ATOM, &[t.above as c_long]);
        XSetClassHint(d, island, &mut class);

        let (mut base, mut err) = (0, 0);
        let randr = if XRRQueryExtension(d, &mut base, &mut err) != 0 { base } else { -1 };
        if randr >= 0 {
            XRRSelectInput(d, root, 1 | 2);
        }
        XSelectInput(d, root, MASK_PROPERTY);

        let mut ui = Ui {
            d,
            root,
            visual,
            depth,
            colormap,
            app: App {
                id: app,
                size: (10, 10),
                pos: (0, 0),
                moved: false,
                mapped: false,
                maximized: false,
                minimized: false,
                focused: false,
                image: None,
                row: Vec::new(),
                min: (1, 1),
                title_press: None,
                last_title: None,
                cursor: 0,
            },
            island: Float {
                id: island,
                at: (0, 0, 10, 10),
                drawn: (0, 0, 0, 0),
                image: None,
                mapped: false,
                through: false,
                input: Vec::new(),
                bounds: Vec::new(),
                blank: true,
                phase: Phase::Rest,
                layer: None,
                want: (0, 0, 0, 0),
                dim: 256,
                anchor: (0, 0, 0, 0),
                still: None,
                placed: None,
                left: None,
            },
            queue: Vec::new(),
            pointer: None,
            over: false,
            captured: None,
            mons: Vec::new(),
            primary: 0,
            dpi: 1.0,
            composited,
            randr,
            keys: None,
            last_key: None,
            cursors: Vec::new(),
            awake: None,
        };
        ui.read_dpi();
        ui.read_monitors();
        ui.set_cursor(68);
        let arrow = ui.app.cursor;
        XDefineCursor(d, island, arrow);
        UI.with(|u| *u.borrow_mut() = Some(ui));
        Ok((Win(app as isize), Win(island as isize)))
    }
}

pub fn init() -> Result<()> {
    bell();
    unsafe {
        for s in [1, 2, 15] {
            c::signal(s, on_signal as extern "C" fn(c_int) as *const c_void);
        }
        c::signal(13, 1 as *const c_void);
        c::mallopt(-8, 2);
        c::prctl(29, 5_000 as c_ulong);
    }
    Ok(())
}

fn plain(text: &str) -> String {
    let fold = |c: char| match c {
        'á' | 'à' | 'â' | 'ã' => 'a',
        'é' | 'ê' => 'e',
        'í' => 'i',
        'ó' | 'ô' | 'õ' => 'o',
        'ú' => 'u',
        'ç' => 'c',
        _ => c,
    };
    text.chars().map(fold).collect()
}

pub fn message(text: &str, error: bool) {
    eprintln!("{text}");
    let (z, k) = if error { ("--error", "--error") } else { ("--info", "--msgbox") };
    let simple = plain(text);
    let tries: [(&str, Vec<&str>); 3] = [
        ("zenity", vec![z, "--no-markup", "--title=Oásis", "--text", text]),
        ("kdialog", vec!["--title", "Oásis", k, text]),
        ("xmessage", vec!["-center", &simple]),
    ];
    for (tool, args) in tries {
        if win::has_program(tool) && std::process::Command::new(tool).args(args).status().is_ok() {
            return;
        }
    }
}

pub fn ask(text: &str) -> bool {
    use std::io::IsTerminal;
    let run = |tool: &str, args: &[&str]| std::process::Command::new(tool).args(args).status().is_ok_and(|s| s.success());
    if std::io::stdin().is_terminal() {
        print!("{text} [s/N] ");
        let _ = std::io::stdout().flush();
        let mut line = String::new();
        let _ = std::io::stdin().read_line(&mut line);
        return matches!(line.trim().to_lowercase().as_str(), "s" | "sim" | "y" | "yes");
    }
    if win::has_program("zenity") {
        return run("zenity", &["--question", "--no-markup", "--title=Oásis", "--text", text]);
    }
    if win::has_program("kdialog") {
        return run("kdialog", &["--title", "Oásis", "--yesno", text]);
    }
    if win::has_program("xmessage") {
        return run("xmessage", &["-center", "-buttons", "Nao:1,Sim:0", &plain(text)]);
    }
    false
}

pub fn reopen(exe: &str) -> bool {
    win::shell_open(exe, "--wait", "open")
}

pub fn elevate() -> bool {
    false
}

pub fn adopt_install() {
    if install::running_installed() {
        crate::tools::adopt_autostart();
    }
}
