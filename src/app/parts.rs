use super::*;
use crate::sensors::HISTORY;

pub const NONE: &str = "—";

pub fn section(ui: &mut Ui, x: f32, y: f32, title: &str) -> f32 {
    ui.p.text(title, R::new(x + 2.0, y, 460.0, 22.0), 14.0, 600, ui.t.text, Align::Left);
    y + 31.0
}

pub fn panel(ui: &mut Ui, r: R, icon: &str, title: &str, note: &str) -> R {
    ui.card(r);
    let t = ui.t;
    ui.p.icon(icon, r.x + 24.0, r.y + 23.0, 19.0, ui.lit());
    let tw = ui.p.gfx.text_width(title, 12.5, 600) + 6.0;
    ui.p.text(title, R::new(r.x + 41.0, r.y + 12.0, tw, 22.0), 12.5, 600, t.text, Align::Left);
    let nx = r.x + 53.0 + tw;
    ui.p.text(note, R::new(nx, r.y + 12.0, r.right() - 16.0 - nx, 22.0), 11.0, 500, t.text2, Align::Right);
    R::new(r.x + 16.0, r.y + 44.0, r.w - 32.0, r.h - 58.0)
}

pub fn celsius(t: Option<f32>) -> String {
    t.map(|t| format!("{t:.0} °C")).unwrap_or_else(|| "sem sensor".into())
}

pub fn num(v: Option<f32>, unit: &str) -> String {
    v.map(|v| format!("{v:.0} {unit}")).unwrap_or_else(|| NONE.into())
}

pub fn money(v: f64) -> String {
    format!("R$ {}", win::dec(v, 2))
}

pub fn meter(ui: &mut Ui, key: u64, r: R, v: f32, c: Color) {
    let v = ui.value(key, 0.0, v.clamp(0.0, 1.0)).clamp(0.0, 1.0);
    let track = ui.t.card2;
    ui.p.rrect(r, r.h / 2.0, track);
    ui.p.rrect(R::new(r.x, r.y, (r.w * v).max(r.h), r.h), r.h / 2.0, c);
}

pub fn specs(ui: &mut Ui, x: f32, y: f32, w: f32, rows: &[(&str, String)]) -> f32 {
    let t = ui.t;
    let cols = if w > 760.0 { 4 } else if w > 520.0 { 3 } else { 2 };
    let lines = rows.len().div_ceil(cols);
    let h = lines as f32 * 52.0 + 12.0;
    ui.card(R::new(x, y, w, h));
    let cw = (w - 16.0) / cols as f32;
    for (i, (name, value)) in rows.iter().enumerate() {
        let cx = x + 16.0 + (i % cols) as f32 * cw;
        let cy = y + 6.0 + (i / cols) as f32 * 52.0;
        if i % cols == 0 && i > 0 {
            ui.p.line(x + 16.0, cy, x + w - 16.0, cy, 0.7, t.line);
        }
        ui.p.text(name, R::new(cx, cy + 8.0, cw - 14.0, 16.0), 10.5, 500, t.text2, Align::Left);
        ui.p.text(value, R::new(cx, cy + 24.0, cw - 14.0, 20.0), 13.0, 600, t.text, Align::Left);
    }
    y + h
}

const ROW: f32 = 60.0;

pub struct Rows {
    x: f32,
    y: f32,
    w: f32,
    n: usize,
    i: usize,
}

impl Rows {
    pub fn new(ui: &mut Ui, x: f32, y: f32, w: f32, n: usize) -> Rows {
        ui.card(R::new(x, y, w, n as f32 * ROW + 6.0));
        Rows { x, y: y + 3.0, w, n, i: 0 }
    }

    pub fn end(&self) -> f32 {
        self.y + self.n as f32 * ROW + 3.0 + 22.0
    }

    pub fn row(&mut self, ui: &mut Ui, icon: &str, name: &str, desc: &str, control: f32) -> R {
        let t = ui.t;
        let y = self.y + self.i as f32 * ROW;
        if self.i > 0 {
            ui.p.line(self.x + 16.0, y, self.x + self.w - 16.0, y, 0.7, t.line);
        }
        self.i += 1;
        let line = R::new(self.x, y, self.w, ROW);
        let over = ui.hover(line);
        if over {
            ui.p.rrect(line.inset(3.0), 7.0, t.text.alpha(0.03));
        }
        ui.p.icon(icon, self.x + 28.0, y + ROW / 2.0, 19.0, t.text2.mix(t.text, if over { 0.7 } else { 0.35 }));
        let tw = self.w - 54.0 - control - 34.0;
        if desc.is_empty() {
            ui.p.text(name, R::new(self.x + 54.0, y, tw, ROW), 13.0, 600, t.text, Align::Left);
        } else {
            ui.p.text(name, R::new(self.x + 54.0, y + 11.0, tw, 20.0), 13.0, 600, t.text, Align::Left);
            ui.p.text(desc, R::new(self.x + 54.0, y + 31.0, tw, 17.0), 11.0, 500, t.text2, Align::Left);
        }
        R::new(self.x + self.w - 18.0 - control, y, control, ROW)
    }

    pub fn toggle(&mut self, ui: &mut Ui, icon: &str, name: &str, desc: &str, v: &mut bool) {
        let r = self.row(ui, icon, name, desc, 42.0);
        if ui.toggle(id(name, 1), r.x, r.cy() - 11.0, *v) {
            *v = !*v;
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn slider(&mut self, ui: &mut Ui, icon: &str, name: &str, desc: &str, shown: &str, v: &mut f32, lo: f32, hi: f32, step: f32) {
        let w = (self.w * 0.40).clamp(200.0, 320.0);
        let r = self.row(ui, icon, name, desc, w);
        let field = R::new(r.right() - 72.0, r.cy() - 14.0, 72.0, 28.0);
        ui.p.rrect(field, 6.0, ui.t.bg.mix(ui.t.card, 0.35));
        ui.p.stroke(field.inset(0.5), 5.5, 1.0, ui.t.line);
        ui.p.text(shown, field, 11.5, 600, ui.t.text, Align::Center);
        let bar = R::new(r.x, r.cy() - 11.0, r.w - 86.0, 22.0);
        if let Some(n) = ui.slider(id(name, 2), bar, (*v - lo) / (hi - lo)) {
            *v = (((lo + n * (hi - lo)) / step).round() * step).clamp(lo, hi);
        }
    }

    pub fn choice(&mut self, ui: &mut Ui, icon: &str, name: &str, desc: &str, labels: &[&str], sel: usize) -> Option<usize> {
        let widest = labels.iter().map(|l| ui.p.gfx.text_width(l, 11.5, 600)).fold(0.0f32, f32::max);
        let w = ((widest + 22.0) * labels.len() as f32 + 4.0).min(self.w * 0.58);
        let r = self.row(ui, icon, name, desc, w);
        ui.segmented(id(name, 3), R::new(r.x, r.cy() - 16.0, r.w, 32.0), labels, sel)
    }
}

pub fn swatches(ui: &mut Ui, rows: &mut Rows, name: &str, desc: &str, v: &mut u8) {
    let n = theme::PALETTE.len();
    let r = rows.row(ui, "palette", name, desc, n as f32 * 26.0);
    for i in 0..n {
        let dot = R::new(r.x + i as f32 * 26.0, r.cy() - 13.0, 26.0, 26.0);
        let (clicked, k) = ui.press(id(name, 100 + i), dot);
        if clicked {
            *v = i as u8;
        }
        let color = theme::palette(i as u8);
        let chip = R::new(dot.cx() - 9.5 * k, dot.cy() - 9.5 * k, 19.0 * k, 19.0 * k);
        ui.p.rrect(chip, 5.0, color);
        ui.p.stroke(chip.inset(0.5), 4.5, 1.0, ui.t.text.alpha(if ui.hover(dot) { 0.5 } else { 0.12 }));
        if *v as usize == i {
            let ink = if color.luma() > 0.55 { theme::BLACK } else { theme::WHITE };
            let (cx, cy) = (dot.cx(), dot.cy());
            ui.p.path(&[(cx - 4.0, cy + 0.2), (cx - 1.2, cy + 3.0), (cx + 4.2, cy - 3.0)], false, None, Some((2.0, ink)));
        }
    }
}

pub struct Series<'a> {
    pub name: &'a str,
    pub data: &'a [f32],
    pub color: Color,
}

pub fn chart(ui: &mut Ui, r: R, series: &[Series], max: f32, secs: f32, fmt: &dyn Fn(f32) -> String) {
    let t = ui.t;
    let labels = [1.0, 0.5, 0.0].map(|k| fmt(max * k));
    let lw = labels.iter().map(|l| ui.p.gfx.text_width(l, 10.0, 500)).fold(0.0f32, f32::max).ceil() + 10.0;
    let plot = R::new(r.x + lw, r.y + 6.0, r.w - lw, r.h - 28.0);
    for i in 0..5 {
        let y = plot.y + plot.h * i as f32 / 4.0;
        ui.p.line(plot.x, y, plot.right(), y, 0.7, t.line.alpha(if i == 4 { 1.0 } else { 0.6 }));
    }
    for (i, l) in labels.iter().enumerate() {
        let y = plot.y + plot.h * i as f32 / 2.0;
        ui.p.text(l, R::new(r.x, y - 8.0, lw - 8.0, 16.0), 10.0, 500, t.text2, Align::Right);
    }
    let foot = plot.bottom() + 5.0;
    let span = secs * (HISTORY - 1) as f32;
    let ago = |s: f32| if s >= 90.0 { format!("{:.0} min", s / 60.0) } else { format!("{s:.0} s") };
    ui.p.text(&format!("há {}", ago(span)), R::new(plot.x, foot, 90.0, 15.0), 10.0, 500, t.text2, Align::Left);
    ui.p.text("agora", R::new(plot.right() - 90.0, foot, 90.0, 15.0), 10.0, 500, t.text2, Align::Right);
    let several = series.len() > 1;
    if several {
        let widths: Vec<f32> = series.iter().map(|s| ui.p.gfx.text_width(s.name, 10.5, 600) + 30.0).collect();
        let mut x = plot.cx() - widths.iter().sum::<f32>() / 2.0;
        for (s, w) in series.iter().zip(widths) {
            ui.p.circle(x + 4.0, foot + 7.5, 4.0, s.color);
            ui.p.text(s.name, R::new(x + 13.0, foot, w, 15.0), 10.5, 600, t.text2, Align::Left);
            x += w;
        }
    }
    for s in series {
        ui.p.curve(plot, s.data, HISTORY, max, s.color, 2.0, if several { 0.0 } else { 0.24 });
    }
    if !ui.hover(plot) {
        return;
    }
    let step = plot.w / (HISTORY - 1) as f32;
    let back = ((plot.right() - ui.input.x) / step).round().max(0.0) as usize;
    let x = plot.right() - back as f32 * step;
    let mut lines = Vec::new();
    for s in series {
        let Some(i) = s.data.len().checked_sub(back + 1) else { continue };
        let v = s.data[i];
        let y = plot.bottom() - (v / max).clamp(0.0, 1.0) * plot.h;
        lines.push((if several { format!("{} {}", s.name, fmt(v)) } else { fmt(v) }, s.color, y));
    }
    if lines.is_empty() {
        return;
    }
    ui.p.line(x, plot.y, x, plot.bottom(), 1.0, t.text2.alpha(0.6));
    for (_, c, y) in &lines {
        ui.p.circle(x, *y, 5.5, t.card);
        ui.p.circle(x, *y, 3.8, *c);
    }
    let when = if back == 0 { "agora".to_string() } else { format!("há {}", ago(back as f32 * secs)) };
    let bw = lines.iter().map(|l| ui.p.gfx.text_width(&l.0, 12.0, 700)).fold(ui.p.gfx.text_width(&when, 10.0, 500), f32::max) + 22.0;
    let bh = 24.0 + lines.len() as f32 * 18.0;
    let bx = if x + 12.0 + bw > plot.right() { x - 12.0 - bw } else { x + 12.0 };
    let b = R::new(bx, plot.y + 4.0, bw, bh);
    ui.p.rrect(b, 8.0, t.card2);
    ui.p.stroke(b.inset(0.5), 7.5, 1.0, t.line);
    ui.p.text(&when, R::new(b.x + 11.0, b.y + 5.0, bw, 14.0), 10.0, 500, t.text2, Align::Left);
    for (i, (s, c, _)) in lines.iter().enumerate() {
        let ink = if several { *c } else { t.text };
        ui.p.text(s, R::new(b.x + 11.0, b.y + 19.0 + i as f32 * 18.0, bw, 18.0), 12.0, 700, ink, Align::Left);
    }
}

pub fn bars(ui: &mut Ui, r: R, days: &[(u32, f64)], fmt: &dyn Fn(f64) -> String) {
    let t = ui.t;
    let top = days.iter().fold(0.0f64, |a, d| a.max(d.1)).max(1e-9);
    let cw = r.w / days.len().max(1) as f32;
    let plot = R::new(r.x, r.y + 24.0, r.w, r.h - 42.0);
    let over = days.iter().enumerate().position(|(i, _)| ui.hover(R::new(r.x + i as f32 * cw, r.y, cw, r.h)));
    let shown = over.unwrap_or(days.len().saturating_sub(1));
    let lit = ui.lit();
    ui.p.line(plot.x, plot.bottom() + 0.5, plot.right(), plot.bottom() + 0.5, 1.0, t.line);
    for (i, (date, v)) in days.iter().enumerate() {
        let x = r.x + i as f32 * cw;
        let h = ((v / top) as f32 * plot.h).max(if *v > 0.0 { 2.0 } else { 0.0 });
        let bw = (cw - 6.0).min(26.0);
        let c = if i == shown { lit } else { t.text2.alpha(0.42) };
        if h > 0.0 {
            ui.p.rrect(R::new(x + (cw - bw) / 2.0, plot.bottom() - h, bw, h), 3.0f32.min(h / 2.0), c);
        }
        let ink = if i == shown { t.text } else { t.text2 };
        ui.p.text(&format!("{:02}", date % 100), R::new(x, plot.bottom() + 3.0, cw, 15.0), 10.0, 500, ink, Align::Center);
    }
    if let Some((date, v)) = days.get(shown) {
        let day = if shown + 1 == days.len() { "Hoje".to_string() } else { format!("{:02}/{:02}", date % 100, date / 100 % 100) };
        ui.p.text(&day, R::new(r.x, r.y - 2.0, 60.0, 18.0), 11.0, 500, t.text2, Align::Left);
        ui.p.text(&fmt(*v), R::new(r.x + 60.0, r.y - 2.0, r.w - 60.0, 18.0), 12.0, 600, t.text, Align::Right);
    }
}

pub fn fps_invite(ui: &mut Ui, d: &Data, out: &mut Vec<Do>, r: R) {
    let t = ui.t;
    let ask = cfg!(windows) && !d.fps_on && !d.elevated;
    let h = if ask { 128.0 } else { 88.0 };
    let y = r.cy() - h / 2.0;
    ui.p.icon("gamepad", r.cx(), y + 17.0, 34.0, t.text2);
    let text = if d.fps_on {
        "Pronto para medir. Abra um jogo e o FPS, o 1% low e o frametime aparecem aqui."
    } else if d.elevated {
        d.fps_msg
    } else {
        os("O Windows só libera a medição de FPS para programas com permissão de administrador.", "Não foi possível ler os quadros do servidor gráfico.")
    };
    let tw = r.w.min(330.0);
    ui.p.text_wrap(text, R::new(r.cx() - tw / 2.0, y + 42.0, tw, 38.0), 12.0, 500, t.text2, Align::Center);
    if ask && ui.button(id("elev", r.w as usize), R::new(r.cx() - 80.0, y + 90.0, 160.0, 36.0), "Ativar FPS", "shield", Kind::Primary) {
        out.push(Do::Elevate);
    }
}

pub fn fps_board(ui: &mut Ui, d: &Data, r: R) {
    let t = ui.t;
    let f = &d.snap.fps;
    let cols = [
        ("FPS", format!("{:.0}", f.fps)),
        ("1% low", format!("{:.0}", f.low1)),
        ("0,1% low", format!("{:.0}", f.low01)),
        ("Frametime", format!("{} ms", win::dec(f.frametime, 1))),
    ];
    let c = r.w / 4.0;
    for (i, (name, value)) in cols.iter().enumerate() {
        let x = r.x + i as f32 * c;
        ui.p.text(value, R::new(x, r.y, c, 28.0), if i == 0 { 24.0 } else { 18.0 }, 700, t.text, Align::Left);
        ui.p.text(name, R::new(x, r.y + 28.0, c, 15.0), 10.5, 500, t.text2, Align::Left);
    }
    let max = f.history.iter().fold(20.0f32, |a, &b| a.max(b)) * 1.1;
    let col = theme::palette(d.cfg.ev_color[crate::config::EV_GAME]);
    ui.p.spark(R::new(r.x, r.y + 54.0, r.w, r.h - 54.0), &f.history, 160, max, col);
}
