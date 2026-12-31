use std::ffi::c_char;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU8, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};

use super::bus::{self, name_of, Bus, Ptr, VTable, Var};
use super::text;
use crate::plat::{deliver, Event};

const ITEM: &str = "/StatusNotifierItem";
const MENU: &str = "/MenuBar";
const WATCHER: &str = "org.kde.StatusNotifierWatcher";
const MENU_IFACE: &str = "com.canonical.dbusmenu";

static WORKING: AtomicBool = AtomicBool::new(false);
static ISLAND: AtomicBool = AtomicBool::new(true);
static LOCKED: AtomicBool = AtomicBool::new(false);
static REVISION: AtomicU32 = AtomicU32::new(1);
static SHADE: AtomicU8 = AtomicU8::new(0);
static ICON: OnceLock<(i32, Vec<u8>)> = OnceLock::new();
static BUS: Mutex<Option<Bus>> = Mutex::new(None);

const ITEM_XML: &str = r#"<node><interface name="org.kde.StatusNotifierItem">
<property name="Category" type="s" access="read"/><property name="Id" type="s" access="read"/>
<property name="Title" type="s" access="read"/><property name="Status" type="s" access="read"/>
<property name="WindowId" type="i" access="read"/><property name="IconName" type="s" access="read"/>
<property name="IconPixmap" type="a(iiay)" access="read"/><property name="OverlayIconName" type="s" access="read"/>
<property name="AttentionIconName" type="s" access="read"/><property name="ToolTip" type="(sa(iiay)ss)" access="read"/>
<property name="ItemIsMenu" type="b" access="read"/><property name="Menu" type="o" access="read"/>
<method name="Activate"><arg type="i" direction="in"/><arg type="i" direction="in"/></method>
<method name="SecondaryActivate"><arg type="i" direction="in"/><arg type="i" direction="in"/></method>
<method name="ContextMenu"><arg type="i" direction="in"/><arg type="i" direction="in"/></method>
<method name="Scroll"><arg type="i" direction="in"/><arg type="s" direction="in"/></method>
<signal name="NewIcon"/><signal name="NewStatus"><arg type="s"/></signal>
</interface></node>"#;

const MENU_XML: &str = r#"<node><interface name="com.canonical.dbusmenu">
<property name="Version" type="u" access="read"/><property name="TextDirection" type="s" access="read"/>
<property name="Status" type="s" access="read"/><property name="IconThemePath" type="as" access="read"/>
<method name="GetLayout"><arg type="i" direction="in"/><arg type="i" direction="in"/><arg type="as" direction="in"/>
<arg type="u" direction="out"/><arg type="(ia{sv}av)" direction="out"/></method>
<method name="GetGroupProperties"><arg type="ai" direction="in"/><arg type="as" direction="in"/><arg type="a(ia{sv})" direction="out"/></method>
<method name="GetProperty"><arg type="i" direction="in"/><arg type="s" direction="in"/><arg type="v" direction="out"/></method>
<method name="Event"><arg type="i" direction="in"/><arg type="s" direction="in"/><arg type="v" direction="in"/><arg type="u" direction="in"/></method>
<method name="EventGroup"><arg type="a(isvu)" direction="in"/><arg type="ai" direction="out"/></method>
<method name="AboutToShow"><arg type="i" direction="in"/><arg type="b" direction="out"/></method>
<method name="AboutToShowGroup"><arg type="ai" direction="in"/><arg type="ai" direction="out"/><arg type="ai" direction="out"/></method>
<signal name="LayoutUpdated"><arg type="u"/><arg type="i"/></signal>
<signal name="ItemsPropertiesUpdated"><arg type="a(ia{sv})"/><arg type="a(ias)"/></signal>
</interface></node>"#;

const ROWS: [(i32, &str); 6] = [
    (1, "Abrir o Oásis"),
    (2, "Mostrar ilha"),
    (3, "Cliques atravessam a ilha"),
    (4, "Liberar memória"),
    (5, ""),
    (9, "Sair"),
];

fn row(id: i32) -> Var {
    let name = ROWS.iter().find(|r| r.0 == id).map_or("", |r| r.1);
    if name.is_empty() {
        return Var::dict(vec![("type", Var::s("separator"))]);
    }
    let mut v = vec![("label", Var::s(name)), ("enabled", Var::b(true)), ("visible", Var::b(true))];
    let on = match id {
        2 => Some(ISLAND.load(Relaxed)),
        3 => Some(LOCKED.load(Relaxed)),
        _ => None,
    };
    if let Some(on) = on {
        v.push(("toggle-type", Var::s("checkmark")));
        v.push(("toggle-state", Var::i(on as i32)));
    }
    Var::dict(v)
}

fn layout(id: i32) -> Var {
    let kids: Vec<Var> = if id == 0 {
        ROWS.iter().map(|r| Var::v(Var::tuple(&[Var::i(r.0), row(r.0), Var::list("v", &[])]))).collect()
    } else {
        Vec::new()
    };
    let own = if id == 0 { Var::dict(vec![("children-display", Var::s("submenu"))]) } else { row(id) };
    Var::tuple(&[Var::i(id), own, Var::list("v", &kids)])
}

fn pressed(id: i32, what: &str) {
    if what == "clicked" && id > 0 {
        deliver(Event::TrayPick(id as usize));
    }
}

unsafe extern "C" fn on_call(_: Ptr, _: *const c_char, _: *const c_char, _: *const c_char, method: *const c_char, args: Ptr, call: Ptr, _: Ptr) {
    let args = Var::borrow(args);
    let int = |i: usize| args.at(i).and_then(|v| v.number()).unwrap_or(0.0) as i32;
    let ids = || args.at(0).map(|l| l.items().filter_map(|v| v.number()).map(|n| n as i32).collect::<Vec<_>>()).unwrap_or_default();
    match name_of(method) {
        "Activate" | "SecondaryActivate" => {
            deliver(Event::TrayClick);
            bus::reply(call, &[]);
        }
        "GetLayout" => bus::reply(call, &[Var::u(REVISION.load(Relaxed)), layout(int(0))]),
        "GetGroupProperties" => {
            let mut ids = ids();
            if ids.is_empty() {
                ids = ROWS.iter().map(|r| r.0).collect();
            }
            let list: Vec<Var> = ids.iter().map(|&i| Var::tuple(&[Var::i(i), row(i)])).collect();
            bus::reply(call, &[Var::list("(ia{sv})", &list)]);
        }
        "GetProperty" => {
            let key = args.at(1).and_then(|k| k.text()).unwrap_or_default();
            bus::reply(call, &[Var::v(row(int(0)).field(&key).unwrap_or_else(|| Var::s("")))]);
        }
        "Event" => {
            pressed(int(0), &args.at(1).and_then(|v| v.text()).unwrap_or_default());
            bus::reply(call, &[]);
        }
        "EventGroup" => {
            for e in args.at(0).iter().flat_map(|l| l.items().collect::<Vec<_>>()) {
                let id = e.at(0).and_then(|v| v.number()).unwrap_or(0.0) as i32;
                pressed(id, &e.at(1).and_then(|v| v.text()).unwrap_or_default());
            }
            bus::reply(call, &[Var::list("i", &[])]);
        }
        "AboutToShow" => bus::reply(call, &[Var::b(false)]),
        "AboutToShowGroup" => bus::reply(call, &[Var::list("i", &[]), Var::list("i", &[])]),
        _ => bus::reply(call, &[]),
    }
}

unsafe extern "C" fn on_get(_: Ptr, _: *const c_char, _: *const c_char, _: *const c_char, prop: *const c_char, _: *mut Ptr, _: Ptr) -> Ptr {
    let pixmap = || {
        let list: Vec<Var> = ICON.get().map(|(n, px)| Var::tuple(&[Var::i(*n), Var::i(*n), Var::bytes(px)])).into_iter().collect();
        Var::list("(iiay)", &list)
    };
    let v = match name_of(prop) {
        "Category" => Var::s("ApplicationStatus"),
        "Id" => Var::s("oasis"),
        "Title" => Var::s("Oásis"),
        "WindowId" => Var::i(0),
        "IconPixmap" => pixmap(),
        "ToolTip" => Var::tuple(&[Var::s(""), Var::list("(iiay)", &[]), Var::s("Oásis"), Var::s("")]),
        "ItemIsMenu" => Var::b(false),
        "Menu" => Var::o(MENU),
        "Version" => Var::u(3),
        "TextDirection" => Var::s("ltr"),
        "IconThemePath" => Var::list("s", &[]),
        "Status" => Var::s("Active"),
        _ => Var::s(""),
    };
    v.give()
}

unsafe extern "C" fn on_get_menu(a: Ptr, b: *const c_char, c: *const c_char, d: *const c_char, prop: *const c_char, e: *mut Ptr, f: Ptr) -> Ptr {
    if name_of(prop) == "Status" {
        return Var::s("normal").give();
    }
    on_get(a, b, c, d, prop, e, f)
}

static ITEM_TABLE: VTable = VTable { call: on_call, get: on_get, set: std::ptr::null_mut(), pad: [std::ptr::null_mut(); 8] };
static MENU_TABLE: VTable = VTable { call: on_call, get: on_get_menu, set: std::ptr::null_mut(), pad: [std::ptr::null_mut(); 8] };

fn own_name() -> String {
    format!("org.kde.StatusNotifierItem-{}-1", std::process::id())
}

unsafe extern "C" fn appeared(_: Ptr, _: *const c_char, _: *const c_char, _: Ptr) {
    let Some(bus) = *BUS.lock().unwrap() else { return };
    let ok = bus.call(WATCHER, "/StatusNotifierWatcher", WATCHER, "RegisterStatusNotifierItem", &[Var::s(&own_name())], 3000).is_some();
    WORKING.store(ok, Relaxed);
}

unsafe extern "C" fn vanished(_: Ptr, _: *const c_char, _: Ptr) {
    WORKING.store(false, Relaxed);
}

fn read_shade() {
    let light = match bus::portal_setting("org.freedesktop.appearance", "color-scheme") {
        Some(v) if v == 1.0 => false,
        Some(v) if v == 2.0 => true,
        _ => !dark_theme(),
    };
    let new = if light { 2 } else { 1 };
    if SHADE.swap(new, Relaxed) != new {
        deliver(Event::Display);
    }
}

unsafe extern "C" fn setting_changed(_: Ptr, _: *const c_char, _: *const c_char, _: *const c_char, _: *const c_char, args: Ptr, _: Ptr) {
    if Var::borrow(args).at(1).and_then(|v| v.text()).as_deref() == Some("color-scheme") {
        read_shade();
    }
}

fn dark_theme() -> bool {
    let conf = super::xdg("XDG_CONFIG_HOME", ".config");
    let gtk = text(conf.join("gtk-3.0/settings.ini")).unwrap_or_default().to_lowercase();
    let kde = text(conf.join("kdeglobals")).unwrap_or_default().to_lowercase();
    let env = std::env::var("GTK_THEME").unwrap_or_default().to_lowercase();
    let value = |t: &str, key: &str| t.lines().find_map(|l| l.trim().strip_prefix(key).map(|v| v.trim_start_matches([' ', '=']).to_string()));
    env.contains("dark")
        || value(&gtk, "gtk-application-prefer-dark-theme").is_some_and(|v| v == "1" || v == "true")
        || value(&gtk, "gtk-theme-name").is_some_and(|v| v.contains("dark"))
        || value(&kde, "colorscheme").is_some_and(|v| v.contains("dark"))
        || (gtk.is_empty() && kde.is_empty())
}

pub fn light() -> bool {
    SHADE.load(Relaxed) == 2
}

pub fn working() -> bool {
    WORKING.load(Relaxed)
}

pub fn set_icon(size: i32, px: &[u32]) {
    let _ = ICON.set((size, px.iter().flat_map(|p| p.to_be_bytes()).collect()));
}

pub fn show(on: bool) {
    if !on {
        return;
    }
    static STARTED: AtomicBool = AtomicBool::new(false);
    if STARTED.swap(true, Relaxed) {
        return;
    }
    let body = || unsafe {
        let context = bus::g_main_context_new();
        bus::g_main_context_push_thread_default(context);
        let Some(bus) = bus::session() else {
            read_shade();
            return;
        };
        *BUS.lock().unwrap() = Some(bus);
        let object = |path, xml, table| bus.publish(path, xml, table);
        if object(ITEM, ITEM_XML, &ITEM_TABLE) && object(MENU, MENU_XML, &MENU_TABLE) {
            const DBUS: &str = "org.freedesktop.DBus";
            bus.call(DBUS, "/org/freedesktop/DBus", DBUS, "RequestName", &[Var::s(&own_name()), Var::u(4)], 3000);
            bus.watch(WATCHER, appeared, vanished);
        }
        let none = std::ptr::null_mut();
        bus.listen("org.freedesktop.portal.Settings", "SettingChanged", "/org/freedesktop/portal/desktop", setting_changed, none);
        read_shade();
        bus::g_main_loop_run(bus::g_main_loop_new(context, 0));
    };
    std::thread::Builder::new().name("bandeja".into()).stack_size(256 * 1024).spawn(body).ok();
}

pub fn state(island: bool, locked: bool) {
    let changed = ISLAND.swap(island, Relaxed) != island;
    if LOCKED.swap(locked, Relaxed) == locked && !changed {
        return;
    }
    let n = REVISION.fetch_add(1, Relaxed) + 1;
    if let Some(bus) = *BUS.lock().unwrap() {
        bus.emit(MENU, MENU_IFACE, "LayoutUpdated", &[Var::u(n), Var::i(0)]);
    }
}
