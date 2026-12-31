use crate::metrics::{self, M};

pub const EDGE_TOP: u8 = 0;
pub const EDGE_BOTTOM: u8 = 1;
pub const EDGE_LEFT: u8 = 2;
pub const EDGE_RIGHT: u8 = 3;
pub const FLOATING: u8 = 4;

pub const LAYOUTS: [&str; 4] = ["Pílula", "Barra", "Lista", "Gráfico"];

pub const MATERIALS: [&str; 7] = ["Preto", "Grafite", "Metal", "Vidro", "Vidro claro", "Neon", "Do tema"];
pub const MAT_THEME: u8 = 6;

pub const INTERVALS: [u32; 5] = [100, 250, 500, 1000, 2000];
pub const INTERVAL_NAMES: [&str; 5] = ["0,1 s", "0,25 s", "0,5 s", "1 s", "2 s"];

pub const GRIPS: [&str; 6] = ["Barra", "Pontos", "Setinha", "Linha", "Ponto", "Nada"];

pub const PING_HOSTS: [(&str, [u8; 4]); 3] = [("Cloudflare", [1, 1, 1, 1]), ("Google", [8, 8, 8, 8]), ("Quad9", [9, 9, 9, 9])];

pub const ART_STYLES: [&str; 3] = ["Capa", "Disco girando", "Pulsando"];

pub const EVENTS: [(&str, &str, u8); 8] = [
    ("Temperatura alta", "CPU ou GPU acima do limite", 6),
    ("Memória cheia", "RAM acima do limite", 5),
    ("Jogo detectado", "Quando um jogo abrir (veja a aba Jogos)", 3),
    ("Volume", "Quando o volume mudar", 0),
    ("Música", "Troca de faixa", 4),
    ("Rede", "Conexão caiu ou voltou", 2),
    ("Energia", "Carregador e bateria", 9),
    ("Limpeza", "RAM ou arquivos limpos", 7),
];
pub const EV_TEMP: usize = 0;
pub const EV_RAM: usize = 1;
pub const EV_GAME: usize = 2;
pub const EV_VOLUME: usize = 3;
pub const EV_MEDIA: usize = 4;
pub const EV_NET: usize = 5;
pub const EV_POWER: usize = 6;
pub const EV_CLEAN: usize = 7;

#[derive(Clone, PartialEq)]
pub struct Config {
    pub theme: u8,
    pub accent: u8,
    pub color_metrics: bool,
    pub ui_scale: f32,
    pub speed: f32,
    pub bounce: f32,
    pub anim_fps: u32,
    pub water: bool,
    pub gpu: bool,
    pub siglas: bool,
    pub contando: bool,
    pub island_on: bool,
    pub dock: u8,
    pub dock_pos: f32,
    pub float_x: i32,
    pub float_y: i32,
    pub peek: f32,
    pub peek_width: f32,
    pub island_scale: f32,
    pub opacity: f32,
    pub bg_opacity: f32,
    pub material: u8,
    pub grip: u8,
    pub music_color: u8,
    pub music_pick: u8,
    pub art_style: u8,
    pub notch_player: bool,
    pub pinned: bool,
    pub fixed: bool,
    pub two_step: bool,
    pub edge_pull: f32,
    pub tab: u8,
    pub auto_close: f32,
    pub hover_open: bool,
    pub glow: f32,
    pub shadow: bool,
    pub hide_fullscreen: bool,
    pub island_metrics: Vec<M>,
    pub layout: u8,
    pub overlay_metrics: Vec<M>,
    pub locked: bool,
    pub ev_on: [bool; 8],
    pub ev_color: [u8; 8],
    pub ev_secs: f32,
    pub temp_limit: f32,
    pub ram_limit: f32,
    pub interval_ms: u32,
    pub fps_window: u32,
    pub cpu_tdp: f32,
    pub base_watts: f32,
    pub psu_eff: f32,
    pub price_kwh: f32,
    pub toured: bool,
    pub game_list_only: bool,
    pub game_fullscreen: bool,
    pub game_color: bool,
    pub glow_mode: u8,
    pub glow_always: bool,
    pub glow_a: u8,
    pub glow_b: u8,
    pub game_yes: Vec<String>,
    pub game_log: bool,
    pub game_boost: bool,
    pub game_power: bool,
    pub game_quiet: bool,
    pub plan_before: u128,
    pub net_bits: bool,
    pub ping_host: u8,
    pub game_no: Vec<String>,
    pub start_hidden: bool,
    pub close_to_tray: bool,
    pub hotkeys: bool,
    pub auto_ram: bool,
    pub win_x: i32,
    pub win_y: i32,
    pub win_w: f32,
    pub win_h: f32,
    pub win_max: bool,
}

impl Default for Config {
    fn default() -> Self {
        let mut ev_color = [0u8; 8];
        for (i, e) in EVENTS.iter().enumerate() {
            ev_color[i] = e.2;
        }
        Config {
            theme: 0,
            accent: 0,
            color_metrics: false,
            ui_scale: 1.0,
            speed: 1.0,
            bounce: 0.45,
            anim_fps: 0,
            water: true,
            gpu: true,
            siglas: false,
            contando: true,
            island_on: true,
            dock: EDGE_TOP,
            dock_pos: 0.5,
            float_x: 300,
            float_y: 200,
            peek: 7.0,
            peek_width: 150.0,
            island_scale: 1.0,
            opacity: 1.0,
            bg_opacity: 0.97,
            material: 0,
            grip: 0,
            music_color: 1,
            music_pick: 6,
            art_style: 0,
            notch_player: false,
            pinned: false,
            fixed: false,
            two_step: true,
            edge_pull: 0.6,
            tab: 0,
            auto_close: 6.0,
            hover_open: false,
            glow: 0.7,
            shadow: true,
            hide_fullscreen: false,
            island_metrics: vec![M::Cpu, M::Gpu, M::Ram, M::Watts, M::Fps, M::Low1, M::GpuTemp, M::CpuTemp],
            layout: 0,
            overlay_metrics: vec![M::Fps, M::Cpu, M::Gpu, M::GpuTemp, M::Watts],
            locked: false,
            ev_on: [true; 8],
            ev_color,
            ev_secs: 3.0,
            temp_limit: 85.0,
            ram_limit: 90.0,
            interval_ms: 500,
            fps_window: 20,
            cpu_tdp: 0.0,
            base_watts: 35.0,
            psu_eff: 0.86,
            price_kwh: 0.95,
            toured: false,
            game_list_only: false,
            game_fullscreen: false,
            game_color: false,
            glow_mode: 0,
            glow_always: true,
            glow_a: 2,
            glow_b: 8,
            game_yes: Vec::new(),
            game_log: true,
            game_boost: false,
            game_power: false,
            game_quiet: false,
            plan_before: 0,
            net_bits: false,
            ping_host: 0,
            game_no: Vec::new(),
            start_hidden: false,
            close_to_tray: true,
            hotkeys: true,
            auto_ram: false,
            win_x: -1,
            win_y: -1,
            win_w: 1180.0,
            win_h: 760.0,
            win_max: false,
        }
    }
}

pub fn dir() -> std::path::PathBuf {
    let base = crate::win::config_dir();
    base.join(crate::plat::os("Oasis", "oasis"))
}

pub const GLOWS: [&str; 5] = ["Do aviso", "Uma cor", "Alternando", "Degradê", "Arco-íris"];

fn names(v: &str) -> Vec<String> {
    v.split('|').map(str::trim).filter(|n| !n.is_empty()).map(String::from).take(64).collect()
}

impl Config {
    pub fn load() -> Config {
        let old = |name: &str| std::fs::read_to_string(dir().with_file_name(name).join("config.ini"));
        let saved = std::fs::read_to_string(dir().join("config.ini"));
        let before = saved.or_else(|_| old(concat!("Vit", "als"))).or_else(|_| old(concat!("Pul", "so")));
        match before.or_else(|_| old(concat!("Go", "ta"))) {
            Ok(t) => {
                let mut c = Config::parse(&t);
                if !t.lines().any(|l| l.starts_with("material=")) {
                    (c.win_w, c.win_h) = (c.win_w.max(1180.0), c.win_h.max(760.0));
                }
                c
            }
            Err(_) => Config::default(),
        }
    }

    pub fn save(&self) {
        let d = dir();
        let _ = std::fs::create_dir_all(&d);
        let _ = std::fs::write(d.join("config.ini"), self.serialize());
    }

    pub fn parse(text: &str) -> Config {
        let mut c = Config::default();
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else { continue };
            let (k, v) = (k.trim(), v.trim());
            macro_rules! num {
                ($field:expr, $lo:expr, $hi:expr) => {
                    if let Ok(x) = v.parse() {
                        $field = x;
                        $field = $field.clamp($lo, $hi);
                    }
                };
            }
            let b = v == "1";
            match k {
                "theme" => num!(c.theme, 0, 3),
                "accent" => num!(c.accent, 0, 9),
                "color_metrics" => c.color_metrics = b,
                "ui_scale" => num!(c.ui_scale, 0.75, 1.5),
                "speed" => num!(c.speed, 0.5, 2.0),
                "bounce" => num!(c.bounce, 0.0, 1.0),
                "anim_fps" => {
                    num!(c.anim_fps, 0, 200);
                    if c.anim_fps > 0 {
                        c.anim_fps = c.anim_fps.max(120);
                    }
                }
                "water" => c.water = b,
                "gpu" => c.gpu = b,
                "siglas" => c.siglas = b,
                "contando" => c.contando = b,
                "island_on" => c.island_on = b,
                "dock" => num!(c.dock, 0, 4),
                "dock_pos" => num!(c.dock_pos, 0.0, 1.0),
                "float_x" => num!(c.float_x, -20000, 20000),
                "float_y" => num!(c.float_y, -20000, 20000),
                "peek" => num!(c.peek, 3.0, 26.0),
                "peek_width" => num!(c.peek_width, 60.0, 320.0),
                "island_scale" => num!(c.island_scale, 0.7, 1.6),
                "opacity" => num!(c.opacity, 0.2, 1.0),
                "bg_opacity" => num!(c.bg_opacity, 0.2, 1.0),
                "island_black" if !b => c.material = MAT_THEME,
                "material" => num!(c.material, 0, MATERIALS.len() as u8 - 1),
                "pinned" => c.pinned = b,
                "fixed" => c.fixed = b,
                "two_step" => c.two_step = b,
                "edge_pull" => num!(c.edge_pull, 0.2, 1.0),
                "tab" => num!(c.tab, 0, 3),
                "auto_close" => num!(c.auto_close, 0.0, 30.0),
                "hover_open" => c.hover_open = b,
                "glow" => num!(c.glow, 0.0, 1.0),
                "shadow" => c.shadow = b,
                "hide_fullscreen" => c.hide_fullscreen = b,
                "island_metrics" => c.island_metrics = metrics::parse_list(v),
                "layout" => num!(c.layout, 0, 3),
                "overlay_metrics" => c.overlay_metrics = metrics::parse_list(v),
                "locked" => c.locked = b,
                "ev_on" => {
                    for (i, ch) in v.chars().take(8).enumerate() {
                        c.ev_on[i] = ch == '1';
                    }
                }
                "ev_color" => {
                    for (i, ch) in v.split(',').take(8).enumerate() {
                        c.ev_color[i] = ch.parse().unwrap_or(c.ev_color[i]).min(9);
                    }
                }
                "ev_secs" => num!(c.ev_secs, 1.0, 10.0),
                "temp_limit" => num!(c.temp_limit, 50.0, 105.0),
                "ram_limit" => num!(c.ram_limit, 50.0, 99.0),
                "interval_ms" => num!(c.interval_ms, 100, 5000),
                "grip" => num!(c.grip, 0, GRIPS.len() as u8 - 1),
                "music_color" => num!(c.music_color, 0, 2),
                "music_pick" => num!(c.music_pick, 0, crate::theme::PALETTE.len() as u8 - 1),
                "art_style" => num!(c.art_style, 0, ART_STYLES.len() as u8 - 1),
                "notch_player" => c.notch_player = b,
                "fps_window" => num!(c.fps_window, 5, 60),
                "cpu_tdp" => num!(c.cpu_tdp, 0.0, 400.0),
                "base_watts" => num!(c.base_watts, 0.0, 200.0),
                "psu_eff" => num!(c.psu_eff, 0.6, 1.0),
                "price_kwh" => num!(c.price_kwh, 0.0, 10.0),
                "toured" => c.toured = b,
                "game_list_only" => c.game_list_only = b,
                "game_fullscreen" => c.game_fullscreen = b,
                "game_color" => c.game_color = b,
                "glow_always" => c.glow_always = b,
                "glow_mode" => num!(c.glow_mode, 0, GLOWS.len() as u8 - 1),
                "glow_a" => num!(c.glow_a, 0, 9),
                "glow_b" => num!(c.glow_b, 0, 9),
                "game_yes" => c.game_yes = names(v),
                "game_log" => c.game_log = b,
                "game_boost" => c.game_boost = b,
                "game_power" => c.game_power = b,
                "game_quiet" => c.game_quiet = b,
                "plan_before" => c.plan_before = v.parse().unwrap_or(0),
                "net_bits" => c.net_bits = b,
                "ping_host" => num!(c.ping_host, 0, PING_HOSTS.len() as u8 - 1),
                "game_no" => c.game_no = names(v),
                "start_hidden" => c.start_hidden = b,
                "close_to_tray" => c.close_to_tray = b,
                "hotkeys" => c.hotkeys = b,
                "auto_ram" => c.auto_ram = b,
                "win_x" => num!(c.win_x, -20000, 20000),
                "win_y" => num!(c.win_y, -20000, 20000),
                "win_w" => num!(c.win_w, 960.0, 4000.0),
                "win_h" => num!(c.win_h, 600.0, 3000.0),
                "win_max" => c.win_max = b,
                _ => {}
            }
        }
        if c.dock == EDGE_BOTTOM {
            c.dock = EDGE_TOP;
        }
        if text.lines().any(|l| l.starts_with("album_color=")) && c.art_style == 1 {
            c.art_style = 0;
        }
        if !text.lines().any(|l| l.starts_with("grip=")) && c.interval_ms == 1000 {
            c.interval_ms = 250;
        }
        if !text.lines().any(|l| l.starts_with("barra=")) && c.grip == 4 {
            c.grip = 0;
        }
        if !text.lines().any(|l| l.starts_with("siglas=")) && !c.island_metrics.contains(&M::CpuTemp) {
            if let Some(slot) = c.island_metrics.iter_mut().find(|m| **m == M::Down) {
                *slot = M::CpuTemp;
            }
        }
        c
    }

    pub fn serialize(&self) -> String {
        let c = self;
        let mut s = String::new();
        let mut put = |k: &str, v: String| {
            s.push_str(k);
            s.push('=');
            s.push_str(&v);
            s.push('\n');
        };
        let b = |v: bool| if v { "1".to_string() } else { "0".to_string() };
        put("theme", c.theme.to_string());
        put("accent", c.accent.to_string());
        put("color_metrics", b(c.color_metrics));
        put("ui_scale", c.ui_scale.to_string());
        put("speed", c.speed.to_string());
        put("bounce", c.bounce.to_string());
        put("anim_fps", c.anim_fps.to_string());
        put("water", b(c.water));
        put("gpu", b(c.gpu));
        put("siglas", b(c.siglas));
        put("contando", b(c.contando));
        put("island_on", b(c.island_on));
        put("dock", c.dock.to_string());
        put("dock_pos", c.dock_pos.to_string());
        put("float_x", c.float_x.to_string());
        put("float_y", c.float_y.to_string());
        put("peek", c.peek.to_string());
        put("peek_width", c.peek_width.to_string());
        put("island_scale", c.island_scale.to_string());
        put("opacity", c.opacity.to_string());
        put("bg_opacity", c.bg_opacity.to_string());
        put("material", c.material.to_string());
        put("grip", c.grip.to_string());
        put("barra", b(true));
        put("music_color", c.music_color.to_string());
        put("music_pick", c.music_pick.to_string());
        put("art_style", c.art_style.to_string());
        put("notch_player", b(c.notch_player));
        put("pinned", b(c.pinned));
        put("fixed", b(c.fixed));
        put("two_step", b(c.two_step));
        put("edge_pull", c.edge_pull.to_string());
        put("tab", c.tab.to_string());
        put("auto_close", c.auto_close.to_string());
        put("hover_open", b(c.hover_open));
        put("glow", c.glow.to_string());
        put("shadow", b(c.shadow));
        put("hide_fullscreen", b(c.hide_fullscreen));
        put("island_metrics", metrics::join_list(&c.island_metrics));
        put("layout", c.layout.to_string());
        put("overlay_metrics", metrics::join_list(&c.overlay_metrics));
        put("locked", b(c.locked));
        put("ev_on", c.ev_on.iter().map(|&v| if v { '1' } else { '0' }).collect());
        put("ev_color", c.ev_color.map(|v| v.to_string()).join(","));
        put("ev_secs", c.ev_secs.to_string());
        put("temp_limit", c.temp_limit.to_string());
        put("ram_limit", c.ram_limit.to_string());
        put("interval_ms", c.interval_ms.to_string());
        put("fps_window", c.fps_window.to_string());
        put("cpu_tdp", c.cpu_tdp.to_string());
        put("base_watts", c.base_watts.to_string());
        put("psu_eff", c.psu_eff.to_string());
        put("price_kwh", c.price_kwh.to_string());
        put("toured", b(c.toured));
        put("game_list_only", b(c.game_list_only));
        put("game_fullscreen", b(c.game_fullscreen));
        put("game_color", b(c.game_color));
        put("glow_always", b(c.glow_always));
        put("glow_mode", c.glow_mode.to_string());
        put("glow_a", c.glow_a.to_string());
        put("glow_b", c.glow_b.to_string());
        put("game_yes", c.game_yes.join("|"));
        put("game_log", b(c.game_log));
        put("game_boost", b(c.game_boost));
        put("game_power", b(c.game_power));
        put("game_quiet", b(c.game_quiet));
        put("plan_before", c.plan_before.to_string());
        put("net_bits", b(c.net_bits));
        put("ping_host", c.ping_host.to_string());
        put("game_no", c.game_no.join("|"));
        put("start_hidden", b(c.start_hidden));
        put("close_to_tray", b(c.close_to_tray));
        put("hotkeys", b(c.hotkeys));
        put("auto_ram", b(c.auto_ram));
        put("win_x", c.win_x.to_string());
        put("win_y", c.win_y.to_string());
        put("win_w", c.win_w.to_string());
        put("win_h", c.win_h.to_string());
        put("win_max", b(c.win_max));
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dot_becomes_bar_only_once() {
        let mut c = Config::parse("grip=4\n");
        assert_eq!(c.grip, 0);
        c.grip = 4;
        assert_eq!(Config::parse(&c.serialize()).grip, 4);
        assert_eq!(Config::parse("grip=1\n").grip, 1);
    }

    #[test]
    fn roundtrip() {
        let mut c = Config::default();
        c.theme = 2;
        c.island_metrics = vec![M::Low01, M::Uptime];
        c.ev_on[3] = false;
        c.material = 3;
        c.grip = 2;
        c.art_style = 2;
        c.notch_player = true;
        c.toured = true;
        c.game_color = true;
        c.glow_mode = 4;
        c.glow_always = false;
        c.music_color = 2;
        c.music_pick = 3;
        c.glow_a = 6;
        c.glow_b = 3;
        c.game_list_only = true;
        c.game_log = false;
        c.game_power = true;
        c.plan_before = 0x8c5e7fda_e8bf_4a96_9a85_a6e23a8c635c;
        c.net_bits = true;
        c.ping_host = 2;
        c.game_yes = vec!["jogo.exe".into(), "outro jogo.exe".into()];
        c.game_no = vec!["scrcpy.exe".into()];
        c.interval_ms = 1000;
        c.pinned = true;
        c.edge_pull = 0.8;
        assert!(Config::parse(&c.serialize()) == c);
    }
    #[test]
    fn music_starts_with_the_theme_color_and_a_still_cover() {
        let c = Config::parse("album_color=1\nart_style=1");
        assert!((c.music_color, c.art_style) == (1, 0));
        assert!(Config::parse("music_color=1\nart_style=1").art_style == 1);
    }
    #[test]
    fn old_background_choice_is_kept() {
        assert!(Config::parse("island_black=1").material == 0);
        assert!(Config::parse("island_black=0").material == MAT_THEME);
    }
    #[test]
    fn bottom_edge_moves_to_the_top() {
        assert!(Config::parse("dock=1").dock == EDGE_TOP);
        assert!(Config::parse("dock=3").dock == EDGE_RIGHT);
    }
    #[test]
    fn old_settings_get_cpu_temperature() {
        let old = Config::parse("island_metrics=cpu,gputemp,down");
        assert!(old.island_metrics == vec![M::Cpu, M::GpuTemp, M::CpuTemp]);
        let new = Config::parse("siglas=0\nisland_metrics=cpu,down");
        assert!(new.island_metrics == vec![M::Cpu, M::Down]);
    }
}
