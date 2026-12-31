use std::ffi::{c_char, c_int, c_uint, c_void, CStr};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use super::c::cstr;

pub type Ptr = *mut c_void;
type SignalFn = unsafe extern "C" fn(Ptr, *const c_char, *const c_char, *const c_char, *const c_char, Ptr, Ptr);
pub type NameFn = unsafe extern "C" fn(Ptr, *const c_char, *const c_char, Ptr);
pub type GoneFn = unsafe extern "C" fn(Ptr, *const c_char, Ptr);

#[link(name = "glib-2.0")]
extern "C" {
    fn g_error_free(e: Ptr);
    fn g_variant_ref_sink(v: Ptr) -> Ptr;
    fn g_variant_unref(v: Ptr);
    fn g_variant_new_string(s: *const c_char) -> Ptr;
    fn g_variant_new_object_path(s: *const c_char) -> Ptr;
    fn g_variant_new_boolean(v: c_int) -> Ptr;
    fn g_variant_new_int32(v: i32) -> Ptr;
    fn g_variant_new_uint32(v: u32) -> Ptr;
    fn g_variant_new_uint64(v: u64) -> Ptr;
    fn g_variant_new_variant(v: Ptr) -> Ptr;
    fn g_variant_new_tuple(v: *const Ptr, n: usize) -> Ptr;
    fn g_variant_new_array(kind: *const c_char, v: *const Ptr, n: usize) -> Ptr;
    fn g_variant_new_dict_entry(k: Ptr, v: Ptr) -> Ptr;
    fn g_variant_new_fixed_array(kind: *const c_char, data: *const c_void, n: usize, size: usize) -> Ptr;
    fn g_variant_n_children(v: Ptr) -> usize;
    fn g_variant_get_child_value(v: Ptr, i: usize) -> Ptr;
    fn g_variant_get_variant(v: Ptr) -> Ptr;
    fn g_variant_get_string(v: Ptr, n: *mut usize) -> *const c_char;
    fn g_variant_get_type_string(v: Ptr) -> *const c_char;
    fn g_variant_get_boolean(v: Ptr) -> c_int;
    fn g_variant_get_int32(v: Ptr) -> i32;
    fn g_variant_get_uint32(v: Ptr) -> u32;
    fn g_variant_get_int64(v: Ptr) -> i64;
    fn g_variant_get_uint64(v: Ptr) -> u64;
    fn g_variant_get_double(v: Ptr) -> f64;
    pub fn g_main_context_new() -> Ptr;
    pub fn g_main_context_push_thread_default(c: Ptr);
    fn g_main_context_pop_thread_default(c: Ptr);
    pub fn g_main_context_iteration(c: Ptr, block: c_int) -> c_int;
    fn g_main_context_unref(c: Ptr);
    pub fn g_main_loop_new(c: Ptr, running: c_int) -> Ptr;
    pub fn g_main_loop_run(l: Ptr);
}

#[link(name = "gobject-2.0")]
extern "C" {
    fn g_object_unref(o: Ptr);
}

#[link(name = "gio-2.0")]
extern "C" {
    fn g_bus_get_sync(kind: c_int, cancel: Ptr, err: *mut Ptr) -> Ptr;
    fn g_dbus_connection_set_exit_on_close(c: Ptr, v: c_int);
    fn g_dbus_connection_get_unique_name(c: Ptr) -> *const c_char;
    fn g_dbus_connection_call_sync(
        c: Ptr, name: *const c_char, path: *const c_char, iface: *const c_char, method: *const c_char, args: Ptr, reply: *const c_char,
        flags: c_int, ms: c_int, cancel: Ptr, err: *mut Ptr,
    ) -> Ptr;
    fn g_dbus_connection_call_with_unix_fd_list_sync(
        c: Ptr, name: *const c_char, path: *const c_char, iface: *const c_char, method: *const c_char, args: Ptr, reply: *const c_char,
        flags: c_int, ms: c_int, fds: Ptr, out: *mut Ptr, cancel: Ptr, err: *mut Ptr,
    ) -> Ptr;
    fn g_unix_fd_list_get(l: Ptr, i: c_int, err: *mut Ptr) -> c_int;
    fn g_dbus_connection_emit_signal(
        c: Ptr, dest: *const c_char, path: *const c_char, iface: *const c_char, name: *const c_char, args: Ptr, err: *mut Ptr,
    ) -> c_int;
    fn g_dbus_connection_signal_subscribe(
        c: Ptr, sender: *const c_char, iface: *const c_char, member: *const c_char, path: *const c_char, arg0: *const c_char, flags: c_int,
        f: SignalFn, data: Ptr, free: Ptr,
    ) -> c_uint;
    fn g_dbus_connection_signal_unsubscribe(c: Ptr, id: c_uint);
    fn g_dbus_node_info_new_for_xml(xml: *const c_char, err: *mut Ptr) -> *mut NodeInfo;
    fn g_dbus_connection_register_object(c: Ptr, path: *const c_char, iface: Ptr, table: *const VTable, data: Ptr, free: Ptr, err: *mut Ptr) -> c_uint;
    fn g_dbus_method_invocation_return_value(i: Ptr, v: Ptr);
    fn g_bus_watch_name_on_connection(c: Ptr, name: *const c_char, flags: c_int, on: NameFn, off: GoneFn, data: Ptr, free: Ptr) -> c_uint;
}

#[repr(C)]
struct NodeInfo {
    refs: c_int,
    path: *mut c_char,
    interfaces: *mut Ptr,
}

pub type CallFn = unsafe extern "C" fn(Ptr, *const c_char, *const c_char, *const c_char, *const c_char, Ptr, Ptr, Ptr);
pub type GetFn = unsafe extern "C" fn(Ptr, *const c_char, *const c_char, *const c_char, *const c_char, *mut Ptr, Ptr) -> Ptr;

#[repr(C)]
pub struct VTable {
    pub call: CallFn,
    pub get: GetFn,
    pub set: Ptr,
    pub pad: [Ptr; 8],
}
unsafe impl Sync for VTable {}

pub struct Var(Ptr);

impl Drop for Var {
    fn drop(&mut self) {
        unsafe { g_variant_unref(self.0) }
    }
}

impl Clone for Var {
    fn clone(&self) -> Self {
        Var::sink(self.0)
    }
}

impl Var {
    fn sink(p: Ptr) -> Var {
        unsafe { Var(g_variant_ref_sink(p)) }
    }
    fn own(p: Ptr) -> Option<Var> {
        (!p.is_null()).then(|| Var(p))
    }
    pub fn borrow(p: Ptr) -> Var {
        Var::sink(p)
    }
    pub fn give(self) -> Ptr {
        let p = self.0;
        std::mem::forget(self);
        p
    }

    pub fn s(v: &str) -> Var {
        Var::sink(unsafe { g_variant_new_string(cstr(v).as_ptr()) })
    }
    pub fn o(v: &str) -> Var {
        Var::sink(unsafe { g_variant_new_object_path(cstr(v).as_ptr()) })
    }
    pub fn b(v: bool) -> Var {
        Var::sink(unsafe { g_variant_new_boolean(v as c_int) })
    }
    pub fn i(v: i32) -> Var {
        Var::sink(unsafe { g_variant_new_int32(v) })
    }
    pub fn u(v: u32) -> Var {
        Var::sink(unsafe { g_variant_new_uint32(v) })
    }
    pub fn t(v: u64) -> Var {
        Var::sink(unsafe { g_variant_new_uint64(v) })
    }
    pub fn v(v: Var) -> Var {
        Var::sink(unsafe { g_variant_new_variant(v.0) })
    }
    pub fn tuple(v: &[Var]) -> Var {
        let p: Vec<Ptr> = v.iter().map(|v| v.0).collect();
        Var::sink(unsafe { g_variant_new_tuple(p.as_ptr(), p.len()) })
    }
    pub fn list(kind: &str, v: &[Var]) -> Var {
        let p: Vec<Ptr> = v.iter().map(|v| v.0).collect();
        Var::sink(unsafe { g_variant_new_array(cstr(kind).as_ptr(), p.as_ptr(), p.len()) })
    }
    pub fn dict(v: Vec<(&str, Var)>) -> Var {
        let items: Vec<Var> = v
            .into_iter()
            .map(|(k, v)| {
                let (k, v) = (Var::s(k), Var::v(v));
                Var::sink(unsafe { g_variant_new_dict_entry(k.0, v.0) })
            })
            .collect();
        Var::list("{sv}", &items)
    }
    pub fn bytes(v: &[u8]) -> Var {
        Var::sink(unsafe { g_variant_new_fixed_array(c"y".as_ptr(), v.as_ptr() as *const c_void, v.len(), 1) })
    }

    pub fn kind(&self) -> &str {
        unsafe { CStr::from_ptr(g_variant_get_type_string(self.0)) }.to_str().unwrap_or("")
    }
    pub fn len(&self) -> usize {
        if self.kind().starts_with(['a', '(', '{', 'v']) {
            unsafe { g_variant_n_children(self.0) }
        } else {
            0
        }
    }
    pub fn at(&self, i: usize) -> Option<Var> {
        let v = (i < self.len()).then(|| Var(unsafe { g_variant_get_child_value(self.0, i) }))?;
        Some(v.open())
    }
    fn open(self) -> Var {
        if self.kind() == "v" {
            Var(unsafe { g_variant_get_variant(self.0) }).open()
        } else {
            self
        }
    }
    pub fn items(&self) -> impl Iterator<Item = Var> + '_ {
        (0..self.len()).filter_map(|i| self.at(i))
    }
    pub fn field(&self, key: &str) -> Option<Var> {
        self.items().find(|e| e.at(0).and_then(|k| k.text()).as_deref() == Some(key)).and_then(|e| e.at(1))
    }
    pub fn text(&self) -> Option<String> {
        matches!(self.kind(), "s" | "o" | "g")
            .then(|| unsafe { CStr::from_ptr(g_variant_get_string(self.0, std::ptr::null_mut())) }.to_string_lossy().into_owned())
    }
    pub fn number(&self) -> Option<f64> {
        unsafe {
            Some(match self.kind() {
                "b" => g_variant_get_boolean(self.0) as f64,
                "i" => g_variant_get_int32(self.0) as f64,
                "u" => g_variant_get_uint32(self.0) as f64,
                "x" => g_variant_get_int64(self.0) as f64,
                "t" => g_variant_get_uint64(self.0) as f64,
                "d" => g_variant_get_double(self.0),
                _ => return None,
            })
        }
    }
}

#[derive(Clone, Copy)]
pub struct Bus(Ptr);
unsafe impl Send for Bus {}
unsafe impl Sync for Bus {}

fn open(kind: c_int) -> Option<Bus> {
    unsafe {
        let mut err = std::ptr::null_mut();
        let c = g_bus_get_sync(kind, std::ptr::null_mut(), &mut err);
        forget(err);
        if c.is_null() {
            return None;
        }
        g_dbus_connection_set_exit_on_close(c, 0);
        Some(Bus(c))
    }
}

pub fn session() -> Option<Bus> {
    open(2)
}

pub fn system() -> Option<Bus> {
    open(1)
}

unsafe fn forget(err: Ptr) {
    if !err.is_null() {
        g_error_free(err);
    }
}

impl Bus {
    pub fn call(&self, name: &str, path: &str, iface: &str, method: &str, args: &[Var], ms: i32) -> Option<Var> {
        let args = Var::tuple(args);
        unsafe {
            let mut err = std::ptr::null_mut();
            let (n, p, i, m) = (cstr(name), cstr(path), cstr(iface), cstr(method));
            let none = std::ptr::null_mut();
            let r = g_dbus_connection_call_sync(self.0, n.as_ptr(), p.as_ptr(), i.as_ptr(), m.as_ptr(), args.0, std::ptr::null(), 0, ms, none, &mut err);
            forget(err);
            Var::own(r)
        }
    }

    pub fn get(&self, name: &str, path: &str, iface: &str, prop: &str) -> Option<Var> {
        self.call(name, path, "org.freedesktop.DBus.Properties", "Get", &[Var::s(iface), Var::s(prop)], 1500)?.at(0)
    }

    pub fn set(&self, name: &str, path: &str, iface: &str, prop: &str, v: Var) -> bool {
        self.call(name, path, "org.freedesktop.DBus.Properties", "Set", &[Var::s(iface), Var::s(prop), Var::v(v)], 5000).is_some()
    }

    pub fn emit(&self, path: &str, iface: &str, name: &str, args: &[Var]) {
        let args = Var::tuple(args);
        unsafe {
            let mut err = std::ptr::null_mut();
            g_dbus_connection_emit_signal(self.0, std::ptr::null(), cstr(path).as_ptr(), cstr(iface).as_ptr(), cstr(name).as_ptr(), args.0, &mut err);
            forget(err);
        }
    }

    pub fn publish(&self, path: &str, xml: &str, table: &'static VTable) -> bool {
        unsafe {
            let mut err = std::ptr::null_mut();
            let node = g_dbus_node_info_new_for_xml(cstr(xml).as_ptr(), &mut err);
            forget(err);
            if node.is_null() {
                return false;
            }
            let mut err = std::ptr::null_mut();
            let none = std::ptr::null_mut();
            let id = g_dbus_connection_register_object(self.0, cstr(path).as_ptr(), *(*node).interfaces, table, none, none, &mut err);
            forget(err);
            id != 0
        }
    }

    pub fn watch(&self, name: &str, on: NameFn, off: GoneFn) {
        let none = std::ptr::null_mut();
        unsafe { g_bus_watch_name_on_connection(self.0, cstr(name).as_ptr(), 0, on, off, none, none) };
    }

    pub fn listen(&self, iface: &str, signal: &str, path: &str, f: SignalFn, data: Ptr) -> u32 {
        let none = std::ptr::null_mut();
        unsafe {
            g_dbus_connection_signal_subscribe(
                self.0, std::ptr::null(), cstr(iface).as_ptr(), cstr(signal).as_ptr(), cstr(path).as_ptr(), std::ptr::null(), 0, f, data, none,
            )
        }
    }

    fn unique(&self) -> String {
        unsafe {
            let p = g_dbus_connection_get_unique_name(self.0);
            if p.is_null() { String::new() } else { CStr::from_ptr(p).to_string_lossy().into_owned() }
        }
    }
}

pub fn reply(invocation: Ptr, v: &[Var]) {
    unsafe { g_dbus_method_invocation_return_value(invocation, Var::tuple(v).0) }
}

pub unsafe fn name_of(p: *const c_char) -> &'static str {
    if p.is_null() { "" } else { CStr::from_ptr(p).to_str().unwrap_or("") }
}

const PORTAL: &str = "org.freedesktop.portal.Desktop";
const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";

unsafe extern "C" fn answered(_: Ptr, _: *const c_char, _: *const c_char, _: *const c_char, _: *const c_char, args: Ptr, data: Ptr) {
    *(data as *mut Option<Var>) = Some(Var::borrow(args));
}

pub fn portal(iface: &str, method: &str, first: &[Var], options: Vec<(&str, Var)>) -> Option<Var> {
    let bus = session()?;
    unsafe {
        let context = g_main_context_new();
        g_main_context_push_thread_default(context);
        let token = format!("oasis{}", std::process::id());
        let me = bus.unique().trim_start_matches(':').replace('.', "_");
        let path = format!("{PORTAL_PATH}/request/{me}/{token}");
        let mut answer: Option<Var> = None;
        let slot = &mut answer as *mut Option<Var>;
        let id = bus.listen("org.freedesktop.portal.Request", "Response", &path, answered, slot as Ptr);
        let mut options = options;
        options.push(("handle_token", Var::s(&token)));
        let mut args = first.to_vec();
        args.push(Var::dict(options));
        let started = Instant::now();
        if bus.call(PORTAL, PORTAL_PATH, iface, method, &args, 20_000).is_some() {
            while (*slot).is_none() && started.elapsed() < Duration::from_secs(600) {
                if g_main_context_iteration(context, 0) == 0 {
                    std::thread::sleep(Duration::from_millis(40));
                }
            }
        }
        g_dbus_connection_signal_unsubscribe(bus.0, id);
        while g_main_context_iteration(context, 0) != 0 {}
        g_main_context_pop_thread_default(context);
        g_main_context_unref(context);
        let v = (*slot).take()?;
        if v.at(0)?.number()? == 0.0 { v.at(1) } else { None }
    }
}

pub fn has_portal() -> bool {
    session().and_then(|b| b.get(PORTAL, PORTAL_PATH, "org.freedesktop.portal.FileChooser", "version")).is_some()
}

pub fn portal_setting(space: &str, key: &str) -> Option<f64> {
    session()?.call(PORTAL, PORTAL_PATH, "org.freedesktop.portal.Settings", "Read", &[Var::s(space), Var::s(key)], 4000)?.at(0)?.number()
}

enum Held {
    Cookie(&'static str, &'static str, &'static str, &'static str, u32),
    File(#[allow(dead_code)] std::os::fd::OwnedFd),
}

static HELD: Mutex<Vec<Held>> = Mutex::new(Vec::new());

pub fn inhibit(on: bool) {
    let mut held = HELD.lock().unwrap();
    for h in held.drain(..) {
        if let Held::Cookie(name, path, iface, method, n) = h {
            session().and_then(|b| b.call(name, path, iface, method, &[Var::u(n)], 1500));
        }
    }
    if !on {
        return;
    }
    let (app, why) = (Var::s("Oásis"), Var::s("Não suspender"));
    if let Some(b) = session() {
        const GNOME: (&str, &str) = ("org.gnome.SessionManager", "/org/gnome/SessionManager");
        const SAVER: (&str, &str) = ("org.freedesktop.ScreenSaver", "/org/freedesktop/ScreenSaver");
        let number = |v: Option<Var>| v.and_then(|v| v.at(0)).and_then(|v| v.number()).map(|n| n as u32);
        let gnome = b.call(GNOME.0, GNOME.1, GNOME.0, "Inhibit", &[app.clone(), Var::u(0), why.clone(), Var::u(12)], 1500);
        if let Some(n) = number(gnome) {
            held.push(Held::Cookie(GNOME.0, GNOME.1, GNOME.0, "Uninhibit", n));
        } else if let Some(n) = number(b.call(SAVER.0, SAVER.1, SAVER.0, "Inhibit", &[app.clone(), why.clone()], 1500)) {
            held.push(Held::Cookie(SAVER.0, SAVER.1, SAVER.0, "UnInhibit", n));
        }
    }
    if let Some(b) = system() {
        use std::os::fd::FromRawFd;
        let args = Var::tuple(&[Var::s("idle:sleep"), app, why, Var::s("block")]);
        unsafe {
            let (mut err, mut fds) = (std::ptr::null_mut(), std::ptr::null_mut());
            let none = std::ptr::null_mut();
            let r = g_dbus_connection_call_with_unix_fd_list_sync(
                b.0,
                c"org.freedesktop.login1".as_ptr(),
                c"/org/freedesktop/login1".as_ptr(),
                c"org.freedesktop.login1.Manager".as_ptr(),
                c"Inhibit".as_ptr(),
                args.0,
                std::ptr::null(),
                0,
                1500,
                none,
                &mut fds,
                none,
                &mut err,
            );
            forget(err);
            if let Some(_answer) = Var::own(r) {
                if !fds.is_null() {
                    let fd = g_unix_fd_list_get(fds, 0, std::ptr::null_mut());
                    if fd >= 0 {
                        held.push(Held::File(std::os::fd::OwnedFd::from_raw_fd(fd)));
                    }
                }
            }
            if !fds.is_null() {
                g_object_unref(fds);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_come_back_as_sent() {
        let v = Var::tuple(&[Var::s("olá"), Var::i(-3), Var::dict(vec![("a", Var::u(7)), ("b", Var::b(true))])]);
        assert_eq!(v.kind(), "(sia{sv})");
        assert_eq!(v.at(0).unwrap().text().as_deref(), Some("olá"));
        assert_eq!(v.at(1).unwrap().number(), Some(-3.0));
        let d = v.at(2).unwrap();
        assert_eq!(d.field("a").unwrap().number(), Some(7.0));
        assert_eq!(d.field("b").unwrap().number(), Some(1.0));
        assert!(d.field("c").is_none() && v.at(9).is_none());
        assert_eq!(Var::bytes(&[1, 2, 3]).len(), 3);
        assert_eq!(Var::list("s", &[]).len(), 0);
    }
}
