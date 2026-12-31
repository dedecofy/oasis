#[cfg(windows)]
mod win32;
#[cfg(windows)]
pub use win32::*;

#[cfg(target_os = "linux")]
#[path = "../linux/x11.rs"]
mod x11;
#[cfg(target_os = "linux")]
pub use x11::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Win(pub isize);

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

#[derive(Clone, Copy, Debug)]
pub struct Mon {
    pub full: Rect,
    pub work: Rect,
    pub dpi: f32,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Key {
    Esc,
    Left,
    Right,
    Enter,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Event {
    LeftDown,
    LeftUp,
    Move,
    RightUp,
    Leave,
    Wheel(f32),
    CaptureLost,
    Key(Key),
    Size,
    SizeDone,
    DpiChanged,
    Paint,
    Close,
    HotIsland,
    HotLock,
    ShowApp,
    ShowTour,
    Quit,
    TrayClick,
    #[cfg_attr(target_os = "linux", allow(dead_code))]
    TrayMenu,
    #[cfg(target_os = "linux")]
    TrayPick(usize),
    #[cfg_attr(target_os = "linux", allow(dead_code))]
    TrayLost,
    Display,
    Data,
    Media,
    Tools,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Wake {
    Data,
    Media,
    Tools,
}

pub enum Item<'a> {
    Pick { id: usize, text: &'a str, on: bool },
    Sub { text: &'a str, items: Vec<Item<'a>> },
    Line,
}

pub fn pick(id: usize, text: &str, on: bool) -> Item<'_> {
    Item::Pick { id, text, on }
}

pub const fn os<'a>(windows: &'a str, linux: &'a str) -> &'a str {
    if cfg!(windows) {
        windows
    } else {
        linux
    }
}
