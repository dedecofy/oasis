use crate::gfx::{Gfx, Surface, R};
use crate::{theme, Result};

fn draw(gfx: &Gfx, size: i32) -> Result<Surface> {
    let mut s = Surface::new(gfx, size, size)?;
    let f = size as f32;
    s.paint(gfx, 1.0, (0.0, 0.0), |p| {
        p.gradient(R::new(0.0, 0.0, f, f), f * 0.26, theme::hex(0x2C2C30), theme::BLACK);
        p.icon("palm", f / 2.0, f / 2.0, f * 0.92, theme::WHITE);
    });
    Ok(s)
}

pub fn pixels(gfx: &Gfx, size: i32) -> Vec<u32> {
    let Ok(mut s) = draw(gfx, size) else { return Vec::new() };
    s.pixels()
        .iter()
        .map(|&p| {
            let a = p >> 24;
            if a == 0 {
                return 0;
            }
            let un = |shift: u32| ((((p >> shift) & 255) * 255 / a).min(255)) << shift;
            (a << 24) | un(0) | un(8) | un(16)
        })
        .collect()
}

pub fn save(gfx: &Gfx, size: i32, path: &str) -> Result<()> {
    draw(gfx, size)?.write_png(path)
}

pub fn stamp(gfx: &Gfx, dir: &str) -> Result<()> {
    for size in [48, 64, 128, 256] {
        save(gfx, size, &format!("{dir}/oasis-{size}.png"))?;
    }
    Ok(())
}
