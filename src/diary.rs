use std::time::{Duration, Instant};

use crate::sensors::Snapshot;

const DAYS: usize = 92;
const MATCHES: usize = 40;
const SHORTEST: u32 = 120;
const GAP: Duration = Duration::from_secs(90);

#[derive(Clone, Default, PartialEq, Debug)]
pub struct Day {
    pub date: u32,
    pub wh: f64,
    pub down: u64,
    pub up: u64,
}

#[derive(Clone, Default, PartialEq, Debug)]
pub struct Match {
    pub date: u32,
    pub minute: u32,
    pub secs: u32,
    pub fps: f32,
    pub low1: f32,
    pub temp: f32,
    pub name: String,
}

struct Live {
    pid: u32,
    seen: Instant,
    secs: f32,
    fps: f64,
    low1: f64,
    game: Match,
}

#[derive(Default)]
pub struct Diary {
    pub days: Vec<Day>,
    pub matches: Vec<Match>,
    live: Option<Live>,
    last: (f64, u64, u64),
    changed: bool,
    saved: Option<Instant>,
    pub frozen: bool,
}

fn file() -> std::path::PathBuf {
    crate::config::dir().join("historico.txt")
}

impl Diary {
    pub fn load() -> Diary {
        let mut d = Diary::parse(&std::fs::read_to_string(file()).unwrap_or_default());
        d.saved = Some(Instant::now());
        d
    }

    pub fn parse(text: &str) -> Diary {
        let mut d = Diary::default();
        for line in text.lines() {
            let f: Vec<&str> = line.splitn(8, ';').collect();
            macro_rules! n {
                ($i:expr) => {
                    f.get($i).and_then(|v| v.trim().parse().ok()).unwrap_or_default()
                };
            }
            match f[0] {
                "d" if f.len() >= 5 => d.days.push(Day { date: n!(1), wh: n!(2), down: n!(3), up: n!(4) }),
                "p" if f.len() == 8 => d.matches.push(Match {
                    date: n!(1),
                    minute: n!(2),
                    secs: n!(3),
                    fps: n!(4),
                    low1: n!(5),
                    temp: n!(6),
                    name: f[7].to_string(),
                }),
                _ => {}
            }
        }
        d.days.retain(|d| d.date > 0 && d.wh.is_finite());
        d.trim();
        d
    }

    pub fn serialize(&self) -> String {
        let days = self.days.iter().map(|d| format!("d;{};{:.3};{};{}\n", d.date, d.wh, d.down, d.up));
        let games = self.matches.iter().map(|m| {
            format!("p;{};{};{};{:.1};{:.1};{:.0};{}\n", m.date, m.minute, m.secs, m.fps, m.low1, m.temp, m.name)
        });
        days.chain(games).collect()
    }

    fn trim(&mut self) {
        let extra = self.days.len().saturating_sub(DAYS);
        self.days.drain(..extra);
        let extra = self.matches.len().saturating_sub(MATCHES);
        self.matches.drain(..extra);
    }

    pub fn step(&mut self, s: &Snapshot, date: u32, minute: u32, record: bool) {
        let now = (s.power.session_wh, s.net.session_down, s.net.session_up);
        if self.days.last().map(|d| d.date) != Some(date) {
            self.days.push(Day { date, ..Default::default() });
            self.trim();
        }
        if let Some(day) = self.days.last_mut() {
            day.wh += (now.0 - self.last.0).max(0.0);
            day.down += now.1.saturating_sub(self.last.1);
            day.up += now.2.saturating_sub(self.last.2);
        }
        self.changed |= now != self.last;
        self.last = now;

        let f = &s.fps;
        if self.live.as_ref().is_some_and(|l| l.seen.elapsed() > GAP || f.in_game && f.pid != l.pid) {
            self.finish(record);
        }
        if f.in_game && f.fps > 0.0 {
            let live = self.live.get_or_insert_with(|| Live {
                pid: f.pid,
                seen: Instant::now(),
                secs: 0.0,
                fps: 0.0,
                low1: 0.0,
                game: Match { date, minute, name: f.process.trim_end_matches(".exe").to_string(), ..Default::default() },
            });
            let dt = live.seen.elapsed().as_secs_f32().min(5.0);
            live.seen = Instant::now();
            live.secs += dt;
            live.fps += (f.fps * dt) as f64;
            live.low1 += (f.low1 * dt) as f64;
            live.game.temp = live.game.temp.max(s.gpu.temp.unwrap_or(0.0));
        }
        if self.changed && self.saved.map_or(true, |t| t.elapsed() > Duration::from_secs(300)) {
            self.save();
        }
    }

    fn finish(&mut self, record: bool) {
        let Some(l) = self.live.take() else { return };
        let mut m = l.game;
        m.secs = l.secs as u32;
        if !record || m.secs < SHORTEST {
            return;
        }
        m.fps = (l.fps / l.secs as f64) as f32;
        m.low1 = (l.low1 / l.secs as f64) as f32;
        self.matches.push(m);
        self.trim();
        self.save();
    }

    pub fn close(&mut self, record: bool) {
        self.finish(record);
        self.save();
    }

    pub fn save(&mut self) {
        if self.frozen {
            return;
        }
        self.saved = Some(Instant::now());
        self.changed = false;
        let _ = std::fs::create_dir_all(crate::config::dir());
        let _ = std::fs::write(file(), self.serialize());
    }

    pub fn playing(&self) -> bool {
        self.live.is_some()
    }

    pub fn playing_for(&self) -> Option<u32> {
        self.live.as_ref().map(|l| l.secs as u32)
    }

    pub fn today(&self) -> Day {
        self.days.last().cloned().unwrap_or_default()
    }

    pub fn month(&self, date: u32) -> (Day, u32) {
        let mut sum = Day { date, ..Default::default() };
        let mut n = 0;
        for d in self.days.iter().filter(|d| d.date / 100 == date / 100) {
            sum.wh += d.wh;
            sum.down += d.down;
            sum.up += d.up;
            n += 1;
        }
        (sum, n)
    }

    pub fn recent(&self, date: u32, n: usize) -> Vec<Day> {
        let end = to_number(date);
        (0..n as i64)
            .rev()
            .map(|back| {
                let date = to_date(end - back);
                self.days.iter().find(|d| d.date == date).cloned().unwrap_or(Day { date, ..Default::default() })
            })
            .collect()
    }
}

fn to_number(date: u32) -> i64 {
    let (y, m, d) = ((date / 10000) as i64, (date / 100 % 100) as i64, (date % 100) as i64);
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy
}

fn to_date(n: i64) -> u32 {
    let era = n.div_euclid(146_097);
    let doe = n - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y * 10_000 + m * 100 + d) as u32
}

pub fn days_in_month(date: u32) -> u32 {
    let (y, m) = (date / 10000, date / 100 % 100);
    let next = if m == 12 { (y + 1) * 10000 + 101 } else { y * 10000 + (m + 1) * 100 + 1 };
    (to_number(next) - to_number(date / 100 * 100 + 1)) as u32
}

pub fn sample(date: u32) -> Diary {
    let mut d = Diary { frozen: true, ..Default::default() };
    let end = to_number(date);
    for i in 0..20i64 {
        let k = i as f64;
        if i == 7 || i == 12 {
            continue;
        }
        let wh = 900.0 + 700.0 * (k * 1.3).sin() + 40.0 * k;
        d.days.push(Day { date: to_date(end - 19 + i), wh, down: (wh * 9.0e6) as u64, up: (wh * 1.1e6) as u64 });
    }
    for (back, minute, secs, fps, low1, temp, name) in [
        (3, 1290, 5400, 143.2, 96.0, 71.0, "javaw"),
        (1, 1215, 2760, 88.0, 61.5, 76.0, "Cyberpunk2077"),
        (0, 870, 1500, 199.4, 131.0, 64.0, "cs2"),
    ] {
        d.matches.push(Match { date: to_date(end - back), minute, secs, fps, low1, temp, name: name.into() });
    }
    d
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip() {
        let mut d = sample(20261230);
        d.matches[0].name = "nome; com ponto e virgula".into();
        let back = Diary::parse(&d.serialize());
        assert_eq!(back.matches, d.matches);
        assert_eq!(back.days.len(), d.days.len());
        assert!((back.days[3].wh - d.days[3].wh).abs() < 0.001);
        assert_eq!(Diary::parse("d;abc\n\np;1;2\nd;20260101;5.0;1;2").days.len(), 1);
    }

    #[test]
    fn calendar_walks_across_months_and_years() {
        assert_eq!(to_date(to_number(20270101) - 1), 20261231);
        assert_eq!(to_date(to_number(20280228) + 1), 20280229);
        assert_eq!(days_in_month(20261215), 31);
        assert_eq!(days_in_month(20270214), 28);
        let list = sample(20270102).recent(20270102, 14);
        assert_eq!((list.len(), list[0].date, list[13].date), (14, 20261220, 20270102));
    }

    #[test]
    fn sums_what_was_used_today() {
        let mut d = Diary { frozen: true, ..Default::default() };
        let mut s = Snapshot::default();
        for wh in [1.0, 2.5, 4.0] {
            s.power.session_wh = wh;
            s.net.session_down += 100;
            d.step(&s, 20261230, 10, true);
        }
        assert_eq!((d.today().wh, d.today().down), (4.0, 300));
        s.power.session_wh = 5.0;
        d.step(&s, 20261231, 0, true);
        assert_eq!((d.days.len(), d.today().wh), (2, 1.0));
        assert_eq!(d.month(20261231).0.wh, 5.0);
    }

    #[test]
    fn short_matches_are_left_out() {
        let mut d = Diary { frozen: true, ..Default::default() };
        let mut s = Snapshot::default();
        (s.fps.in_game, s.fps.fps, s.fps.pid) = (true, 120.0, 7);
        s.fps.process = "jogo.exe".into();
        d.step(&s, 20261230, 10, true);
        assert!(d.playing());
        d.close(true);
        assert!(d.matches.is_empty() && !d.playing());
        d.step(&s, 20261230, 10, true);
        if let Some(l) = d.live.as_mut() {
            (l.secs, l.fps, l.low1) = (600.0, 72_000.0, 48_000.0);
        }
        d.close(true);
        assert_eq!((d.matches[0].name.as_str(), d.matches[0].fps, d.matches[0].low1), ("jogo", 120.0, 80.0));
    }
}
