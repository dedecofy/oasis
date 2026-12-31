use super::*;
use crate::config::{INTERVALS, INTERVAL_NAMES};

fn looks(ui: &mut Ui, d: &mut Data, local: &mut Local, x: f32, mut y: f32, w: f32) -> f32 {
    let t = ui.t;
    let c = &mut *d.cfg;
    let lit = ui.lit();

    y = section(ui, x, y, "Tema");
    let cw = (w - 36.0) / 4.0;
    for (i, name) in theme::THEMES.iter().enumerate() {
        let r = R::new(x + i as f32 * (cw + 12.0), y, cw, 116.0);
        let (clicked, k) = ui.press(id("theme", i), r);
        if clicked {
            c.theme = i as u8;
        }
        let look = theme::make(i as u8, c.accent, false, false);
        let mini = R::new(r.x, y, cw, 88.0);
        ui.p.push(mini.cx(), mini.cy(), k, 0.0);
        ui.p.clip_round(mini, 10.0);
        ui.p.rrect(mini, 0.0, look.bg);
        if i == 3 {
            ui.p.rrect(R::new(mini.cx(), mini.y, mini.w / 2.0, mini.h), 0.0, theme::hex(0xF2F2F7));
        }
        let side = mini.w * 0.24;
        ui.p.rrect(R::new(mini.x, mini.y, side, mini.h), 0.0, look.bg.mix(look.card, 0.55));
        for k in 0..3 {
            let row = R::new(mini.x + 8.0, mini.y + 14.0 + k as f32 * 15.0, side - 16.0, 6.0);
            ui.p.rrect(row, 3.0, if k == 0 { look.accent.alpha(0.8) } else { look.text2.alpha(0.4) });
        }
        let (cx, half) = (mini.x + side + 9.0, (mini.w - side - 26.0) / 2.0);
        for k in 0..2 {
            let card = if i == 3 && k == 1 { theme::WHITE } else { look.card };
            ui.p.rrect(R::new(cx + k as f32 * (half + 8.0), mini.y + 12.0, half, 26.0), 5.0, card);
        }
        ui.p.rrect(R::new(cx, mini.y + 46.0, half * 2.0 + 8.0, 30.0), 5.0, look.card);
        ui.p.unclip_round();
        let sel = c.theme == i as u8;
        ui.p.stroke(mini.inset(if sel { -1.0 } else { 0.5 }), 10.0, if sel { 2.4 } else { 1.0 }, if sel { lit } else { t.line });
        ui.p.pop();
        ui.p.text(name, R::new(r.x, y + 94.0, cw, 18.0), 11.5, 600, if sel { t.text } else { t.text2 }, Align::Center);
    }
    y += 130.0;

    let mut rows = Rows::new(ui, x, y, w, 3);
    swatches(ui, &mut rows, "Cor de destaque", "Botões, seleções e gráficos", &mut c.accent);
    rows.toggle(ui, "star", "Cada informação com sua cor", "CPU azul, GPU verde, memória roxa…", &mut c.color_metrics);
    let mut scale = local.scale_pending.unwrap_or(c.ui_scale);
    let before = scale;
    let v = format!("{:.0}%", scale * 100.0);
    rows.slider(ui, "window", "Zoom da janela", "Aplica ao soltar", &v, &mut scale, 0.8, 1.5, 0.05);
    if (scale - before).abs() > 0.001 {
        local.scale_pending = Some(scale);
    }
    y = rows.end();

    y = section(ui, x, y, "Animações");
    let mut rows = Rows::new(ui, x, y, w, 5);
    let v = format!("{}×", win::dec(c.speed, 1));
    rows.slider(ui, "speed", "Velocidade", "Ritmo das animações", &v, &mut c.speed, 0.5, 2.0, 0.1);
    let v = format!("{:.0}%", c.bounce * 100.0);
    rows.slider(ui, "drop", "Elasticidade", "Quanto a ilha balança ao abrir e fechar", &v, &mut c.bounce, 0.0, 1.0, 0.05);
    rows.toggle(ui, "drop", "Ondas e gotas", "A superfície da ilha reage a toques e movimento", &mut c.water);
    let fps = [0u32, 120, 144, 165, 200];
    let sel = fps.iter().position(|&f| f == c.anim_fps).unwrap_or(0);
    if let Some(i) = rows.choice(ui, "frame", "Quadros por segundo", "Auto segue o monitor, de 120 a 200", &["Auto", "120", "144", "165", "200"], sel) {
        c.anim_fps = fps[i];
    }
    if cfg!(windows) {
        rows.toggle(ui, "graphics-card", "Janela pela placa de vídeo", "Mais fluida; usa cerca de 45 MB a mais com a janela aberta", &mut c.gpu);
    }
    rows.end() - 18.0
}

fn data(ui: &mut Ui, d: &mut Data, x: f32, mut y: f32, w: f32) -> f32 {
    let c = &mut *d.cfg;
    y = section(ui, x, y, "Leitura dos sensores");
    let mut rows = Rows::new(ui, x, y, w, 2);
    let sel = INTERVALS.iter().position(|&f| f == c.interval_ms).unwrap_or(3);
    if let Some(i) = rows.choice(ui, "clock", "Atualizar a cada", "Menos vezes gasta menos processador", &INTERVAL_NAMES, sel) {
        c.interval_ms = INTERVALS[i];
    }
    let window = [10u32, 20, 60];
    let sel = window.iter().position(|&f| f == c.fps_window).unwrap_or(1);
    if let Some(i) = rows.choice(ui, "gamepad", "Janela do 1% e do 0,1% low", "Quanto tempo de jogo entra na conta", &["10 s", "20 s", "60 s"], sel) {
        c.fps_window = window[i];
    }
    y = rows.end();

    y = section(ui, x, y, "Estimativa de consumo");
    let mut rows = Rows::new(ui, x, y, w, 4);
    let v = if c.cpu_tdp < 1.0 { "auto".to_string() } else { format!("{:.0} W", c.cpu_tdp) };
    rows.slider(ui, "cpu", "TDP do processador", "Usado quando não há sensor de watts", &v, &mut c.cpu_tdp, 0.0, 250.0, 5.0);
    let v = format!("{:.0} W", c.base_watts);
    rows.slider(ui, "server", "Demais peças", "Placa-mãe, discos e ventoinhas", &v, &mut c.base_watts, 0.0, 150.0, 5.0);
    let v = format!("{:.0}%", c.psu_eff * 100.0);
    rows.slider(ui, "plug", "Eficiência da fonte", "Entra no consumo total", &v, &mut c.psu_eff, 0.6, 1.0, 0.01);
    let v = money(c.price_kwh as f64);
    rows.slider(ui, "wallet", "Preço do kWh", "Está na sua conta de luz", &v, &mut c.price_kwh, 0.0, 3.0, 0.05);
    rows.end() - 18.0
}

fn system(ui: &mut Ui, d: &mut Data, local: &mut Local, out: &mut Vec<Do>, x: f32, mut y: f32, w: f32) -> f32 {
    let t = ui.t;
    let elevated = d.elevated;
    let c = &mut *d.cfg;
    y = section(ui, x, y, os("Windows", "Sistema"));
    let mut rows = Rows::new(ui, x, y, w, 5);
    if crate::install::managed() {
        rows.row(ui, "install", "Instalado pelo sistema", "Para tirar, use o gerenciador de pacotes", 0.0);
    } else if local.installed {
        let r = rows.row(ui, "install", "Instalado como app", os("No menu Iniciar e na lista de apps do Windows", "No menu de aplicativos"), 130.0);
        if ui.button(id("uninst", 0), R::new(r.x, r.cy() - 17.0, r.w, 34.0), "Desinstalar", "", Kind::Plain) {
            local.sheet = Some(Sheet {
                title: "Desinstalar o Oásis?".into(),
                message: os("O programa e os atalhos saem do Windows. Seus ajustes ficam guardados.", "O programa e os atalhos saem do sistema. Seus ajustes ficam guardados.").into(),
                confirm: "Desinstalar".into(),
                action: SheetAction::Uninstall,
            });
        }
    } else {
        let r = rows.row(ui, "install", "Instalar como app", os("Menu Iniciar, busca e lista de apps do Windows", "Menu de aplicativos e busca"), 130.0);
        if ui.button(id("inst", 0), R::new(r.x, r.cy() - 17.0, r.w, 34.0), "Instalar", "", Kind::Primary) {
            out.push(Do::Install);
        }
    }
    let mut auto = local.cache.autostart;
    rows.toggle(ui, "rocket", os("Iniciar com o Windows", "Iniciar com o sistema"), "Abre sozinho quando o PC liga", &mut auto);
    if auto != local.cache.autostart {
        local.cache.autostart = auto;
        out.push(Do::Autostart(auto));
    }
    rows.toggle(ui, "eye", "Abrir só com a ilha", "A janela fica guardada na bandeja", &mut c.start_hidden);
    rows.toggle(ui, "collapse", "Fechar manda para a bandeja", "O X não encerra o Oásis", &mut c.close_to_tray);
    let keys = "Ctrl+Shift+G mostra a ilha; Ctrl+Shift+L atravessa cliques";
    let keys = if crate::plat::hotkeys_everywhere() { keys } else { "No Wayland só valem com a janela do Oásis em uso" };
    rows.toggle(ui, "keyboard", "Atalhos do teclado", keys, &mut c.hotkeys);
    y = rows.end();

    y = section(ui, x, y, "Avançado");
    let mut rows = Rows::new(ui, x, y, w, 3);
    let r = rows.row(ui, "sparkle", "Tutorial", "O que o Oásis faz e como usar", 130.0);
    if ui.button(id("tour", 0), R::new(r.x, r.cy() - 17.0, r.w, 34.0), "Ver de novo", "", Kind::Plain) {
        local.tour = Some(0);
    }
    if cfg!(target_os = "linux") {
        let (name, desc) = tools::cpu_sensor(d.snap.cpu.watts_real);
        rows.row(ui, "shield", name, desc, 0.0);
    } else if elevated {
        rows.row(ui, "shield", "Aberto como administrador", "FPS e limpeza profunda liberados", 0.0);
    } else {
        let r = rows.row(ui, "shield", "Permissão de administrador", "Libera o FPS e a limpeza profunda", 130.0);
        if ui.button(id("adm", 0), R::new(r.x, r.cy() - 17.0, r.w, 34.0), "Reabrir", "", Kind::Plain) {
            out.push(Do::Elevate);
        }
    }
    let r = rows.row(ui, "restart", "Restaurar padrão", "Volta todos os ajustes ao original", 130.0);
    if ui.button(id("reset", 0), R::new(r.x, r.cy() - 17.0, r.w, 34.0), "Restaurar", "", Kind::Plain) {
        local.sheet = Some(Sheet {
            title: "Restaurar padrões?".into(),
            message: "Temas, métricas, posição da ilha e todos os ajustes voltam ao original.".into(),
            confirm: "Restaurar".into(),
            action: SheetAction::Reset,
        });
    }
    y = rows.end();

    ui.card(R::new(x, y, w, 64.0));
    ui.p.icon("palm", x + 36.0, y + 32.0, 34.0, t.text);
    ui.p.text("Produzido por: Dedecofy", R::new(x + 66.0, y, w - 82.0, 64.0), 13.5, 600, t.text, Align::Left);
    y + 64.0
}
pub fn draw(ui: &mut Ui, d: &mut Data, local: &mut Local, out: &mut Vec<Do>, x: f32, mut y: f32, w: f32) -> f32 {
    let names = ["Aparência", "Dados e consumo", "Sistema"];
    if let Some(i) = ui.tabs(id("settab", 0), R::new(x, y, w, 38.0), &names, local.settings_tab) {
        local.settings_tab = i;
    }
    y += 52.0;
    match local.settings_tab {
        0 => looks(ui, d, local, x, y, w),
        1 => data(ui, d, x, y, w),
        _ => system(ui, d, local, out, x, y, w),
    }
}
