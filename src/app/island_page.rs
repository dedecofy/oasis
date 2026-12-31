use super::*;
use crate::config::*;
use crate::island::Ctx;
use crate::metrics::{self, M};
use crate::panel::{self, Look, Pen};

fn material(ui: &mut Ui, r: R, rad: f32, look: &Look) {
    if look.neon {
        ui.p.stroke(r.inset(-2.5), rad + 2.5, 5.0, look.rim.alpha(0.25));
    }
    ui.p.gradient(r, rad, look.top, look.bottom);
    if look.inner.a > 0.0 {
        ui.p.stroke(r.inset(3.0), rad - 3.0, 5.0, look.inner.alpha(look.inner.a * 0.35));
    }
    ui.p.stroke(r.inset(0.7), rad - 0.7, 1.3, look.rim);
}

fn halo(ui: &mut Ui, r: R, c: &Config, time: f32) {
    if c.glow_mode == 0 || c.glow <= 0.0 {
        return;
    }
    let (a, b) = (theme::palette(c.glow_a), theme::palette(c.glow_b));
    let few = |v: f32| (v * 48.0).round() / 48.0;
    let spots = ((r.w / r.h.max(1.0)) * 2.0).round().clamp(3.0, 14.0) as usize;
    for i in 0..spots {
        let along = (i as f32 + 0.5) / spots as f32;
        for (edge, y) in [(0.0, r.y + 4.0), (1.0, r.bottom() - 4.0)] {
            let color = match c.glow_mode {
                1 => a,
                2 => a.mix(b, few(((time / 2.4 * std::f32::consts::TAU).sin() * 1.6).clamp(-1.0, 1.0) * 0.5 + 0.5)),
                3 => a.mix(b, few(((along - 0.15) / 0.7).clamp(0.0, 1.0))),
                _ => crate::liquid::hue(few((if edge == 0.0 { along } else { 2.0 - along }) * 0.5 - time / 3.5).rem_euclid(1.0)),
            };
            ui.p.glow(r.x + r.w * along, y, 30.0, color.alpha(0.5 * c.glow));
        }
    }
}

fn preview(ui: &mut Ui, d: &Data, r: R, clock: f32) {
    let seen = !ui.calm && r.bottom() > ui.view.y && r.y < ui.view.bottom();
    ui.st.ambient |= seen;
    ui.st.spot = Some(r);
    scene::draw(ui, r, 12.0, clock);
    let look = Look::of(d.cfg, &d.theme);
    let ctx = Ctx { cfg: d.cfg, theme: &d.theme, snap: d.snap, media: d.media, gfx: ui.p.gfx, extra: d.extra };
    let mut pen = Pen { c: &ctx, defer_art: false, art: Vec::new(), look, hits: Vec::new(), mouse: (-1.0, -1.0), held: None, base: 1.0, page: 1.0, tab: 0.0, spin: 0.0, beat: 0.0, pop: None };
    let (w, h) = panel::overlay_size(&ctx, 0.0);
    let (tw, th) = panel::overlay_size(&ctx, 1.0);
    let turns = d.cfg.layout < 2;
    let room = if turns { r.w - 170.0 } else { r.w - 40.0 };
    let k = (room / w).min((r.h - 28.0) / h).min(1.25);
    let cx = if turns { r.x + 20.0 + room / 2.0 } else { r.cx() };
    ui.p.push(0.0, 0.0, k, 0.0);
    ui.p.translate(cx / k - w / 2.0, r.cy() / k - h / 2.0);
    halo(ui, R::new(0.0, 0.0, w, h), d.cfg, clock);
    material(ui, R::new(0.0, 0.0, w, h), (h / 2.0).min(19.0), &look);
    pen.overlay(ui.p, w, h, 0.0);
    ui.p.pop();
    ui.p.pop();
    if turns {
        let k = ((r.h - 16.0) / th).min(0.9);
        ui.p.clip_round(r, 12.0);
        ui.p.push(0.0, 0.0, k, 0.0);
        ui.p.translate(r.right() / k - tw, r.cy() / k - th / 2.0);
        material(ui, R::new(0.0, 0.0, tw + 30.0, th), 19.0, &look);
        pen.overlay(ui.p, tw, th, 1.0);
        ui.p.pop();
        ui.p.pop();
        ui.p.unclip_round();
    }
}

fn badge(ui: &mut Ui, key: u64, r: R, list: &mut Vec<M>, m: M, max: usize) {
    let t = ui.t;
    let order = list.iter().position(|v| *v == m);
    let (clicked, k) = ui.press(key, r);
    let on = ui.anim(key ^ 0x77, if order.is_some() { 1.0 } else { 0.0 }).clamp(0.0, 1.0);
    let lit = ui.lit();
    ui.p.push(r.cx(), r.cy(), k, 0.0);
    ui.p.rrect(r, 7.0, t.card2.mix(lit, on));
    if ui.hover(r) {
        ui.p.stroke(r.inset(0.5), 6.5, 1.2, lit.alpha(0.8));
    }
    match order {
        Some(n) => {
            let ink = if lit.luma() > 0.6 { theme::BLACK } else { theme::WHITE };
            ui.p.text(&format!("{}", n + 1), r, 11.0, 700, ink, Align::Center);
        }
        None => ui.p.text("+", r, 12.0, 600, t.text2, Align::Center),
    }
    ui.p.pop();
    if clicked {
        if let Some(i) = order {
            list.remove(i);
        } else if list.len() < max {
            list.push(m);
        }
    }
}

fn content(ui: &mut Ui, c: &mut Config, x: f32, mut y: f32, w: f32) -> f32 {
    let t = ui.t;
    let mut rows = Rows::new(ui, x, y, w, 3);
    if let Some(i) = rows.choice(ui, "layers", "Formato", "Nos lados da tela, pílula e barra ficam na vertical", &LAYOUTS, c.layout as usize) {
        c.layout = i as u8;
    }
    if let Some(i) = rows.choice(ui, "star", "Identificar por", "O que vem antes de cada valor", &["Ícones", "Siglas"], c.siglas as usize) {
        c.siglas = i == 1;
    }
    if let Some(i) = rows.choice(ui, "speed", "Números", "Como o valor muda", &["Contando", "Instantâneo"], usize::from(!c.contando)) {
        c.contando = i == 0;
    }
    y = rows.end();

    y = section(ui, x, y, "O que mostrar");
    ui.p.text("O número é a ordem. Notch e solta: até 10. Expandida: até 12.", R::new(x + 120.0, y - 27.0, w - 122.0, 20.0), 11.0, 500, t.text2, Align::Right);
    let cols = if w > 760.0 { 3 } else { 2 };
    let n = metrics::ALL.len().div_ceil(cols);
    let cw = (w - 12.0) / cols as f32;
    let h = 36.0 + n as f32 * 34.0;
    ui.card(R::new(x, y, w, h));
    for col in 0..cols {
        let cx = x + 6.0 + col as f32 * cw;
        ui.p.text("Notch", R::new(cx + cw - 98.0, y + 9.0, 44.0, 16.0), 10.0, 600, t.text2, Align::Center);
        ui.p.text("Expandida", R::new(cx + cw - 58.0, y + 9.0, 56.0, 16.0), 10.0, 600, t.text2, Align::Center);
        if col > 0 {
            ui.p.line(cx, y + 10.0, cx, y + h - 10.0, 0.7, t.line);
        }
    }
    for (i, &m) in metrics::ALL.iter().enumerate() {
        let cx = x + 6.0 + (i / n) as f32 * cw;
        let ry = y + 30.0 + (i % n) as f32 * 34.0;
        let used = c.island_metrics.contains(&m) || c.overlay_metrics.contains(&m);
        ui.p.icon(m.icon(), cx + 22.0, ry + 17.0, 18.0, if used { ui.lit() } else { t.text2 });
        ui.p.text(m.label(), R::new(cx + 40.0, ry, cw - 142.0, 34.0), 12.0, 500, if used { t.text } else { t.text2 }, Align::Left);
        badge(ui, id("mo", i), R::new(cx + cw - 90.0, ry + 5.0, 28.0, 24.0), &mut c.overlay_metrics, m, 10);
        badge(ui, id("mi", i), R::new(cx + cw - 44.0, ry + 5.0, 28.0, 24.0), &mut c.island_metrics, m, 12);
    }
    y + h
}

fn lights(ui: &mut Ui, c: &mut Config, x: f32, mut y: f32, w: f32) -> f32 {
    y = section(ui, x, y, "Cores do brilho");
    let colors = match c.glow_mode {
        1 => 1,
        2 | 3 => 2,
        _ => 0,
    };
    let mut rows = Rows::new(ui, x, y, w, 1 + colors + usize::from(c.glow_mode != 0));
    if let Some(i) = rows.choice(ui, "sparkle", "Estilo", "Cor e movimento da luz em volta", &crate::config::GLOWS, c.glow_mode as usize) {
        c.glow_mode = i as u8;
    }
    if c.glow_mode != 0 {
        rows.toggle(ui, "eye", "Sempre aceso", "Desligado, só nos avisos", &mut c.glow_always);
    }
    if colors >= 1 {
        let (name, desc) = if colors == 1 { ("Cor", "A cor da luz") } else { ("Primeira cor", "Uma ponta da mistura") };
        swatches(ui, &mut rows, name, desc, &mut c.glow_a);
    }
    if colors == 2 {
        swatches(ui, &mut rows, "Segunda cor", "A outra ponta", &mut c.glow_b);
    }
    rows.end()
}

fn appearance(ui: &mut Ui, c: &mut Config, x: f32, mut y: f32, w: f32) -> f32 {
    let t = ui.t;
    y = section(ui, x, y, "Material");
    let n = MATERIALS.len();
    let cw = (w - 10.0 * (n - 1) as f32) / n as f32;
    for (i, name) in MATERIALS.iter().enumerate() {
        let r = R::new(x + i as f32 * (cw + 10.0), y, cw, 96.0);
        let (clicked, k) = ui.press(id("mat", i), r);
        if clicked {
            c.material = i as u8;
        }
        let sel = c.material == i as u8;
        let mini = R::new(r.x, r.y, cw, 68.0);
        ui.p.push(mini.cx(), mini.cy(), k, 0.0);
        scene::draw(ui, mini, 10.0, 0.0);
        let look = Look::material(i as u8, c.bg_opacity, &t);
        let pill = R::new(mini.x + cw * 0.14, mini.cy() - 13.0, cw * 0.72, 26.0);
        material(ui, pill, 13.0, &look);
        ui.p.circle(pill.x + 14.0, pill.cy(), 4.0, look.fg);
        ui.p.rrect(R::new(pill.x + 24.0, pill.cy() - 2.0, (pill.w - 38.0).max(6.0), 4.0), 2.0, look.fg.alpha(0.6));
        if sel {
            ui.p.stroke(mini.inset(-2.0), 12.0, 2.2, ui.lit());
        } else if ui.hover(r) {
            ui.p.stroke(mini.inset(-1.0), 11.0, 1.2, t.text2);
        }
        ui.p.pop();
        ui.p.text(name, R::new(r.x - 6.0, r.y + 74.0, cw + 12.0, 18.0), 11.5, 600, if sel { t.text } else { t.text2 }, Align::Center);
    }
    y += 112.0;
    y = section(ui, x, y, "Alça escondida");
    let cw = (w - 10.0 * (GRIPS.len() - 1) as f32) / GRIPS.len() as f32;
    for (i, name) in GRIPS.iter().enumerate() {
        let r = R::new(x + i as f32 * (cw + 10.0), y, cw, 70.0);
        let (clicked, k) = ui.press(id("grip", i), r);
        if clicked {
            c.grip = i as u8;
        }
        let sel = c.grip == i as u8;
        let mini = R::new(r.x, r.y, cw, 46.0);
        ui.p.push(mini.cx(), mini.cy(), k, 0.0);
        scene::draw(ui, mini, 10.0, 0.0);
        let look = Look::of(c, &t);
        let flap = R::new(mini.cx() - 50.0f32.min(cw * 0.42), mini.y - 14.0, 100.0f32.min(cw * 0.84), 40.0);
        ui.p.clip_round(mini, 10.0);
        material(ui, flap, 13.0, &look);
        ui.p.unclip_round();
        crate::island::grip(ui.p, i as u8, EDGE_TOP, (mini.cx(), mini.y + 16.0), false, look.fg.alpha(0.75));
        if sel {
            ui.p.stroke(mini.inset(-2.0), 12.0, 2.2, ui.lit());
        } else if ui.hover(r) {
            ui.p.stroke(mini.inset(-1.0), 11.0, 1.2, t.text2);
        }
        ui.p.pop();
        ui.p.text(name, R::new(r.x - 6.0, r.y + 50.0, cw + 12.0, 18.0), 11.5, 600, if sel { t.text } else { t.text2 }, Align::Center);
    }
    y += 86.0;
    y = lights(ui, c, x, y, w);
    y = section(ui, x, y, "Música");
    let mut rows = Rows::new(ui, x, y, w, 3 + usize::from(c.music_color == 2));
    let from = ["Do álbum", "Do tema", "Escolher"];
    if let Some(i) = rows.choice(ui, "palette", "Cor da música", "Do player e do aviso de música", &from, c.music_color as usize) {
        c.music_color = i as u8;
    }
    if c.music_color == 2 {
        swatches(ui, &mut rows, "Qual cor", "Vale para toda música", &mut c.music_pick);
    }
    if let Some(i) = rows.choice(ui, "music", "Capa", "Enquanto a música toca", &ART_STYLES, c.art_style as usize) {
        c.art_style = i as u8;
    }
    rows.toggle(ui, "transfer", "Player no notch", "Ou deslize o notch de lado para trocar", &mut c.notch_player);
    y = rows.end();
    y = section(ui, x, y, "Medidas");
    let mut rows = Rows::new(ui, x, y, w, 7);
    let pct = |v: f32| format!("{:.0}%", v * 100.0);
    let v = pct(c.island_scale);
    rows.slider(ui, "window", "Tamanho", "Da ilha inteira", &v, &mut c.island_scale, 0.7, 1.6, 0.05);
    let v = pct(c.bg_opacity);
    rows.slider(ui, "layers", "Opacidade do fundo", "Só o fundo; os números continuam nítidos", &v, &mut c.bg_opacity, 0.2, 1.0, 0.05);
    let v = pct(c.opacity);
    rows.slider(ui, "eye", "Opacidade geral", "Ctrl + rolagem sobre a ilha também muda", &v, &mut c.opacity, 0.2, 1.0, 0.05);
    let v = pct(c.glow);
    rows.slider(ui, "sparkle", "Brilho", "Força da luz em volta", &v, &mut c.glow, 0.0, 1.0, 0.05);
    let v = format!("{:.0} px", c.peek);
    rows.slider(ui, "collapse", "Quanto aparece escondida", "Altura da aba na borda", &v, &mut c.peek, 3.0, 26.0, 1.0);
    let v = format!("{:.0} px", c.peek_width);
    rows.slider(ui, "transfer", "Largura escondida", "Comprimento da aba na borda", &v, &mut c.peek_width, 60.0, 320.0, 5.0);
    rows.toggle(ui, "moon", "Sombra", "Sombra suave em volta da ilha", &mut c.shadow);
    rows.end()
}

fn behavior(ui: &mut Ui, c: &mut Config, x: f32, y: f32, w: f32) -> f32 {
    let mut rows = Rows::new(ui, x, y, w, 9);
    const PLACES: [u8; 4] = [EDGE_TOP, EDGE_LEFT, EDGE_RIGHT, FLOATING];
    let now = PLACES.iter().position(|p| *p == c.dock).unwrap_or(0);
    if let Some(i) = rows.choice(ui, "monitor", "Lugar", "Ou arraste a ilha na tela", &["Topo", "Esquerda", "Direita", "Solta"], now) {
        c.dock = PLACES[i];
        c.dock_pos = 0.5;
    }
    rows.toggle(ui, "cursor", "Abrir em duas etapas", "Um clique mostra o notch, o segundo expande tudo", &mut c.two_step);
    rows.toggle(ui, "pin", "Notch sempre à vista", "Não volta a se esconder na borda", &mut c.pinned);
    rows.toggle(ui, "lock", "Prender posição", "Não arrasta, mas continua clicável", &mut c.fixed);
    rows.toggle(ui, "ghost", "Cliques atravessam", "Para jogos. Segure Ctrl para clicar nela; Ctrl+Shift+L desfaz", &mut c.locked);
    rows.toggle(ui, "sparkle", "Abrir ao passar o mouse", "Abre sem precisar clicar", &mut c.hover_open);
    rows.toggle(ui, "gamepad", "Esconder sobre tela cheia", "Some em jogos e vídeos cheios", &mut c.hide_fullscreen);
    let v = format!("{:.0}%", c.edge_pull * 100.0);
    rows.slider(ui, "exit", "Empurrão para esconder", "Quanto dela precisa passar da borda da tela", &v, &mut c.edge_pull, 0.2, 1.0, 0.05);
    let v = if c.auto_close < 0.5 { "nunca".to_string() } else { format!("{:.0} s", c.auto_close) };
    rows.slider(ui, "clock", "Recolher sozinha", "Tempo sem o mouse em cima", &v, &mut c.auto_close, 0.0, 30.0, 1.0);
    rows.end()
}

fn events(ui: &mut Ui, c: &mut Config, out: &mut Vec<Do>, x: f32, mut y: f32, w: f32) -> f32 {
    const ICONS: [&str; 8] = ["thermometer", "memory", "gamepad", "volume", "music", "wifi", "battery", "broom"];
    let t = ui.t;
    y = section(ui, x, y + 6.0, "Avisos na ilha");
    if ui.button(id("testev", 0), R::new(x + w - 132.0, y - 35.0, 132.0, 30.0), "Testar aviso", "bell", Kind::Plain) {
        out.push(Do::TestAlert);
    }
    let mut rows = Rows::new(ui, x, y, w, EVENTS.len());
    for (i, (name, desc, _)) in EVENTS.iter().enumerate() {
        let r = rows.row(ui, ICONS[i], name, desc, 92.0);
        let dot = R::new(r.x, r.cy() - 15.0, 30.0, 30.0);
        let (clicked, k) = ui.press(id("evc", i), dot);
        if clicked {
            c.ev_color[i] = (c.ev_color[i] + 1) % theme::PALETTE.len() as u8;
        }
        let chip = R::new(dot.cx() - 9.5 * k, dot.cy() - 9.5 * k, 19.0 * k, 19.0 * k);
        ui.p.rrect(chip, 5.0, theme::palette(c.ev_color[i]));
        ui.p.stroke(chip.inset(0.5), 4.5, 1.0, t.text.alpha(if ui.hover(dot) { 0.6 } else { 0.12 }));
        if ui.toggle(id("evt", i), r.right() - 42.0, r.cy() - 11.0, c.ev_on[i]) {
            c.ev_on[i] = !c.ev_on[i];
        }
    }
    y = rows.end();
    let mut rows = Rows::new(ui, x, y, w, 3);
    let v = format!("{:.0} s", c.ev_secs);
    rows.slider(ui, "clock", "Duração", "Quanto tempo o aviso fica na tela", &v, &mut c.ev_secs, 1.0, 10.0, 1.0);
    let v = format!("{:.0} °C", c.temp_limit);
    rows.slider(ui, "thermometer", "Avisar temperatura em", "Vale para processador e placa", &v, &mut c.temp_limit, 50.0, 105.0, 1.0);
    let v = format!("{:.0}%", c.ram_limit);
    rows.slider(ui, "memory", "Avisar memória em", "Quanto da RAM em uso", &v, &mut c.ram_limit, 50.0, 99.0, 1.0);
    rows.end()
}

pub fn draw(ui: &mut Ui, d: &mut Data, local: &mut Local, out: &mut Vec<Do>, x: f32, mut y: f32, w: f32) -> f32 {
    preview(ui, d, R::new(x, y, w, 176.0), local.scene.max(0.01));
    y += 190.0;
    let names = vec!["Conteúdo", "Aparência", "Comportamento", "Avisos"];
    local.island_tab = if local.island_tab < names.len() { local.island_tab } else { 0 };
    if let Some(i) = ui.tabs(id("isltab", 0), R::new(x, y, w, 38.0), &names, local.island_tab) {
        local.island_tab = i;
    }
    y += 52.0;
    let c = &mut *d.cfg;
    match local.island_tab {
        0 => content(ui, c, x, y, w),
        1 => appearance(ui, c, x, y, w),
        2 => behavior(ui, c, x, y, w),
        _ => events(ui, c, out, x, y, w),
    }
}
