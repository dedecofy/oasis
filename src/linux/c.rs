#![allow(non_camel_case_types)]

use std::ffi::{c_char, c_int, c_long, c_short, c_ulong, c_void, CString};

#[repr(C)]
pub struct pollfd {
    pub fd: c_int,
    pub events: c_short,
    pub revents: c_short,
}
pub const POLLIN: c_short = 1;

#[repr(C)]
#[derive(Default)]
pub struct timespec {
    pub sec: i64,
    pub nsec: c_long,
}

#[repr(C)]
#[derive(Default)]
pub struct tm {
    pub sec: c_int,
    pub min: c_int,
    pub hour: c_int,
    pub mday: c_int,
    pub mon: c_int,
    pub year: c_int,
    pub wday: c_int,
    pub yday: c_int,
    pub isdst: c_int,
    pub gmtoff: c_long,
    pub zone: usize,
}

#[repr(C)]
#[derive(Default)]
pub struct statvfs {
    pub bsize: c_ulong,
    pub frsize: c_ulong,
    pub blocks: u64,
    pub bfree: u64,
    pub bavail: u64,
    rest: [u64; 12],
}

#[repr(C)]
pub struct sockaddr_in {
    pub family: u16,
    pub port: u16,
    pub addr: [u8; 4],
    pub zero: [u8; 8],
}

extern "C" {
    pub fn ppoll(fds: *mut pollfd, n: c_ulong, timeout: *const timespec, mask: *const c_void) -> c_int;
    pub fn clock_gettime(id: c_int, t: *mut timespec) -> c_int;
    pub fn time(t: *mut i64) -> i64;
    pub fn localtime_r(t: *const i64, out: *mut tm) -> *mut tm;
    pub fn geteuid() -> u32;
    pub fn kill(pid: c_int, sig: c_int) -> c_int;
    pub fn statvfs(path: *const c_char, out: *mut statvfs) -> c_int;
    pub fn malloc_trim(pad: usize) -> c_int;
    pub fn memfd_create(name: *const c_char, flags: u32) -> c_int;
    pub fn dlopen(name: *const c_char, flags: c_int) -> *mut c_void;
    pub fn dlsym(lib: *mut c_void, name: *const c_char) -> *mut c_void;
    pub fn shmget(key: c_int, size: usize, flags: c_int) -> c_int;
    pub fn shmat(id: c_int, addr: *const c_void, flags: c_int) -> *mut c_void;
    pub fn shmdt(addr: *const c_void) -> c_int;
    pub fn shmctl(id: c_int, cmd: c_int, buf: *mut c_void) -> c_int;
    pub fn socket(family: c_int, kind: c_int, proto: c_int) -> c_int;
    pub fn sendto(fd: c_int, buf: *const c_void, n: usize, flags: c_int, to: *const sockaddr_in, len: u32) -> isize;
    pub fn recv(fd: c_int, buf: *mut c_void, n: usize, flags: c_int) -> isize;
    pub fn sysconf(name: c_int) -> c_long;
    pub fn prctl(op: c_int, ...) -> c_int;
    pub fn write(fd: c_int, buf: *const c_void, n: usize) -> isize;
    pub fn signal(sig: c_int, f: *const c_void) -> *const c_void;
    pub fn mallopt(what: c_int, v: c_int) -> c_int;
}

pub fn cstr(s: &str) -> CString {
    CString::new(s.replace('\0', "")).unwrap_or_default()
}

pub fn micros() -> i64 {
    let mut t = timespec::default();
    unsafe { clock_gettime(1, &mut t) };
    t.sec * 1_000_000 + t.nsec / 1000
}

pub fn wait(fds: &[c_int], time: std::time::Duration) {
    let mut list: Vec<pollfd> = fds.iter().map(|&fd| pollfd { fd, events: POLLIN, revents: 0 }).collect();
    let t = timespec { sec: time.as_secs() as i64, nsec: time.subsec_nanos() as c_long };
    unsafe { ppoll(list.as_mut_ptr(), list.len() as c_ulong, &t, std::ptr::null()) };
}

pub fn load(lib: &str, name: &str) -> Option<*const c_void> {
    unsafe {
        let h = dlopen(cstr(lib).as_ptr(), 1);
        if h.is_null() {
            return None;
        }
        let f = dlsym(h, cstr(name).as_ptr());
        (!f.is_null()).then_some(f as *const c_void)
    }
}
