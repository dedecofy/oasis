use std::time::Duration;

use super::sys::CpuUsage;
use super::{gpu, hwinfo, pdh, Cpu, Gpu, Now, Reading};

pub struct Source {
    q: pdh::Query,
    perf: Option<usize>,
    read: Option<usize>,
    write: Option<usize>,
    idle: Option<usize>,
    rapl: Option<usize>,
    thermal: Option<usize>,
    gpu: gpu::GpuReader,
    cpu: CpuUsage,
}

impl Source {
    pub fn new(cpu: &Cpu) -> Source {
        let mut q = pdh::Query::new();
        let perf = q.add(r"\Processor Information(_Total)\% Processor Performance");
        let read = q.add(r"\PhysicalDisk(_Total)\Disk Read Bytes/sec");
        let write = q.add(r"\PhysicalDisk(_Total)\Disk Write Bytes/sec");
        let idle = q.add(r"\PhysicalDisk(_Total)\% Idle Time");
        let rapl = q.add(r"\Energy Meter(RAPL_Package0_PKG)\Power");
        let thermal = q.add(r"\Thermal Zone Information(*)\Temperature");
        let gpu = gpu::GpuReader::new(&mut q);
        let mut cpu = CpuUsage::new(cpu.threads as usize);
        q.collect();
        cpu.read(Duration::ZERO);
        Source { q, perf, read, write, idle, rapl, thermal, gpu, cpu }
    }

    pub fn read(&mut self, window: Duration) -> Reading {
        let q = &self.q;
        q.collect();
        let (usage, per_core) = self.cpu.read(window);
        let hw = hwinfo::read();
        let temp = hw.cpu_temp.or_else(|| {
            q.array(self.thermal)
                .into_iter()
                .map(|k| k as f32 - 273.15)
                .filter(|c| *c > 20.0 && *c < 120.0)
                .fold(None, |a: Option<f32>, c| Some(a.map_or(c, |a| a.max(c))))
        });
        Reading {
            usage,
            per_core,
            ratio: q.value(self.perf).map(|v| v as f32 / 100.0).unwrap_or(1.0),
            temp,
            watts: hw.cpu_watts.or_else(|| q.value(self.rapl).filter(|v| *v > 0.0).map(|mw| mw as f32 / 1000.0)),
            read_bps: q.value(self.read).unwrap_or(0.0),
            write_bps: q.value(self.write).unwrap_or(0.0),
            disk_active: q.value(self.idle).map(|v| (100.0 - v).clamp(0.0, 100.0) as f32).unwrap_or(0.0),
        }
    }

    pub fn gpu(&mut self, window: Duration) -> Gpu {
        self.gpu.read(&self.q, window)
    }

    pub fn sample(&mut self) {
        self.gpu.sample();
    }
}

pub fn uptime() -> u64 {
    unsafe { windows::Win32::System::SystemInformation::GetTickCount64() / 1000 }
}

pub fn local_time() -> Now {
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    Now { year: t.wYear as u32, month: t.wMonth as u32, day: t.wDay as u32, hour: t.wHour as u32, minute: t.wMinute as u32, second: t.wSecond as u32 }
}
