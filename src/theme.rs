#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

pub const fn hex(v: u32) -> Color {
    Color {
        r: ((v >> 16) & 255) as f32 / 255.0,
        g: ((v >> 8) & 255) as f32 / 255.0,
        b: (v & 255) as f32 / 255.0,
        a: 1.0,
    }
}

impl Color {
    pub const fn alpha(self, a: f32) -> Color {
        Color { r: self.r, g: self.g, b: self.b, a }
    }
    pub fn mix(self, o: Color, t: f32) -> Color {
        let l = |a: f32, b: f32| a + (b - a) * t;
        Color { r: l(self.r, o.r), g: l(self.g, o.g), b: l(self.b, o.b), a: l(self.a, o.a) }
    }
    pub fn luma(self) -> f32 {
        0.299 * self.r + 0.587 * self.g + 0.114 * self.b
    }
}

pub const WHITE: Color = hex(0xFFFFFF);
pub const BLACK: Color = hex(0x000000);
pub const GREEN: Color = hex(0x30D158);
pub const ORANGE: Color = hex(0xFF9F0A);
pub const RED: Color = hex(0xFF453A);
pub const BLUE: Color = hex(0x0A84FF);
pub const PURPLE: Color = hex(0xBF5AF2);
pub const CYAN: Color = hex(0x64D2FF);
pub const PINK: Color = hex(0xFF375F);
pub const YELLOW: Color = hex(0xFFD60A);
pub const GRAY: Color = hex(0x8E8E93);

pub const PALETTE: [(&str, Color); 10] = [
    ("Branco", WHITE),
    ("Cinza", GRAY),
    ("Azul", BLUE),
    ("Verde", GREEN),
    ("Roxo", PURPLE),
    ("Laranja", ORANGE),
    ("Vermelho", RED),
    ("Ciano", CYAN),
    ("Rosa", PINK),
    ("Amarelo", YELLOW),
];

pub fn palette(i: u8) -> Color {
    PALETTE[(i as usize) % PALETTE.len()].1
}

pub const THEMES: [&str; 4] = ["AMOLED", "Grafite", "Branco", "Auto"];

#[derive(Clone, Copy)]
pub struct Theme {
    pub bg: Color,
    pub card: Color,
    pub card2: Color,
    pub line: Color,
    pub text: Color,
    pub text2: Color,
    pub accent: Color,
    pub dark: bool,
    pub color_metrics: bool,
}

pub fn make(theme: u8, accent: u8, system_light: bool, color_metrics: bool) -> Theme {
    let kind = if theme == 3 { if system_light { 2 } else { 0 } } else { theme };
    let mut accent = palette(accent);
    let t = match kind {
        1 => Theme {
            bg: hex(0x161618),
            card: hex(0x242427),
            card2: hex(0x343438),
            line: hex(0x3F3F44),
            text: WHITE,
            text2: hex(0x9A9AA0),
            accent,
            dark: true,
            color_metrics,
        },
        2 => {
            if accent.luma() > 0.85 {
                accent = hex(0x1C1C1E);
            }
            Theme {
                bg: hex(0xF2F2F7),
                card: WHITE,
                card2: hex(0xE5E5EA),
                line: hex(0xD8D8DE),
                text: hex(0x0B0B0D),
                text2: hex(0x6C6C72),
                accent,
                dark: false,
                color_metrics,
            }
        }
        _ => Theme {
            bg: BLACK,
            card: hex(0x121214),
            card2: hex(0x212124),
            line: hex(0x2A2A2E),
            text: WHITE,
            text2: hex(0x8E8E93),
            accent,
            dark: true,
            color_metrics,
        },
    };
    t
}

impl Theme {
    pub fn metric(&self, c: Color) -> Color {
        if self.color_metrics {
            c
        } else {
            self.accent
        }
    }
}
