use std::ffi::{c_char, c_int, c_uint, c_void};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::linux::c;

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

struct Link {
    c: Conn,
    ext: *mut Extension,
    send: unsafe extern "C" fn(Conn, c_int, *mut Part, *const Request) -> c_uint,
    reply: unsafe extern "C" fn(Conn, c_uint, *mut *mut c_void) -> *mut u8,
    free: unsafe extern "C" fn(*mut c_void),
}

unsafe impl Send for Link {}

impl Link {
    unsafe fn open() -> Option<Link> {
        let f = |n: &str| c::load("libxcb.so.1", n);
        let connect: unsafe extern "C" fn(*const c_char, *mut c_int) -> Conn = std::mem::transmute(f("xcb_connect")?);
        let error: unsafe extern "C" fn(Conn) -> c_int = std::mem::transmute(f("xcb_connection_has_error")?);
        let find: unsafe extern "C" fn(Conn, *mut Extension) -> *const u8 = std::mem::transmute(f("xcb_get_extension_data")?);
        let send = std::mem::transmute(f("xcb_send_request")?);
        let reply = std::mem::transmute(f("xcb_wait_for_reply")?);
        let free = std::mem::transmute(c::load("libc.so.6", "free")?);
        let c = connect(std::ptr::null(), std::ptr::null_mut());
        if c.is_null() || error(c) != 0 {
            return None;
        }
        let ext = Box::into_raw(Box::new(Extension { name: c"X-Resource".as_ptr(), id: 0 }));
        let data = find(c, ext);
        if data.is_null() || *data.add(8) == 0 {
            return None;
        }
        let x = Link { c, ext, send, reply, free };
        let v = x.ask(0, &[0x0201])?;
        (v.get(8).copied() == Some(1) && v.get(10).is_some_and(|m| *m >= 2)).then_some(x)
    }

    unsafe fn ask(&self, opcode: u8, args: &[u32]) -> Option<Vec<u8>> {
        let mut words = [0u32; 6];
        words[1..=args.len()].copy_from_slice(args);
        let none = Part { base: std::ptr::null_mut(), len: 0 };
        let mut parts = [none, none, Part { base: words.as_mut_ptr() as *mut c_void, len: 4 + args.len() * 4 }, none];
        let r = Request { count: 2, ext: self.ext, opcode, is_void: 0 };
        let mut error = std::ptr::null_mut();
        let id = (self.send)(self.c, 1, parts.as_mut_ptr().add(2), &r);
        let p = (self.reply)(self.c, id, &mut error);
        if !error.is_null() {
            (self.free)(error);
        }
        if p.is_null() {
            return None;
        }
        let len = 32 + (p.add(4) as *const u32).read_unaligned() as usize * 4;
        let out = std::slice::from_raw_parts(p, len).to_vec();
        (self.free)(p as *mut c_void);
        Some(out)
    }

    fn pid(&self, window: u32) -> Option<u32> {
        found(&unsafe { self.ask(4, &[1, window, 2]) }?)
    }
}

fn found(reply: &[u8]) -> Option<u32> {
    let at = |i: usize| reply.get(i..i + 4).map(|b| u32::from_ne_bytes([b[0], b[1], b[2], b[3]]));
    let mut i = 32;
    for _ in 0..at(8)? {
        let len = at(i + 8)? as usize;
        if at(i + 4)? == 2 && len >= 4 {
            return at(i + 12).filter(|p| *p > 0);
        }
        i += 12 + (len + 3) / 4 * 4;
    }
    None
}

enum State {
    New,
    Missing,
    Open(Link),
}

type Last = Option<(u32, Instant, Option<u32>)>;

pub fn of(window: u32) -> Option<u32> {
    static LINK: Mutex<(State, Last)> = Mutex::new((State::New, None));
    let mut slot = LINK.lock().ok()?;
    if let Some((w, at, pid)) = slot.1 {
        if w == window && at.elapsed() < Duration::from_secs(2) {
            return pid;
        }
    }
    if matches!(slot.0, State::New) {
        slot.0 = unsafe { Link::open() }.map_or(State::Missing, State::Open);
    }
    let State::Open(x) = &slot.0 else { return None };
    let pid = x.pid(window);
    slot.1 = Some((window, Instant::now(), pid));
    pid
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_process_in_the_answer() {
        let mut r = vec![0u8; 32];
        r[8] = 2;
        for v in [7u32, 1, 4, 9, 7, 2, 4, 4321] {
            r.extend_from_slice(&v.to_ne_bytes());
        }
        assert_eq!(found(&r), Some(4321));
        r.truncate(40);
        assert_eq!(found(&r), None);
    }
}
