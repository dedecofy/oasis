use super::*;
use crate::media::ART;
use crate::metrics::M;

const GAP: f32 = 12.0;

fn problems(d: &Data) -> Vec<String> {
    let s = d.snap;
    let mut out = Vec::new();
    for (name, temp) in [("CPU", s.cpu.temp), ("GPU", s.gpu.temp)] {
        if let Some(v) = temp.filter(|v| *v >= d.cfg.temp_limit) {
            out.push(format!("{name} a {v:.0} °C"));
        }
    }
    if s.ram.load >= d.cfg.ram_limit {
        out.push(format!("memória em {:.0}%", s.ram.load));
    }
    for v in s.disk.drives.iter().filter(|v| !v.removable && v.total > 0 && v.free * 10 < v.total) {
        out.push(format!("disco {} com só {} livres", v.letter, win::bytes(v.free)));
    }
    if s.net.ready && !s.net.up {
        out.push("sem conexão com a rede".into());
    }
    out
}

fn status(ui: &mut Ui, d: &Data, out: &mut Vec<Do>, goto: &mut Option<usize>, r: R) {
    let t = ui.t;
    ui.card(r);
    let list = problems(d);
    let ok = list.is_empty();
    let color = if ok { theme::GREEN } else { theme::ORANGE };
    ui.p.circle(r.x + 36.0, r.cy(), 19.0, color.alpha(0.16));
    ui.p.icon(if ok { "check" } else { "warning" }, r.x + 36.0, r.cy(), 23.0, color);

    let wide = r.w > 820.0;
    let bw = if wide { 134.0 } else { 40.0 };
    let busy = d.tools.job == tools::Job::Boost;
    let items = [
        (if busy { "Liberando…" } else { "Liberar RAM" }, "rocket"),
        ("Limpar disco", "trash"),
        ("Tarefas", "list"),
    ];
    let bx = r.right() - 16.0 - items.len() as f32 * (bw + 8.0) + 8.0;
    for (i, (label, icon)) in items.into_iter().enumerate() {
        let b = R::new(bx + i as f32 * (bw + 8.0), r.cy() - 18.0, bw, 36.0);
        let kind = if i == 0 { Kind::Primary } else { Kind::Plain };
        if ui.button(id("quick", i), b, if wide { label } else { "" }, icon, kind) {
            match i {
                0 if !busy => out.push(Do::Boost),
                1 => *goto = Some(CLEAN),
                2 => {
                    win::shell_open(win::TASKS, "", "open");
                }
                _ => {}
            }
        }
    }
    let tw = bx - r.x - 78.0;
    let (title, sub) = if ok {
        let free = d.snap.ram.avail;
        ("Tudo em ordem", format!("{} de memória livre, {} processos abertos", win::bytes(free), d.snap.ram.processes))
    } else {
        ("Vale olhar", list.join("  ·  "))
    };
    ui.p.text(title, R::new(r.x + 68.0, r.y + 13.0, tw, 22.0), 14.5, 700, t.text, Align::Left);
    ui.p.text(&sub, R::new(r.x + 68.0, r.y + 35.0, tw, 18.0), 11.5, 500, t.text2, Align::Left);
}

#[allow(clippy::too_many_arguments)]
fn stat(ui: &mut Ui, i: usize, r: R, title: &str, m: M, value: &str, sub: &str, hot: bool, d: &Data) -> bool {
    let t = ui.t;
    let color = if hot { theme::RED } else if t.color_metrics { m.color() } else { ui.lit() };
    let clicked = ui.card_button(id("stat", i), r);
    ui.p.icon(m.icon(), r.x + 25.0, r.y + 25.0, 22.0, color);
    ui.p.text(title, R::new(r.x + 44.0, r.y + 14.0, r.w - 56.0, 22.0), 12.0, 600, t.text2, Align::Left);
    if ui.hover(r) {
        ui.p.icon("right", r.right() - 20.0, r.y + 25.0, 15.0, t.text2);
    }
    ui.p.text(value, R::new(r.x + 16.0, r.y + 42.0, r.w - 28.0, 34.0), 26.0, 700, t.text, Align::Left);
    ui.p.text(sub, R::new(r.x + 16.0, r.y + 76.0, r.w - 28.0, 16.0), 11.0, 500, t.text2, Align::Left);
    if let Some((data, max)) = m.history(d.snap) {
        ui.p.spark(R::new(r.x + 16.0, r.bottom() - 40.0, r.w - 32.0, 28.0), &data, crate::sensors::HISTORY, max, color);
    }
    ui.p.pop();
    clicked
}

fn history(ui: &mut Ui, d: &Data, local: &mut Local, r: R) {
    let s = d.snap;
    let b = panel(ui, r, "clock", "Histórico", "");
    let names = ["Uso", "Temperatura", "Rede", "Consumo"];
    let sw = (r.w - 138.0).min(380.0);
    if let Some(i) = ui.segmented(id("graph", 0), R::new(r.right() - 14.0 - sw, r.y + 9.0, sw, 28.0), &names, local.graph) {
        local.graph = i;
    }
    let all = |q: &std::collections::VecDeque<f32>| q.iter().copied().collect::<Vec<f32>>();
    let secs = d.cfg.interval_ms.max(1000) as f32 / 1000.0;
    let plot = R::new(b.x, b.y + 2.0, b.w, b.h + 4.0);
    let h = &s.hist;
    match local.graph {
        0 => {
            let (a, g, m) = (all(&h.cpu), all(&h.gpu), all(&h.ram));
            let list = [
                Series { name: "CPU", data: &a, color: theme::BLUE },
                Series { name: "GPU", data: &g, color: theme::GREEN },
                Series { name: "RAM", data: &m, color: theme::PURPLE },
            ];
            chart(ui, plot, &list, 100.0, secs, &|v| format!("{v:.0}%"));
        }
        1 => {
            let (a, g) = (all(&h.cpu_temp), all(&h.gpu_temp));
            let mut list = Vec::new();
            if s.cpu.temp.is_some() {
                list.push(Series { name: "CPU", data: &a, color: theme::BLUE });
            }
            if s.gpu.temp.is_some() {
                list.push(Series { name: "GPU", data: &g, color: theme::GREEN });
            }
            chart(ui, plot, &list, 100.0, secs, &|v| format!("{v:.0} °C"));
        }
        2 => {
            let (a, g) = (all(&h.down), all(&h.up));
            let top = a.iter().chain(&g).fold(100_000.0f32, |a, &b| a.max(b)) * 1.12;
            let list = [
                Series { name: "Download", data: &a, color: theme::CYAN },
                Series { name: "Upload", data: &g, color: theme::ORANGE },
            ];
            chart(ui, plot, &list, top, secs, &|v| win::net_speed(v as f64));
        }
        _ => {
            let a = all(&h.watts);
            let top = (a.iter().fold(60.0f32, |a, &b| a.max(b)) * 1.12 / 20.0).ceil() * 20.0;
            chart(ui, plot, &[Series { name: "Total", data: &a, color: theme::YELLOW }], top, secs, &|v| format!("{v:.0} W"));
        }
    }
}

fn consumption(ui: &mut Ui, d: &Data, r: R) {
    let t = ui.t;
    let s = d.snap;
    let b = panel(ui, r, "lightning", "Consumo", if s.power.measured { "medido na bateria" } else { "estimativa" });
    let watts = ui.value(id("watts", 0), 0.0, s.power.total);
    let text = format!("{watts:.0}");
    let tw = ui.p.gfx.text_width(&text, 40.0, 700);
    ui.p.text(&text, R::new(b.x, b.y - 2.0, tw + 8.0, 50.0), 40.0, 700, t.text, Align::Left);
    ui.p.text("watts agora", R::new(b.x + tw + 9.0, b.y + 19.0, 110.0, 22.0), 12.5, 500, t.text2, Align::Left);

    let parts = [
        ("CPU", s.cpu.watts, theme::BLUE, s.cpu.watts_real),
        ("GPU", s.power.gpu, theme::GREEN, s.power.gpu_real),
        ("Outros", s.power.other, theme::GRAY, false),
    ];
    let sum: f32 = parts.iter().map(|p| p.1).sum::<f32>().max(1.0);
    let mut bx = b.x;
    let names: Vec<String> = parts.iter().map(|(name, v, _, real)| format!("{name} {}{v:.0} W", if *real { "" } else { "~" })).collect();
    let widths: Vec<f32> = names.iter().map(|n| ui.p.gfx.text_width(n, 11.0, 600) + 17.0).collect();
    let gap = ((b.w - widths.iter().sum::<f32>()) / 2.0).clamp(4.0, 30.0);
    let mut lx = b.x;
    for (i, (_, v, c, _)) in parts.iter().enumerate() {
        let pw = ui.value(id("split", i), 0.0, b.w * v / sum);
        ui.p.rrect(R::new(bx, b.y + 56.0, (pw - 3.0).max(4.0), 8.0), 4.0, *c);
        bx += pw;
        ui.p.circle(lx + 4.0, b.y + 81.0, 4.0, *c);
        ui.p.text(&names[i], R::new(lx + 12.0, b.y + 72.0, widths[i], 18.0), 11.0, 600, t.text2, Align::Left);
        lx += widths[i] + gap;
    }
    let n = s.hist.watts.len().max(1) as f32;
    let mean = s.hist.watts.iter().sum::<f32>() / n;
    let price = d.cfg.price_kwh as f64;
    let hour = mean as f64 / 1000.0 * price;
    let kwh = s.power.session_wh / 1000.0;
    let lines = [
        ("Nesta sessão", format!("{} · {}", format!("{} kWh", win::dec(kwh, 2)), money(kwh * price))),
        ("Por hora de uso", money(hour)),
        ("Em 30 dias, 8 h por dia", money(hour * 240.0)),
    ];
    let y = b.bottom() - 78.0;
    for (i, (name, v)) in lines.iter().enumerate() {
        let ry = y + i as f32 * 27.0;
        ui.p.line(b.x, ry, b.right(), ry, 0.7, t.line);
        ui.p.text(name, R::new(b.x, ry, b.w * 0.6, 27.0), 11.5, 500, t.text2, Align::Left);
        ui.p.text(v, R::new(b.x + b.w * 0.42, ry, b.w * 0.58, 27.0), 12.0, 600, t.text, Align::Right);
    }
}

fn temperatures(ui: &mut Ui, d: &Data, r: R) {
    let t = ui.t;
    let s = d.snap;
    let b = panel(ui, r, "thermometer", "Temperaturas", &format!("limite {:.0} °C", d.cfg.temp_limit));
    let rows = [
        ("Processador", s.cpu.temp),
        ("Placa de vídeo", s.gpu.temp),
        ("Ponto mais quente", s.gpu.hotspot),
        ("Memória de vídeo", s.gpu.mem_temp),
    ];
    for (i, (name, v)) in rows.iter().enumerate() {
        let y = b.y + i as f32 * 36.0;
        ui.p.text(name, R::new(b.x, y, b.w - 74.0, 18.0), 11.5, 500, t.text2, Align::Left);
        ui.p.text(&celsius(*v), R::new(b.right() - 90.0, y, 90.0, 18.0), 12.0, 600, if v.is_some() { t.text } else { t.text2 }, Align::Right);
        let v = v.unwrap_or(0.0);
        let c = if v >= d.cfg.temp_limit { theme::RED } else if v >= d.cfg.temp_limit - 12.0 { theme::ORANGE } else { ui.lit() };
        meter(ui, id("temp", i), R::new(b.x, y + 22.0, b.w, 4.0), v / 100.0, if v > 0.0 { c } else { t.card2 });
    }
}

fn storage(ui: &mut Ui, d: &Data, r: R) {
    let t = ui.t;
    let s = d.snap;
    let b = panel(ui, r, "drive", "Armazenamento", &format!("{:.0}% ativo", s.disk.active));
    for (i, v) in s.disk.drives.iter().take(3).enumerate() {
        let y = b.y + i as f32 * 36.0;
        let used = 1.0 - v.free as f32 / v.total.max(1) as f32;
        let name = if v.label.is_empty() { "Disco local" } else { &v.label };
        ui.p.text(&format!("{} {name}", v.letter), R::new(b.x, y, b.w - 100.0, 18.0), 11.5, 500, t.text2, Align::Left);
        ui.p.text(&format!("{} livres", win::bytes(v.free)), R::new(b.right() - 110.0, y, 110.0, 18.0), 12.0, 600, t.text, Align::Right);
        let c = if used > 0.9 { theme::RED } else { ui.lit() };
        meter(ui, id("hdrive", i), R::new(b.x, y + 22.0, b.w, 4.0), used, c);
    }
    let y = b.y + 3.0 * 36.0 + 2.0;
    let half = b.w / 2.0;
    ui.p.text(&format!("Lendo {}", win::speed(s.disk.read_bps)), R::new(b.x, y, half, 20.0), 11.0, 600, t.text2, Align::Left);
    ui.p.text(&format!("Gravando {}", win::speed(s.disk.write_bps)), R::new(b.x + half - 12.0, y, half + 12.0, 20.0), 11.0, 600, t.text2, Align::Right);
}

fn network(ui: &mut Ui, d: &Data, r: R) {
    let t = ui.t;
    let s = d.snap;
    let up = s.net.up || !s.net.ready;
    let name = if up { s.net.name.as_str() } else { "desconectado" };
    let b = panel(ui, r, if up { "wifi" } else { "wifi-off" }, "Rede", name);
    let half = b.w / 2.0;
    for (i, (icon, v, name)) in [("download", s.net.down_bps, "Download"), ("upload", s.net.up_bps, "Upload")].into_iter().enumerate() {
        let x = b.x + i as f32 * half;
        ui.p.icon(icon, x + 9.0, b.y + 12.0, 18.0, ui.lit());
        ui.p.text(&win::net_speed(v), R::new(x + 24.0, b.y, half - 26.0, 24.0), 14.0, 700, t.text, Align::Left);
        ui.p.text(name, R::new(x + 24.0, b.y + 23.0, half - 26.0, 15.0), 10.5, 500, t.text2, Align::Left);
    }
    if let Some((data, max)) = M::Down.history(s) {
        ui.p.spark(R::new(b.x, b.y + 46.0, b.w, 32.0), &data, crate::sensors::HISTORY, max, ui.lit());
    }
    let rows = [
        ("Nesta sessão", format!("{} baixados", win::bytes(s.net.session_down))),
        ("IP local", if s.net.ip.is_empty() { NONE.into() } else { s.net.ip.clone() }),
    ];
    for (i, (name, v)) in rows.iter().enumerate() {
        let y = b.y + 90.0 + i as f32 * 25.0;
        ui.p.line(b.x, y, b.right(), y, 0.7, t.line);
        ui.p.text(name, R::new(b.x, y, 100.0, 25.0), 11.0, 500, t.text2, Align::Left);
        ui.p.text(v, R::new(b.x + 90.0, y, b.w - 90.0, 25.0), 11.5, 600, t.text, Align::Right);
    }
}

fn busiest(ui: &mut Ui, d: &Data, goto: &mut Option<usize>, r: R) {
    let t = ui.t;
    let b = panel(ui, r, "apps", "Programas que mais usam", "");
    if ui.button(id("seeall", 0), R::new(r.right() - 92.0, r.y + 9.0, 78.0, 28.0), "Ver todos", "", Kind::Plain) {
        *goto = Some(PROGRAMS);
    }
    if d.snap.procs.is_empty() {
        ui.p.text("Carregando…", b, 12.0, 500, t.text2, Align::Center);
    }
    let top = d.snap.procs.first().map_or(1, |p| p.mem).max(1);
    let name_w = (b.w * 0.36).max(110.0);
    for (i, p) in d.snap.procs.iter().take(5).enumerate() {
        let y = b.y + i as f32 * 30.0;
        ui.p.text(&p.name, R::new(b.x, y, name_w, 28.0), 12.0, 600, t.text, Align::Left);
        let bar = R::new(b.x + name_w + 8.0, y + 12.0, (b.w - name_w - 156.0).max(20.0), 4.0);
        meter(ui, id("hproc", i), bar, p.mem as f32 / top as f32, ui.lit());
        ui.p.text(&win::bytes(p.mem), R::new(b.right() - 140.0, y, 76.0, 28.0), 12.0, 600, t.text, Align::Right);
        ui.p.text(&format!("{:.0}% CPU", p.cpu), R::new(b.right() - 62.0, y, 62.0, 28.0), 11.0, 500, t.text2, Align::Right);
    }
}

fn playing(ui: &mut Ui, d: &Data, out: &mut Vec<Do>, r: R) {
    let t = ui.t;
    let m = d.media;
    ui.card(r);
    let art = R::new(r.x + 12.0, r.y + 12.0, 48.0, 48.0);
    match &m.art {
        Some(a) => ui.p.image(art, 8.0, a, ART),
        None => {
            ui.p.rrect(art, 8.0, t.card2);
            ui.p.icon("music", art.cx(), art.cy(), 24.0, if m.has { ui.lit() } else { t.text2 });
        }
    }
    let vol = R::new(r.right() - 196.0, r.cy() - 11.0, 180.0, 22.0);
    let tw = vol.x - r.x - 230.0;
    if m.has {
        ui.p.text(&m.title, R::new(r.x + 74.0, r.y + 16.0, tw, 20.0), 13.0, 700, t.text, Align::Left);
        let sub = if m.artist.is_empty() { m.app.clone() } else { format!("{}  ·  {}", m.artist, m.app) };
        ui.p.text(&sub, R::new(r.x + 74.0, r.y + 37.0, tw, 18.0), 11.0, 500, t.text2, Align::Left);
        let icons = [("prev", Cmd::Prev), (if m.playing { "pause" } else { "play" }, Cmd::PlayPause), ("next", Cmd::Next)];
        for (i, (icon, cmd)) in icons.into_iter().enumerate() {
            let b = R::new(vol.x - 140.0 + i as f32 * 40.0, r.cy() - 18.0, 36.0, 36.0);
            let (clicked, k) = ui.press(id("media", i), b);
            if ui.hover(b) {
                ui.p.circle(b.cx(), b.cy(), 18.0, t.card2);
            }
            ui.p.icon(icon, b.cx(), b.cy(), if i == 1 { 24.0 } else { 18.0 } * k, t.text);
            if clicked {
                out.push(Do::Media(cmd));
            }
        }
    } else {
        ui.p.text("Nada tocando. Músicas e vídeos, inclusive do navegador, aparecem aqui", R::new(r.x + 74.0, r.y, tw + 140.0, r.h), 12.0, 500, t.text2, Align::Left);
    }
    let mute = R::new(vol.x - 6.0, r.cy() - 15.0, 30.0, 30.0);
    let (clicked, k) = ui.press(id("mute", 0), mute);
    if ui.hover(mute) {
        ui.p.circle(mute.cx(), mute.cy(), 15.0, t.card2);
    }
    ui.p.icon(if m.muted { "muted" } else { "volume" }, mute.cx(), mute.cy(), 19.0 * k, t.text);
    if clicked {
        out.push(Do::Media(Cmd::Mute));
    }
    let level = if m.muted { 0.0 } else { m.volume };
    if let Some(v) = ui.slider(id("volume", 0), R::new(vol.x + 28.0, vol.y, vol.w - 28.0, vol.h), level) {
        if (v - level).abs() > 0.004 {
            out.push(Do::Media(Cmd::Volume(v)));
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn draw(ui: &mut Ui, d: &mut Data, local: &mut Local, out: &mut Vec<Do>, goto: &mut Option<usize>, x: f32, mut y: f32, w: f32) -> f32 {
    let s = d.snap;
    status(ui, d, out, goto, R::new(x, y, w, 68.0));
    y += 68.0 + GAP;

    let cw = (w - GAP * 3.0) / 4.0;
    let temp = |v: Option<f32>| v.map(|v| format!("  ·  {v:.0} °C")).unwrap_or_default();
    let vram = s.gpu.vram_used as f32 / s.gpu.vram_total.max(1) as f32 * 100.0;
    let cards = [
        ("Processador", M::Cpu, s.cpu.usage, format!("{} GHz{}", win::dec(s.cpu.mhz / 1000.0, 2), temp(s.cpu.temp)), Part::Cpu),
        ("Placa de vídeo", M::Gpu, s.gpu.usage, format!("{}{}", num(s.gpu.watts, "W"), temp(s.gpu.temp)), Part::Gpu),
        ("Memória", M::Ram, s.ram.load, format!("{} de {}", win::bytes(s.ram.used), win::bytes(s.ram.total)), Part::Ram),
        ("Memória de vídeo", M::Vram, vram, format!("{} de {}", win::bytes(s.gpu.vram_used), win::bytes(s.gpu.vram_total)), Part::Gpu),
    ];
    for (i, (title, m, v, sub, part)) in cards.into_iter().enumerate() {
        let r = R::new(x + i as f32 * (cw + GAP), y, cw, 144.0);
        let hot = v >= 95.0 && m != M::Gpu;
        if stat(ui, i, r, title, m, &format!("{v:.0}%"), &sub, hot, d) {
            local.open_part = Some(part);
            *goto = Some(PERF);
        }
    }
    y += 144.0 + GAP;

    let left = ((w - GAP) * 0.62).floor();
    let right = w - GAP - left;
    history(ui, d, local, R::new(x, y, left, 256.0));
    consumption(ui, d, R::new(x + left + GAP, y, right, 256.0));
    y += 256.0 + GAP;

    let tw = (w - GAP * 2.0) / 3.0;
    temperatures(ui, d, R::new(x, y, tw, 200.0));
    storage(ui, d, R::new(x + tw + GAP, y, tw, 200.0));
    network(ui, d, R::new(x + (tw + GAP) * 2.0, y, tw, 200.0));
    y += 200.0 + GAP;

    let half = (w - GAP) / 2.0;
    busiest(ui, d, goto, R::new(x, y, half, 210.0));
    let g = R::new(x + half + GAP, y, half, 210.0);
    let name = if s.fps.active { s.fps.process.as_str() } else { "" };
    let b = panel(ui, g, "gamepad", "Desempenho em jogos", name);
    if s.fps.active {
        fps_board(ui, d, b);
    } else {
        fps_invite(ui, d, out, b);
    }
    y += 210.0 + GAP;

    playing(ui, d, out, R::new(x, y, w, 72.0));
    y + 72.0
}
