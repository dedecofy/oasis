use super::*;
use crate::config::{EV_NET, PING_HOSTS};
use std::sync::mpsc::{channel, Receiver};

const KEEP: usize = 60;

#[derive(Default)]
pub struct Ping {
    host: u8,
    pub list: Vec<Option<f32>>,
    rx: Option<Receiver<Option<u32>>>,
    at: Option<Instant>,
}

impl Ping {
    fn step(&mut self, host: u8, run: bool) {
        if self.host != host {
            *self = Ping { host, ..Default::default() };
        }
        if let Some(r) = self.rx.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.rx = None;
            self.list.push(r.map(|ms| ms as f32));
            let extra = self.list.len().saturating_sub(KEEP);
            self.list.drain(..extra);
        }
        if run && self.rx.is_none() && self.at.map_or(true, |t| t.elapsed().as_millis() >= 950) {
            self.at = Some(Instant::now());
            let (tx, rx) = channel();
            let ip = PING_HOSTS[host as usize % PING_HOSTS.len()].1;
            std::thread::spawn(move || {
                let _ = tx.send(tools::ping(ip));
            });
            self.rx = Some(rx);
        }
    }
}

fn response(ui: &mut Ui, local: &Local, r: R, host: &str) {
    let t = ui.t;
    let list = &local.ping.list;
    let b = panel(ui, r, "pulse", "Tempo de resposta", host);
    let good: Vec<f32> = list.iter().flatten().copied().collect();
    let now = match list.last() {
        Some(Some(ms)) => format!("{ms:.0} ms"),
        Some(None) => "sem resposta".into(),
        None => "medindo…".into(),
    };
    ui.p.text(&now, R::new(b.x, b.y, b.w * 0.5, 34.0), 24.0, 700, t.text, Align::Left);
    if !good.is_empty() {
        let mean = good.iter().sum::<f32>() / good.len() as f32;
        let worst = good.iter().fold(0.0f32, |a, &b| a.max(b));
        let lost = (list.len() - good.len()) as f32 / list.len() as f32 * 100.0;
        let cells = [("Média", format!("{mean:.0} ms")), ("Pior", format!("{worst:.0} ms")), ("Perda", format!("{lost:.0}%"))];
        let cw = 66.0;
        for (i, (name, v)) in cells.iter().enumerate() {
            let x = b.right() - cw * (3 - i) as f32;
            ui.p.text(v, R::new(x, b.y, cw, 18.0), 12.5, 600, t.text, Align::Right);
            ui.p.text(name, R::new(x, b.y + 17.0, cw, 15.0), 10.5, 500, t.text2, Align::Right);
        }
        let top = (worst * 1.25).max(20.0);
        let plot = R::new(b.x, b.y + 44.0, b.w, b.h - 46.0);
        ui.p.line(plot.x, plot.bottom(), plot.right(), plot.bottom(), 0.7, t.line);
        let lit = ui.lit();
        ui.p.curve(plot, &good, KEEP, top, lit, 1.8, 0.0);
    }
}

pub fn draw(ui: &mut Ui, d: &mut Data, local: &mut Local, x: f32, mut y: f32, w: f32) -> f32 {
    let s = d.snap;
    local.ping.step(d.cfg.ping_host, !ui.calm);
    let lit = ui.lit();
    let secs = d.cfg.interval_ms.max(1000) as f32 / 1000.0;
    let (down, up) = (perf::all(&s.hist.down), perf::all(&s.hist.up));
    let top = down.iter().chain(&up).fold(100_000.0f32, |a, &b| a.max(b)) * 1.12;
    let speed = |v: f32| win::net_speed(v as f64);
    let list = [Series { name: "Download", data: &down, color: lit }, Series { name: "Upload", data: &up, color: theme::ORANGE }];
    let name = if s.net.up || !s.net.ready { s.net.name.as_str() } else { "Desconectado" };
    let ip = format!("IP {}", if s.net.ip.is_empty() { NONE } else { &s.net.ip });
    let sub = if s.net.link_mbps > 0 { format!("Link de {} Mbps  ·  {ip}", s.net.link_mbps) } else { ip };
    y = perf::hero(ui, x, y, w, name, &sub, &win::net_speed(s.net.down_bps), &list, top, secs, &speed);

    let left = ((w - 12.0) * 0.5).floor();
    let host = PING_HOSTS[d.cfg.ping_host as usize % PING_HOSTS.len()].0;
    response(ui, local, R::new(x, y, left, 214.0), host);
    let r = R::new(x + left + 12.0, y, w - left - 12.0, 214.0);
    let today = crate::sensors::today();
    let b = panel(ui, r, "calendar", "Baixado por dia", "Últimos 14 dias");
    let days: Vec<_> = d.diary.recent(today, 14).iter().map(|d| (d.date, d.down as f64)).collect();
    bars(ui, b, &days, &|v| win::bytes(v as u64));
    y = r.bottom() + 12.0;

    let (day, (month, _)) = (d.diary.today(), d.diary.month(today));
    y = specs(ui, x, y, w, &[
        ("Baixado hoje", win::bytes(day.down)),
        ("Enviado hoje", win::bytes(day.up)),
        ("Baixado no mês", win::bytes(month.down)),
        ("Enviado no mês", win::bytes(month.up)),
    ]) + 18.0;

    y = section(ui, x, y, "Opções");
    let c = &mut *d.cfg;
    let mut rows = Rows::new(ui, x, y, w, 5);
    let units = ["MB/s", "Mbps"];
    if let Some(i) = rows.choice(ui, "speed", "Velocidade em", "Mbps é a medida que as operadoras usam", &units, usize::from(c.net_bits)) {
        c.net_bits = i == 1;
    }
    let hosts = PING_HOSTS.map(|h| h.0);
    if let Some(i) = rows.choice(ui, "pulse", "Medir resposta com", "Servidor usado no teste de ping", &hosts, c.ping_host as usize) {
        c.ping_host = i as u8;
    }
    rows.toggle(ui, "wifi-off", "Avisar se a internet cair", "Aparece na ilha ao cair e ao voltar", &mut c.ev_on[EV_NET]);
    let r = rows.row(ui, "globe", "Limpar DNS", "Resolve quando só alguns sites não abrem", 120.0);
    if ui.button(id("dns", 0), R::new(r.x, r.cy() - 17.0, r.w, 34.0), "Limpar", "", Kind::Plain) {
        let (text, color) = if tools::flush_dns() {
            ("Cache DNS limpo", theme::GREEN)
        } else {
            ("Não foi possível limpar o DNS", theme::RED)
        };
        local.toast = Some((text.into(), color, Instant::now()));
    }
    let r = rows.row(ui, "wifi", os("Rede no Windows", "Rede no sistema"), "Wi-Fi, cabo, VPN e proxy", 120.0);
    if ui.button(id("netset", 0), R::new(r.x, r.cy() - 17.0, r.w, 34.0), "Abrir", "", Kind::Plain) {
        win::shell_open(win::NETWORK, "", "open");
    }
    rows.end() - 18.0
}
