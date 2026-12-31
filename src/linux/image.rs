use std::ffi::{c_char, c_int, c_uint};
use std::sync::atomic::Ordering;

use super::c;
use super::xlib::*;
use crate::plat::LAST_ERROR;

pub struct Image {
    pub w: i32,
    pub h: i32,
    d: *mut Display,
    gc: GC,
    img: *mut XImage,
    shared: Option<Box<XShmSegmentInfo>>,
    own: Vec<u32>,
    data: *mut u32,
    pub busy: bool,
    pub stale: bool,
}

impl Image {
    pub fn new(d: *mut Display, win: Id, visual: *mut Visual, depth: i32, w: i32, h: i32) -> Option<Image> {
        unsafe {
            let gc = XCreateGC(d, win, 0, std::ptr::null_mut());
            let mut i = Image { w, h, d, gc, img: std::ptr::null_mut(), shared: None, own: Vec::new(), data: std::ptr::null_mut(), busy: false, stale: true };
            if !i.share(visual, depth) {
                i.own = vec![0; (w * h) as usize];
                i.data = i.own.as_mut_ptr();
                i.img = XCreateImage(d, visual, depth as c_uint, 2, 0, i.data as *mut c_char, w as c_uint, h as c_uint, 32, w * 4);
            }
            (!i.img.is_null()).then_some(i)
        }
    }

    unsafe fn share(&mut self, visual: *mut Visual, depth: i32) -> bool {
        if XShmQueryExtension(self.d) == 0 {
            return false;
        }
        let mut seg = Box::new(XShmSegmentInfo { shmseg: 0, shmid: -1, shmaddr: std::ptr::null_mut(), read_only: 0 });
        let img = XShmCreateImage(self.d, visual, depth as c_uint, 2, std::ptr::null_mut(), &mut *seg, self.w as c_uint, self.h as c_uint);
        if img.is_null() {
            return false;
        }
        let size = (*img).bytes_per_line as usize * self.h as usize;
        seg.shmid = c::shmget(0, size, 0o1000 | 0o600);
        if seg.shmid >= 0 && (*img).bytes_per_line == self.w * 4 {
            let at = c::shmat(seg.shmid, std::ptr::null(), 0);
            if at as isize != -1 {
                seg.shmaddr = at as *mut c_char;
                LAST_ERROR.store(0, Ordering::Relaxed);
                let ok = XShmAttach(self.d, &mut *seg) != 0;
                XSync(self.d, 0);
                c::shmctl(seg.shmid, 0, std::ptr::null_mut());
                if ok && LAST_ERROR.load(Ordering::Relaxed) == 0 {
                    (*img).data = seg.shmaddr;
                    self.data = seg.shmaddr as *mut u32;
                    self.img = img;
                    self.shared = Some(seg);
                    return true;
                }
                c::shmdt(at);
            } else {
                c::shmctl(seg.shmid, 0, std::ptr::null_mut());
            }
        }
        XFree(img as *mut _);
        false
    }

    pub fn pixels(&mut self) -> &mut [u32] {
        if std::mem::take(&mut self.busy) && self.shared.is_some() {
            unsafe { XSync(self.d, 0) };
        }
        unsafe { std::slice::from_raw_parts_mut(self.data, (self.w * self.h) as usize) }
    }

    pub fn peek(&self) -> &[u32] {
        unsafe { std::slice::from_raw_parts(self.data, (self.w * self.h) as usize) }
    }

    pub fn put(&self, win: Id, (x, y, w, h): (c_int, c_int, c_int, c_int)) {
        let (w, h) = (w.min(self.w - x), h.min(self.h - y));
        if w < 1 || h < 1 {
            return;
        }
        let (w, h) = (w as c_uint, h as c_uint);
        unsafe {
            if self.shared.is_some() {
                XShmPutImage(self.d, win, self.gc, self.img, x, y, x, y, w, h, 0);
            } else {
                XPutImage(self.d, win, self.gc, self.img, x, y, x, y, w, h);
            }
        }
    }
}

impl Drop for Image {
    fn drop(&mut self) {
        unsafe {
            XFreeGC(self.d, self.gc);
            if !self.img.is_null() {
                (*self.img).data = std::ptr::null_mut();
                XFree(self.img as *mut _);
            }
            if let Some(mut seg) = self.shared.take() {
                XShmDetach(self.d, &mut *seg);
                XSync(self.d, 0);
                c::shmdt(seg.shmaddr as *const _);
            }
        }
    }
}
