use std::time::{Duration, Instant};

use crate::app::{self, Part, Sheet, SheetAction};
use crate::config::*;
use crate::island::View;
use crate::media::Media;
use crate::{Oásis, Result};

const BACKDROP: u32 = 0x5B6B8C;

fn at(dir: &str, name: &str, ext: &str) -> String {
    std::path::Path::new(dir).join(format!("{name}.{ext}")).display().to_string()
}

pub fn run(g: &mut Oásis, dir: &str) -> Result<()> {
    #[cfg(windows)]
    {
        std::fs::create_dir_all(dir).ok();
        crate::setup::shots(crate::gfx::Gfx::new()?, dir)?;
    }
    std::fs::create_dir_all(dir).ok();
    g.shared.want_procs.store(true, std::sync::atomic::Ordering::Relaxed);
    crate::tools::scan(&g.tools, 0);
    std::thread::sleep(Duration::from_millis(4500));
    g.refresh();
    g.tool_view = g.tools.lock().unwrap().clone();
    let mut log = String::new();
    {
        let m = g.media.lock().unwrap();
        log += &format!("midia reconhecida: {} ({}, tocando: {}, capa: {})\n", m.has, m.app, m.playing, m.art.is_some());
    }
    {
        let h = &mut g.snap.hist;
        let list = [&mut h.cpu, &mut h.gpu, &mut h.ram, &mut h.down, &mut h.up, &mut h.watts, &mut h.vram, &mut h.disk, &mut h.cpu_temp, &mut h.gpu_temp];
        for (k, q) in list.into_iter().enumerate() {
            let base = q.back().copied().unwrap_or(30.0).max(4.0);
            q.clear();
            for i in 0..crate::sensors::HISTORY {
                let t = i as f32 * 0.21 + k as f32;
                q.push_back(base * (0.85 + 0.22 * t.sin() + 0.13 * (t * 2.7).cos()));
            }
        }
    }
    let snap = g.snap.clone();
    g.ticker.retarget(&snap, false);

    g.window.set_test_size(1180, 760);
    let shots: [(&str, usize, usize, f32); 24] = [
        ("app-painel", app::HOME, 0, 0.0),
        ("app-painel-2", app::HOME, 0, 900.0),
        ("app-desempenho-cpu", app::PERF, 0, 0.0),
        ("app-desempenho-cpu-2", app::PERF, 0, 900.0),
        ("app-desempenho-gpu", app::PERF, 1, 0.0),
        ("app-desempenho-disco", app::PERF, 3, 0.0),
        ("app-energia", app::POWER, 0, 0.0),
        ("app-energia-2", app::POWER, 0, 900.0),
        ("app-jogos", app::GAMES, 0, 0.0),
        ("app-jogos-2", app::GAMES, 0, 480.0),
        ("app-rede", app::NET, 0, 0.0),
        ("app-rede-2", app::NET, 0, 900.0),
        ("app-limpeza", app::CLEAN, 0, 0.0),
        ("app-limpeza-2", app::CLEAN, 0, 900.0),
        ("app-programas", app::PROGRAMS, 0, 0.0),
        ("app-ilha-conteudo", app::ISLAND, 0, 0.0),
        ("app-ilha-aparencia", app::ISLAND, 1, 0.0),
        ("app-ilha-comportamento", app::ISLAND, 2, 0.0),
        ("app-ilha-avisos", app::ISLAND, 3, 0.0),
        ("app-ajustes", app::SETTINGS, 0, 0.0),
        ("app-ajustes-dados", app::SETTINGS, 1, 0.0),
        ("app-ajustes-sistema", app::SETTINGS, 2, 0.0),
        ("app-ajustes-sistema-2", app::SETTINGS, 2, 900.0),
        ("app-ilha-aparencia-2", app::ISLAND, 1, 900.0),
    ];
    const PARTS: [Part; 5] = [Part::Cpu, Part::Gpu, Part::Ram, Part::Disk, Part::System];
    g.window.local.ping.list = (0..50).map(|i| (i != 31).then(|| 14.0 + ((i * 37) % 11) as f32 * if i % 13 == 0 { 3.0 } else { 0.6 })).collect();
    for (name, tab, sub, scroll) in shots {
        g.window.enter_tab(tab);
        match tab {
            app::PERF => g.window.local.part = PARTS[sub],
            app::ISLAND => g.window.local.island_tab = sub,
            app::SETTINGS => g.window.local.settings_tab = sub,
            _ => {}
        }
        for _ in 0..2 {
            g.draw_window(3.0);
        }
        g.window.set_scroll(scroll);
        for _ in 0..2 {
            g.draw_window(3.0);
        }
        save_window(g, dir, name)?;
    }
    g.cfg.glow_mode = 4;
    g.window.enter_tab(app::ISLAND);
    g.window.local.island_tab = 1;
    for (name, scroll) in [("app-estilo", 0.0), ("app-estilo-cores", 420.0)] {
        for _ in 0..2 {
            g.draw_window(3.0);
        }
        g.window.set_scroll(scroll);
        for _ in 0..2 {
            g.draw_window(3.0);
        }
        save_window(g, dir, name)?;
    }
    g.window.set_scroll(0.0);
    g.cfg.glow_mode = 0;
    g.cfg.music_color = 2;
    g.draw_window(3.0);
    g.window.set_scroll(520.0);
    for _ in 0..2 {
        g.draw_window(3.0);
    }
    save_window(g, dir, "app-cor-musica")?;
    g.cfg.music_color = 1;
    g.window.set_scroll(0.0);
    g.window.enter_tab(0);
    g.window.local.sheet = Some(Sheet {
        title: "Apagar 1,2 GB?".into(),
        message: "3.214 arquivos serão apagados de vez. Não dá para desfazer.".into(),
        confirm: "Apagar".into(),
        action: SheetAction::Reset,
    });
    for _ in 0..3 {
        g.draw_window(3.0);
    }
    save_window(g, dir, "app-folha")?;
    g.window.local.sheet = None;
    g.window.enter_tab(app::CLEAN);
    for _ in 0..3 {
        g.draw_window(3.0);
    }
    for i in 0..22 {
        g.window.poke(300.0 + i as f32 * 8.0, 240.0 + (i % 4) as f32 * 4.0, false);
        std::thread::sleep(Duration::from_millis(16));
        g.draw_window(0.016);
    }
    save_window(g, dir, "app-agua")?;
    for i in 0..60 {
        let y = if i < 6 { 215.0 + i as f32 * 14.0 } else { 700.0 };
        g.window.poke(320.0, y, false);
        g.draw_window(0.016);
        if matches!(i, 5 | 9 | 14 | 22 | 34 | 59) {
            save_window(g, dir, &format!("agua-{i:02}"))?;
        }
    }
    g.window.poke(-100.0, -100.0, false);
    for page in 0..8 {
        g.window.local.tour = Some(page);
        for i in 0..90 {
            g.draw_window(0.033);
            if i % 15 == 3 {
                save_window(g, dir, &format!("passo-{page}-{i:02}"))?;
            }
        }
    }
    g.window.local.tour = None;
    g.draw_window(0.033);
    for page in 0..8 {
        g.window.local.tour = Some(page);
        g.draw_window(3.0);
        for _ in 0..3 {
            g.draw_window(3.0);
        }
        save_window(g, dir, &format!("tour-{page}"))?;
    }
    g.window.local.tour = None;
    g.cfg.theme = 2;
    for _ in 0..3 {
        g.draw_window(3.0);
    }
    save_window(g, dir, "app-branco")?;
    g.cfg.theme = 0;
    g.window.set_test_size(1600, 900);
    for (name, tab) in [("app-grande", app::HOME), ("app-grande-limpeza", app::CLEAN)] {
        g.window.enter_tab(tab);
        for _ in 0..3 {
            g.draw_window(3.0);
        }
        save_window(g, dir, name)?;
    }
    g.window.set_test_size(960, 600);
    for (name, tab) in [("app-pequena", app::HOME), ("app-pequena-programas", app::PROGRAMS), ("app-pequena-ilha", app::ISLAND), ("app-pequena-limpeza", app::CLEAN)] {
        g.window.enter_tab(tab);
        for _ in 0..3 {
            g.draw_window(3.0);
        }
        save_window(g, dir, name)?;
    }
    g.window.set_test_size(1180, 760);
    g.window.enter_tab(0);
    g.draw_window(3.0);

    for (i, (name, _)) in app::TABS.iter().enumerate() {
        g.window.enter_tab(i);
        g.draw_window(3.0);
        log += &format!("{name}: {:.2} ms\n", best(40, || g.draw_window(0.008)));
    }
    g.window.enter_tab(0);
    g.draw_window(3.0);

    g.cfg.dock = EDGE_TOP;
    g.cfg.dock_pos = 0.5;
    g.cfg.float_x = 960;
    g.cfg.float_y = 500;
    g.media_now = Media {
        has: true,
        title: "Música de exemplo".into(),
        artist: "Artista".into(),
        playing: true,
        ..Default::default()
    };
    island(g, dir, "ilha-escondida", View::Peek)?;
    for (tab, name) in ["ilha-aberta", "ilha-aberta-jogo", "ilha-aberta-midia", "ilha-aberta-acoes"].iter().enumerate().rev() {
        g.cfg.tab = tab as u8;
        island(g, dir, name, View::Open)?;
    }
    g.island.pose_wave(900.0, 14);
    island_save(g, dir, "ilha-onda")?;
    for m in 1..MATERIALS.len() {
        g.cfg.material = m as u8;
        island(g, dir, &format!("ilha-material-{m}"), View::Open)?;
    }
    g.cfg.material = 0;
    island(g, dir, "ilha-aberta", View::Open)?;
    log += &format!("ilha aberta: {:.2} ms\n", best(80, || { g.island_render(); }));
    {
        use crate::liquid::{render, Shape, Style};
        use crate::theme;
        let (w, h) = (516usize, 320usize);
        let mut buf = vec![0u32; w * h];
        let shapes = [
            Shape::Round { x: 38.0, y: -30.0, w: 440.0, h: 318.0, r: 36.0 },
            Shape::Edge { nx: 0.0, ny: 1.0, c: 1.0 },
        ];
        let st = Style {
        spread: crate::liquid::Spread::One,
            top: theme::BLACK,
            bottom: theme::BLACK,
            rim: theme::WHITE.alpha(0.11),
            inner: theme::WHITE.alpha(0.0),
            inner_size: 0.0,
            glow: theme::WHITE,
            glow_size: 26.0,
            glow_strength: 0.4,
            shadow: 0.8,
        };
        let ms = best(200, || render(&mut buf, w, w, h, std::hint::black_box(&shapes), 24.0, &st, None));
        log += &format!("so a forma liquida: {ms:.2} ms\n");
    }

    g.island.view = View::Peek;
    g.test_alert();
    island(g, dir, "ilha-evento", View::Alert)?;
    g.test_alert();
    g.test_alert();
    g.island.clear_alerts();
    g.island.view = View::Peek;
    for (mode, name, view) in [(4, "parado-arco", View::Notch), (3, "parado-degrade", View::Notch), (4, "parado-escondida", View::Peek)] {
        g.cfg.glow_mode = mode;
        island(g, dir, name, view)?;
    }
    g.cfg.glow_mode = 0;
    g.island.view = View::Peek;
    for (mode, name) in [(3, "ilha-brilho-degrade"), (4, "ilha-brilho-arco")] {
        g.cfg.glow_mode = mode;
        g.watch.test = 0;
        g.test_alert();
        island(g, dir, name, View::Alert)?;
        g.island.clear_alerts();
        g.island.view = View::Peek;
    }
    g.cfg.glow_mode = 0;
    let (grip, material) = (g.cfg.grip, g.cfg.material);
    g.cfg.grip = 1;
    for (kind, name) in [(0, "aba-pontos"), (5, "aba-pontos-neon")] {
        g.cfg.material = kind;
        island(g, dir, name, View::Peek)?;
    }
    (g.cfg.grip, g.cfg.material) = (grip, material);
    let kept = g.ticker.shown.clone();
    island(g, dir, "notch-normal", View::Notch)?;
    g.ticker.shown.cpu.usage = 100.0;
    g.ticker.shown.gpu.usage = 100.0;
    g.ticker.shown.gpu.temp = Some(108.0);
    g.ticker.shown.power.total = 1288.0;
    g.ticker.shown.fps.capturing = true;
    g.ticker.shown.fps.active = true;
    g.ticker.shown.fps.fps = 999.0;
    island(g, dir, "notch-maximo", View::Notch)?;
    (g.ticker.shown.cpu.usage, g.ticker.shown.gpu.usage, g.ticker.shown.gpu.temp) = (31.0, 97.0, Some(68.0));
    (g.ticker.shown.power.total, g.ticker.shown.fps.fps) = (214.0, 144.0);
    island(g, dir, "notch-jogando", View::Notch)?;
    (g.ticker.shown.power.total, g.ticker.shown.fps.fps) = (96.0, 48.0);
    island(g, dir, "notch-leve", View::Notch)?;
    g.ticker.shown = kept;
    g.watch.test = 1;
    g.test_alert();
    island(g, dir, "ilha-jogo", View::Alert)?;
    g.island.clear_alerts();
    g.island.view = View::Peek;
    g.alert(EV_MEDIA, "music", "Música de exemplo", "Artista", "♪".into(), None);
    island(g, dir, "ilha-musica", View::Alert)?;
    g.island.clear_alerts();

    let mut art = vec![0u8; (crate::media::ART * crate::media::ART * 4) as usize];
    for (i, px) in art.chunks_exact_mut(4).enumerate() {
        let (x, y) = (i % crate::media::ART as usize, i / crate::media::ART as usize);
        let sun = (x as i32 - 100).pow(2) + (y as i32 - 60).pow(2) < 900;
        px.copy_from_slice(&if sun { [90, 220, 255, 255] } else { [60, (40 + y / 3) as u8, (150 + x / 2) as u8, 255] });
    }
    g.media_now.art = Some(std::sync::Arc::new(art));
    g.media_now.tint = Some(0xFF7A45);
    g.media_now.title = "Uma música com um nome bem comprido".into();
    g.media_now.time = Some((72.0, 215.0, Instant::now()));
    g.island.view = View::Peek;
    g.alert(EV_MEDIA, "music", "Música de exemplo", "Artista", "♪".into(), None);
    island(g, dir, "aviso-musica", View::Alert)?;
    g.island.clear_alerts();
    g.cfg.notch_player = true;
    for (dock, side) in [(EDGE_TOP, "topo"), (EDGE_LEFT, "esquerda"), (EDGE_RIGHT, "direita")] {
        g.cfg.dock = dock;
        island(g, dir, &format!("player-{side}"), View::Notch)?;
    }
    g.cfg.dock = EDGE_TOP;
    let kept = g.media_now.clone();
    g.media_now = Media::default();
    island(g, dir, "player-vazio", View::Notch)?;
    g.media_now = kept;
    g.cfg.notch_player = false;
    for (i, _) in GRIPS.iter().enumerate() {
        g.cfg.grip = i as u8;
        island(g, dir, &format!("alca-{i}"), View::Peek)?;
    }
    for dock in [EDGE_LEFT, EDGE_RIGHT] {
        g.cfg.dock = dock;
        g.cfg.grip = 2;
        island(g, dir, &format!("alca-lado-{dock}"), View::Peek)?;
    }
    g.cfg.dock = EDGE_TOP;
    g.cfg.grip = 0;

    g.island.view = View::Peek;
    g.island_settle();
    g.island_drag(0.0, 62.0);
    island_save(g, dir, "ilha-puxando")?;
    g.island_drag(0.0, 90.0);
    island_save(g, dir, "ilha-solta-arrastando")?;
    g.island.end_pose();
    for (i, dy) in [40.0, 66.0, 90.0, 106.0].into_iter().enumerate() {
        g.island.view = View::Peek;
        g.island_settle();
        g.island_drag(0.0, dy);
        island_save(g, dir, &format!("gota-puxa-{i}"))?;
        g.island.end_pose();
    }
    g.island.view = View::Peek;
    g.island_settle();
    g.island_drag(0.0, 165.0);
    g.island_render();
    for (i, age) in [0.04, 0.14, 0.24, 0.34, 0.42].into_iter().enumerate() {
        g.island.pose_drip(age);
        island_save(g, dir, &format!("gota-cai-{i}"))?;
    }
    g.island.end_pose();

    for (dock, side) in [(EDGE_LEFT, "esquerda"), (EDGE_RIGHT, "direita"), (EDGE_TOP, "topo")] {
        g.cfg.dock = dock;
        for (i, name) in ["pilula", "barra", "lista", "grafico"].iter().enumerate() {
            g.cfg.layout = i as u8;
            island(g, dir, &format!("notch-{side}-{name}"), View::Notch)?;
        }
    }
    g.cfg.layout = 0;
    g.cfg.dock = EDGE_LEFT;
    island(g, dir, "ilha-esquerda-aberta", View::Open)?;
    g.cfg.dock = FLOATING;
    for k in [25, 50, 75] {
        island(g, dir, "descarte", View::Peek)?;
        g.island_flip(k as f32 / 100.0);
        island_save(g, dir, &format!("muda-formato-{k}"))?;
    }
    let _ = std::fs::remove_file(at(dir, "descarte", "png"));
    for (i, name) in ["overlay-pilula", "overlay-barra", "overlay-lista", "overlay-grafico"].iter().enumerate() {
        g.cfg.layout = i as u8;
        island(g, dir, name, View::Peek)?;
    }
    g.cfg.siglas = true;
    for (i, name) in [(0, "overlay-pilula-siglas"), (2, "overlay-lista-siglas")] {
        g.cfg.layout = i;
        island(g, dir, name, View::Peek)?;
    }
    g.cfg.dock = EDGE_TOP;
    island(g, dir, "ilha-aberta-siglas", View::Open)?;
    g.cfg.siglas = false;
    std::fs::write(at(dir, "tempos", "txt"), log).ok();
    Ok(())
}

fn best(n: u32, mut f: impl FnMut()) -> f64 {
    (0..n).fold(f64::MAX, |m, _| {
        let t = Instant::now();
        f();
        m.min(t.elapsed().as_secs_f64() * 1000.0)
    })
}

fn save_window(g: &mut Oásis, dir: &str, name: &str) -> Result<()> {
    let (w, h) = g.window.size;
    g.window.surf.save_png(&g.gfx, &at(dir, name, "png"), w, h, BACKDROP)
}

fn island(g: &mut Oásis, dir: &str, name: &str, view: View) -> Result<()> {
    g.island.view = view;
    g.island_settle();
    island_save(g, dir, name)
}

fn island_save(g: &mut Oásis, dir: &str, name: &str) -> Result<()> {
    let (_, _, w, h) = g.island_render();
    g.island.surf.save_png(&g.gfx, &at(dir, name, "png"), w, h, BACKDROP)
}
