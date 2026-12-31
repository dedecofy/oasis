use windows::core::PCWSTR;
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Memory::*;

use crate::win::{from_ansi, wide};

#[derive(Default)]
pub struct HwInfo {
    pub cpu_temp: Option<f32>,
    pub cpu_watts: Option<f32>,
}

pub fn read() -> HwInfo {
    let mut out = HwInfo::default();
    with_mapping(r"Global\HWiNFO_SENS_SM2", |d| parse_hwinfo(d, &mut out));
    if out.cpu_temp.is_none() || out.cpu_watts.is_none() {
        with_mapping("MAHMSharedMemory", |d| parse_afterburner(d, &mut out));
    }
    out
}

fn with_mapping(name: &str, f: impl FnOnce(&[u8])) {
    unsafe {
        let name = wide(name);
        let Ok(map) = OpenFileMappingW(FILE_MAP_READ.0, false, PCWSTR(name.as_ptr())) else { return };
        let view = MapViewOfFile(map, FILE_MAP_READ, 0, 0, 0);
        if !view.Value.is_null() {
            let mut info = MEMORY_BASIC_INFORMATION::default();
            VirtualQuery(Some(view.Value), &mut info, std::mem::size_of::<MEMORY_BASIC_INFORMATION>());
            f(std::slice::from_raw_parts(view.Value as *const u8, info.RegionSize));
            let _ = UnmapViewOfFile(view);
        }
        let _ = CloseHandle(map);
    }
}

fn u32_at(d: &[u8], o: usize) -> Option<u32> {
    d.get(o..o + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap()))
}

fn parse_hwinfo(d: &[u8], out: &mut HwInfo) {
    if u32_at(d, 0) != Some(0x5369_5748) {
        return;
    }
    let (Some(off), Some(size), Some(count)) = (u32_at(d, 32), u32_at(d, 36), u32_at(d, 40)) else { return };
    let (off, size) = (off as usize, size as usize);
    if size < 292 {
        return;
    }
    for i in 0..count.min(2000) as usize {
        let Some(e) = d.get(off + i * size..off + i * size + size) else { break };
        let kind = u32::from_le_bytes(e[0..4].try_into().unwrap());
        let label = from_ansi(&e[12..140]);
        let value = f64::from_le_bytes(e[284..292].try_into().unwrap()) as f32;
        if kind == 1 && out.cpu_temp.is_none() && (label == "CPU Package" || label.starts_with("CPU (Tctl")) {
            out.cpu_temp = Some(value);
        }
        if kind == 5 && out.cpu_watts.is_none() && label.starts_with("CPU Package Power") {
            out.cpu_watts = Some(value);
        }
    }
}

fn parse_afterburner(d: &[u8], out: &mut HwInfo) {
    const CPU_TEMPERATURE: u32 = 0x80;
    const CPU_POWER: u32 = 0x100;
    if u32_at(d, 0) != Some(0x4D41_484D) {
        return;
    }
    let (Some(head), Some(count), Some(size)) = (u32_at(d, 8), u32_at(d, 12), u32_at(d, 16)) else { return };
    let (head, size) = (head as usize, size as usize);
    if size < 1324 {
        return;
    }
    let (mut temp, mut hottest_core, mut watts) = (None, None, None);
    for i in 0..count.min(2000) as usize {
        let Some(e) = d.get(head + i * size..head + i * size + size) else { break };
        let value = f32::from_le_bytes(e[1300..1304].try_into().unwrap());
        if !(value > 0.0 && value < 10_000.0) {
            continue;
        }
        let name = from_ansi(&e[0..260]);
        match u32::from_le_bytes(e[1320..1324].try_into().unwrap()) {
            CPU_TEMPERATURE if name == "CPU temperature" => temp = Some(value),
            CPU_TEMPERATURE => hottest_core = Some(value.max(hottest_core.unwrap_or(0.0))),
            CPU_POWER if name == "CPU power" => watts = Some(value),
            _ => {}
        }
    }
    out.cpu_temp = out.cpu_temp.or(temp).or(hottest_core);
    out.cpu_watts = out.cpu_watts.or(watts);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, id: u32, value: f32) -> Vec<u8> {
        let mut e = vec![0u8; 1324];
        e[..name.len()].copy_from_slice(name.as_bytes());
        e[1300..1304].copy_from_slice(&value.to_le_bytes());
        e[1320..1324].copy_from_slice(&id.to_le_bytes());
        e
    }

    #[test]
    fn afterburner_cpu() {
        let mut d = Vec::new();
        for v in [0x4D41_484Du32, 0x0002_0000, 32, 4, 1324, 0, 0, 0] {
            d.extend_from_slice(&v.to_le_bytes());
        }
        d.extend(entry("CPU1 temperature", 0x80, 71.0));
        d.extend(entry("CPU temperature", 0x80, 63.0));
        d.extend(entry("CPU power", 0x100, 88.5));
        d.extend(entry("GPU temperature", 0, 40.0));
        let mut out = HwInfo::default();
        parse_afterburner(&d, &mut out);
        assert_eq!((out.cpu_temp, out.cpu_watts), (Some(63.0), Some(88.5)));
        d[0..4].copy_from_slice(&0xDEADu32.to_le_bytes());
        let mut out = HwInfo::default();
        parse_afterburner(&d, &mut out);
        assert_eq!(out.cpu_temp, None);
    }
}
