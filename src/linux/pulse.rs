use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use super::c;

type P = *mut c_void;

#[repr(C)]
#[derive(Clone, Copy)]
struct Volumes {
    channels: u8,
    values: [u32; 32],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Sample {
    format: c_int,
    rate: u32,
    channels: u8,
}

#[repr(C)]
struct ServerInfo {
    texts: [*const c_char; 4],
    sample: Sample,
    sink: *const c_char,
}

#[repr(C)]
struct SinkInfo {
    name: *const c_char,
    index: u32,
    description: *const c_char,
    sample: Sample,
    map: (u8, [c_int; 32]),
    owner: u32,
    volume: Volumes,
    mute: c_int,
}

#[repr(C)]
struct Buffer {
    max: u32,
    target: u32,
    before: u32,
    min_request: u32,
    fragment: u32,
}

macro_rules! library {
    ($($name:ident: fn($($a:ty),*) $(-> $r:ty)?,)*) => {
        #[allow(non_snake_case)]
        struct Lib { $($name: unsafe extern "C" fn($($a),*) $(-> $r)?,)* }
        impl Lib {
            fn load() -> Option<Lib> {
                unsafe { Some(Lib { $($name: std::mem::transmute(c::load("libpulse.so.0", concat!("pa_", stringify!($name)))?),)* }) }
            }
        }
    };
}

library! {
    threaded_mainloop_new: fn() -> P,
    threaded_mainloop_start: fn(P) -> c_int,
    threaded_mainloop_stop: fn(P),
    threaded_mainloop_free: fn(P),
    threaded_mainloop_lock: fn(P),
    threaded_mainloop_unlock: fn(P),
    threaded_mainloop_get_api: fn(P) -> P,
    context_new: fn(P, *const c_char) -> P,
    context_connect: fn(P, *const c_char, c_int, P) -> c_int,
    context_disconnect: fn(P),
    context_unref: fn(P),
    context_get_state: fn(P) -> c_int,
    context_set_state_callback: fn(P, P, P),
    context_set_subscribe_callback: fn(P, P, P),
    context_subscribe: fn(P, c_int, P, P) -> P,
    context_get_server_info: fn(P, P, P) -> P,
    context_get_sink_info_by_name: fn(P, *const c_char, P, P) -> P,
    context_set_sink_volume_by_name: fn(P, *const c_char, *const Volumes, P, P) -> P,
    context_set_sink_mute_by_name: fn(P, *const c_char, c_int, P, P) -> P,
    operation_unref: fn(P),
    stream_new: fn(P, *const c_char, *const Sample, P) -> P,
    stream_connect_record: fn(P, *const c_char, *const Buffer, c_int) -> c_int,
    stream_set_read_callback: fn(P, P, P),
    stream_peek: fn(P, *mut P, *mut usize) -> c_int,
    stream_drop: fn(P) -> c_int,
    stream_disconnect: fn(P) -> c_int,
    stream_unref: fn(P),
}

fn lib() -> Option<&'static Lib> {
    static LIB: OnceLock<Option<Lib>> = OnceLock::new();
    LIB.get_or_init(Lib::load).as_ref()
}

struct Now {
    sink: CString,
    volume: Volumes,
    muted: bool,
}

static NOW: Mutex<Option<Now>> = Mutex::new(None);
static PEAK: AtomicU32 = AtomicU32::new(0);

unsafe fn done(op: P) {
    if !op.is_null() {
        (lib().unwrap().operation_unref)(op);
    }
}

unsafe extern "C" fn on_state(ctx: P, _: P) {
    let Some(l) = lib() else { return };
    if (l.context_get_state)(ctx) == 4 {
        done((l.context_subscribe)(ctx, 0x81, std::ptr::null_mut(), std::ptr::null_mut()));
        ask(ctx);
    }
}

unsafe fn ask(ctx: P) {
    done((lib().unwrap().context_get_server_info)(ctx, on_server as *const () as P, std::ptr::null_mut()));
}

unsafe extern "C" fn on_change(ctx: P, _: c_int, _: u32, _: P) {
    ask(ctx);
}

unsafe extern "C" fn on_server(ctx: P, info: *const ServerInfo, _: P) {
    if !info.is_null() && !(*info).sink.is_null() {
        done((lib().unwrap().context_get_sink_info_by_name)(ctx, (*info).sink, on_sink as *const () as P, std::ptr::null_mut()));
    }
}

unsafe extern "C" fn on_sink(_: P, info: *const SinkInfo, end: c_int, _: P) {
    if end == 0 && !info.is_null() {
        let i = &*info;
        *NOW.lock().unwrap() = Some(Now { sink: CStr::from_ptr(i.name).to_owned(), volume: i.volume, muted: i.mute != 0 });
    }
}

unsafe extern "C" fn on_sound(stream: P, _: usize, _: P) {
    let l = lib().unwrap();
    let (mut data, mut n) = (std::ptr::null_mut(), 0usize);
    if (l.stream_peek)(stream, &mut data, &mut n) != 0 {
        return;
    }
    if !data.is_null() && n >= 4 {
        let last = *(data as *const f32).add(n / 4 - 1);
        PEAK.store(last.abs().clamp(0.0, 1.0).to_bits(), Relaxed);
    }
    if n > 0 {
        (l.stream_drop)(stream);
    }
}

const FULL: f32 = 65536.0;

struct Link {
    l: &'static Lib,
    main: P,
    ctx: P,
    meter: P,
    wanted: Option<Instant>,
}
unsafe impl Send for Link {}

static LINK: Mutex<Option<Link>> = Mutex::new(None);

impl Link {
    fn open() -> Option<Link> {
        let l = lib()?;
        unsafe {
            let main = (l.threaded_mainloop_new)();
            let ctx = (l.context_new)((l.threaded_mainloop_get_api)(main), c"Oasis".as_ptr());
            let none = std::ptr::null_mut();
            (l.context_set_state_callback)(ctx, on_state as *const () as P, none);
            (l.context_set_subscribe_callback)(ctx, on_change as *const () as P, none);
            (l.context_connect)(ctx, std::ptr::null(), 1, none);
            (l.threaded_mainloop_start)(main);
            Some(Link { l, main, ctx, meter: none, wanted: None })
        }
    }

    fn locked<T>(&self, f: impl FnOnce(&Lib) -> T) -> T {
        unsafe {
            (self.l.threaded_mainloop_lock)(self.main);
            let out = f(self.l);
            (self.l.threaded_mainloop_unlock)(self.main);
            out
        }
    }

    fn state(&self) -> c_int {
        self.locked(|l| unsafe { (l.context_get_state)(self.ctx) })
    }

    fn listen(&mut self, on: bool) {
        let none = std::ptr::null_mut();
        if on && self.meter.is_null() && self.state() == 4 {
            self.meter = self.locked(|l| unsafe {
                let s = (l.stream_new)(self.ctx, c"nivel".as_ptr(), &Sample { format: 5, rate: 30, channels: 1 }, none);
                if !s.is_null() {
                    let b = Buffer { max: u32::MAX, target: u32::MAX, before: u32::MAX, min_request: u32::MAX, fragment: 4 };
                    (l.stream_set_read_callback)(s, on_sound as *const () as P, none);
                    (l.stream_connect_record)(s, c"@DEFAULT_MONITOR@".as_ptr(), &b, 0x0800 | 0x2000);
                }
                s
            });
        } else if !on && !self.meter.is_null() {
            let s = std::mem::replace(&mut self.meter, none);
            self.locked(|l| unsafe {
                (l.stream_disconnect)(s);
                (l.stream_unref)(s);
            });
            PEAK.store(0, Relaxed);
        }
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        self.listen(false);
        self.locked(|l| unsafe {
            (l.context_disconnect)(self.ctx);
            (l.context_unref)(self.ctx);
        });
        unsafe {
            (self.l.threaded_mainloop_stop)(self.main);
            (self.l.threaded_mainloop_free)(self.main);
        }
    }
}

pub fn tend() {
    static TRIED: Mutex<Option<Instant>> = Mutex::new(None);
    let mut link = LINK.lock().unwrap();
    if link.as_ref().is_some_and(|l| l.state() >= 5) {
        *link = None;
        *NOW.lock().unwrap() = None;
    }
    let mut tried = TRIED.lock().unwrap();
    if link.is_none() && tried.map_or(true, |t| t.elapsed() > Duration::from_secs(5)) {
        *tried = Some(Instant::now());
        *link = Link::open();
    }
    if let Some(l) = link.as_mut() {
        if l.wanted.is_some_and(|t| t.elapsed() > Duration::from_secs(3)) {
            l.wanted = None;
            l.listen(false);
        }
    }
}

pub fn level() -> Option<(f32, bool)> {
    let now = NOW.lock().unwrap();
    let n = now.as_ref()?;
    let k = (n.volume.channels as usize).clamp(1, 32);
    let top = n.volume.values[..k].iter().copied().max().unwrap_or(0);
    Some(((top as f32 / FULL).min(1.0), n.muted))
}

pub fn set(volume: Option<f32>, mute: bool) {
    let link = LINK.lock().unwrap();
    let Some(link) = link.as_ref() else { return };
    let (sink, wanted) = {
        let mut now = NOW.lock().unwrap();
        let Some(n) = now.as_mut() else { return };
        if let Some(v) = volume {
            let k = (n.volume.channels as usize).clamp(1, 32);
            let top = n.volume.values[..k].iter().copied().max().unwrap_or(0).max(1) as f32;
            let goal = v.clamp(0.0, 1.0) * FULL;
            let even = top < 64.0;
            for c in &mut n.volume.values[..k] {
                *c = if even { goal as u32 } else { (*c as f32 / top * goal) as u32 };
            }
        }
        n.muted = mute;
        (n.sink.clone(), n.volume)
    };
    link.locked(|l| unsafe {
        let none = std::ptr::null_mut();
        if volume.is_some() {
            done((l.context_set_sink_volume_by_name)(link.ctx, sink.as_ptr(), &wanted, none, none));
        }
        done((l.context_set_sink_mute_by_name)(link.ctx, sink.as_ptr(), mute as c_int, none, none));
    });
}

pub fn peak() -> f32 {
    if let Some(l) = LINK.lock().unwrap().as_mut() {
        l.wanted = Some(Instant::now());
        l.listen(true);
    }
    f32::from_bits(PEAK.load(Relaxed))
}
