use std::ffi::c_void;

use super::Gpu;
use crate::win;

const LIB: &str = if cfg!(windows) { "nvml.dll" } else { "libnvidia-ml.so.1" };

#[repr(C)]
struct NvUtil {
    gpu: u32,
    memory: u32,
}
#[repr(C)]
struct NvMem {
    total: u64,
    free: u64,
    used: u64,
}

type NvDev = *mut c_void;
type FnInit = unsafe extern "C" fn() -> i32;
type FnHandle = unsafe extern "C" fn(u32, *mut NvDev) -> i32;
type FnUtil = unsafe extern "C" fn(NvDev, *mut NvUtil) -> i32;
type FnU32 = unsafe extern "C" fn(NvDev, *mut u32) -> i32;
type FnSel = unsafe extern "C" fn(NvDev, u32, *mut u32) -> i32;
type FnMem = unsafe extern "C" fn(NvDev, *mut NvMem) -> i32;

pub struct Nvml {
    dev: NvDev,
    util: FnUtil,
    power: Option<FnU32>,
    temp: Option<FnSel>,
    clock: Option<FnSel>,
    mem: Option<FnMem>,
    fan: Option<FnU32>,
    close: Option<FnInit>,
}

impl Drop for Nvml {
    fn drop(&mut self) {
        if let Some(close) = self.close {
            unsafe { close() };
        }
    }
}

impl Nvml {
    pub unsafe fn load() -> Option<Nvml> {
        let f = |n: &str| win::proc_addr(LIB, n);
        let init: FnInit = std::mem::transmute(f("nvmlInit_v2")?);
        let handle: FnHandle = std::mem::transmute(f("nvmlDeviceGetHandleByIndex_v2")?);
        let util: FnUtil = std::mem::transmute(f("nvmlDeviceGetUtilizationRates")?);
        if init() != 0 {
            return None;
        }
        let mut dev = std::ptr::null_mut();
        if handle(0, &mut dev) != 0 {
            return None;
        }
        Some(Nvml {
            dev,
            util,
            power: f("nvmlDeviceGetPowerUsage").map(|p| std::mem::transmute(p)),
            temp: f("nvmlDeviceGetTemperature").map(|p| std::mem::transmute(p)),
            clock: f("nvmlDeviceGetClockInfo").map(|p| std::mem::transmute(p)),
            mem: f("nvmlDeviceGetMemoryInfo").map(|p| std::mem::transmute(p)),
            fan: f("nvmlDeviceGetFanSpeed").map(|p| std::mem::transmute(p)),
            close: f("nvmlShutdown").map(|p| std::mem::transmute(p)),
        })
    }

    pub unsafe fn read(&self, g: &mut Gpu) {
        let mut u = NvUtil { gpu: 0, memory: 0 };
        if (self.util)(self.dev, &mut u) == 0 {
            g.usage = u.gpu as f32;
        }
        let one = |f: Option<FnU32>| {
            let mut v = 0;
            f.and_then(|f| (f(self.dev, &mut v) == 0).then_some(v as f32))
        };
        let sel = |f: Option<FnSel>, s: u32| {
            let mut v = 0;
            f.and_then(|f| (f(self.dev, s, &mut v) == 0).then_some(v as f32))
        };
        g.watts = one(self.power).map(|mw| mw / 1000.0);
        g.fan_pct = one(self.fan);
        g.temp = sel(self.temp, 0);
        g.clock = sel(self.clock, 0);
        g.mem_clock = sel(self.clock, 2);
        if let Some(m) = self.mem {
            let mut v = NvMem { total: 0, free: 0, used: 0 };
            if m(self.dev, &mut v) == 0 {
                g.vram_used = v.used;
                g.vram_total = v.total;
            }
        }
    }
}
