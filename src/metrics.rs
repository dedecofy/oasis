use crate::sensors::Snapshot;
use crate::theme::{self, Color};
use crate::win;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum M {
    Cpu,
    CpuFreq,
    CpuTemp,
    CpuW,
    Gpu,
    GpuTemp,
    GpuHot,
    GpuW,
    GpuClock,
    Vram,
    Fan,
    Ram,
    Watts,
    Fps,
    Low1,
    Low01,
    Frame,
    Down,
    Up,
    DiskR,
    DiskW,
    Clock,
    Battery,
    Uptime,
}

pub const ALL: [M; 24] = [
    M::Cpu,
    M::Gpu,
    M::Ram,
    M::Watts,
    M::Fps,
    M::Low1,
    M::Low01,
    M::Frame,
    M::CpuTemp,
    M::CpuFreq,
    M::CpuW,
    M::GpuTemp,
    M::GpuHot,
    M::GpuW,
    M::GpuClock,
    M::Vram,
    M::Fan,
    M::Down,
    M::Up,
    M::DiskR,
    M::DiskW,
    M::Clock,
    M::Battery,
    M::Uptime,
];

pub struct Value {
    pub text: String,
    pub ratio: Option<f32>,
    pub hot: bool,
}

impl M {
    pub fn key(self) -> &'static str {
        match self {
            M::Cpu => "cpu",
            M::CpuFreq => "cpufreq",
            M::CpuTemp => "cputemp",
            M::CpuW => "cpuw",
            M::Gpu => "gpu",
            M::GpuTemp => "gputemp",
            M::GpuHot => "gpuhot",
            M::GpuW => "gpuw",
            M::GpuClock => "gpuclock",
            M::Vram => "vram",
            M::Fan => "fan",
            M::Ram => "ram",
            M::Watts => "watts",
            M::Fps => "fps",
            M::Low1 => "low1",
            M::Low01 => "low01",
            M::Frame => "frame",
            M::Down => "down",
            M::Up => "up",
            M::DiskR => "diskr",
            M::DiskW => "diskw",
            M::Clock => "clock",
            M::Battery => "battery",
            M::Uptime => "uptime",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            M::Cpu => "Uso da CPU",
            M::CpuFreq => "Clock da CPU",
            M::CpuTemp => "Temperatura da CPU",
            M::CpuW => "Watts da CPU",
            M::Gpu => "Uso da GPU",
            M::GpuTemp => "Temperatura da GPU",
            M::GpuHot => "Hotspot da GPU",
            M::GpuW => "Watts da GPU",
            M::GpuClock => "Clock da GPU",
            M::Vram => "Memória de vídeo",
            M::Fan => "Ventoinha da GPU",
            M::Ram => "Memória RAM",
            M::Watts => "Consumo total",
            M::Fps => "FPS",
            M::Low1 => "1% low",
            M::Low01 => "0,1% low",
            M::Frame => "Frametime",
            M::Down => "Download",
            M::Up => "Upload",
            M::DiskR => "Leitura de disco",
            M::DiskW => "Gravação de disco",
            M::Clock => "Relógio",
            M::Battery => "Bateria",
            M::Uptime => "Tempo ligado",
        }
    }

    pub fn short(self) -> &'static str {
        match self {
            M::Cpu => "CPU",
            M::CpuFreq => "CLOCK",
            M::CpuTemp => "CPU °C",
            M::CpuW => "CPU W",
            M::Gpu => "GPU",
            M::GpuTemp => "GPU °C",
            M::GpuHot => "HOTSPOT",
            M::GpuW => "GPU W",
            M::GpuClock => "GPU MHz",
            M::Vram => "VRAM",
            M::Fan => "FAN",
            M::Ram => "RAM",
            M::Watts => "TOTAL",
            M::Fps => "FPS",
            M::Low1 => "1% LOW",
            M::Low01 => "0,1% LOW",
            M::Frame => "FRAME",
            M::Down => "DOWN",
            M::Up => "UP",
            M::DiskR => "LEITURA",
            M::DiskW => "GRAVAÇÃO",
            M::Clock => "HORA",
            M::Battery => "BATERIA",
            M::Uptime => "LIGADO",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            M::Ram => "Memória",
            M::Watts => "Consumo",
            M::CpuFreq => "Clock CPU",
            M::GpuClock => "Clock GPU",
            M::GpuHot => "Hotspot",
            M::Fan => "Ventoinha",
            M::Low1 => "1% low",
            M::Low01 => "0,1% low",
            M::Frame => "Frametime",
            M::Down => "Download",
            M::Up => "Upload",
            M::DiskR => "Leitura",
            M::DiskW => "Gravação",
            M::Clock => "Hora",
            M::Battery => "Bateria",
            M::Uptime => "Ligado há",
            m => m.short(),
        }
    }

    pub fn history(self, s: &Snapshot) -> Option<(Vec<f32>, f32)> {
        let h = &s.hist;
        let (q, floor) = match self {
            M::Cpu => (&h.cpu, 100.0),
            M::Gpu => (&h.gpu, 100.0),
            M::Ram => (&h.ram, 100.0),
            M::Vram => (&h.vram, 100.0),
            M::Watts => (&h.watts, 60.0),
            M::Down => (&h.down, 100_000.0),
            M::Up => (&h.up, 100_000.0),
            M::DiskR | M::DiskW => (&h.disk, 1_000_000.0),
            M::GpuTemp => (&h.gpu_temp, 100.0),
            M::CpuTemp if s.cpu.temp.is_some() => (&h.cpu_temp, 100.0),
            _ => return None,
        };
        let top = q.iter().fold(floor, |a: f32, &b| a.max(b));
        Some((q.iter().copied().collect(), if floor == 100.0 { 100.0 } else { top * 1.12 }))
    }

    pub fn mark(self) -> &'static str {
        match self {
            M::Cpu | M::CpuFreq | M::CpuTemp | M::CpuW => "CPU",
            M::Gpu | M::GpuTemp | M::GpuHot | M::GpuW | M::GpuClock => "GPU",
            M::Vram => "VRAM",
            M::Fan => "FAN",
            M::Ram => "RAM",
            M::Watts => "TOT",
            M::Fps => "FPS",
            M::Low1 => "1%",
            M::Low01 => "0,1%",
            M::Frame => "FT",
            M::Down => "↓",
            M::Up => "↑",
            M::DiskR => "LER",
            M::DiskW => "GRV",
            M::Clock => "HR",
            M::Battery => "BAT",
            M::Uptime => "ON",
        }
    }

    pub fn detail(self) -> &'static str {
        match self {
            M::Cpu | M::Gpu | M::Ram => "USO",
            M::CpuFreq | M::GpuClock => "CLOCK",
            M::CpuTemp | M::GpuTemp => "TEMP.",
            M::GpuHot => "HOTSPOT",
            M::CpuW | M::GpuW => "WATTS",
            M::Vram => "VÍDEO",
            M::Fan => "RPM",
            M::Watts => "CONSUMO",
            M::Fps => "QUADROS",
            M::Low1 | M::Low01 => "LOW",
            M::Frame => "FRAME",
            M::Down => "DOWNLOAD",
            M::Up => "UPLOAD",
            M::DiskR => "DISCO",
            M::DiskW => "DISCO",
            M::Clock => "HORA",
            M::Battery => "CARGA",
            M::Uptime => "LIGADO",
        }
    }

    pub fn widest(self) -> &'static str {
        match self {
            M::Cpu | M::Gpu | M::Ram | M::Battery => "88%",
            M::CpuFreq => "8.88 GHz",
            M::CpuTemp | M::GpuTemp | M::GpuHot => "88°",
            M::CpuW | M::GpuW | M::Watts => "~888 W",
            M::GpuClock => "8888 MHz",
            M::Vram => "88.8 GB",
            M::Fan => "8888 rpm",
            M::Fps | M::Low1 | M::Low01 => "888",
            M::Frame => "88.8 ms",
            M::Down | M::Up if win::BITS.load(std::sync::atomic::Ordering::Relaxed) => "888.8 Mbps",
        M::Down | M::Up | M::DiskR | M::DiskW => "88.8 MB/s",
            M::Clock => "88:88",
            M::Uptime => "88d 88h 88min",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            M::Cpu | M::CpuFreq => "cpu",
            M::CpuTemp | M::GpuTemp | M::GpuHot => "thermometer",
            M::CpuW | M::GpuW | M::Watts => "lightning",
            M::Gpu | M::GpuClock => "graphics-card",
            M::Vram | M::Ram => "memory",
            M::Fan => "fan",
            M::Fps => "gamepad",
            M::Low1 => "low",
            M::Low01 => "low01",
            M::Frame => "frame",
            M::Down => "download",
            M::Up => "upload",
            M::DiskR | M::DiskW => "drive",
            M::Clock => "clock",
            M::Battery => "battery",
            M::Uptime => "uptime",
        }
    }

    pub fn color(self) -> Color {
        match self {
            M::Cpu | M::CpuFreq | M::CpuW => theme::BLUE,
            M::Gpu | M::GpuClock | M::GpuW | M::Fan => theme::GREEN,
            M::CpuTemp | M::GpuTemp | M::GpuHot => theme::ORANGE,
            M::Ram | M::Vram => theme::PURPLE,
            M::Watts => theme::YELLOW,
            M::Fps | M::Low1 | M::Low01 | M::Frame => theme::PINK,
            M::Down | M::Up => theme::CYAN,
            M::DiskR | M::DiskW => theme::hex(0xAC8E68),
            M::Clock | M::Uptime => theme::GRAY,
            M::Battery => theme::GREEN,
        }
    }

    pub fn value(self, s: &Snapshot) -> Value {
        let v = |text: String| Value { text, ratio: None, hot: false };
        let pct = |p: f32, hot: f32| Value { text: format!("{p:02.0}%"), ratio: Some(p / 100.0), hot: p >= hot };
        let temp = |t: Option<f32>| match t {
            Some(t) => Value { text: format!("{t:02.0}°"), ratio: Some(t / 100.0), hot: t >= 82.0 },
            None => v("—".into()),
        };
        let opt = |t: Option<f32>, unit: &str| match t {
            Some(t) => v(format!("{t:02.0}{unit}")),
            None => v("—".into()),
        };
        let fps = |x: f32| v(if s.fps.active { format!("{x:02.0}") } else { "—".to_string() });
        match self {
            M::Cpu => pct(s.cpu.usage, 92.0),
            M::CpuFreq => v(format!("{} GHz", crate::win::dec(s.cpu.mhz / 1000.0, 2))),
            M::CpuTemp => temp(s.cpu.temp),
            M::CpuW => v(format!("{}{:02.0} W", if s.cpu.watts_real { "" } else { "~" }, s.cpu.watts)),
            M::Gpu => pct(s.gpu.usage, 98.5),
            M::GpuTemp => temp(s.gpu.temp),
            M::GpuHot => temp(s.gpu.hotspot),
            M::GpuW => opt(s.gpu.watts, " W"),
            M::GpuClock => opt(s.gpu.clock, " MHz"),
            M::Vram => Value {
                text: format!("{} GB", crate::win::dec(s.gpu.vram_used as f64 / 1073741824.0, 1)),
                ratio: (s.gpu.vram_total > 0).then(|| s.gpu.vram_used as f32 / s.gpu.vram_total as f32),
                hot: false,
            },
            M::Fan => opt(s.gpu.fan_rpm, " rpm"),
            M::Ram => pct(s.ram.load, 90.0),
            M::Watts => Value {
                text: format!("{}{:02.0} W", if s.power.measured { "" } else { "~" }, s.power.total),
                ratio: None,
                hot: false,
            },
            M::Fps => fps(s.fps.fps),
            M::Low1 => fps(s.fps.low1),
            M::Low01 => fps(s.fps.low01),
            M::Frame => {
                if s.fps.active {
                    v(format!("{} ms", crate::win::dec(s.fps.frametime, 1)))
                } else {
                    v("—".to_string())
                }
            }
            M::Down => v(win::net_speed(s.net.down_bps)),
            M::Up => v(win::net_speed(s.net.up_bps)),
            M::DiskR => v(win::speed(s.disk.read_bps)),
            M::DiskW => v(win::speed(s.disk.write_bps)),
            M::Clock => v(s.clock.clone()),
            M::Battery => match &s.battery {
                Some(b) => pct(b.percent as f32, 101.0),
                None => v("—".into()),
            },
            M::Uptime => v(win::duration(s.sys.uptime)),
        }
    }
}

pub fn parse_list(v: &str) -> Vec<M> {
    let mut out = Vec::new();
    for k in v.split(',') {
        if let Some(m) = ALL.iter().find(|m| m.key() == k.trim()) {
            if !out.contains(m) {
                out.push(*m);
            }
        }
    }
    out
}

pub fn join_list(l: &[M]) -> String {
    l.iter().map(|m| m.key()).collect::<Vec<_>>().join(",")
}
