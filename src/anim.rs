#[derive(Clone, Copy, Debug)]
pub struct Spring {
    pub x: f32,
    pub v: f32,
    pub t: f32,
}

#[derive(Clone, Copy)]
pub struct Feel {
    pub response: f32,
    pub damping: f32,
}

impl Spring {
    pub fn new(x: f32) -> Self {
        Spring { x, v: 0.0, t: x }
    }

    pub fn snap(&mut self, x: f32) {
        self.x = x;
        self.t = x;
        self.v = 0.0;
    }

    pub fn moving(&self) -> bool {
        (self.x - self.t).abs() > 0.02 || self.v.abs() > 0.2
    }

    pub fn step(&mut self, dt: f32, feel: Feel) -> bool {
        if !self.moving() {
            self.x = self.t;
            self.v = 0.0;
            return false;
        }
        let w = std::f32::consts::TAU / feel.response.max(0.05);
        let k = w * w;
        let c = 2.0 * feel.damping * w;
        let n = (dt / 0.004).ceil().max(1.0) as u32;
        let h = dt / n as f32;
        for _ in 0..n {
            let a = -k * (self.x - self.t) - c * self.v;
            self.v += a * h;
            self.x += self.v * h;
        }
        true
    }
}

pub fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
