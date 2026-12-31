use super::*;

fn open_now(ui: &mut Ui, d: &Data, local: &mut Local, x: f32, y: f32, w: f32) -> f32 {
    let t = ui.t;
    const N: usize = 12;
    let r = R::new(x, y, w, 52.0 + N as f32 * 34.0 + 6.0);
    panel(ui, r, "apps", "Abertos agora", "");
    let seg = R::new(r.right() - 194.0, r.y + 9.0, 180.0, 28.0);
    if let Some(i) = ui.segmented(id("sort", 0), seg, &["Por memória", "Por CPU"], local.by_cpu as usize) {
        local.by_cpu = i == 1;
    }
    let mut list: Vec<_> = d.snap.procs.iter().collect();
    if local.by_cpu {
        list.sort_by(|a, b| b.cpu.total_cmp(&a.cpu));
    }
    if list.is_empty() {
        ui.p.text("Carregando…", R::new(x, y + 50.0, w, 60.0), 12.0, 500, t.text2, Align::Center);
    }
    let load = |p: &crate::sensors::Proc| if local.by_cpu { p.cpu } else { p.mem as f32 };
    let top = list.first().map_or(1.0, |p| load(p)).max(1.0);
    let name_w = (w * 0.30).max(130.0);
    let bar_x = x + 26.0 + name_w;
    let bar_w = (w - name_w - 226.0).max(20.0);
    for (i, p) in list.iter().take(N).enumerate() {
        let row = R::new(x + 6.0, y + 50.0 + i as f32 * 34.0, w - 12.0, 34.0);
        if ui.hover(row) {
            ui.p.rrect(row, 8.0, t.text.alpha(0.05));
        }
        ui.p.text(&p.name, R::new(x + 18.0, row.y, name_w, row.h), 12.0, 600, t.text, Align::Left);
        meter(ui, id("proc", i), R::new(bar_x, row.cy() - 2.0, bar_w, 4.0), load(p) / top, ui.lit());
        ui.p.text(&win::bytes(p.mem), R::new(x + w - 188.0, row.y, 74.0, row.h), 12.0, 600, t.text, Align::Right);
        ui.p.text(&format!("{:.0}% CPU", p.cpu), R::new(x + w - 110.0, row.y, 60.0, row.h), 11.0, 500, t.text2, Align::Right);
        if tools::protected(&p.name) {
            continue;
        }
        let b = R::new(x + w - 42.0, row.y + 4.0, 26.0, 26.0);
        let (clicked, k) = ui.press(id("kill", i), b);
        let over = ui.hover(b);
        if over {
            ui.p.circle(b.cx(), b.cy(), 13.0 * k, theme::RED);
        }
        ui.p.icon("close", b.cx(), b.cy(), 17.0, if over { theme::WHITE } else { t.text2 });
        if clicked {
            local.sheet = Some(Sheet {
                title: format!("Encerrar {}?", p.name),
                message: "Trabalho não salvo neste programa será perdido.".into(),
                confirm: "Encerrar".into(),
                action: SheetAction::Kill(p.pids.clone(), p.name.clone()),
            });
        }
    }
    r.bottom() + 12.0
}

fn startup(ui: &mut Ui, d: &Data, local: &mut Local, x: f32, y: f32, w: f32) -> f32 {
    let t = ui.t;
    let n = local.cache.startup.len();
    let on = local.cache.startup.iter().filter(|s| s.enabled).count();
    let r = R::new(x, y, w, 50.0 + n.max(1) as f32 * 46.0 + 6.0);
    panel(ui, r, "rocket", os("Iniciam com o Windows", "Iniciam com o sistema"), &format!("{on} de {n} ligados"));
    if n == 0 {
        ui.p.text("Nenhum programa", R::new(x, y + 48.0, w, 46.0), 12.0, 500, t.text2, Align::Center);
    }
    let mut change = None;
    for (i, item) in local.cache.startup.iter().enumerate() {
        let ry = y + 48.0 + i as f32 * 46.0;
        let locked = item.machine && !d.elevated;
        ui.p.text(&item.name, R::new(x + 18.0, ry + 5.0, w - 92.0, 20.0), 12.0, 600, if item.enabled { t.text } else { t.text2 }, Align::Left);
        let sub = if locked { "De todos os usuários: precisa de administrador" } else { &item.command };
        ui.p.text(sub, R::new(x + 18.0, ry + 24.0, w - 92.0, 16.0), 10.5, 500, t.text2, Align::Left);
        let before = ui.enabled;
        ui.enabled = before && !locked;
        if ui.toggle(id("start", i), x + w - 58.0, ry + 12.0, item.enabled) {
            change = Some(i);
        }
        ui.enabled = before;
    }
    if let Some(i) = change {
        let item = &local.cache.startup[i];
        if !tools::set_startup(item, !item.enabled) {
            local.toast = Some(("Não foi possível alterar".into(), theme::RED, Instant::now()));
        }
        local.cache.startup = tools::startup_list();
    }
    r.bottom() + 12.0
}

pub fn draw(ui: &mut Ui, d: &mut Data, local: &mut Local, x: f32, y: f32, w: f32) -> f32 {
    let left = ((w - 12.0) * 0.58).floor();
    let a = open_now(ui, d, local, x, y, left);
    let (rx, rw) = (x + left + 12.0, w - left - 12.0);
    let b = startup(ui, d, local, rx, y, rw);
    a.max(b)
}
