use std::collections::VecDeque;
use std::ffi::c_void;
use std::time::{Duration, Instant};
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::System::Com::CoTaskMemAlloc;

use super::pdh::Query;
use super::nvml::Nvml;
use super::Gpu;
use crate::win;

#[repr(C)]
#[derive(Clone, Copy)]
struct AdapterInfo {
    size: i32,
    index: i32,
    udid: [u8; 256],
    bus: i32,
    device: i32,
    function: i32,
    vendor: i32,
    name: [u8; 256],
    display: [u8; 256],
    present: i32,
    exist: i32,
    driver_path: [u8; 256],
    driver_path_ext: [u8; 256],
    pnp: [u8; 256],
    os_display: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Sensor {
    supported: i32,
    value: i32,
}

#[repr(C)]
struct PmLog {
    size: i32,
    sensors: [Sensor; 1024],
}

type Malloc = unsafe extern "system" fn(i32) -> *mut c_void;
type FnCreate = unsafe extern "system" fn(Malloc, i32, *mut *mut c_void) -> i32;
type FnCount = unsafe extern "system" fn(*mut c_void, *mut i32) -> i32;
type FnInfo = unsafe extern "system" fn(*mut c_void, *mut AdapterInfo, i32) -> i32;
type FnPmLog = unsafe extern "system" fn(*mut c_void, i32, *mut PmLog) -> i32;

unsafe extern "system" fn adl_malloc(size: i32) -> *mut c_void {
    CoTaskMemAlloc(size.max(1) as usize)
}

struct Adl {
    ctx: *mut c_void,
    index: i32,
    query: FnPmLog,
}

const S_CLK_GFX: usize = 1;
const S_CLK_MEM: usize = 2;
const S_TEMP_EDGE: usize = 8;
const S_TEMP_MEM: usize = 9;
const S_FAN_RPM: usize = 14;
const S_FAN_PCT: usize = 15;
const S_ACTIVITY_GFX: usize = 19;
const S_GFX_VOLTAGE: usize = 21;
const S_ASIC_POWER: usize = 23;
const S_TEMP_HOTSPOT: usize = 27;
const S_GFX_POWER: usize = 30;
const S_BOARD_POWER: usize = 73;

impl Adl {
    unsafe fn load() -> Option<Adl> {
        let create: FnCreate = std::mem::transmute(win::proc_addr("atiadlxx.dll", "ADL2_Main_Control_Create")?);
        let count: FnCount = std::mem::transmute(win::proc_addr("atiadlxx.dll", "ADL2_Adapter_NumberOfAdapters_Get")?);
        let info: FnInfo = std::mem::transmute(win::proc_addr("atiadlxx.dll", "ADL2_Adapter_AdapterInfo_Get")?);
        let query: FnPmLog = std::mem::transmute(win::proc_addr("atiadlxx.dll", "ADL2_New_QueryPMLogData_Get")?);
        let mut ctx = std::ptr::null_mut();
        if create(adl_malloc, 1, &mut ctx) != 0 {
            return None;
        }
        let mut n = 0i32;
        if count(ctx, &mut n) != 0 || n <= 0 || n > 64 {
            return None;
        }
        let mut list: Vec<AdapterInfo> = vec![std::mem::zeroed(); n as usize];
        if info(ctx, list.as_mut_ptr(), (std::mem::size_of::<AdapterInfo>() * n as usize) as i32) != 0 {
            return None;
        }
        for a in &list {
            if a.present == 0 {
                continue;
            }
            let mut data: Box<PmLog> = Box::new(std::mem::zeroed());
            data.size = std::mem::size_of::<PmLog>() as i32;
            if query(ctx, a.index, &mut *data) == 0 && data.sensors.iter().take(256).any(|s| s.supported != 0) {
                return Some(Adl { ctx, index: a.index, query });
            }
        }
        None
    }

    unsafe fn read(&self, g: &mut Gpu) -> bool {
        let mut data: Box<PmLog> = Box::new(std::mem::zeroed());
        data.size = std::mem::size_of::<PmLog>() as i32;
        if (self.query)(self.ctx, self.index, &mut *data) != 0 {
            return false;
        }
        let s = |i: usize| (data.sensors[i].supported != 0).then(|| data.sensors[i].value as f32);
        if let Some(u) = s(S_ACTIVITY_GFX) {
            g.usage = u.clamp(0.0, 100.0);
        }
        g.temp = s(S_TEMP_EDGE);
        g.hotspot = s(S_TEMP_HOTSPOT);
        g.mem_temp = s(S_TEMP_MEM);
        g.clock = s(S_CLK_GFX);
        g.mem_clock = s(S_CLK_MEM);
        g.fan_rpm = s(S_FAN_RPM);
        g.fan_pct = s(S_FAN_PCT);
        g.voltage = s(S_GFX_VOLTAGE).map(|v| v / 1000.0);
        g.watts = s(S_BOARD_POWER)
            .filter(|w| *w > 0.0)
            .or_else(|| s(S_ASIC_POWER).filter(|w| *w > 0.0))
            .or_else(|| s(S_GFX_POWER).filter(|w| *w > 0.0));
        true
    }
}

pub fn dump(samples: u32, path: &str) {
    let mut q = Query::new();
    let time = q.add(r"\Processor Information(_Total)\% Processor Time");
    let utility = q.add(r"\Processor Information(_Total)\% Processor Utility");
    let perf = q.add(r"\Processor Information(_Total)\% Processor Performance");
    let rapl = q.add(r"\Energy Meter(*)\Power");
    let thermal = q.add(r"\Thermal Zone Information(*)\Temperature");
    let engine = q.add(r"\GPU Engine(*engtype_3D)\Utilization Percentage");
    let adl = unsafe { Adl::load() };
    let mut out = String::new();
    q.collect();
    for i in 0..samples {
        std::thread::sleep(std::time::Duration::from_millis(1000));
        let t = std::time::Instant::now();
        q.collect();
        let pdh_ms = t.elapsed().as_secs_f32() * 1000.0;
        out += &format!(
            "#{i} {} cpu_tempo={:.1} cpu_utility={:.1} perf={:.1} rapl={:?} termica_K={:?} gpu_pdh3d={:.1} pdh_ms={pdh_ms:.1}\n",
            {
                let t = super::local_time();
                format!("{:02}:{:02}:{:02}", t.hour, t.minute, t.second)
            },
            q.value(time).unwrap_or(-1.0),
            q.value(utility).unwrap_or(-1.0),
            q.value(perf).unwrap_or(-1.0),
            q.array(rapl),
            q.array(thermal),
            q.array(engine).iter().sum::<f64>(),
        );
        if let Some(a) = &adl {
            let t = std::time::Instant::now();
            let mut data: Box<PmLog> = Box::new(unsafe { std::mem::zeroed() });
            data.size = std::mem::size_of::<PmLog>() as i32;
            let r = unsafe { (a.query)(a.ctx, a.index, &mut *data) };
            out += &format!("   adl r={r} ms={:.2}:", t.elapsed().as_secs_f32() * 1000.0);
            for (k, s) in data.sensors.iter().enumerate().take(256) {
                if s.supported != 0 {
                    out += &format!(" {k}={}", s.value);
                }
            }
            out += "\n";
        }
    }
    if let Some(a) = &adl {
        out += "brutas (ms uso watts clock custo_ms)\n";
        let from = std::time::Instant::now();
        while from.elapsed().as_secs() < 12 {
            let t = std::time::Instant::now();
            let mut g = super::Gpu::default();
            unsafe { a.read(&mut g) };
            out += &format!("{} {:.0} {:.1} {:.0} {:.3}\n", from.elapsed().as_millis(), g.usage, g.watts.unwrap_or(-1.0), g.clock.unwrap_or(-1.0), t.elapsed().as_secs_f32() * 1000.0);
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    }
    let _ = std::fs::write(path, out);
}

pub struct GpuReader {
    adl: Option<Adl>,
    nvml: Option<Nvml>,
    base: Gpu,
    recent: VecDeque<(Instant, [f32; 4])>,
    fallback: f32,
    usage: Option<usize>,
    vram: Option<usize>,
}

fn dxgi_info(g: &mut Gpu) {
    unsafe {
        let Ok(factory) = CreateDXGIFactory1::<IDXGIFactory1>() else { return };
        for i in 0..8 {
            let Ok(adapter) = factory.EnumAdapters1(i) else { break };
            let Ok(d) = adapter.GetDesc1() else { continue };
            if d.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 {
                continue;
            }
            if d.DedicatedVideoMemory as u64 >= g.vram_total {
                g.vram_total = d.DedicatedVideoMemory as u64;
                g.name = win::from_wide(&d.Description);
                g.vendor = d.VendorId;
            }
        }
    }
}

fn driver_version(name: &str) -> String {
    use windows::Win32::System::Registry::HKEY_LOCAL_MACHINE;
    const CLASS: &str = r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}";
    for i in 0..10 {
        let key = format!(r"{CLASS}\{i:04}");
        if win::reg_string(HKEY_LOCAL_MACHINE, &key, "DriverDesc").as_deref() == Some(name) {
            return win::reg_string(HKEY_LOCAL_MACHINE, &key, "DriverVersion").unwrap_or_default();
        }
    }
    String::new()
}

impl GpuReader {
    pub fn new(pdh: &mut Query) -> GpuReader {
        let mut base = Gpu::default();
        dxgi_info(&mut base);
        base.driver = driver_version(&base.name);
        let adl = if base.vendor == 0x1002 { unsafe { Adl::load() } } else { None };
        let nvml = if base.vendor == 0x10DE { unsafe { Nvml::load() } } else { None };
        base.source = if adl.is_some() {
            "Driver AMD"
        } else if nvml.is_some() {
            "Driver NVIDIA"
        } else {
            "Contadores do Windows"
        };
        let usage = pdh.add(r"\GPU Engine(*engtype_3D)\Utilization Percentage");
        let vram = pdh.add(r"\GPU Adapter Memory(*)\Dedicated Usage");
        GpuReader { adl, nvml, base, usage, vram, recent: VecDeque::new(), fallback: 0.0 }
    }

    fn driver(&self, g: &mut Gpu) {
        unsafe {
            if let Some(a) = &self.adl {
                a.read(g);
            }
            if let Some(n) = &self.nvml {
                n.read(g);
            }
        }
    }

    fn keep(&mut self, g: &Gpu) {
        let v = [g.usage, g.clock.unwrap_or(0.0), g.mem_clock.unwrap_or(0.0), g.watts.unwrap_or(0.0)];
        self.recent.push_back((Instant::now(), v));
    }

    pub fn sample(&mut self) {
        if self.adl.is_none() && self.nvml.is_none() {
            return;
        }
        let mut g = self.base.clone();
        g.usage = self.fallback;
        self.driver(&mut g);
        self.keep(&g);
    }

    pub fn read(&mut self, pdh: &Query, window: Duration) -> Gpu {
        let mut g = self.base.clone();
        g.usage = pdh.array(self.usage).iter().sum::<f64>().clamp(0.0, 100.0) as f32;
        g.vram_used = pdh.array(self.vram).iter().fold(0.0f64, |a, &b| a.max(b)) as u64;
        self.fallback = g.usage;
        self.driver(&mut g);
        self.keep(&g);
        self.recent.retain(|s| s.0.elapsed() <= window);
        let n = self.recent.len().max(1) as f32;
        let mean = |i: usize| self.recent.iter().map(|s| s.1[i]).sum::<f32>() / n;
        g.usage = mean(0);
        g.clock = g.clock.map(|_| mean(1));
        g.mem_clock = g.mem_clock.map(|_| mean(2));
        g.watts = g.watts.map(|_| mean(3));
        g
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn works_without_a_vendor_driver() {
        let mut q = Query::new();
        let mut r = GpuReader::new(&mut q);
        (r.adl, r.nvml) = (None, None);
        q.collect();
        std::thread::sleep(Duration::from_millis(200));
        q.collect();
        r.sample();
        let g = r.read(&q, Duration::from_secs(1));
        assert!((0.0..=100.0).contains(&g.usage));
        assert!(g.temp.is_none() && g.watts.is_none() && g.clock.is_none());
    }

    #[test]
    fn missing_nvidia_library_is_not_an_error() {
        if unsafe { win::proc_addr("nvml.dll", "nvmlInit_v2") }.is_none() {
            assert!(unsafe { Nvml::load() }.is_none());
        }
    }
}