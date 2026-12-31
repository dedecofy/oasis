use super::*;

const TEXT: [(&str, &str); 8] = [
    (
        "Boas-vindas ao Oásis",
        "Aqui você acompanha o que o seu computador está fazendo: numa ilha no topo da tela e nesta janela, com tudo em detalhe. Em um minuto você aprende o resto.",
    ),
    (
        "A ilha",
        "Ela fica escondida na borda, só com a alça aparecendo. Um clique abre o notch com os dados e o segundo abre o painel completo. Clique no fundo ou fora dela para recolher. O botão direito abre um menu.",
    ),
    (
        "Leve para onde quiser",
        "Puxe para longe da borda e ela vira um overlay solto. Nos lados da tela ela fica em pé. Empurre de volta contra a borda para esconder. Ctrl + rolagem muda a transparência.",
    ),
    (
        "Música",
        "Arraste o notch de lado para trocar entre os dados e o player. Quando a música muda, aparece um aviso com a capa, o nome e o tempo.",
    ),
    (
        "No painel completo",
        os(
            "Abas Resumo, Jogo, Mídia e Ações. Em Ações dá para liberar memória, capturar a tela, manter o PC acordado e abrir o Gerenciador de Tarefas. No canto: manter à vista, prender a posição e abrir o programa.",
            "Abas Resumo, Jogo, Mídia e Ações. Em Ações dá para liberar memória, capturar a tela, manter o PC acordado e abrir o monitor do sistema. No canto: manter à vista, prender a posição e abrir o programa.",
        ),
    ),
    (
        "Nos jogos",
        os(
            "FPS, 1% low e tempo de quadro aparecem sozinhos. Para ler o FPS o Oásis precisa de permissão de administrador (Ajustes > Sistema). Ctrl+Shift+L faz os cliques atravessarem a ilha.",
            "FPS, 1% low e tempo de quadro aparecem sozinhos. Não precisa de permissão especial. Ctrl+Shift+L faz os cliques atravessarem a ilha.",
        ),
    ),
    ("Esta janela", "Cada item do menu à esquerda cuida de uma coisa. Passe por eles quando quiser ajustar o Oásis do seu jeito."),
    (
        "Tudo pronto",
        "Ctrl+Shift+G mostra a ilha a qualquer momento. Para rever este tutorial, vá em Ajustes > Sistema.",
    ),
];

pub const PAGES: usize = TEXT.len();
const W: f32 = 680.0;
const H: f32 = 500.0;
const ART_H: f32 = 270.0;

pub fn draw(ui: &mut Ui, mouse: &mut Mouse, lw: f32, lh: f32, page: usize, enter: f32, time: f32) -> Option<usize> {
    let t = ui.t;
    let page = page.min(PAGES - 1);
    let mut go = None;
    ui.p.rrect(R::new(0.0, TITLE_H, lw, lh - TITLE_H), 0.0, t.bg.alpha(0.94));
    let card = R::new((lw - W) / 2.0, TITLE_H + (lh - TITLE_H - H) / 2.0, W, H);
    ui.p.rrect(card, 18.0, t.card);
    ui.p.stroke(card.inset(0.5), 17.5, 1.0, t.line);

    let k = enter.clamp(0.0, 1.0);
    let art = R::new(card.x + 14.0, card.y + 14.0, W - 28.0, ART_H);
    ui.st.spot = Some(art);
    if !ui.calm {
        mouse.scene += ui.dt;
    }
    scene::draw(ui, art, 12.0, mouse.scene);
    ui.p.clip_round(art, 12.0);
    ui.p.alpha = k;
    ui.p.translate((1.0 - enter) * 60.0, 0.0);
    let at = match page {
        0 => welcome(ui, art, time),
        1 => open(ui, art, time),
        2 => drag(ui, art, time),
        3 => music(ui, art, time),
        4 => header(ui, art, time),
        5 => games(ui, art, time),
        6 => window(ui, art, time),
        _ => done(ui, art, time),
    };
    ui.p.pop();
    ui.p.alpha = 1.0;
    mouse.follow(page, time, (at.0 - art.x, at.1 - art.y));
    arrow(ui, art.x + mouse.at.0, art.y + mouse.at.1, at.2);
    ui.p.unclip_round();

    let (title, body) = TEXT[page];
    let y = art.bottom() + 16.0;
    ui.p.alpha = k;
    let lift = (1.0 - enter) * 12.0;
    ui.p.text(title, R::new(card.x + 30.0, y + lift, W - 60.0, 30.0), 21.0, 700, t.text, Align::Center);
    ui.p.text_wrap(body, R::new(card.x + 44.0, y + 38.0 + lift, W - 88.0, 66.0), 13.0, 500, t.text2, Align::Center);
    ui.p.alpha = 1.0;

    let lit = ui.lit();
    let step = 18.0;
    let x0 = card.cx() - step * (PAGES - 1) as f32 / 2.0;
    for i in 0..PAGES {
        let r = R::new(x0 + i as f32 * step - 9.0, card.bottom() - 40.0, 18.0, 18.0);
        let (clicked, _) = ui.press(id("tourdot", i), r);
        let on = ui.anim(id("tourdoton", i), if i == page { 1.0 } else { 0.0 }).clamp(0.0, 1.0);
        ui.p.rrect(R::new(r.cx() - 3.0 - on * 4.0, r.cy() - 3.0, 6.0 + on * 8.0, 6.0), 3.0, t.text2.alpha(0.45).mix(lit, on));
        if clicked {
            go = Some(i);
        }
    }

    let by = card.bottom() - 52.0;
    let last = page == PAGES - 1;
    if !last && ui.button(id("tourskip", 0), R::new(card.x + 22.0, by, 92.0, 36.0), "Pular", "", Kind::Plain) {
        go = Some(PAGES);
    }
    if page > 0 && ui.button(id("tourback", 0), R::new(card.right() - 258.0, by, 92.0, 36.0), "Voltar", "", Kind::Plain) {
        go = Some(page - 1);
    }
    let next = if page == 0 { "Começar" } else if last { "Usar o Oásis" } else { "Próximo" };
    if ui.button(id("tournext", 0), R::new(card.right() - 158.0, by, 136.0, 36.0), next, "", Kind::Primary) {
        go = Some(page + 1);
    }
    go
}

const INK: Color = theme::WHITE;

fn beat(time: f32, steps: usize, secs: f32) -> (usize, f32) {
    let at = (time / secs) % steps as f32;
    (at as usize % steps, at.fract())
}

fn mix(a: f32, b: f32, k: f32) -> f32 {
    a + (b - a) * k
}

fn shape(ui: &mut Ui, r: R, rad: f32) {
    ui.p.rrect(r, rad, theme::BLACK);
    ui.p.stroke(r.inset(0.6), (rad - 0.6).max(0.0), 1.0, INK.alpha(0.16));
}

type Spot = (f32, f32, f32);

#[derive(Default)]
pub struct Mouse {
    at: (f32, f32),
    from: Option<(f32, f32)>,
    page: usize,
    off: (f32, f32),
    scene: f32,
}

impl Mouse {
    fn follow(&mut self, page: usize, time: f32, to: (f32, f32)) {
        match self.from {
            None => self.off = (0.0, 0.0),
            Some(was) if page != self.page => self.off = (was.0 - to.0, was.1 - to.1),
            _ => {}
        }
        self.page = page;
        let k = 1.0 - smooth(time * 1.45);
        self.at = (to.0 + self.off.0 * k, to.1 + self.off.1 * k);
        self.from = Some(self.at);
    }
}

fn arrow(ui: &mut Ui, x: f32, y: f32, press: f32) {
    const SHAPE: [(f32, f32); 7] = [(0.0, 0.0), (0.0, 17.0), (4.0, 13.4), (6.7, 19.6), (9.5, 18.4), (6.9, 12.4), (12.3, 12.0)];
    let k = 1.18 - 0.16 * press;
    let at = |dx: f32, dy: f32| SHAPE.map(|(sx, sy)| (x + dx + sx * k, y + dy + sy * k));
    ui.p.path(&at(1.0, 2.0), true, Some(theme::BLACK.alpha(0.28)), None);
    ui.p.path(&at(0.0, 0.0), true, Some(INK), Some((1.3, theme::BLACK)));
}

fn tap(t: f32, at: f32) -> f32 {
    smooth((t - at + 0.05) * 20.0) * (1.0 - smooth((t - at - 0.05) * 14.0))
}

fn hold(t: f32, from: f32, to: f32) -> f32 {
    smooth((t - from) * 14.0) * (1.0 - smooth((t - to) * 14.0))
}

fn values(ui: &mut Ui, r: R, alpha: f32) {
    let was = ui.p.alpha;
    ui.p.alpha = was * alpha;
    let w = r.w / 4.0;
    for (i, (icon, value)) in [("cpu", "32%"), ("graphics-card", "58%"), ("memory", "61%"), ("gamepad", "144")].iter().enumerate() {
        let x = r.x + i as f32 * w;
        ui.p.icon(icon, x + w / 2.0 - 18.0, r.cy(), 15.0, INK);
        ui.p.text(value, R::new(x + w / 2.0 - 7.0, r.y, 40.0, r.h), 12.0, 700, INK, Align::Left);
    }
    ui.p.alpha = was;
}

fn player(ui: &mut Ui, r: R, alpha: f32, time: f32) {
    let was = ui.p.alpha;
    ui.p.alpha = was * alpha;
    let tone = theme::hex(0xFF8A52);
    let (cx, cy) = (r.x + 30.0, r.cy());
    ui.p.circle(cx, cy, 17.0, tone);
    ui.p.push(cx, cy, 1.0, time * 60.0);
    ui.p.circle(cx + 7.0, cy - 6.0, 5.0, theme::hex(0xFFD45A));
    ui.p.pop();
    ui.p.circle(cx, cy, 3.5, theme::BLACK);
    ui.p.text("Nome da música", R::new(r.x + 56.0, cy - 19.0, 160.0, 18.0), 12.0, 700, INK, Align::Left);
    ui.p.text("Artista", R::new(r.x + 56.0, cy - 2.0, 160.0, 14.0), 10.0, 500, INK.alpha(0.6), Align::Left);
    ui.p.rrect(R::new(r.x + 56.0, cy + 15.0, r.w - 74.0, 3.0), 1.5, INK.alpha(0.2));
    ui.p.rrect(R::new(r.x + 56.0, cy + 15.0, (r.w - 74.0) * (0.2 + (time * 0.04) % 0.7), 3.0), 1.5, tone);
    for (i, icon) in ["prev", "pause", "next"].iter().enumerate() {
        ui.p.icon(icon, r.right() - 70.0 + i as f32 * 24.0, cy - 8.0, 13.0, INK);
    }
    ui.p.alpha = was;
}

#[cfg(windows)]
pub fn poster(ui: &mut Ui, a: R, time: f32) {
    scene::paint(ui, a, 0.0, time, false);
    ui.p.icon("palm", a.cx(), a.y + a.h * 0.58, a.h * 0.72, INK);
}

fn welcome(ui: &mut Ui, a: R, time: f32) -> Spot {
    let (cx, cy) = (a.cx(), a.cy() + 8.0);
    let bob = (time * 1.8).sin() * 4.0;
    ui.p.circle(cx, cy + bob, 58.0, theme::BLACK);
    ui.p.icon("palm", cx, cy + bob, 70.0 * smooth(time * 2.0).max(0.2), INK);
    shape(ui, R::new(cx - 60.0, a.y - 14.0, 120.0, 30.0), 13.0);
    ui.p.rrect(R::new(cx - 18.0, a.y + 6.0, 36.0, 3.0), 1.5, INK.alpha(0.5));
    let k = smooth((time - 0.7) * 0.8);
    (mix(a.right() - 110.0, cx + 34.0, k), mix(a.bottom() - 60.0, a.y + 30.0, k), 0.0)
}

fn open(ui: &mut Ui, a: R, time: f32) -> Spot {
    let (step, t) = beat(time, 3, 2.1);
    let k = smooth((t - 0.5) * 3.8);
    const SIZE: [(f32, f32); 3] = [(130.0, 10.0), (340.0, 48.0), (430.0, 190.0)];
    let (from, to) = (SIZE[step], SIZE[(step + 1) % 3]);
    let (w, h) = (mix(from.0, to.0, k), mix(from.1, to.1, k));
    let r = R::new(a.cx() - w / 2.0, a.y - 18.0, w, h + 18.0);
    shape(ui, r, mix(12.0, 24.0, ((h - 10.0) / 180.0).clamp(0.0, 1.0)));
    let body = R::new(r.x, a.y, w, h);
    let show = |s: usize| if step == s { 1.0 - k } else if (step + 1) % 3 == s { k } else { 0.0 };
    if show(0) > 0.0 {
        ui.p.rrect(R::new(a.cx() - 18.0, a.y + 3.0, 36.0, 3.0), 1.5, INK.alpha(0.6 * show(0)));
    }
    if show(1) > 0.0 {
        values(ui, body, show(1));
    }
    if show(2) > 0.0 {
        let was = ui.p.alpha;
        ui.p.alpha = was * show(2);
        values(ui, R::new(body.x, body.y + 4.0, w, 34.0), 1.0);
        let cw = (w - 46.0) / 4.0;
        for i in 0..8 {
            let c = R::new(body.x + 14.0 + (i % 4) as f32 * (cw + 6.0), body.y + 44.0 + (i / 4) as f32 * 66.0, cw, 60.0);
            ui.p.rrect(c, 9.0, INK.alpha(0.09));
            ui.p.rrect(R::new(c.x + 9.0, c.y + 12.0, cw * 0.4, 5.0), 2.5, INK.alpha(0.4));
            let fill = 0.3 + 0.55 * (i as f32 * 1.7 + time).sin().abs();
            ui.p.rrect(R::new(c.x + 9.0, c.bottom() - 14.0, (cw - 18.0) * fill, 4.0), 2.0, INK.alpha(0.85));
        }
        ui.p.alpha = was;
    }
    let spots = [(a.cx() + 6.0, a.y + 4.0), (a.cx() + 22.0, a.y + 30.0), (a.cx() + 246.0, a.y + 150.0)];
    let (from, to) = (spots[(step + 2) % 3], spots[step]);
    let glide = smooth(t * 2.5);
    (mix(from.0, to.0, glide), mix(from.1, to.1, glide), tap(t, 0.48))
}

fn drag(ui: &mut Ui, a: R, time: f32) -> Spot {
    let (step, t) = beat(time, 3, 2.0);
    let k = smooth((t - 0.32) * 2.0);
    let spots = [
        R::new(a.cx() - 130.0, a.y - 16.0, 260.0, 56.0),
        R::new(a.cx() - 110.0, a.cy() - 20.0, 220.0, 40.0),
        R::new(a.x - 16.0, a.cy() - 100.0, 62.0, 200.0),
    ];
    let (from, to) = (spots[step], spots[(step + 1) % 3]);
    let r = R::new(mix(from.x, to.x, k), mix(from.y, to.y, k), mix(from.w, to.w, k), mix(from.h, to.h, k));
    shape(ui, r, 20.0);
    let tall = r.h > r.w;
    let inner = r.inset(16.0);
    for i in 0..4 {
        let (x, y) = if tall {
            (r.cx() + 6.0, inner.y + (i as f32 + 0.5) * inner.h / 4.0)
        } else {
            (inner.x + (i as f32 + 0.5) * inner.w / 4.0, if r.y < a.y { a.y + 19.0 } else { r.cy() })
        };
        ui.p.icon(["cpu", "graphics-card", "memory", "gamepad"][i], x - if tall { 0.0 } else { 9.0 }, y - if tall { 8.0 } else { 0.0 }, 14.0, INK);
        let v = if tall { R::new(x - 16.0, y + 2.0, 32.0, 14.0) } else { R::new(x + 1.0, y - 8.0, 30.0, 16.0) };
        ui.p.text(["32%", "58%", "61%", "144"][i], v, 10.0, 700, INK, if tall { Align::Center } else { Align::Left });
    }
    (r.cx() + 14.0, r.y + r.h.min(60.0) - 14.0, hold(t, 0.24, 0.86))
}

fn music(ui: &mut Ui, a: R, time: f32) -> Spot {
    let (step, t) = beat(time, 2, 2.6);
    let k = smooth((t - 0.45) * 4.0);
    let playing = if step == 0 { k } else { 1.0 - k };
    let w = mix(330.0, 380.0, playing);
    let h = mix(48.0, 68.0, playing);
    let r = R::new(a.cx() - w / 2.0, a.y - 18.0, w, h + 18.0);
    shape(ui, r, 22.0);
    let body = R::new(r.x, a.y, w, h);
    values(ui, body, 1.0 - playing);
    player(ui, body, playing, time);
    let swipe = smooth((t - 0.38) * 3.5);
    let dir = if step == 0 { 1.0 } else { -1.0 };
    let spot = (a.cx() + dir * mix(-80.0, 80.0, swipe), a.y + h - 14.0, hold(t, 0.3, 0.7));
    let card = R::new(a.cx() - 170.0, a.bottom() - 96.0, 340.0, 74.0);
    shape(ui, card, 22.0);
    player(ui, card, 1.0, time);
    spot
}

fn header(ui: &mut Ui, a: R, time: f32) -> Spot {
    let r = R::new(a.x + 40.0, a.y - 20.0, a.w - 80.0, a.h - 16.0);
    shape(ui, r, 26.0);
    const STEPS: usize = 7;
    const CLICK: f32 = 0.52;
    let (step, t) = beat(time, STEPS, 1.25);
    let u = step as f32 + t;
    let after = |n: f32| smooth((u - n - CLICK) * 5.0);
    let bar = R::new(r.x + 24.0, a.y + 14.0, 300.0, 32.0);
    let tab = after(0.0) + after(1.0) + after(2.0) - 3.0 * after(6.0);
    ui.p.rrect(bar, 16.0, INK.alpha(0.09));
    ui.p.rrect(R::new(bar.x + 2.0 + tab * 74.0, bar.y + 2.0, 74.0, 28.0), 14.0, INK.alpha(0.18));
    for (i, name) in ["Resumo", "Jogo", "Mídia", "Ações"].iter().enumerate() {
        ui.p.text(name, R::new(bar.x + 2.0 + i as f32 * 74.0, bar.y, 74.0, 32.0), 11.5, 600, INK, Align::Center);
    }
    let names = ["Manter à vista", "Prender posição", "Abrir o programa"];
    let button = |i: usize| (r.right() - 118.0 + i as f32 * 40.0, a.y + 30.0);
    for (i, icon) in ["pin", "lock", "window"].iter().enumerate() {
        let (cx, cy) = button(i);
        let off = if i < 2 { after(6.0) } else { smooth((u - 5.0 - CLICK - 0.35) * 5.0) };
        let on = after(3.0 + i as f32) * (1.0 - off);
        ui.p.circle(cx, cy, 15.0 * on, INK);
        ui.p.icon(icon, cx, cy, 17.0, INK.mix(theme::BLACK, on));
    }
    if (3..6).contains(&step) {
        let was = ui.p.alpha;
        ui.p.alpha = was * smooth((t - 0.25) * 6.0) * (1.0 - smooth((t - 0.9) * 10.0));
        ui.p.text(names[step - 3], R::new(r.right() - 210.0, a.y + 50.0, 180.0, 20.0), 12.0, 700, INK, Align::Right);
        ui.p.alpha = was;
    }
    const CARDS: [[(&str, &str); 4]; 4] = [
        [("cpu", "Processador"), ("graphics-card", "Placa de vídeo"), ("memory", "Memória"), ("lightning", "Consumo")],
        [("gamepad", "FPS"), ("chart", "1% low"), ("clock", "Quadro"), ("star", "Partidas")],
        [("prev", "Anterior"), ("pause", "Pausar"), ("next", "Próxima"), ("volume", "Volume")],
        [("rocket", "Liberar RAM"), ("capture", "Capturar"), ("awake", "Acordado"), ("list", "Tarefas")],
    ];
    let cw = (r.w - 66.0) / 4.0;
    let shown = (tab.round().max(0.0) as usize).min(3);
    let clear = 1.0 - 2.0 * (tab - tab.round()).abs();
    for (i, (icon, name)) in CARDS[shown].iter().enumerate() {
        let c = R::new(r.x + 24.0 + i as f32 * (cw + 6.0), a.y + 82.0, cw, 84.0);
        ui.p.rrect(c, 11.0, INK.alpha(0.08));
        ui.p.icon(icon, c.cx(), c.y + 30.0, 26.0, INK.alpha(clear));
        ui.p.text(name, R::new(c.x, c.bottom() - 30.0, c.w, 18.0), 11.0, 600, INK.alpha(0.8 * clear), Align::Center);
    }
    let spot = |s: usize| match s {
        0..=2 => (bar.x + 74.0 * (s as f32 + 1.0) + 46.0, bar.y + 20.0),
        3..=5 => (button(s - 3).0 + 3.0, button(s - 3).1 + 3.0),
        _ => (bar.x + 46.0, bar.y + 20.0),
    };
    let (from, to) = (spot((step + STEPS - 1) % STEPS), spot(step));
    let glide = smooth(t * 2.4);
    (mix(from.0, to.0, glide), mix(from.1, to.1, glide), tap(t, CLICK))
}
fn games(ui: &mut Ui, a: R, time: f32) -> Spot {
    let r = R::new(a.cx() - 200.0, a.cy() - 74.0, 400.0, 148.0);
    shape(ui, r, 26.0);
    let fps = 144.0 + (time * 2.3).sin() * 5.0;
    ui.p.text(&format!("{fps:.0}"), R::new(r.x + 26.0, r.y + 14.0, 160.0, 70.0), 56.0, 800, INK, Align::Left);
    ui.p.text("FPS", R::new(r.x + 28.0, r.y + 84.0, 80.0, 18.0), 12.0, 700, INK.alpha(0.6), Align::Left);
    ui.p.text("1% low  118", R::new(r.x + 190.0, r.y + 30.0, 180.0, 20.0), 14.0, 700, INK, Align::Right);
    ui.p.text(&format!("{:.1} ms", 1000.0 / fps), R::new(r.x + 190.0, r.y + 56.0, 180.0, 20.0), 14.0, 700, INK, Align::Right);
    for i in 0..56 {
        let h = 5.0 + 16.0 * ((i as f32 * 0.9 + time * 4.0).sin() * (i as f32 * 0.37 + time).cos()).abs();
        ui.p.rrect(R::new(r.x + 26.0 + i as f32 * 6.2, r.bottom() - 16.0 - h, 3.5, h), 1.7, theme::GREEN);
    }
    (r.right() + 26.0, r.bottom() - 34.0, 0.0)
}

fn window(ui: &mut Ui, a: R, time: f32) -> Spot {
    const WHAT: [&str; TABS.len()] = [
        "Tudo num olhar",
        "Cada peça a fundo",
        "FPS e partidas",
        "Velocidade e ping",
        "Memória e arquivos",
        "Abertos e início",
        "Watts e custo",
        "Dados e cores",
        "Tema e sistema",
    ];
    let (step, t) = beat(time, TABS.len(), 1.1);
    let (cw, ch) = ((a.w - 56.0) / 3.0, (a.h - 56.0) / 3.0);
    let spot = |i: usize| (a.x + 16.0 + (i % 3) as f32 * (cw + 12.0) + cw * 0.80, a.y + 16.0 + (i / 3) as f32 * (ch + 12.0) + ch * 0.62);
    let was = if time < 1.1 { 0 } else { (step + TABS.len() - 1) % TABS.len() };
    let glide = smooth(t * 2.2);
    let on = if glide > 0.5 { step } else { was };
    let (from, to) = (spot(was), spot(step));
    for (i, (name, icon)) in TABS.iter().enumerate() {
        let c = R::new(a.x + 16.0 + (i % 3) as f32 * (cw + 12.0), a.y + 16.0 + (i / 3) as f32 * (ch + 12.0), cw, ch);
        let come = smooth((time - i as f32 * 0.08) * 3.0);
        let lift = ui.anim(id("tourcard", i), if i == on { 1.0 } else { 0.0 });
        ui.p.push(c.cx(), c.cy(), (0.85 + 0.15 * come) * (1.0 + 0.04 * lift), 0.0);
        ui.p.rrect(c, 14.0, theme::BLACK.alpha(0.88));
        ui.p.stroke(c.inset(0.6), 13.4, 1.2, INK.alpha(0.12 + 0.6 * lift.clamp(0.0, 1.0)));
        ui.p.icon(icon, c.x + 27.0, c.cy(), 26.0, INK);
        ui.p.text(name, R::new(c.x + 50.0, c.cy() - 19.0, c.w - 54.0, 20.0), 13.0, 700, INK, Align::Left);
        ui.p.text(WHAT[i], R::new(c.x + 50.0, c.cy() + 1.0, c.w - 54.0, 16.0), 10.5, 500, INK.alpha(0.65), Align::Left);
        ui.p.pop();
    }
    (mix(from.0, to.0, glide), mix(from.1, to.1, glide), 0.0)
}

fn done(ui: &mut Ui, a: R, time: f32) -> Spot {
    let t = if time < 0.4 { 0.0 } else { (time - 0.4) % 5.0 };
    let show = smooth((t - 0.95) * 3.2) * (1.0 - smooth((t - 4.3) * 3.0));
    let (w, h) = (340.0, 48.0);
    let lift = (1.0 - show) * (h + 12.0);
    let r = R::new(a.cx() - w / 2.0, a.y - 18.0 - lift, w, h + 18.0);
    shape(ui, r, 24.0);
    values(ui, R::new(r.x, a.y - lift, w, h), 1.0);
    let y = a.cy() - 6.0;
    for (i, key) in ["Ctrl", "Shift", "G"].iter().enumerate() {
        let c = R::new(a.cx() - 122.0 + i as f32 * 84.0, y, 76.0, 46.0);
        let down = 4.0 * hold(t, 0.35 + i as f32 * 0.16, 1.35);
        ui.p.rrect(R::new(c.x, c.y + 5.0, c.w, c.h), 10.0, theme::BLACK.alpha(0.55));
        ui.p.rrect(R::new(c.x, c.y + down, c.w, c.h), 10.0, theme::hex(0xF2F2F5));
        ui.p.text(key, R::new(c.x, c.y + down, c.w, c.h), 15.0, 700, theme::BLACK, Align::Center);
    }
    (a.cx() + 176.0, y + 70.0, 0.0)
}