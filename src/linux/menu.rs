use std::time::{Duration, Instant};

use super::c;
use super::image::Image;
use super::wayland;
use super::xlib::*;
use crate::gfx::{Align, Gfx, Surface, R};
use crate::plat::{self, Event, Item, Win};
use crate::theme::{self, Color};

const ROW: f32 = 30.0;
const GAP: f32 = 9.0;
const PAD: f32 = 6.0;

struct Panel<'a> {
    items: &'a [Item<'a>],
    win: Id,
    at: (i32, i32, i32, i32),
    hover: Option<usize>,
    surf: Surface,
    image: Image,
}

struct Look {
    bg: Color,
    line: Color,
    text: Color,
    soft: Color,
    hover: Color,
}

fn label(item: &Item) -> (String, String) {
    let text = match item {
        Item::Pick { text, .. } | Item::Sub { text, .. } => *text,
        Item::Line => "",
    };
    let (a, b) = text.split_once('\t').unwrap_or((text, ""));
    (a.to_string(), b.to_string())
}

fn height(items: &[Item]) -> f32 {
    items.iter().map(|i| if matches!(i, Item::Line) { GAP } else { ROW }).sum::<f32>() + 2.0 * PAD
}

impl Panel<'_> {
    fn row(&self, x: i32, y: i32, s: f32) -> Option<usize> {
        let (px, py, w, h) = self.at;
        if x < px || y < py || x >= px + w || y >= py + h {
            return None;
        }
        let mut top = PAD;
        let at = (y - py) as f32 / s;
        for (i, item) in self.items.iter().enumerate() {
            let line = matches!(item, Item::Line);
            let next = top + if line { GAP } else { ROW };
            if at >= top && at < next {
                return (!line).then_some(i);
            }
            top = next;
        }
        None
    }

    fn top(&self, row: usize) -> f32 {
        PAD + self.items[..row].iter().map(|i| if matches!(i, Item::Line) { GAP } else { ROW }).sum::<f32>()
    }

    fn draw(&mut self, gfx: &Gfx, s: f32, look: &Look) {
        let (_, _, w, h) = self.at;
        let (lw, lh) = (w as f32 / s, h as f32 / s);
        let (items, hover) = (self.items, self.hover);
        self.surf.clear();
        self.surf.paint(gfx, s, (0.0, 0.0), |p| {
            let r = R::new(0.0, 0.0, lw, lh);
            p.rrect(r, 10.0, look.bg);
            p.stroke(r.inset(0.5), 9.5, 1.0, look.line);
            let mut y = PAD;
            for (i, item) in items.iter().enumerate() {
                if matches!(item, Item::Line) {
                    p.rrect(R::new(10.0, y + GAP / 2.0 - 0.5, lw - 20.0, 1.0), 0.0, look.line);
                    y += GAP;
                    continue;
                }
                let r = R::new(PAD, y, lw - 2.0 * PAD, ROW);
                if hover == Some(i) {
                    p.rrect(r, 6.0, look.hover);
                }
                let (name, keys) = label(item);
                p.text(&name, R::new(r.x + 28.0, r.y, r.w - 36.0, r.h), 12.5, 500, look.text, Align::Left);
                p.text(&keys, R::new(r.x + 28.0, r.y, r.w - 38.0, r.h), 11.5, 500, look.soft, Align::Right);
                match item {
                    Item::Pick { on: true, .. } => {
                        let (x, m) = (r.x + 10.0, r.cy());
                        p.path(&[(x, m), (x + 3.5, m + 3.5), (x + 10.0, m - 4.0)], false, None, Some((1.8, look.text)));
                    }
                    Item::Sub { .. } => {
                        let (x, m) = (r.right() - 13.0, r.cy());
                        p.path(&[(x, m - 4.0), (x + 4.0, m), (x, m + 4.0)], false, None, Some((1.6, look.soft)));
                    }
                    _ => {}
                }
                y += ROW;
            }
        });
        let stride = self.surf.w as usize;
        let src = self.surf.pixels();
        let px = self.image.pixels();
        for y in 0..h as usize {
            px[y * w as usize..][..w as usize].copy_from_slice(&src[y * stride..][..w as usize]);
        }
        self.image.put(self.win, (0, 0, w, h));
        self.image.busy = true;
    }
}

fn open<'a>(gfx: &Gfx, kit: &plat::Kit, items: &'a [Item<'a>], corner: (i32, i32), beside: Option<i32>, s: f32) -> Option<Panel<'a>> {
    let wide = items.iter().map(|i| {
        let (a, b) = label(i);
        let keys = if b.is_empty() { 0.0 } else { gfx.text_width(&b, 11.5, 500) + 26.0 };
        gfx.text_width(&a, 12.5, 500) + keys
    });
    let w = ((wide.fold(110.0, f32::max) + 62.0) * s) as i32;
    let h = (height(items) * s) as i32;
    let area = plat::monitor_at(corner.0, corner.1).work;
    let (mut x, mut y) = corner;
    if x + w > area.right {
        x = beside.map_or(area.right - w, |left| left - w);
    }
    if y + h > area.bottom {
        y = area.bottom - h;
    }
    let (x, y) = (x.max(area.left), y.max(area.top));
    unsafe {
        let mask = MASK_BUTTONS | MASK_MOTION | MASK_EXPOSURE | MASK_CROSSING;
        let win = kit.loose(x, y, w, h, mask, plat::menu_kind());
        if !kit.composited {
            let k = (4.0 * s) as i16;
            let (w, h) = (w as i16, h as i16);
            let r = |x: i16, y: i16, w: i16, h: i16| XRectangle { x, y, width: w as u16, height: h as u16 };
            let cut = [r(k, 0, w - 2 * k, h), r(0, k, w, h - 2 * k)];
            XShapeCombineRectangles(kit.d, win, 0, 0, 0, cut.as_ptr(), 2, 0, 0);
        }
        let image = Image::new(kit.d, win, kit.visual, kit.depth, w, h)?;
        let surf = Surface::new(gfx, w, h).ok()?;
        XMapRaised(kit.d, win);
        Some(Panel { items, win, at: (x, y, w, h), hover: None, surf, image })
    }
}

pub fn menu(gfx: &Gfx, _owner: Win, items: &[Item]) -> usize {
    let Some(kit) = plat::kit() else { return 0 };
    let (mx, my) = plat::cursor();
    let s = plat::monitor_at(mx, my).dpi;
    let light = plat::system_light();
    let look = if light {
        Look { bg: theme::hex(0xFAFAFB), line: theme::hex(0xDADADF), text: theme::hex(0x1C1C1E), soft: theme::hex(0x77777D), hover: theme::hex(0xE8E8ED) }
    } else {
        Look { bg: theme::hex(0x242428), line: theme::hex(0x3C3C42), text: theme::hex(0xF2F2F4), soft: theme::hex(0x98989F), hover: theme::hex(0x3A3A41) }
    };
    let Some(first) = open(gfx, &kit, items, (mx, my), None, s) else { return 0 };
    let mut panels = vec![first];
    panels[0].draw(gfx, s, &look);
    let d = kit.d;
    unsafe {
        XSync(d, 0);
        let mask = (MASK_BUTTONS | MASK_MOTION) as u32;
        XGrabPointer(d, panels[0].win, 1, mask, 1, 1, 0, 0, 0);
        XGrabKeyboard(d, panels[0].win, 1, 1, 1, 0);
    }
    let fd = unsafe { XConnectionNumber(d) };
    let opened = Instant::now();
    let mut outside: Option<Instant> = None;
    let mut picked = None;
    while picked.is_none() && !crate::quitting() {
        if unsafe { XPending(d) } == 0 {
            c::wait(&[fd], Duration::from_millis(200));
        }
        if wayland() && outside.is_some_and(|t| t.elapsed() > Duration::from_millis(1600)) {
            break;
        }
        while unsafe { XPending(d) } > 0 && picked.is_none() {
            let mut e = XEvent::default();
            unsafe { XNextEvent(d, &mut e) };
            let (kind, i) = unsafe { (e.kind, e.input) };
            match kind {
                MOTION | BUTTON_PRESS | BUTTON_RELEASE => {
                    let (x, y) = (i.x_root, i.y_root);
                    let hit = (0..panels.len()).rev().find_map(|p| panels[p].row(x, y, s).map(|r| (p, r)));
                    let over = panels.iter().any(|p| x >= p.at.0 && y >= p.at.1 && x < p.at.0 + p.at.2 && y < p.at.1 + p.at.3);
                    outside = if over { None } else { outside.or(Some(Instant::now())) };
                    if let Some((p, row)) = hit {
                        if panels[p].hover != Some(row) {
                            close(d, &mut panels, p + 1);
                            panels[p].hover = Some(row);
                            panels[p].draw(gfx, s, &look);
                            if let Item::Sub { items, .. } = &panels[p].items[row] {
                                let (px, py, pw, _) = panels[p].at;
                                let y = py + ((panels[p].top(row) - PAD) * s) as i32;
                                if let Some(mut sub) = open(gfx, &kit, items, (px + pw - 4, y), Some(px + 4), s) {
                                    sub.draw(gfx, s, &look);
                                    panels.push(sub);
                                }
                            }
                        }
                    }
                    if kind == BUTTON_RELEASE && matches!(i.detail, 1 | 3) && opened.elapsed() > Duration::from_millis(250) {
                        if let Some((p, row)) = hit {
                            if let Item::Pick { id, .. } = &panels[p].items[row] {
                                picked = Some(*id);
                            }
                        }
                    }
                    if kind == BUTTON_PRESS && !over {
                        picked = Some(0);
                    }
                }
                KEY_PRESS => {
                    let mut k = i;
                    match unsafe { XLookupKeysym(&mut k, 0) } {
                        0xff1b => picked = Some(0),
                        0xff0d | 0xff8d => {
                            let last = panels.last().and_then(|p| p.hover.map(|h| &p.items[h]));
                            if let Some(Item::Pick { id, .. }) = last {
                                picked = Some(*id);
                            }
                        }
                        key @ (0xff52 | 0xff54) => {
                            if let Some(p) = panels.last_mut() {
                                step(p, key == 0xff54);
                                p.draw(gfx, s, &look);
                            }
                        }
                        _ => {}
                    }
                }
                EXPOSE => match panels.iter().find(|p| p.win == i.window) {
                    Some(p) => p.image.put(p.win, (0, 0, p.at.2, p.at.3)),
                    None => plat::forward(&e),
                },
                _ if panels.iter().any(|p| p.win == i.window) => {}
                _ => plat::forward(&e),
            }
        }
    }
    unsafe {
        XUngrabPointer(d, 0);
        XUngrabKeyboard(d, 0);
    }
    close(d, &mut panels, 0);
    unsafe { XFlush(d) };
    plat::deliver(Event::Display);
    picked.unwrap_or(0)
}

fn step(p: &mut Panel, down: bool) {
    let n = p.items.len();
    let mut at = p.hover.unwrap_or(if down { n - 1 } else { 0 });
    for _ in 0..n {
        at = if down { (at + 1) % n } else { (at + n - 1) % n };
        if !matches!(p.items[at], Item::Line) {
            break;
        }
    }
    p.hover = Some(at);
}

fn close(d: *mut Display, panels: &mut Vec<Panel>, keep: usize) {
    for p in panels.drain(keep.min(panels.len())..) {
        let win = p.win;
        drop(p);
        unsafe { XDestroyWindow(d, win) };
    }
}
