use super::*;
use crate::metrics::M;

#[derive(Clone, Copy, PartialEq)]
pub enum Part {
    Cpu,
    Gpu,
    Ram,
    Disk,
    System,
}

pub fn place(m: M) -> (usize, Part) {
    match m {
        M::Cpu | M::CpuFreq | M::CpuTemp | M::CpuW => (PERF, Part::Cpu),
        M::Gpu | M::GpuTemp | M::GpuHot | M::GpuW | M::GpuClock | M::Vram | M::Fan => (PERF, Part::Gpu),
        M::Ram => (PERF, Part::Ram),
        M::DiskR | M::DiskW => (PERF, Part::Disk),
        M::Clock | M::Uptime => (PERF, Part::System),
        M::Down | M::Up => (NET, Part::Cpu),
        M::Watts | M::Battery => (POWER, Part::Cpu),
        M::Fps | M::Low1 | M::Low01 | M::Frame => (GAMES, Part::Cpu),
    }
}

const LIST: [(Part, &str, &str); 5] = [
    (Part::Cpu, "Processador", "cpu"),
    (Part::Gpu, "Placa de vídeo", "graphics-card"),
    (Part::Ram, "Memória", "memory"),
    (Part::Disk, "Armazenamento", "drive"),
    (Part::System, "Sistema", "monitor"),
];
fn side(ui: &mut Ui, d: &Data, local: &mut Local, x: f32, y: f32, w: f32) -> f32 {
    let t = ui.t;
    let s = d.snap;
    let lit = ui.lit();
    for (i, (part, name, icon)) in LIST.iter().enumerate() {
        let r = R::new(x, y + i as f32 * 60.0, w, 54.0);
        let on = local.part == *part;
        if ui.card_button(id("part", i), r) {
            local.part = *part;
        }
        if on {
            ui.p.rrect(r, 8.0, t.text.alpha(0.07));
            ui.p.rrect(R::new(r.x, r.cy() - 11.0, 3.0, 22.0), 1.5, lit);
        }
        let (value, m) = match part {
            Part::Cpu => (format!("{:.0}%  ·  {} GHz", s.cpu.usage, win::dec(s.cpu.mhz / 1000.0, 2)), Some(M::Cpu)),
            Part::Gpu => (format!("{:.0}%  ·  {}", s.gpu.usage, celsius(s.gpu.temp)), Some(M::Gpu)),
            Part::Ram => (format!("{:.0}%  ·  {}", s.ram.load, win::bytes(s.ram.used)), Some(M::Ram)),
            Part::Disk => (format!("{:.0}% ativo", s.disk.active), Some(M::DiskR)),
            Part::System => (format!("{} processos", s.ram.processes), None),
        };
        ui.p.icon(icon, r.x + 25.0, r.cy(), 22.0, if on { lit } else { t.text2 });
        ui.p.text(name, R::new(r.x + 47.0, r.y + 9.0, w - 56.0, 19.0), 12.5, 600, t.text, Align::Left);
        ui.p.text(&value, R::new(r.x + 47.0, r.y + 28.0, w - 104.0, 16.0), 10.5, 500, t.text2, Align::Left);
        if let Some((data, max)) = m.and_then(|m| m.history(s)) {
            let last = &data[data.len().saturating_sub(40)..];
            ui.p.curve(R::new(r.right() - 58.0, r.y + 27.0, 46.0, 17.0), last, 40, max, if on { lit } else { t.text2 }, 1.4, 0.0);
        }
        ui.p.pop();
    }
    y + LIST.len() as f32 * 60.0
}

#[allow(clippy::too_many_arguments)]
pub(super) fn hero(ui: &mut Ui, x: f32, y: f32, w: f32, name: &str, sub: &str, value: &str, series: &[Series], max: f32, secs: f32, fmt: &dyn Fn(f32) -> String) -> f32 {
    let t = ui.t;
    ui.card(R::new(x, y, w, 300.0));
    let vw = ui.p.gfx.text_width(value, 28.0, 700) + 6.0;
    ui.p.text(name, R::new(x + 18.0, y + 14.0, w - 44.0 - vw, 24.0), 15.0, 700, t.text, Align::Left);
    ui.p.text(sub, R::new(x + 18.0, y + 38.0, w - 44.0 - vw, 18.0), 11.5, 500, t.text2, Align::Left);
    ui.p.text(value, R::new(x + w - 18.0 - vw, y + 14.0, vw, 40.0), 28.0, 700, t.text, Align::Right);
    chart(ui, R::new(x + 16.0, y + 68.0, w - 32.0, 222.0), series, max, secs, fmt);
    y + 300.0 + 12.0
}

pub(super) fn all(q: &std::collections::VecDeque<f32>) -> Vec<f32> {
    q.iter().copied().collect()
}

fn cores(ui: &mut Ui, d: &Data, x: f32, y: f32, w: f32) -> f32 {
    let t = ui.t;
    let list = &d.snap.cpu.per_core;
    let n = list.len().max(1);
    let cols = n.min(16);
    let rows = n.div_ceil(cols);
    let h = 44.0 + rows as f32 * 62.0 + 4.0;
    let b = panel(ui, R::new(x, y, w, h), "tuning", "Uso por thread", &format!("{n} threads"));
    let bw = b.w / cols as f32;
    for (i, v) in list.iter().enumerate() {
        let bx = b.x + (i % cols) as f32 * bw;
        let by = b.y + (i / cols) as f32 * 62.0;
        let k = ui.value(id("core", i), 0.0, v / 100.0).clamp(0.0, 1.0);
        let track = R::new(bx + 2.0, by, bw - 4.0, 42.0);
        ui.p.rrect(track, 4.0, t.card2);
        let fill = (42.0 * k).max(3.0);
        let c = if *v > 92.0 { theme::RED } else { ui.lit() };
        ui.p.rrect(R::new(track.x, by + 42.0 - fill, track.w, fill), 4.0, c);
        ui.p.text(&format!("{}", i + 1), R::new(bx - 4.0, by + 43.0, bw + 8.0, 13.0), 9.0, 500, t.text2, Align::Center);
    }
    y + h + 12.0
}

pub fn draw(ui: &mut Ui, d: &mut Data, local: &mut Local, x: f32, y: f32, w: f32) -> f32 {
    let t = ui.t;
    let s = d.snap;
    let lw = (w * 0.25).clamp(204.0, 260.0);
    let a = side(ui, d, local, x, y, lw);
    let (x, w) = (x + lw + 14.0, w - lw - 14.0);
    let secs = d.cfg.interval_ms.max(1000) as f32 / 1000.0;
    let lit = ui.lit();
    let pct = |v: f32| format!("{v:.0}%");
    let h = &s.hist;
    let mut y = y;
    match local.part {
        Part::Cpu => {
            let data = all(&h.cpu);
            let sub = format!("{} núcleos, {} threads", s.cpu.cores, s.cpu.threads);
            y = hero(ui, x, y, w, &s.cpu.name, &sub, &pct(s.cpu.usage), &[Series { name: "Uso", data: &data, color: lit }], 100.0, secs, &pct);
            y = specs(ui, x, y, w, &[
                ("Clock agora", format!("{} GHz", win::dec(s.cpu.mhz / 1000.0, 2))),
                ("Clock base", format!("{} GHz", win::dec(s.cpu.base_mhz as f32 / 1000.0, 2))),
                ("Temperatura", celsius(s.cpu.temp)),
                ("Consumo", format!("{}{:.0} W", if s.cpu.watts_real { "" } else { "~" }, s.cpu.watts)),
                ("TDP considerado", format!("{:.0} W", s.cpu.tdp)),
                ("Processos", s.ram.processes.to_string()),
                ("Threads do sistema", s.ram.threads.to_string()),
                ("Identificadores", s.ram.handles.to_string()),
            ]) + 12.0;
            y = cores(ui, d, x, y, w);
            if s.cpu.temp.is_none() || !s.cpu.watts_real {
                let r = R::new(x, y, w, 58.0);
                ui.card(r);
                ui.p.icon("info", x + 27.0, r.cy(), 20.0, t.text2);
                ui.p.text_wrap(
                    os(
                        "Temperatura e watts reais da CPU exigem um driver de sensor. Deixe o MSI Afterburner aberto (ou o HWiNFO com \"Shared Memory Support\") e o Oásis usa os valores dele.",
                        if s.cpu.temp.is_none() {
                            "O sistema não encontrou o termômetro do processador. Em máquinas virtuais ele não existe; em algumas placas falta carregar o módulo do sensor (coretemp ou k10temp)."
                        } else {
                            "Os watts do processador são uma estimativa pelo uso e pelo TDP: o sistema só deixa o administrador ler o sensor de consumo."
                        },
                    ),
                    R::new(x + 52.0, y + 12.0, w - 68.0, 40.0),
                    11.0,
                    500,
                    t.text2,
                    Align::Left,
                );
                y += 70.0;
            }
        }
        Part::Gpu => {
            let (data, vram) = (all(&h.gpu), all(&h.vram));
            let list = [Series { name: "Uso", data: &data, color: lit }, Series { name: "VRAM", data: &vram, color: theme::PURPLE }];
            y = hero(ui, x, y, w, &s.gpu.name, &format!("Dados: {}", s.gpu.source), &pct(s.gpu.usage), &list, 100.0, secs, &pct);
            let fan = match (s.gpu.fan_rpm, s.gpu.fan_pct) {
                (Some(r), Some(p)) => format!("{r:.0} rpm ({p:.0}%)"),
                (Some(r), None) => format!("{r:.0} rpm"),
                (None, Some(p)) => format!("{p:.0}%"),
                _ => NONE.into(),
            };
            y = specs(ui, x, y, w, &[
                ("Temperatura", celsius(s.gpu.temp)),
                ("Ponto mais quente", celsius(s.gpu.hotspot)),
                ("Memória de vídeo", celsius(s.gpu.mem_temp)),
                ("Consumo", num(s.gpu.watts, "W")),
                ("Clock do núcleo", num(s.gpu.clock, "MHz")),
                ("Clock da memória", num(s.gpu.mem_clock, "MHz")),
                ("Tensão", s.gpu.voltage.filter(|v| *v > 0.0).map(|v| format!("{} V", win::dec(v, 3))).unwrap_or_else(|| NONE.into())),
                ("Ventoinha", fan),
                ("VRAM em uso", win::bytes(s.gpu.vram_used)),
                ("VRAM total", win::bytes(s.gpu.vram_total)),
                ("Versão do driver", if s.gpu.driver.is_empty() { NONE.into() } else { s.gpu.driver.clone() }),
            ]);
        }
        Part::Ram => {
            let data = all(&h.ram);
            let kind = if s.ram.speed > 0 { format!("{} {} MT/s", s.ram.kind, s.ram.speed) } else { "Memória do sistema".into() };
            let name = format!("{} de {}", win::bytes(s.ram.used), win::bytes(s.ram.total));
            y = hero(ui, x, y, w, &name, &kind, &pct(s.ram.load), &[Series { name: "Uso", data: &data, color: lit }], 100.0, secs, &pct);
            y = specs(ui, x, y, w, &[
                ("Disponível", win::bytes(s.ram.avail)),
                ("Em cache", win::bytes(s.ram.cached)),
                ("Confirmada", win::bytes(s.ram.commit_used)),
                ("Limite confirmado", win::bytes(s.ram.commit_total)),
                (os("Pool paginado", "Núcleo, recuperável"), win::bytes(s.ram.paged)),
                (os("Pool não paginado", "Núcleo, fixa"), win::bytes(s.ram.nonpaged)),
                ("Slots ocupados", format!("{} de {}", s.ram.slots_used, s.ram.slots_total)),
            ]) + 12.0;
            for m in &s.ram.modules {
                ui.card(R::new(x, y, w, 40.0));
                ui.p.icon("memory", x + 24.0, y + 20.0, 18.0, t.text2);
                ui.p.text(m, R::new(x + 44.0, y, w - 56.0, 40.0), 12.0, 500, t.text, Align::Left);
                y += 46.0;
            }
        }
        Part::Disk => {
            let data = all(&h.disk);
            let top = data.iter().fold(1_000_000.0f32, |a, &b| a.max(b)) * 1.12;
            let sub = format!("Lendo {}, gravando {}", win::speed(s.disk.read_bps), win::speed(s.disk.write_bps));
            let speed = |v: f32| win::speed(v as f64);
            y = hero(ui, x, y, w, "Leitura e gravação somadas", &sub, &pct(s.disk.active), &[Series { name: "Total", data: &data, color: lit }], top, secs, &speed);
            for (i, v) in s.disk.drives.iter().enumerate() {
                ui.card(R::new(x, y, w, 64.0));
                ui.p.icon("drive", x + 28.0, y + 32.0, 25.0, t.text2);
                let label = if !v.label.is_empty() { &v.label } else if v.removable { "Removível" } else { "Disco local" };
                ui.p.text(&format!("{label} ({})", v.letter), R::new(x + 54.0, y + 9.0, w * 0.4, 20.0), 12.5, 600, t.text, Align::Left);
                let text = format!("{} livres de {}  ·  {}", win::bytes(v.free), win::bytes(v.total), v.fs);
                ui.p.text(&text, R::new(x + w * 0.42, y + 9.0, w * 0.58 - 16.0, 20.0), 11.5, 500, t.text2, Align::Right);
                let used = 1.0 - v.free as f32 / v.total.max(1) as f32;
                meter(ui, id("drive", i), R::new(x + 54.0, y + 41.0, w - 70.0, 6.0), used, if used > 0.9 { theme::RED } else { lit });
                y += 70.0;
            }
        }
        Part::System => {
            let r = R::new(x, y, w, 72.0);
            ui.card(r);
            ui.p.icon("monitor", x + 34.0, r.cy(), 32.0, lit);
            ui.p.text(&s.sys.host, R::new(x + 66.0, y + 13.0, w - 84.0, 24.0), 15.0, 700, t.text, Align::Left);
            ui.p.text(&s.sys.os, R::new(x + 66.0, y + 38.0, w - 84.0, 18.0), 11.5, 500, t.text2, Align::Left);
            y += 84.0;
            let mut rows: Vec<(&str, String)> = vec![
                ("Usuário", s.sys.user.clone()),
                ("Ligado há", win::duration(s.sys.uptime)),
                ("Processos", s.ram.processes.to_string()),
                ("Placa-mãe", s.sys.board.clone()),
                ("BIOS", s.sys.bios.clone()),
            ];
            for screen in &s.sys.screens {
                rows.push(("Tela", screen.clone()));
            }
            y = specs(ui, x, y, w, &rows);
        }
    }
    a.max(y)
}
