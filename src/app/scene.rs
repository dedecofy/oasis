use super::*;

const DAY: f32 = 36.0;
const SUN: f32 = 0.70;

struct Light {
    sky: u32,
    far: u32,
    mid: u32,
    near: u32,
    water: u32,
}

const LIGHTS: [Light; 4] = [
    Light { sky: 0x8A91A8, far: 0xA79AA2, mid: 0xB58F86, near: 0x86666A, water: 0x5E6A82 },
    Light { sky: 0x6FA3B8, far: 0xD0B88C, mid: 0xC29A62, near: 0x957044, water: 0x3F7F8C },
    Light { sky: 0xC9785A, far: 0xA35A56, mid: 0x7E4350, near: 0x542F42, water: 0x3D3350 },
    Light { sky: 0x2B3550, far: 0x3A4666, mid: 0x2E3854, near: 0x212940, water: 0x1B2A44 },
];

fn dune(at: f32, seed: f32) -> f32 {
    0.5 + 0.34 * (at + seed).sin() + 0.16 * (at * 2.3 + seed * 1.7).sin()
}

pub fn draw(ui: &mut Ui, r: R, rad: f32, time: f32) {
    paint(ui, r, rad, time, true);
}

pub fn paint(ui: &mut Ui, r: R, rad: f32, time: f32, palms: bool) {
    let h = r.h;
    let day = (time / DAY + 0.10).fract();
    let part = day * LIGHTS.len() as f32;
    let (a, b) = (&LIGHTS[part as usize % 4], &LIGHTS[(part as usize + 1) % 4]);
    let k = smooth((part.fract() - 0.45) / 0.55);
    let c = |f: fn(&Light) -> u32| theme::hex(f(a)).mix(theme::hex(f(b)), k);
    let (sky, far, mid, near, water) = (c(|l| l.sky), c(|l| l.far), c(|l| l.mid), c(|l| l.near), c(|l| l.water));
    let shore = r.y + h * 0.86;

    ui.p.rrect(r, rad, sky);
    ui.p.clip_round(r, rad);

    let night = (1.0 - (sky.luma() - 0.21) / 0.12).clamp(0.0, 1.0);
    if night > 0.0 {
        for i in 0..26 {
            let f = i as f32;
            let (x, y) = ((f * 0.754_877 + 0.5).fract(), (f * 0.569_84 + 0.13).fract());
            let size = 0.7 + (i % 3) as f32 * 0.35;
            ui.p.circle(r.x + r.w * x, r.y + h * 0.46 * y, size, theme::WHITE.alpha(0.75 * night));
        }
    }

    let (walk, size, tone) = if day < SUN {
        (day / SUN, 0.115, theme::hex(0xFFE3B0))
    } else {
        ((day - SUN) / (1.0 - SUN), 0.075, theme::hex(0xE6EBF5))
    };
    let (sx, sy) = (r.x + r.w * (0.06 + 0.88 * walk), r.y + h * (0.66 - 0.50 * (walk * std::f32::consts::PI).sin()));
    ui.p.circle(sx, sy, h * size, tone);

    let layers = [(far, 0.42, 0.20, 0.62, 0.020, 0.0), (mid, 0.54, 0.22, 0.46, 0.045, 2.6), (near, 0.67, 0.22, 0.55, 0.095, 4.4)];
    let steps = (r.w / 9.0).ceil().max(8.0) as usize;
    let mut line = Vec::with_capacity(steps + 3);
    for (n, (color, top, tall, long, speed, seed)) in layers.into_iter().enumerate() {
        let shift = time * speed;
        let ground = |x: f32| r.y + h * (top + tall * (1.0 - dune(x / (h * long) + shift / long, seed)));
        if n == 2 && palms {
            let gap = h * 1.55;
            let first = (shift * h / gap).floor();
            for i in 0..=(r.w / gap) as i32 + 2 {
                let f = first + i as f32;
                let luck = (f * 0.618).rem_euclid(1.0);
                let x = (f + luck * 0.55) * gap - shift * h;
                let size = h * (0.30 + 0.16 * luck);
                ui.p.icon("palm", r.x + x, ground(x) - size * 0.36, size, near.mix(theme::BLACK, 0.38));
            }
        }
        line.clear();
        line.push((r.x - 2.0, r.bottom() + 2.0));
        for i in 0..=steps {
            let x = r.w * i as f32 / steps as f32;
            line.push((r.x + x + if i == 0 { -2.0 } else if i == steps { 2.0 } else { 0.0 }, ground(x)));
        }
        line.push((r.right() + 2.0, r.bottom() + 2.0));
        ui.p.path(&line, true, Some(color), None);
    }

    ui.p.rrect(R::new(r.x - 2.0, shore, r.w + 4.0, r.bottom() - shore + 2.0), 0.0, water);
    let deep = r.bottom() - shore;
    for i in 0..5 {
        let f = i as f32;
        let w = h * (0.17 - 0.022 * f) * (0.75 + 0.25 * (time * 1.7 + f * 1.9).sin());
        let x = sx + (time * 1.1 + f * 2.4).sin() * h * 0.018;
        ui.p.rrect(R::new(x - w / 2.0, shore + deep * (0.12 + 0.19 * f), w, (h * 0.011).max(1.0)), 0.8, tone.alpha(0.62 - 0.08 * f));
    }
    for i in 0..7 {
        let f = i as f32;
        let x = r.x + ((f * 0.618 + time * (0.006 + 0.002 * (i % 3) as f32)).fract() * 1.2 - 0.1) * r.w;
        let y = shore + deep * (0.2 + 0.7 * (f * 0.381).fract());
        ui.p.rrect(R::new(x, y, h * (0.10 + 0.05 * (i % 3) as f32), 1.0), 0.5, theme::WHITE.alpha(0.16));
    }
    ui.p.unclip_round();
}
