use std::time::Instant;

use crate::metrics::M;
use crate::sensors::Snapshot;

const SECS: f32 = 0.4;
const N: usize = 21;

#[derive(Default)]
pub struct Ticker {
    pub shown: Snapshot,
    from: [Option<f64>; N],
    to: [Option<f64>; N],
    since: Option<Instant>,
    primed: bool,
    drawn: String,
}

impl Ticker {
    pub fn retarget(&mut self, new: &Snapshot, animate: bool) {
        let from = numbers(&mut self.shown);
        self.shown = new.clone();
        self.since = None;
        if animate && self.primed {
            self.from = from;
            self.to = numbers(&mut self.shown);
            self.since = Some(Instant::now());
            self.set(0.0);
        }
        self.primed = true;
    }

    pub fn step(&mut self) -> bool {
        let Some(since) = self.since else { return false };
        let k = (since.elapsed().as_secs_f32() / SECS).min(1.0);
        self.set(k);
        if k >= 1.0 {
            self.since = None;
        }
        true
    }

    pub fn changed(&mut self, metrics: &[M]) -> bool {
        use std::fmt::Write;
        let mut now = format!("{:.0};", self.shown.power.total);
        for &m in metrics {
            let v = m.value(&self.shown);
            let ring = v.ratio.map_or(0, |r| (r * 150.0) as i32);
            let _ = write!(now, "{}{ring};", v.text);
        }
        let changed = now != self.drawn;
        self.drawn = now;
        changed
    }

    fn set(&mut self, k: f32) {
        let e = 1.0 - (1.0 - k as f64).powi(3);
        let (from, to) = (self.from, self.to);
        each(&mut self.shown, |i, v| {
            if let (Some(a), Some(b)) = (from[i], to[i]) {
                *v = if k >= 1.0 { b } else { a + (b - a) * e };
            }
        });
    }
}

fn numbers(s: &mut Snapshot) -> [Option<f64>; N] {
    let mut out = [None; N];
    each(s, |i, v| out[i] = Some(*v));
    out
}

fn each(s: &mut Snapshot, mut f: impl FnMut(usize, &mut f64)) {
    let mut i = 0;
    macro_rules! num {
        ($field:expr, $kind:ty) => {{
            let mut v = $field as f64;
            f(i, &mut v);
            $field = v as $kind;
            i += 1;
        }};
    }
    macro_rules! opt {
        ($field:expr) => {{
            if let Some(x) = $field {
                let mut v = x as f64;
                f(i, &mut v);
                $field = Some(v as f32);
            }
            i += 1;
        }};
    }
    num!(s.cpu.usage, f32);
    num!(s.cpu.mhz, f32);
    opt!(s.cpu.temp);
    num!(s.cpu.watts, f32);
    num!(s.gpu.usage, f32);
    opt!(s.gpu.temp);
    opt!(s.gpu.hotspot);
    opt!(s.gpu.watts);
    opt!(s.gpu.clock);
    opt!(s.gpu.fan_rpm);
    num!(s.gpu.vram_used, u64);
    num!(s.ram.load, f32);
    num!(s.power.total, f32);
    num!(s.fps.fps, f32);
    num!(s.fps.low1, f32);
    num!(s.fps.low01, f32);
    num!(s.fps.frametime, f32);
    num!(s.net.down_bps, f64);
    num!(s.net.up_bps, f64);
    num!(s.disk.read_bps, f64);
    num!(s.disk.write_bps, f64);
    debug_assert_eq!(i, N);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_from_old_to_new() {
        let mut a = Snapshot::default();
        a.cpu.usage = 10.0;
        a.power.total = 90.0;
        let mut t = Ticker::default();
        t.retarget(&a, true);
        assert!(!t.step() && t.shown.cpu.usage == 10.0, "o primeiro quadro entra direto");

        let mut b = a.clone();
        b.cpu.usage = 50.0;
        b.power.total = 70.0;
        b.gpu.temp = Some(49.0);
        t.retarget(&b, true);
        assert_eq!((t.shown.cpu.usage, t.shown.power.total), (10.0, 90.0));
        assert_eq!(t.shown.gpu.temp, Some(49.0));
        t.set(0.5);
        assert!(t.shown.cpu.usage > 30.0 && t.shown.cpu.usage < 50.0);
        assert!(t.shown.power.total < 80.0 && t.shown.power.total > 70.0);
        t.set(1.0);
        assert_eq!((t.shown.cpu.usage, t.shown.power.total), (50.0, 70.0));

        t.retarget(&a, false);
        assert!(!t.step() && t.shown.cpu.usage == 10.0);
    }
}
