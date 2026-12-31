use std::ffi::{c_char, c_int, c_uint, c_void};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};

use super::{named, not_a_game, FpsState, KEEP, RULES};
use crate::linux::c;
use crate::linux::xlib::{XFree, XQueryTree};
use crate::plat;
use crate::win;

pub fn now() -> i64 {
    c::micros()
}

pub fn freq() -> i64 {
    1_000_000
}

pub fn flush(_: &FpsState) {}

pub fn stop_if_owner(_: &FpsState) {}

#[repr(C)]
struct Extension {
    name: *const c_char,
    id: c_int,
}

#[repr(C)]
struct Request {
    count: usize,
    ext: *mut Extension,
    opcode: u8,
    is_void: u8,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Part {
    base: *mut c_void,
    len: usize,
}

type Conn = *mut c_void;

struct Xcb {
    c: Conn,
    error: unsafe extern "C" fn(Conn) -> c_int,
    poll: unsafe extern "C" fn(Conn) -> *mut u8,
    send: unsafe extern "C" fn(Conn, c_int, *mut Part, *const Request) -> c_uint,
    new_id: unsafe extern "C" fn(Conn) -> u32,
    flush: unsafe extern "C" fn(Conn) -> c_int,
    free: unsafe extern "C" fn(*mut u8),
    fd: c_int,
    present: *mut Extension,
    present_code: u8,
    damage: Option<(*mut Extension, u8)>,
}

impl Xcb {
    unsafe fn open() -> Option<Xcb> {
        let f = |n: &str| c::load("libxcb.so.1", n);
        let connect: unsafe extern "C" fn(*const c_char, *mut c_int) -> Conn = std::mem::transmute(f("xcb_connect")?);
        let error: unsafe extern "C" fn(Conn) -> c_int = std::mem::transmute(f("xcb_connection_has_error")?);
        let fd: unsafe extern "C" fn(Conn) -> c_int = std::mem::transmute(f("xcb_get_file_descriptor")?);
        let find: unsafe extern "C" fn(Conn, *mut Extension) -> *const u8 = std::mem::transmute(f("xcb_get_extension_data")?);
        let discard: unsafe extern "C" fn(Conn, c_uint) = std::mem::transmute(f("xcb_discard_reply")?);
        let c = connect(std::ptr::null(), std::ptr::null_mut());
        if c.is_null() || error(c) != 0 {
            return None;
        }
        let extension = |name: &'static std::ffi::CStr| {
            let ext = Box::into_raw(Box::new(Extension { name: name.as_ptr(), id: 0 }));
            let data = find(c, ext);
            (!data.is_null() && *data.add(8) != 0).then(|| (ext, *data.add(9), *data.add(10)))
        };
        let present = extension(c"Present")?;
        let damage = extension(c"DAMAGE");
        let x = Xcb {
            c,
            error,
            poll: std::mem::transmute(f("xcb_poll_for_event")?),
            send: std::mem::transmute(f("xcb_send_request")?),
            new_id: std::mem::transmute(f("xcb_generate_id")?),
            flush: std::mem::transmute(f("xcb_flush")?),
            free: std::mem::transmute(f("free").or_else(|| c::load("libc.so.6", "free"))?),
            fd: fd(c),
            present: present.0,
            present_code: present.1,
            damage: damage.map(|d| (d.0, d.2)),
        };
        discard(c, x.ask(x.present, 0, false, &[1, 0]));
        if let Some((ext, _)) = x.damage {
            discard(c, x.ask(ext, 0, false, &[1, 1]));
        }
        Some(x)
    }

    fn ask(&self, ext: *mut Extension, opcode: u8, is_void: bool, args: &[u32]) -> c_uint {
        let mut words = [0u32; 6];
        words[1..=args.len()].copy_from_slice(args);
        let none = Part { base: std::ptr::null_mut(), len: 0 };
        let mut parts = [none, none, Part { base: words.as_mut_ptr() as *mut c_void, len: 4 + args.len() * 4 }, none];
        let r = Request { count: 2, ext, opcode, is_void: is_void as u8 };
        unsafe { (self.send)(self.c, 0, parts.as_mut_ptr().add(2), &r) }
    }

    fn id(&self) -> u32 {
        unsafe { (self.new_id)(self.c) }
    }

    fn select(&self, id: u32, window: u32, on: bool) {
        self.ask(self.present, 3, true, &[id, window, if on { 2 } else { 0 }]);
    }

    fn next(&self) -> Option<Notice> {
        loop {
            let e = unsafe { (self.poll)(self.c) };
            if e.is_null() {
                return None;
            }
            let notice = unsafe { self.read(e) };
            unsafe { (self.free)(e) };
            if notice.is_some() {
                return notice;
            }
        }
    }

    unsafe fn read(&self, e: *const u8) -> Option<Notice> {
        let u32_at = |i: usize| (e.add(i) as *const u32).read_unaligned();
        let kind = *e & 0x7f;
        if kind == 35 && *e.add(1) == self.present_code {
            let frame = (e.add(8) as *const u16).read_unaligned() == 1 && *e.add(10) == 0;
            return frame.then(|| Notice::Frame { window: u32_at(16), at: (e.add(24) as *const u64).read_unaligned() as i64 });
        }
        if self.damage.is_some_and(|d| d.1 == kind) {
            return Some(Notice::Drawn(u32_at(8)));
        }
        None
    }
}

enum Notice {
    Frame { window: u32, at: i64 },
    Drawn(u32),
}

struct Surface {
    window: u32,
    id: u32,
    count: u32,
    last: i64,
}

struct Drawn {
    id: u32,
    since: Instant,
    count: u32,
}

struct Program {
    top: isize,
    pid: u32,
    surfaces: Vec<Surface>,
    main: u32,
    by_arrival: bool,
    framed: Option<Instant>,
    seen: Instant,
    scanned: Instant,
    drawn: Option<Drawn>,
    retry: Instant,
}

fn family(top: isize) -> Vec<u32> {
    let d = plat::link();
    let mut out = vec![top as u32];
    let mut i = 0;
    while i < out.len() && out.len() < 40 {
        unsafe {
            let (mut root, mut parent, mut kids, mut n) = (0, 0, std::ptr::null_mut(), 0);
            if XQueryTree(d, out[i] as _, &mut root, &mut parent, &mut kids, &mut n) != 0 && !kids.is_null() {
                out.extend(std::slice::from_raw_parts(kids, n as usize).iter().take(20).map(|&k| k as u32));
                XFree(kids as *mut _);
            }
        }
        i += 1;
    }
    out
}

impl Program {
    fn new(x: &Xcb, top: isize, pid: u32) -> Program {
        let t = Instant::now();
        let mut p = Program {
            top,
            pid,
            surfaces: Vec::new(),
            main: 0,
            by_arrival: false,
            framed: None,
            seen: t,
            scanned: t,
            drawn: None,
            retry: t,
        };
        p.scan(x);
        p
    }

    fn scan(&mut self, x: &Xcb) {
        self.scanned = Instant::now();
        for window in family(self.top) {
            if !self.surfaces.iter().any(|s| s.window == window) {
                let id = x.id();
                x.select(id, window, true);
                self.surfaces.push(Surface { window, id, count: 0, last: 0 });
            }
        }
    }

    fn drop_drawn(&mut self, x: &Xcb) {
        if let (Some(d), Some((ext, _))) = (self.drawn.take(), x.damage) {
            x.ask(ext, 2, true, &[d.id]);
        }
    }

    fn leave(mut self, x: &Xcb) {
        self.drop_drawn(x);
        for s in &self.surfaces {
            x.select(s.id, s.window, false);
        }
    }

    fn framing(&self) -> bool {
        self.framed.is_some_and(|t| t.elapsed() < Duration::from_secs(2))
    }

    fn check(&mut self, x: &Xcb, front: bool) {
        if let Some(s) = self.surfaces.iter().max_by_key(|s| s.count).filter(|s| s.count > 0) {
            self.main = s.window;
        }
        self.surfaces.iter_mut().for_each(|s| s.count = 0);
        if self.framing() {
            return self.drop_drawn(x);
        }
        if self.scanned.elapsed() > Duration::from_secs(2) {
            self.scan(x);
        }
        match &mut self.drawn {
            None if front && self.seen.elapsed() > Duration::from_millis(1500) && self.retry <= Instant::now() => {
                let Some((ext, _)) = x.damage else { return };
                let id = x.id();
                x.ask(ext, 1, true, &[id, self.top as u32, 3]);
                self.drawn = Some(Drawn { id, since: Instant::now(), count: 0 });
            }
            Some(d) if d.since.elapsed() > Duration::from_millis(1200) => {
                let rate = d.count as f32 / d.since.elapsed().as_secs_f32();
                (d.since, d.count) = (Instant::now(), 0);
                if rate < 15.0 {
                    self.drop_drawn(x);
                    self.retry = Instant::now() + Duration::from_secs(3);
                }
            }
            _ => {}
        }
    }
}

fn store(state: &FpsState, pid: u32, src: usize, t: i64) {
    let Ok(mut map) = state.frames.lock() else { return };
    if map.len() > 24 {
        let limit = t - state.freq * 5;
        map.retain(|_, f| f.src.iter().any(|q| q.back().is_some_and(|&t| t > limit)));
    }
    let q = &mut map.entry(pid).or_default().src[src];
    if q.len() >= KEEP {
        q.pop_front();
    }
    let t = q.back().map_or(t, |&last| t.max(last + 1));
    q.push_back(t);
}

struct Watcher {
    x: Xcb,
    state: Arc<FpsState>,
    list: Vec<Program>,
    front: (isize, u32, bool),
}

impl Watcher {
    fn choose(&mut self) {
        let (w, pid) = plat::foreground();
        if (w.0, pid) != (self.front.0, self.front.1) {
            let mine = w.0 == 0 || pid == 0 || pid == std::process::id();
            let name = if mine { String::new() } else { win::process_name(pid) };
            let asked = RULES.lock().is_ok_and(|r| named(&r.yes, &name));
            let known = not_a_game(&name);
            self.front = (w.0, pid, !name.is_empty() && (asked || !known));
        }
        let (top, pid, fits) = self.front;
        let game = self.state.memory.lock().map_or(0, |m| m.game);
        let mut i = 0;
        while i < self.list.len() {
            let p = &self.list[i];
            let keep = if p.pid == pid && fits { p.top == top } else { p.pid == game && p.pid != 0 };
            if keep {
                i += 1;
            } else {
                self.list.swap_remove(i).leave(&self.x);
            }
        }
        if fits && !self.list.iter().any(|p| p.top == top) {
            self.list.push(Program::new(&self.x, top, pid));
        }
        for p in &mut self.list {
            p.check(&self.x, p.top == top);
        }
        unsafe { (self.x.flush)(self.x.c) };
    }

    fn take(&mut self) {
        while let Some(n) = self.x.next() {
            match n {
                Notice::Frame { window, at } => self.frame(window, at),
                Notice::Drawn(id) => self.redrawn(id),
            }
        }
    }

    fn frame(&mut self, window: u32, at: i64) {
        let Some(p) = self.list.iter_mut().find(|p| p.surfaces.iter().any(|s| s.window == window)) else { return };
        let Some(s) = p.surfaces.iter_mut().find(|s| s.window == window) else { return };
        s.count += 1;
        p.framed = Some(Instant::now());
        let t = now();
        if at == s.last || (t - at).abs() > 2_000_000 {
            p.by_arrival = true;
        }
        s.last = at;
        if p.main == 0 {
            p.main = window;
        }
        if p.main == window {
            store(&self.state, p.pid, 0, if p.by_arrival { t } else { at });
        }
    }

    fn redrawn(&mut self, id: u32) {
        let Some((ext, _)) = self.x.damage else { return };
        let Some(p) = self.list.iter_mut().find(|p| p.drawn.as_ref().is_some_and(|d| d.id == id)) else { return };
        if let Some(d) = &mut p.drawn {
            d.count += 1;
        }
        let pid = p.pid;
        store(&self.state, pid, 2, now());
        std::thread::sleep(Duration::from_micros(1200));
        self.x.ask(ext, 3, true, &[id, 0, 0]);
        unsafe { (self.x.flush)(self.x.c) };
    }

    fn run(&mut self) {
        const LOOK: Duration = Duration::from_millis(400);
        let mut looked: Option<Instant> = None;
        while unsafe { (self.x.error)(self.x.c) } == 0 {
            if looked.map_or(true, |t| t.elapsed() >= LOOK) {
                looked = Some(Instant::now());
                self.choose();
            }
            self.take();
            if self.list.iter().any(|p| p.by_arrival || p.drawn.is_some()) {
                let rest = LOOK.saturating_sub(looked.map_or(LOOK, |t| t.elapsed()));
                c::wait(&[self.x.fd], rest.max(Duration::from_millis(1)));
            } else {
                std::thread::sleep(Duration::from_millis(if self.list.is_empty() { 400 } else { 100 }));
            }
        }
    }
}

pub fn start(state: Arc<FpsState>) {
    if state.active.swap(true, Ordering::SeqCst) {
        return;
    }
    let body = move || {
        let error = match (plat::link().is_null(), unsafe { Xcb::open() }) {
            (false, Some(x)) => {
                Watcher { x, state: state.clone(), list: Vec::new(), front: (0, 0, false) }.run();
                "O servidor gráfico fechou a conexão"
            }
            _ => "O servidor gráfico não informa os quadros",
        };
        *state.error.lock().unwrap() = error.into();
        state.active.store(false, Ordering::SeqCst);
    };
    std::thread::Builder::new().name("fps".into()).stack_size(256 * 1024).spawn(body).ok();
}
