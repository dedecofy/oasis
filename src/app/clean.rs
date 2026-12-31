use super::*;
use crate::config::{EV_CLEAN, EV_RAM};
use crate::tools::Job;

struct Fill {
    used: f32,
    cached: f32,
    goal: f32,
}

fn tank(ui: &mut Ui, local: &mut Local, r: R, fill: Fill, color: Color, busy: bool, lively: bool) -> Option<usize> {
    let t = ui.t;
    let line = |v: f32| r.bottom() - r.h * v.clamp(0.0, 1.0);
    let (top, high) = (line(fill.used), line(fill.used + fill.cached));

    if lively && !ui.calm {
        let (mx, my) = (ui.input.x, ui.input.y);
        let (px, py) = local.pointer;
        if ui.hover(r) && r.inset(-20.0).has(px, py) {
            let near = (-((my - top) / 26.0).powi(2)).exp();
            let (dx, dy) = ((mx - px).clamp(-40.0, 40.0), (my - py).clamp(-40.0, 40.0));
            if near > 0.05 && dx.abs() + dy.abs() > 0.3 {
                local.ripple.stroke((mx - r.x) / r.w, dx * near * 5.0, -dy * near * 7.5);
            }
        }
        if ui.hover(r) && ui.input.pressed {
            local.ripple.stroke((ui.input.x - r.x) / r.w, 0.0, -210.0);
        }
        if local.shove.abs() > 1.0 {
            local.ripple.slosh(0.0, (-local.shove * 0.22).clamp(-170.0, 170.0));
        }
        let moved = (top - local.level).clamp(-6.0, 6.0);
        if local.level > 0.0 && (fill.goal - fill.used).abs() > 0.025 {
            local.ripple.slosh(0.0, moved * 2.2);
        }
        if busy {
            local.ripple.slosh(0.0, (local.phase * 1.2).sin() * 150.0 * ui.dt);
        }
    }
    local.pointer = (ui.input.x, ui.input.y);
    local.level = top;
    if local.ripple.step(ui.dt) {
        ui.st.animating = true;
    }

    let over = ui.hover(r).then(|| if ui.input.y >= top { 0 } else if ui.input.y >= high { 1 } else { 2 });
    ui.p.rrect(r, 8.0, t.bg.mix(t.card, 0.35));
    ui.p.clip_round(r, 8.0);
    let surface = |level: f32, k: f32| {
        let n = (r.w / 3.0).ceil() as usize;
        (0..=n)
            .map(|i| {
                let u = i as f32 / n as f32;
                (r.x + u * r.w, level - local.ripple.at(u) * k)
            })
            .collect::<Vec<_>>()
    };
    let glint = if t.dark { theme::WHITE } else { theme::BLACK };
    for (layer, level, k, body, edge) in [
        (1, high, 0.55, color.alpha(0.24), color.alpha(0.55)),
        (0, top, 1.0, color, color.mix(theme::WHITE, 0.5)),
    ] {
        if layer == 1 && fill.cached < 0.005 {
            continue;
        }
        let edge_line = surface(level, k);
        let mut body_line = edge_line.clone();
        body_line.push((r.right(), r.bottom()));
        body_line.push((r.x, r.bottom()));
        if layer == 0 {
            let mut face: Vec<_> = (0..=40)
                .map(|i| {
                    let u = i as f32 / 40.0;
                    (r.x + u * r.w, level - 7.0 - local.ripple.at(1.0 - u) * 0.35 - local.ripple.at(u) * 0.3)
                })
                .collect();
            face.extend(edge_line.iter().rev());
            ui.p.path(&face, true, Some(color.mix(theme::WHITE, 0.2)), None);
        }
        let body = if over == Some(layer) { Color { a: body.a, ..body.mix(glint, 0.1) } } else { body };
        ui.p.path(&body_line, true, Some(body), None);
        if layer == 0 {
            let deep = R::new(r.x, level + 16.0, r.w, (r.bottom() - level - 16.0).max(1.0));
            ui.p.gradient(deep, 0.0, theme::BLACK.alpha(0.0), theme::BLACK.alpha(0.3));
        }
        ui.p.path(&edge_line, false, None, Some((1.3, edge)));
    }
    ui.p.unclip_round();
    for i in 1..4 {
        let y = r.y + r.h * i as f32 / 4.0;
        ui.p.line(r.right() - 7.0, y, r.right() - 1.0, y, 1.0, t.text.alpha(0.35));
    }
    ui.p.stroke(r.inset(0.5), 7.5, 1.0, t.line);
    over
}

fn memory(ui: &mut Ui, d: &mut Data, local: &mut Local, out: &mut Vec<Do>, x: f32, y: f32, w: f32) -> f32 {
    let t = ui.t;
    let ram = &d.snap.ram;
    let busy = d.tools.job == Job::Boost;
    let color = theme::palette(d.cfg.ev_color[EV_CLEAN]).mix(theme::BLACK, if t.dark { 0.42 } else { 0.18 });
    let r = R::new(x, y, w, 390.0);
    panel(ui, r, "memory", "Memória", &format!("{} no total", win::bytes(ram.total)));

    let total = ram.total.max(1) as f32;
    let cached = ram.cached.min(ram.avail);
    let empty = ram.avail - cached;
    let fill = Fill {
        used: ui.value(id("water", 0), 0.0, ram.used as f32 / total),
        cached: ui.value(id("water", 1), 0.0, cached as f32 / total),
        goal: ram.used as f32 / total,
    };
    let used = fill.used;
    let tank_r = R::new(x + 16.0, y + 102.0, w - 32.0 - 26.0, 138.0);
    let lively = d.cfg.water;
    let over = tank(ui, local, tank_r, fill, color, busy, lively);
    let gb = (total / 1_073_741_824.0).round();
    for i in 0..3 {
        let ty = tank_r.y + tank_r.h * i as f32 / 2.0;
        let v = gb * (1.0 - i as f32 / 2.0);
        ui.p.text(&format!("{v:.0}"), R::new(tank_r.right() + 2.0, ty - 8.0, 24.0, 16.0), 10.0, 500, t.text2, Align::Right);
    }

    let layers = [
        ("Em uso", ram.used, "ocupada pelos programas"),
        ("Em cache", cached, "liberada quando faltar espaço"),
        ("Vazia", empty, "sem nada guardado"),
    ];
    let pick = over.unwrap_or(0);
    let share = if pick == 0 { used } else { layers[pick].1 as f32 / total };
    ui.p.text(&format!("{:.0}%", share * 100.0), R::new(x + 16.0, y + 48.0, 96.0, 42.0), 34.0, 700, t.text, Align::Left);
    ui.p.text(layers[pick].0, R::new(x + 108.0, y + 51.0, w - 124.0, 18.0), 12.5, 600, t.text, Align::Left);
    ui.p.text(layers[pick].2, R::new(x + 108.0, y + 69.0, w - 124.0, 16.0), 11.0, 500, t.text2, Align::Left);

    let third = (w - 32.0) / 3.0;
    for (i, (name, v, _)) in layers.into_iter().enumerate() {
        let cx = x + 16.0 + i as f32 * third;
        let cy = y + 252.0;
        let dot = R::new(cx, cy + 5.0, 9.0, 9.0);
        match i {
            0 => ui.p.rrect(dot, 2.5, color),
            1 => ui.p.rrect(dot, 2.5, color.alpha(0.4)),
            _ => ui.p.stroke(dot.inset(0.5), 2.0, 1.0, t.text2),
        }
        let ink = if over.is_none() || over == Some(i) { t.text } else { t.text2 };
        ui.p.text(name, R::new(cx + 15.0, cy, third - 15.0, 18.0), 11.0, 500, t.text2, Align::Left);
        ui.p.text(&win::bytes(v), R::new(cx + 15.0, cy + 17.0, third - 15.0, 20.0), 13.0, 600, ink, Align::Left);
    }
    let label = if busy { "Liberando…" } else { "Liberar memória" };
    if ui.button(id("boost", 0), R::new(x + 16.0, y + 306.0, w - 32.0, 38.0), label, "", Kind::Primary) && d.tools.job == Job::Idle {
        out.push(Do::Boost);
    }
    let note = match &local.result {
        Some((text, at)) if at.elapsed().as_secs() < 12 => (text.as_str(), theme::GREEN),
        _ if d.elevated => ("Limpeza profunda ativa (administrador)", t.text2),
        _ => (os("Como administrador a limpeza vai mais fundo", "O programa que está na frente não é tocado"), t.text2),
    };
    ui.p.text(note.0, R::new(x + 8.0, y + 352.0, w - 16.0, 20.0), 11.0, 500, note.1, Align::Center);
    r.bottom() + 12.0
}

fn automatic(ui: &mut Ui, d: &mut Data, x: f32, y: f32, w: f32) -> f32 {
    let y = section(ui, x, y, "Automático");
    let c = &mut *d.cfg;
    let mut rows = Rows::new(ui, x, y, w, 4);
    rows.toggle(ui, "memory", "Liberar memória sozinho", "Quando passar do limite, no máximo a cada 5 minutos", &mut c.auto_ram);
    let v = format!("{:.0}%", c.ram_limit);
    rows.slider(ui, "speed", "Limite de memória", "A partir daqui o Oásis libera e avisa", &v, &mut c.ram_limit, 50.0, 99.0, 1.0);
    rows.toggle(ui, "bell", "Avisar com a memória cheia", "Mostra na ilha quando passar do limite", &mut c.ev_on[EV_RAM]);
    rows.toggle(ui, "gamepad", "Liberar ao abrir um jogo", "Dá mais espaço para o jogo carregar", &mut c.game_boost);
    rows.end()
}

pub type Link = (&'static str, &'static str, &'static str, &'static str, &'static str);
#[cfg(windows)]
const FASTER: [Link; 6] = [
    ("Modo de Jogo", "Prioridade para o jogo aberto", "gamepad", "ms-settings:gaming-gamemode", ""),
    ("Efeitos visuais", "Menos animações, mais resposta", "sparkle", "SystemPropertiesPerformance.exe", ""),
    ("Gráficos por app", "Qual placa cada app usa", "graphics-card", "ms-settings:display-advancedgraphics", ""),
    ("Inicialização", "O que abre com o Windows", "rocket", "ms-settings:startupapps", ""),
    ("Otimizar unidades", "TRIM no SSD, desfragmentar HD", "drive", "dfrgui.exe", ""),
    ("Tarefas", "O que está pesando agora", "list", "taskmgr.exe", ""),
];
#[cfg(windows)]
const UPKEEP: [Link; 6] = [
    ("Armazenamento", "Uso do disco por tipo", "folder", "ms-settings:storagesense", ""),
    ("Limpeza de disco", "Arquivos antigos do sistema", "broom", "cleanmgr.exe", ""),
    ("Apps instalados", "Desinstalar programas", "apps", "ms-settings:appsfeatures", ""),
    ("Windows Update", "Buscar atualizações", "update", "ms-settings:windowsupdate", ""),
    ("Ponto de restauração", "Voltar se algo der errado", "shield", "SystemPropertiesProtection.exe", ""),
    ("Histórico de falhas", "Travamentos por dia", "warning", "perfmon.exe", "/rel"),
];

#[cfg(target_os = "linux")]
use tools::{FASTER, UPKEEP};

fn links(ui: &mut Ui, title: &str, list: &[Link], x: f32, y: f32, w: f32) -> f32 {
    let t = ui.t;
    let list: Vec<&Link> = list.iter().filter(|l| win::can_open(l.3)).collect();
    if list.is_empty() {
        return y;
    }
    let y = section(ui, x, y, title);
    let cols = 3;
    let cw = (w - 10.0 * (cols - 1) as f32) / cols as f32;
    for (i, (name, desc, icon, target, args)) in list.iter().copied().enumerate() {
        let r = R::new(x + (i % cols) as f32 * (cw + 10.0), y + (i / cols) as f32 * 64.0, cw, 54.0);
        let clicked = ui.card_button(id(name, 7), r);
        ui.p.icon(icon, r.x + 26.0, r.cy(), 20.0, t.text2.mix(t.text, 0.5));
        ui.p.text(name, R::new(r.x + 50.0, r.y + 9.0, r.w - 56.0, 19.0), 12.5, 600, t.text, Align::Left);
        ui.p.text(desc, R::new(r.x + 50.0, r.y + 28.0, r.w - 56.0, 16.0), 11.0, 500, t.text2, Align::Left);
        ui.p.pop();
        if clicked {
            win::shell_open(target, args, "open");
        }
    }
    y + list.len().div_ceil(cols) as f32 * 64.0 + 8.0
}
fn files(ui: &mut Ui, d: &Data, local: &mut Local, out: &mut Vec<Do>, x: f32, y: f32, w: f32) -> f32 {
    let t = ui.t;
    let color = theme::palette(d.cfg.ev_color[EV_CLEAN]);
    match d.tools.job {
        Job::Scan | Job::Clean => {
            let r = R::new(x, y, w, 390.0);
            panel(ui, r, "trash", "Arquivos desnecessários", "");
            let (cx, cy) = (r.cx(), y + 186.0);
            if d.tools.job == Job::Scan {
                let turn = (local.phase * 0.22).fract();
                ui.p.ring(cx, cy, 34.0, 5.0, t.card2);
                ui.p.arc(cx, cy, 34.0, turn, 0.28, 5.0, color);
                ui.p.icon("folder", cx, cy, 28.0, t.text);
                ui.p.text("Analisando arquivos…", R::new(x, cy + 48.0, w, 22.0), 13.0, 600, t.text, Align::Center);
            } else {
                let swing = (local.phase * 1.5).sin();
                let bx = cx + swing * 60.0;
                ui.p.push(bx, cy - 24.0, 1.0, swing * 24.0);
                ui.p.icon("broom", bx, cy, 58.0, color);
                ui.p.pop();
                ui.p.line(x + 80.0, cy + 38.0, x + w - 80.0, cy + 38.0, 2.0, t.line);
                ui.p.text("Varrendo os arquivos…", R::new(x, cy + 50.0, w, 22.0), 13.0, 600, t.text, Align::Center);
            }
            r.bottom() + 12.0
        }
        _ if !d.tools.scanned => {
            let r = R::new(x, y, w, 390.0);
            panel(ui, r, "trash", "Arquivos desnecessários", "");
            ui.p.icon("broom", r.cx(), y + 142.0, 46.0, color);
            let tw = (w - 60.0).min(400.0);
            ui.p.text_wrap(
                "Primeiro analisamos e mostramos o tamanho de cada item. Nada é apagado sem você confirmar.",
                R::new(r.cx() - tw / 2.0, y + 184.0, tw, 40.0),
                12.0,
                500,
                t.text2,
                Align::Center,
            );
            let b = R::new(r.cx() - 95.0, y + 240.0, 190.0, 38.0);
            if ui.button(id("scan", 0), b, "Analisar arquivos", "folder", Kind::Primary) && d.tools.job == Job::Idle {
                out.push(Do::Scan);
            }
            r.bottom() + 12.0
        }
        _ => {
            let list = &d.tools.categories;
            let cols = if w > 560.0 { 2 } else { 1 };
            let cw = (w - 12.0) / cols as f32;
            let rows = list.len().div_ceil(cols);
            let r = R::new(x, y, w, (48.0 + rows as f32 * 50.0 + 62.0).max(390.0));
            let bytes: u64 = list.iter().filter(|c| c.selected).map(|c| c.bytes).sum();
            let count: u32 = list.iter().filter(|c| c.selected).map(|c| c.files).sum();
            let total: u64 = list.iter().map(|c| c.bytes).sum();
            panel(ui, r, "trash", "Arquivos desnecessários", &format!("{} encontrados", win::bytes(total)));
            for (i, c) in list.iter().enumerate() {
                let cell = R::new(x + 6.0 + (i % cols) as f32 * cw, y + 46.0 + (i / cols) as f32 * 50.0, cw, 50.0);
                let locked = c.admin && !d.elevated;
                if ui.press(id("cat", i), cell).0 && !locked {
                    let mut st = d.tool_handle.lock().unwrap();
                    if let Some(item) = st.categories.get_mut(i) {
                        item.selected = !item.selected;
                    }
                }
                if ui.hover(cell) && !locked {
                    ui.p.rrect(cell.inset(2.0), 8.0, t.text.alpha(0.05));
                }
                ui.check(cell.x + 22.0, cell.cy(), c.selected && !locked, ui.lit());
                ui.p.text(c.name, R::new(cell.x + 42.0, cell.y + 7.0, cw - 122.0, 20.0), 12.0, 600, if locked { t.text2 } else { t.text }, Align::Left);
                let desc = if locked { "Precisa de administrador" } else { c.desc };
                ui.p.text(desc, R::new(cell.x + 42.0, cell.y + 26.0, cw - 52.0, 16.0), 10.5, 500, t.text2, Align::Left);
                let size = if locked { NONE.into() } else { win::bytes(c.bytes) };
                ui.p.text(&size, R::new(cell.right() - 84.0, cell.y + 7.0, 72.0, 20.0), 12.0, 600, t.text, Align::Right);
            }
            let by = r.bottom() - 52.0;
            ui.p.line(x + 16.0, by - 8.0, r.right() - 16.0, by - 8.0, 0.7, t.line);
            ui.p.text(&format!("{count} arquivos marcados"), R::new(x + 18.0, by, 200.0, 38.0), 11.5, 500, t.text2, Align::Left);
            if ui.button(id("scan", 1), R::new(r.right() - 316.0, by, 116.0, 38.0), "Analisar", "restart", Kind::Plain) {
                out.push(Do::Scan);
            }
            let label = if bytes > 0 { format!("Limpar {}", win::bytes(bytes)) } else { "Nada marcado".into() };
            if ui.button(id("clean", 0), R::new(r.right() - 192.0, by, 178.0, 38.0), &label, "trash", Kind::Primary) && bytes > 0 {
                let trash = list.iter().any(|c| c.id == "bin" && c.selected && c.bytes > 0);
                local.sheet = Some(Sheet {
                    title: format!("Apagar {}?", win::bytes(bytes)),
                    message: format!(
                        "{count} arquivos serão apagados de vez{}. Não dá para desfazer.",
                        if trash { ", incluindo tudo que está na Lixeira" } else { "" }
                    ),
                    confirm: "Apagar".into(),
                    action: SheetAction::Clean,
                });
            }
            r.bottom() + 12.0
        }
    }
}

pub fn draw(ui: &mut Ui, d: &mut Data, local: &mut Local, out: &mut Vec<Do>, x: f32, y: f32, w: f32) -> f32 {
    let lw = (w * 0.33).clamp(262.0, 340.0);
    let (rx, rw) = (x + lw + 12.0, w - lw - 12.0);
    let a = memory(ui, d, local, out, x, y, lw);
    let b = files(ui, d, local, out, rx, y, rw);
    let y = automatic(ui, d, x, a.max(b) + 6.0, w);
    let y = links(ui, os("Deixar o Windows mais rápido", "Deixar o sistema mais rápido"), &FASTER, x, y, w);
    links(ui, "Disco e manutenção", &UPKEEP, x, y + 6.0, w) - 18.0
}
