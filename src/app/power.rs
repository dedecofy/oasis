use super::*;
use crate::config::EV_POWER;

const OFF: [u32; 5] = [0, 30, 60, 120, 180];

fn plans(ui: &mut Ui, local: &mut Local, r: R) {
    let t = ui.t;
    panel(ui, r, "plug", "Plano de energia", "");
    let lit = ui.lit();
    let mut pick = None;
    for (i, (plan, name, active)) in local.cache.plans.iter().take(5).enumerate() {
        let row = R::new(r.x + 6.0, r.y + 46.0 + i as f32 * 36.0, r.w - 12.0, 36.0);
        if ui.press(id("plan", i), row).0 && !active {
            pick = Some(*plan);
        }
        if ui.hover(row) {
            ui.p.rrect(row, 8.0, t.text.alpha(0.05));
        }
        ui.p.ring(r.x + 27.0, row.cy(), 7.5, 1.5, if *active { lit } else { t.text2 });
        if *active {
            ui.p.circle(r.x + 27.0, row.cy(), 4.0, lit);
        }
        ui.p.text(name, R::new(r.x + 46.0, row.y, r.w - 60.0, row.h), 12.0, if *active { 600 } else { 500 }, t.text, Align::Left);
    }
    if local.cache.plans.is_empty() {
        ui.p.text(os("O Windows não informou os planos", "Este sistema não oferece perfis de energia"), R::new(r.x, r.y + 46.0, r.w, 40.0), 12.0, 500, t.text2, Align::Center);
    }
    if let Some(g) = pick {
        if !tools::set_power_plan(g) {
            local.toast = Some(("Não foi possível trocar o plano".into(), theme::RED, Instant::now()));
        }
        local.cache.plans = tools::power_plans();
    }
}

pub fn draw(ui: &mut Ui, d: &mut Data, local: &mut Local, out: &mut Vec<Do>, x: f32, mut y: f32, w: f32) -> f32 {
    let s = d.snap;
    let lit = ui.lit();
    let secs = d.cfg.interval_ms.max(1000) as f32 / 1000.0;
    let data = perf::all(&s.hist.watts);
    let top = (data.iter().fold(60.0f32, |a, &b| a.max(b)) * 1.12 / 20.0).ceil() * 20.0;
    let sub = if s.power.measured { "Medido na bateria" } else { "Estimativa na tomada, com os ajustes de Dados e consumo" };
    let watts = |v: f32| format!("{v:.0} W");
    y = perf::hero(ui, x, y, w, "Consumo do computador", sub, &watts(s.power.total), &[Series { name: "Total", data: &data, color: lit }], top, secs, &watts);

    let price = d.cfg.price_kwh as f64;
    let today = crate::sensors::today();
    let (day, (month, days)) = (d.diary.today(), d.diary.month(today));
    let whole = month.wh / days.max(1) as f64 * crate::diary::days_in_month(today) as f64;
    let kwh = |wh: f64, n: usize| format!("{} kWh", win::dec(wh / 1000.0, n));
    let mut rows = vec![
        ("Hoje", format!("{}  ·  {}", kwh(day.wh, 2), money(day.wh / 1000.0 * price))),
        ("Neste mês", format!("{}  ·  {}", kwh(month.wh, 1), money(month.wh / 1000.0 * price))),
        ("Se usar assim todo dia", format!("{} no mês", money(whole / 1000.0 * price))),
        ("Desde que abriu", kwh(s.power.session_wh, 3)),
        ("Processador", format!("{}{:.0} W", if s.cpu.watts_real { "" } else { "~" }, s.cpu.watts)),
        ("Placa de vídeo", format!("{}{:.0} W", if s.power.gpu_real { "" } else { "~" }, s.power.gpu)),
        ("Demais peças", format!("~{:.0} W", s.power.other)),
        ("Preço usado", format!("{} por kWh", money(price))),
    ];
    if let Some(b) = &s.battery {
        rows.push(("Bateria", format!("{}%", b.percent)));
        rows.push(("Estado", if b.charging { "Carregando" } else if b.on_ac { "Na tomada" } else { "Na bateria" }.into()));
        rows.push(("Tempo restante", b.secs.map(|s| win::duration(s as u64)).unwrap_or_else(|| NONE.into())));
        rows.push(("Fluxo", b.rate_w.map(|w| format!("{} W", win::dec(w, 1))).unwrap_or_else(|| NONE.into())));
    }
    y = specs(ui, x, y, w, &rows) + 12.0;

    let left = ((w - 12.0) * 0.62).floor();
    let r = R::new(x, y, left, 236.0);
    let b = panel(ui, r, "calendar", "Consumo por dia", "Últimos 14 dias");
    let days: Vec<_> = d.diary.recent(today, 14).iter().map(|d| (d.date, d.wh)).collect();
    bars(ui, b, &days, &|v| format!("{} kWh  ·  {}", win::dec(v / 1000.0, 2), money(v / 1000.0 * price)));
    plans(ui, local, R::new(x + left + 12.0, y, w - left - 12.0, 236.0));
    y = r.bottom() + 18.0;

    y = section(ui, x, y, "Opções");
    let extra = d.extra;
    let c = &mut *d.cfg;
    let mut rows = Rows::new(ui, x, y, w, 5);
    let v = money(c.price_kwh as f64);
    rows.slider(ui, "wallet", "Preço do kWh", "Está na sua conta de luz", &v, &mut c.price_kwh, 0.0, 3.0, 0.05);
    let mut awake = extra.awake;
    rows.toggle(ui, "awake", "Não suspender", "Mantém o PC e a tela ligados enquanto o Oásis estiver aberto", &mut awake);
    if awake != extra.awake {
        out.push(Do::Awake);
    }
    let desc = match extra.off_at {
        Some(at) => format!("Faltam {}", win::duration(at.saturating_duration_since(Instant::now()).as_secs() + 59)),
        None => "Precisa do Oásis aberto; avisa 1 minuto antes".to_string(),
    };
    let sel = OFF.iter().position(|&m| m == extra.off_min).unwrap_or(0);
    if let Some(i) = rows.choice(ui, "power", "Desligar o PC sozinho", &desc, &["Não", "30 min", "1 h", "2 h", "3 h"], sel) {
        out.push(Do::OffIn(OFF[i]));
    }
    rows.toggle(ui, "battery", "Avisos de energia", "Carregador ligado, desligado e bateria fraca, na ilha", &mut c.ev_on[EV_POWER]);
    let r = rows.row(ui, "moon", "Tela e suspensão", os("Quando o Windows apaga a tela e dorme", "Quando o sistema apaga a tela e dorme"), 120.0);
    if ui.button(id("sleepset", 0), R::new(r.x, r.cy() - 17.0, r.w, 34.0), "Abrir", "", Kind::Plain) {
        win::shell_open(win::POWER, "", "open");
    }
    rows.end() - 18.0
}
