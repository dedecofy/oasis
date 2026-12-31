const ICONS: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/icons.txt"));
pub const BOX: f32 = 24.0;

pub fn shapes(name: &str) -> impl Iterator<Item = (&'static str, f32, bool)> + '_ {
    ICONS.lines().filter_map(move |l| {
        let mut p = l.splitn(4, '|');
        if p.next()? != name {
            return None;
        }
        let op = p.next()?.parse().ok()?;
        let even = p.next()? == "e";
        Some((p.next()?, op, even))
    })
}

struct Lexer<'a> {
    s: &'a [u8],
    i: usize,
}

impl Lexer<'_> {
    fn skip(&mut self) {
        while self.i < self.s.len() && (self.s[self.i] == b',' || self.s[self.i].is_ascii_whitespace()) {
            self.i += 1;
        }
    }
    fn num(&mut self) -> f32 {
        self.skip();
        let start = self.i;
        let (mut dot, mut exp) = (false, false);
        while self.i < self.s.len() {
            let c = self.s[self.i];
            let ok = match c {
                b'0'..=b'9' => true,
                b'-' | b'+' => self.i == start || matches!(self.s[self.i - 1], b'e' | b'E'),
                b'.' if !dot && !exp => {
                    dot = true;
                    true
                }
                b'e' | b'E' if !exp => {
                    exp = true;
                    true
                }
                _ => false,
            };
            if !ok {
                break;
            }
            self.i += 1;
        }
        std::str::from_utf8(&self.s[start..self.i]).ok().and_then(|t| t.parse().ok()).unwrap_or(0.0)
    }
    fn flag(&mut self) -> bool {
        self.skip();
        let f = self.i < self.s.len() && self.s[self.i] == b'1';
        self.i += 1;
        f
    }
}

pub enum Seg {
    Move(f32, f32),
    Line(f32, f32),
    Cubic((f32, f32), (f32, f32), (f32, f32)),
    Arc { rx: f32, ry: f32, turn: f32, large: bool, sweep: bool, to: (f32, f32) },
    End(bool),
}

pub fn parse(d: &str, mut out: impl FnMut(Seg)) {
    {
        let mut lx = Lexer { s: d.as_bytes(), i: 0 };
        let (mut x, mut y, mut sx, mut sy) = (0f32, 0f32, 0f32, 0f32);
        let (mut cx, mut cy) = (0f32, 0f32);
        let mut open = false;
        let mut cmd = b'M';
        let mut prev = b' ';
        loop {
            lx.skip();
            if lx.i >= lx.s.len() {
                break;
            }
            if lx.s[lx.i].is_ascii_alphabetic() {
                cmd = lx.s[lx.i];
                lx.i += 1;
            } else if cmd == b'M' {
                cmd = b'L';
            } else if cmd == b'm' {
                cmd = b'l';
            }
            let rel = cmd.is_ascii_lowercase();
            let (bx, by) = if rel { (x, y) } else { (0.0, 0.0) };
            let up = cmd.to_ascii_uppercase();
            if up != b'M' && up != b'Z' && !open {
                out(Seg::Move(x, y));
                open = true;
            }
            match up {
                b'M' => {
                    if open {
                        out(Seg::End(false));
                    }
                    x = bx + lx.num();
                    y = by + lx.num();
                    sx = x;
                    sy = y;
                    out(Seg::Move(x, y));
                    open = true;
                }
                b'L' => {
                    x = bx + lx.num();
                    y = by + lx.num();
                    out(Seg::Line(x, y));
                }
                b'H' => {
                    x = bx + lx.num();
                    out(Seg::Line(x, y));
                }
                b'V' => {
                    y = by + lx.num();
                    out(Seg::Line(x, y));
                }
                b'C' | b'S' => {
                    let (x1, y1) = if up == b'C' {
                        (bx + lx.num(), by + lx.num())
                    } else if matches!(prev, b'C' | b'S') {
                        (2.0 * x - cx, 2.0 * y - cy)
                    } else {
                        (x, y)
                    };
                    let x2 = bx + lx.num();
                    let y2 = by + lx.num();
                    x = bx + lx.num();
                    y = by + lx.num();
                    cx = x2;
                    cy = y2;
                    out(Seg::Cubic((x1, y1), (x2, y2), (x, y)));
                }
                b'Q' | b'T' => {
                    let (x1, y1) = if up == b'Q' {
                        (bx + lx.num(), by + lx.num())
                    } else if matches!(prev, b'Q' | b'T') {
                        (2.0 * x - cx, 2.0 * y - cy)
                    } else {
                        (x, y)
                    };
                    let nx = bx + lx.num();
                    let ny = by + lx.num();
                    let c1 = (x + 2.0 / 3.0 * (x1 - x), y + 2.0 / 3.0 * (y1 - y));
                    let c2 = (nx + 2.0 / 3.0 * (x1 - nx), ny + 2.0 / 3.0 * (y1 - ny));
                    out(Seg::Cubic(c1, c2, (nx, ny)));
                    cx = x1;
                    cy = y1;
                    x = nx;
                    y = ny;
                }
                b'A' => {
                    let rx = lx.num().abs();
                    let ry = lx.num().abs();
                    let rot = lx.num();
                    let large = lx.flag();
                    let sweep = lx.flag();
                    x = bx + lx.num();
                    y = by + lx.num();
                    out(Seg::Arc { rx, ry, turn: rot, large, sweep, to: (x, y) });
                }
                _ => {
                    if open {
                        out(Seg::End(true));
                        open = false;
                    }
                    x = sx;
                    y = sy;
                    if up != b'Z' {
                        break;
                    }
                }
            }
            prev = up;
        }
        if open {
            out(Seg::End(false));
        }
    }
}
