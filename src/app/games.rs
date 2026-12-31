use super::*;
use crate::config::EV_GAME;

fn matches(ui: &mut Ui, d: &Data, local: &mut Local, x: f32, y: f32, w: f32) -> f32 {
    let t = ui.t;
    let list = &d.diary.matches;
    let y = section(ui, x, y, "Últimas partidas");
    if list.is_empty() {
        let r = R::new(x, y, w, 72.0);
        ui.card(r);
        let text = if d.cfg.game_log {
            "Jogue por pelo menos 2 minutos e a partida aparece aqui, com FPS médio, 1% low e temperatura."
        } else {
            "Ligue \"Gravar partidas\" logo abaixo para guardar o desempenho de cada jogo."
        };
        ui.p.text_wrap(text, R::new(x + 24.0, y + 18.0, w - 48.0, 40.0), 12.0, 500, t.text2, Align::Center);
        return r.bottom() + 18.0;
    }
    if ui.button(id("forget", 0), R::new(x + w - 130.0, y - 35.0, 130.0, 30.0), "Apagar lista", "trash", Kind::Plain) {
        local.sheet = Some(Sheet {
            title: "Apagar as partidas?".into(),
            message: "A lista de partidas gravadas some de vez. Os jogos não são afetados.".into(),
            confirm: "Apagar".into(),
            action: SheetAction::Forget,
        });
    }
    let shown: Vec<_> = list.iter().rev().take(8).collect();
    let r = R::new(x, y, w, 34.0 + shown.len() as f32 * 38.0 + 6.0);
    ui.card(r);
    let col = ((w - 36.0) * 0.14).min(120.0);
    let heads = ["Quando", "Duração", "FPS médio", "1% low", "GPU"];
    let at = |i: usize| r.right() - 18.0 - col * (heads.len() - i) as f32;
    ui.p.text("Jogo", R::new(x + 18.0, y + 8.0, 120.0, 20.0), 10.5, 500, t.text2, Align::Left);
    for (i, h) in heads.iter().enumerate() {
        ui.p.text(h, R::new(at(i), y + 8.0, col, 20.0), 10.5, 500, t.text2, Align::Right);
    }
    let today = crate::sensors::today();
    for (i, m) in shown.iter().enumerate() {
        let row = R::new(x + 6.0, y + 32.0 + i as f32 * 38.0, w - 12.0, 38.0);
        if ui.hover(row) {
            ui.p.rrect(row, 8.0, t.text.alpha(0.05));
        }
        ui.p.line(x + 18.0, row.y, r.right() - 18.0, row.y, 0.7, t.line);
        ui.p.text(&m.name, R::new(x + 18.0, row.y, at(0) - x - 18.0, row.h), 12.5, 600, t.text, Align::Left);
        let when = if m.date == today {
            format!("hoje {:02}:{:02}", m.minute / 60, m.minute % 60)
        } else {
            format!("{:02}/{:02} {:02}:{:02}", m.date % 100, m.date / 100 % 100, m.minute / 60, m.minute % 60)
        };
        let temp = if m.temp > 0.0 { format!("{:.0} °C", m.temp) } else { NONE.into() };
        let cells = [when, win::duration(m.secs as u64), format!("{:.0}", m.fps), format!("{:.0}", m.low1), temp];
        for (i, c) in cells.iter().enumerate() {
            let (weight, ink) = if i == 2 { (700, t.text) } else { (500, t.text2.mix(t.text, 0.5)) };
            ui.p.text(c, R::new(at(i), row.y, col, row.h), 12.0, weight, ink, Align::Right);
        }
    }
    r.bottom() + 18.0
}

pub fn draw(ui: &mut Ui, d: &mut Data, local: &mut Local, out: &mut Vec<Do>, x: f32, mut y: f32, w: f32) -> f32 {
    let s = d.snap;
    let name = if s.fps.active { s.fps.process.as_str() } else { "" };
    let r = R::new(x, y, w, if s.fps.active { 250.0 } else { 172.0 });
    let b = panel(ui, r, "gamepad", "Jogando agora", name);
    y = r.bottom() + 12.0;
    if s.fps.active {
        fps_board(ui, d, b);
        y = specs(ui, x, y, w, &[
            ("Média", format!("{:.0} FPS", s.fps.average)),
            ("Tempo de jogo", d.diary.playing_for().map(|s| win::duration(s as u64)).unwrap_or_else(|| NONE.into())),
            ("GPU", format!("{:.0}%  ·  {}", s.gpu.usage, celsius(s.gpu.temp))),
            ("Processador", format!("{:.0}%  ·  {}", s.cpu.usage, celsius(s.cpu.temp))),
        ]) + 12.0;
    } else {
        fps_invite(ui, d, out, b);
    }
    y = matches(ui, d, local, x, y + 6.0, w);

    y = section(ui, x, y, "Enquanto você joga");
    let c = &mut *d.cfg;
    let mut rows = Rows::new(ui, x, y, w, 4);
    rows.toggle(ui, "chart", "Gravar partidas", "Guarda FPS médio, 1% low e temperatura de cada jogo", &mut c.game_log);
    rows.toggle(ui, "memory", "Liberar memória ao abrir um jogo", "Dá mais espaço para o jogo carregar", &mut c.game_boost);
    rows.toggle(ui, "lightning", "Plano de alto desempenho", "Troca o plano de energia no jogo e volta ao seu depois", &mut c.game_power);
    rows.toggle(ui, "bell", "Silenciar avisos", "Só os de jogo aberto e temperatura continuam", &mut c.game_quiet);
    y = rows.end();

    let playing = if s.fps.active { s.fps.process.clone() } else { String::new() };
    detection(ui, c, &playing, out, x, y, w)
}

fn detection(ui: &mut Ui, c: &mut Config, playing: &str, out: &mut Vec<Do>, x: f32, mut y: f32, w: f32) -> f32 {
    y = section(ui, x, y, "Detecção de jogos");
    let mut rows = Rows::new(ui, x, y, w, 4);
    rows.toggle(ui, "bell", "Avisar quando um jogo abrir", "Um aviso pequeno na ilha, com o FPS", &mut c.ev_on[EV_GAME]);
    let how = ["Automático", "Só a minha lista"];
    if let Some(i) = rows.choice(ui, "gamepad", "Detectar", "No automático o Oásis percebe o que é jogo", &how, usize::from(c.game_list_only)) {
        c.game_list_only = i == 1;
    }
    rows.toggle(ui, "monitor", "Só em tela cheia", "No automático, ignora programas em janela", &mut c.game_fullscreen);
    rows.toggle(ui, "palette", "Colorir a ilha no jogo", "Desligado, ela fica na cor de sempre", &mut c.game_color);
    y = rows.end();

    y = section(ui, x, y + 6.0, "Programas");
    if ui.button(id("addgame", 0), R::new(x + w - 180.0, y - 35.0, 180.0, 30.0), "Adicionar programa", "gamepad", Kind::Plain) {
        out.push(Do::PickGame);
    }
    let mut names: Vec<String> = Vec::new();
    for n in c.game_yes.iter().chain(&c.game_no).chain(&crate::fps::seen()) {
        if !names.iter().any(|m| m.eq_ignore_ascii_case(n)) {
            names.push(n.clone());
        }
    }
    names.sort_by_key(|n| n.to_lowercase());
    let mut rows = Rows::new(ui, x, y, w, names.len().max(1));
    if names.is_empty() {
        rows.row(ui, "info", "Nenhum programa ainda", "Abra um jogo ou use o botão acima", 0.0);
        return rows.end();
    }
    for name in &names {
        let is = |l: &[String]| l.iter().any(|n| n.eq_ignore_ascii_case(name));
        let now = if is(&c.game_yes) { 1 } else if is(&c.game_no) { 2 } else { 0 };
        let desc = if name.eq_ignore_ascii_case(playing) { "Em jogo agora" } else { "Quando conta como jogo" };
        let title = name.strip_suffix(".exe").unwrap_or(name);
        if let Some(i) = rows.choice(ui, "gamepad", title, desc, &["Automático", "Sempre", "Nunca"], now) {
            c.game_yes.retain(|n| !n.eq_ignore_ascii_case(name));
            c.game_no.retain(|n| !n.eq_ignore_ascii_case(name));
            match i {
                1 => c.game_yes.push(name.clone()),
                2 => c.game_no.push(name.clone()),
                _ => {}
            }
        }
    }
    rows.end()
}
