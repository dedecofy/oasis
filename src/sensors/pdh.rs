use windows::core::PCWSTR;
use windows::Win32::System::Performance::*;

use crate::win::wide;

pub struct Query {
    handle: isize,
    counters: Vec<isize>,
}

impl Query {
    pub fn new() -> Query {
        let mut handle = 0isize;
        unsafe {
            PdhOpenQueryW(PCWSTR::null(), 0, &mut handle);
        }
        Query { handle, counters: Vec::new() }
    }

    pub fn add(&mut self, path: &str) -> Option<usize> {
        let p = wide(path);
        let mut c = 0isize;
        let r = unsafe { PdhAddEnglishCounterW(self.handle, PCWSTR(p.as_ptr()), 0, &mut c) };
        if r != 0 {
            return None;
        }
        self.counters.push(c);
        Some(self.counters.len() - 1)
    }

    pub fn collect(&self) {
        unsafe {
            PdhCollectQueryData(self.handle);
        }
    }

    pub fn value(&self, id: Option<usize>) -> Option<f64> {
        let c = *self.counters.get(id?)?;
        let mut v = PDH_FMT_COUNTERVALUE::default();
        let r = unsafe { PdhGetFormattedCounterValue(c, PDH_FMT_DOUBLE, None, &mut v) };
        (r == 0 && v.CStatus <= 1).then(|| unsafe { v.Anonymous.doubleValue })
    }

    pub fn array(&self, id: Option<usize>) -> Vec<f64> {
        let Some(&c) = id.and_then(|i| self.counters.get(i)) else { return Vec::new() };
        unsafe {
            let (mut size, mut count) = (0u32, 0u32);
            PdhGetFormattedCounterArrayW(c, PDH_FMT_DOUBLE, &mut size, &mut count, None);
            if size == 0 {
                return Vec::new();
            }
            let mut buf = vec![0u64; (size as usize + 7) / 8];
            let items = buf.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W;
            if PdhGetFormattedCounterArrayW(c, PDH_FMT_DOUBLE, &mut size, &mut count, Some(items)) != 0 {
                return Vec::new();
            }
            std::slice::from_raw_parts(items, count as usize)
                .iter()
                .filter(|i| i.FmtValue.CStatus <= 1)
                .map(|i| i.FmtValue.Anonymous.doubleValue)
                .collect()
        }
    }
}
