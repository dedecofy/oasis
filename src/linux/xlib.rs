#![allow(non_camel_case_types, non_snake_case)]

use std::ffi::{c_char, c_int, c_long, c_short, c_uchar, c_uint, c_ulong, c_ushort, c_void};

pub enum Display {}
pub enum Visual {}
pub type GC = *mut c_void;
pub type Id = c_ulong;
pub type Atom = c_ulong;

#[repr(C)]
#[derive(Clone, Copy)]
pub union XEvent {
    pub kind: c_int,
    pub any: XAnyEvent,
    pub input: XInputEvent,
    pub configure: XConfigureEvent,
    pub property: XPropertyEvent,
    pub client: XClientMessageEvent,
    pub expose: XExposeEvent,
    pad: [c_long; 24],
}

impl Default for XEvent {
    fn default() -> Self {
        XEvent { pad: [0; 24] }
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct XAnyEvent {
    pub kind: c_int,
    pub serial: c_ulong,
    pub send_event: c_int,
    pub display: *mut Display,
    pub window: Id,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct XInputEvent {
    pub kind: c_int,
    pub serial: c_ulong,
    pub send_event: c_int,
    pub display: *mut Display,
    pub window: Id,
    pub root: Id,
    pub subwindow: Id,
    pub time: c_ulong,
    pub x: c_int,
    pub y: c_int,
    pub x_root: c_int,
    pub y_root: c_int,
    pub state: c_uint,
    pub detail: c_uint,
    pub same_screen: c_int,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct XConfigureEvent {
    pub kind: c_int,
    pub serial: c_ulong,
    pub send_event: c_int,
    pub display: *mut Display,
    pub event: Id,
    pub window: Id,
    pub x: c_int,
    pub y: c_int,
    pub width: c_int,
    pub height: c_int,
    pub border_width: c_int,
    pub above: Id,
    pub override_redirect: c_int,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct XPropertyEvent {
    pub kind: c_int,
    pub serial: c_ulong,
    pub send_event: c_int,
    pub display: *mut Display,
    pub window: Id,
    pub atom: Atom,
    pub time: c_ulong,
    pub state: c_int,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct XClientMessageEvent {
    pub kind: c_int,
    pub serial: c_ulong,
    pub send_event: c_int,
    pub display: *mut Display,
    pub window: Id,
    pub message_type: Atom,
    pub format: c_int,
    pub data: [c_long; 5],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct XExposeEvent {
    pub kind: c_int,
    pub serial: c_ulong,
    pub send_event: c_int,
    pub display: *mut Display,
    pub window: Id,
    pub x: c_int,
    pub y: c_int,
    pub width: c_int,
    pub height: c_int,
    pub count: c_int,
}

#[repr(C)]
#[derive(Default)]
pub struct XSetWindowAttributes {
    pub background_pixmap: Id,
    pub background_pixel: c_ulong,
    pub border_pixmap: Id,
    pub border_pixel: c_ulong,
    pub bit_gravity: c_int,
    pub win_gravity: c_int,
    pub backing_store: c_int,
    pub backing_planes: c_ulong,
    pub backing_pixel: c_ulong,
    pub save_under: c_int,
    pub event_mask: c_long,
    pub do_not_propagate_mask: c_long,
    pub override_redirect: c_int,
    pub colormap: Id,
    pub cursor: Id,
}
pub const CW_BACK_PIXMAP: c_ulong = 1;
pub const CW_BORDER_PIXEL: c_ulong = 1 << 3;
pub const CW_BIT_GRAVITY: c_ulong = 1 << 4;
pub const CW_OVERRIDE: c_ulong = 1 << 9;
pub const CW_EVENT_MASK: c_ulong = 1 << 11;
pub const CW_COLORMAP: c_ulong = 1 << 13;

#[repr(C)]
pub struct XWindowAttributes {
    pub x: c_int,
    pub y: c_int,
    pub width: c_int,
    pub height: c_int,
    pub border_width: c_int,
    pub depth: c_int,
    pub visual: *mut Visual,
    pub root: Id,
    pub class: c_int,
    pub bit_gravity: c_int,
    pub win_gravity: c_int,
    pub backing_store: c_int,
    pub backing_planes: c_ulong,
    pub backing_pixel: c_ulong,
    pub save_under: c_int,
    pub colormap: Id,
    pub map_installed: c_int,
    pub map_state: c_int,
    pub all_event_masks: c_long,
    pub your_event_mask: c_long,
    pub do_not_propagate_mask: c_long,
    pub override_redirect: c_int,
    pub screen: *mut c_void,
}

#[repr(C)]
pub struct XVisualInfo {
    pub visual: *mut Visual,
    pub visualid: c_ulong,
    pub screen: c_int,
    pub depth: c_int,
    pub class: c_int,
    pub red_mask: c_ulong,
    pub green_mask: c_ulong,
    pub blue_mask: c_ulong,
    pub colormap_size: c_int,
    pub bits_per_rgb: c_int,
}

#[repr(C)]
pub struct XImage {
    pub width: c_int,
    pub height: c_int,
    pub xoffset: c_int,
    pub format: c_int,
    pub data: *mut c_char,
    pub byte_order: c_int,
    pub bitmap_unit: c_int,
    pub bitmap_bit_order: c_int,
    pub bitmap_pad: c_int,
    pub depth: c_int,
    pub bytes_per_line: c_int,
    pub bits_per_pixel: c_int,
    pub red_mask: c_ulong,
    pub green_mask: c_ulong,
    pub blue_mask: c_ulong,
    pub obdata: *mut c_void,
    funcs: [*mut c_void; 6],
}

#[repr(C)]
pub struct XShmSegmentInfo {
    pub shmseg: Id,
    pub shmid: c_int,
    pub shmaddr: *mut c_char,
    pub read_only: c_int,
}

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct XRectangle {
    pub x: c_short,
    pub y: c_short,
    pub width: c_ushort,
    pub height: c_ushort,
}

#[repr(C)]
#[derive(Default)]
pub struct XSizeHints {
    pub flags: c_long,
    pub x: c_int,
    pub y: c_int,
    pub width: c_int,
    pub height: c_int,
    pub min_width: c_int,
    pub min_height: c_int,
    pub max_width: c_int,
    pub max_height: c_int,
    pub width_inc: c_int,
    pub height_inc: c_int,
    pub min_aspect: [c_int; 2],
    pub max_aspect: [c_int; 2],
    pub base_width: c_int,
    pub base_height: c_int,
    pub win_gravity: c_int,
}

#[repr(C)]
pub struct XClassHint {
    pub name: *const c_char,
    pub class: *const c_char,
}

#[repr(C)]
pub struct XRRMonitorInfo {
    pub name: Atom,
    pub primary: c_int,
    pub automatic: c_int,
    pub noutput: c_int,
    pub x: c_int,
    pub y: c_int,
    pub width: c_int,
    pub height: c_int,
    pub mwidth: c_int,
    pub mheight: c_int,
    pub outputs: *mut Id,
}

#[repr(C)]
pub struct XRRModeInfo {
    pub id: Id,
    pub width: c_uint,
    pub height: c_uint,
    pub dot_clock: c_ulong,
    pub h_sync_start: c_uint,
    pub h_sync_end: c_uint,
    pub h_total: c_uint,
    pub h_skew: c_uint,
    pub v_sync_start: c_uint,
    pub v_sync_end: c_uint,
    pub v_total: c_uint,
    pub name: *mut c_char,
    pub name_length: c_uint,
    pub flags: c_ulong,
}

#[repr(C)]
pub struct XRRScreenResources {
    pub timestamp: c_ulong,
    pub config_timestamp: c_ulong,
    pub ncrtc: c_int,
    pub crtcs: *mut Id,
    pub noutput: c_int,
    pub outputs: *mut Id,
    pub nmode: c_int,
    pub modes: *mut XRRModeInfo,
}

#[repr(C)]
pub struct XRRCrtcInfo {
    pub timestamp: c_ulong,
    pub x: c_int,
    pub y: c_int,
    pub width: c_uint,
    pub height: c_uint,
    pub mode: Id,
    pub rotation: c_ushort,
    pub noutput: c_int,
    pub outputs: *mut Id,
    pub rotations: c_ushort,
    pub npossible: c_int,
    pub possible: *mut Id,
}

pub const KEY_PRESS: c_int = 2;
pub const BUTTON_PRESS: c_int = 4;
pub const BUTTON_RELEASE: c_int = 5;
pub const MOTION: c_int = 6;
pub const ENTER: c_int = 7;
pub const LEAVE: c_int = 8;
pub const FOCUS_IN: c_int = 9;
pub const FOCUS_OUT: c_int = 10;
pub const EXPOSE: c_int = 12;
pub const UNMAP: c_int = 18;
pub const MAP: c_int = 19;
pub const CONFIGURE: c_int = 22;
pub const PROPERTY: c_int = 28;
pub const CLIENT_MESSAGE: c_int = 33;

pub const MASK_KEYS: c_long = 1;
pub const MASK_BUTTONS: c_long = 1 << 2 | 1 << 3;
pub const MASK_CROSSING: c_long = 1 << 4 | 1 << 5;
pub const MASK_MOTION: c_long = 1 << 6;
pub const MASK_EXPOSURE: c_long = 1 << 15;
pub const MASK_STRUCTURE: c_long = 1 << 17;
pub const MASK_SUBSTRUCTURE: c_long = 1 << 19 | 1 << 20;
pub const MASK_FOCUS: c_long = 1 << 21;
pub const MASK_PROPERTY: c_long = 1 << 22;

pub const SHIFT: c_uint = 1;
pub const LOCK: c_uint = 2;
pub const CONTROL: c_uint = 4;
pub const NUM_LOCK: c_uint = 16;
pub const BUTTON1: c_uint = 256;

pub type ErrorHandler = unsafe extern "C" fn(*mut Display, *mut c_void) -> c_int;

#[link(name = "X11")]
extern "C" {
    pub fn XInitThreads() -> c_int;
    pub fn XOpenDisplay(name: *const c_char) -> *mut Display;
    pub fn XSetErrorHandler(h: Option<ErrorHandler>) -> Option<ErrorHandler>;
    pub fn XConnectionNumber(d: *mut Display) -> c_int;
    pub fn XDefaultScreen(d: *mut Display) -> c_int;
    pub fn XDefaultRootWindow(d: *mut Display) -> Id;
    pub fn XDefaultVisual(d: *mut Display, s: c_int) -> *mut Visual;
    pub fn XDefaultDepth(d: *mut Display, s: c_int) -> c_int;
    pub fn XDisplayWidth(d: *mut Display, s: c_int) -> c_int;
    pub fn XDisplayHeight(d: *mut Display, s: c_int) -> c_int;
    pub fn XInternAtom(d: *mut Display, name: *const c_char, only: c_int) -> Atom;
    pub fn XMatchVisualInfo(d: *mut Display, s: c_int, depth: c_int, class: c_int, out: *mut XVisualInfo) -> c_int;
    pub fn XCreateColormap(d: *mut Display, w: Id, v: *mut Visual, alloc: c_int) -> Id;
    pub fn XCreateWindow(
        d: *mut Display, parent: Id, x: c_int, y: c_int, w: c_uint, h: c_uint, border: c_uint, depth: c_int, class: c_uint,
        visual: *mut Visual, mask: c_ulong, attrs: *mut XSetWindowAttributes,
    ) -> Id;
    pub fn XDestroyWindow(d: *mut Display, w: Id) -> c_int;
    pub fn XMapRaised(d: *mut Display, w: Id) -> c_int;
    pub fn XUnmapWindow(d: *mut Display, w: Id) -> c_int;
    pub fn XRaiseWindow(d: *mut Display, w: Id) -> c_int;
    pub fn XIconifyWindow(d: *mut Display, w: Id, s: c_int) -> c_int;
    pub fn XWithdrawWindow(d: *mut Display, w: Id, s: c_int) -> c_int;
    pub fn XMoveResizeWindow(d: *mut Display, w: Id, x: c_int, y: c_int, ww: c_uint, h: c_uint) -> c_int;
    pub fn XSelectInput(d: *mut Display, w: Id, mask: c_long) -> c_int;
    pub fn XPending(d: *mut Display) -> c_int;
    pub fn XNextEvent(d: *mut Display, e: *mut XEvent) -> c_int;
    pub fn XSendEvent(d: *mut Display, w: Id, propagate: c_int, mask: c_long, e: *mut XEvent) -> c_int;
    pub fn XFlush(d: *mut Display) -> c_int;
    pub fn XSync(d: *mut Display, discard: c_int) -> c_int;
    pub fn XFree(p: *mut c_void) -> c_int;
    pub fn XQueryPointer(
        d: *mut Display, w: Id, root: *mut Id, child: *mut Id, rx: *mut c_int, ry: *mut c_int, x: *mut c_int, y: *mut c_int, mask: *mut c_uint,
    ) -> c_int;
    pub fn XTranslateCoordinates(d: *mut Display, from: Id, to: Id, x: c_int, y: c_int, ox: *mut c_int, oy: *mut c_int, child: *mut Id) -> c_int;
    pub fn XQueryTree(d: *mut Display, w: Id, root: *mut Id, parent: *mut Id, kids: *mut *mut Id, n: *mut c_uint) -> c_int;
    pub fn XGetWindowAttributes(d: *mut Display, w: Id, a: *mut XWindowAttributes) -> c_int;
    pub fn XGetWindowProperty(
        d: *mut Display, w: Id, prop: Atom, offset: c_long, len: c_long, delete: c_int, kind: Atom, kind_out: *mut Atom,
        format: *mut c_int, n: *mut c_ulong, left: *mut c_ulong, data: *mut *mut c_uchar,
    ) -> c_int;
    pub fn XChangeProperty(d: *mut Display, w: Id, prop: Atom, kind: Atom, format: c_int, mode: c_int, data: *const c_uchar, n: c_int) -> c_int;
    pub fn XDeleteProperty(d: *mut Display, w: Id, prop: Atom) -> c_int;
    pub fn XResetScreenSaver(d: *mut Display) -> c_int;
    pub fn XGetSelectionOwner(d: *mut Display, sel: Atom) -> Id;
    pub fn XSetWMNormalHints(d: *mut Display, w: Id, h: *mut XSizeHints);
    pub fn XSetClassHint(d: *mut Display, w: Id, h: *mut XClassHint) -> c_int;
    pub fn XStoreName(d: *mut Display, w: Id, name: *const c_char) -> c_int;
    pub fn XCreateGC(d: *mut Display, w: Id, mask: c_ulong, values: *mut c_void) -> GC;
    pub fn XFreeGC(d: *mut Display, gc: GC) -> c_int;
    pub fn XCreateFontCursor(d: *mut Display, shape: c_uint) -> Id;
    pub fn XDefineCursor(d: *mut Display, w: Id, c: Id) -> c_int;
    pub fn XGrabPointer(d: *mut Display, w: Id, owner: c_int, mask: c_uint, pm: c_int, km: c_int, confine: Id, cursor: Id, time: c_ulong) -> c_int;
    pub fn XUngrabPointer(d: *mut Display, time: c_ulong) -> c_int;
    pub fn XGrabKeyboard(d: *mut Display, w: Id, owner: c_int, pm: c_int, km: c_int, time: c_ulong) -> c_int;
    pub fn XUngrabKeyboard(d: *mut Display, time: c_ulong) -> c_int;
    pub fn XGrabKey(d: *mut Display, key: c_int, mods: c_uint, w: Id, owner: c_int, pm: c_int, km: c_int) -> c_int;
    pub fn XUngrabKey(d: *mut Display, key: c_int, mods: c_uint, w: Id) -> c_int;
    pub fn XKeysymToKeycode(d: *mut Display, sym: c_ulong) -> c_uchar;
    pub fn XLookupKeysym(e: *mut XInputEvent, index: c_int) -> c_ulong;
    pub fn XCreateImage(
        d: *mut Display, v: *mut Visual, depth: c_uint, format: c_int, offset: c_int, data: *mut c_char, w: c_uint, h: c_uint, pad: c_int, line: c_int,
    ) -> *mut XImage;
    pub fn XPutImage(d: *mut Display, w: Id, gc: GC, i: *mut XImage, sx: c_int, sy: c_int, x: c_int, y: c_int, ww: c_uint, h: c_uint) -> c_int;
}

#[link(name = "Xext")]
extern "C" {
    pub fn XShmQueryExtension(d: *mut Display) -> c_int;
    pub fn XShmCreateImage(
        d: *mut Display, v: *mut Visual, depth: c_uint, format: c_int, data: *mut c_char, info: *mut XShmSegmentInfo, w: c_uint, h: c_uint,
    ) -> *mut XImage;
    pub fn XShmAttach(d: *mut Display, info: *mut XShmSegmentInfo) -> c_int;
    pub fn XShmDetach(d: *mut Display, info: *mut XShmSegmentInfo) -> c_int;
    pub fn XShmPutImage(
        d: *mut Display, w: Id, gc: GC, i: *mut XImage, sx: c_int, sy: c_int, x: c_int, y: c_int, ww: c_uint, h: c_uint, event: c_int,
    ) -> c_int;
    pub fn XShapeCombineRectangles(d: *mut Display, w: Id, kind: c_int, x: c_int, y: c_int, r: *const XRectangle, n: c_int, op: c_int, order: c_int);
    pub fn XShapeCombineMask(d: *mut Display, w: Id, kind: c_int, x: c_int, y: c_int, mask: Id, op: c_int);
}

#[link(name = "Xrandr")]
extern "C" {
    pub fn XRRQueryExtension(d: *mut Display, event: *mut c_int, error: *mut c_int) -> c_int;
    pub fn XRRSelectInput(d: *mut Display, w: Id, mask: c_int);
    pub fn XRRGetMonitors(d: *mut Display, w: Id, active: c_int, n: *mut c_int) -> *mut XRRMonitorInfo;
    pub fn XRRFreeMonitors(m: *mut XRRMonitorInfo);
    pub fn XRRGetScreenResourcesCurrent(d: *mut Display, w: Id) -> *mut XRRScreenResources;
    pub fn XRRFreeScreenResources(r: *mut XRRScreenResources);
    pub fn XRRGetCrtcInfo(d: *mut Display, r: *mut XRRScreenResources, id: Id) -> *mut XRRCrtcInfo;
    pub fn XRRFreeCrtcInfo(c: *mut XRRCrtcInfo);
}
