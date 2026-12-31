use std::sync::atomic::Ordering;
use std::sync::{Arc, OnceLock};

use windows::core::{GUID, PCWSTR, PWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::System::Diagnostics::Etw::*;
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};

use super::{FpsState, KEEP};
use crate::win::{self, wide};

const DXGI: GUID = GUID::from_u128(0xCA11C036_0102_4A2D_A6AD_F03CFED5D3C9);
const D3D9: GUID = GUID::from_u128(0x783ACA0A_790E_4D7F_8451_AA850511C6B9);
const DXGKRNL: GUID = GUID::from_u128(0x802EC45A_1E99_4B83_9920_87C98277BA9D);

static STATE: OnceLock<Arc<FpsState>> = OnceLock::new();

pub fn now() -> i64 {
    let mut t = 0;
    unsafe {
        let _ = QueryPerformanceCounter(&mut t);
    }
    t
}

pub fn freq() -> i64 {
    let mut freq = 0;
    unsafe {
        let _ = QueryPerformanceFrequency(&mut freq);
    }
    freq.max(1)
}

unsafe extern "system" fn on_event(record: *mut EVENT_RECORD) {
    let Some(state) = STATE.get() else { return };
    let h = &(*record).EventHeader;
    let id = h.EventDescriptor.Id;
    let src = if h.ProviderId == DXGI && (id == 42 || id == 55) {
        0
    } else if h.ProviderId == D3D9 && id == 1 {
        1
    } else if h.ProviderId == DXGKRNL && id == 184 {
        2
    } else {
        return;
    };
    if let Ok(mut map) = state.frames.lock() {
        if map.len() > 96 {
            let limit = h.TimeStamp - state.freq * 5;
            map.retain(|_, f| f.src.iter().any(|q| q.back().is_some_and(|&t| t > limit)));
        }
        let q = &mut map.entry(h.ProcessId).or_default().src[src];
        if q.len() >= KEEP {
            q.pop_front();
        }
        q.push_back(h.TimeStamp);
    }
}

#[repr(C)]
struct IdFilter {
    filter_in: u8,
    reserved: u8,
    count: u16,
    events: [u16; 2],
}

fn properties(session: &str) -> Vec<u64> {
    let size = std::mem::size_of::<EVENT_TRACE_PROPERTIES>() + (session.len() + 1) * 2;
    let mut buf = vec![0u64; size.div_ceil(8) + 1];
    unsafe {
        let p = buf.as_mut_ptr() as *mut EVENT_TRACE_PROPERTIES;
        (*p).Wnode.BufferSize = size as u32;
        (*p).Wnode.Flags = WNODE_FLAG_TRACED_GUID;
        (*p).Wnode.ClientContext = 1;
        (*p).LogFileMode = EVENT_TRACE_REAL_TIME_MODE;
        (*p).FlushTimer = 1;
        (*p).BufferSize = 128;
        (*p).MinimumBuffers = 32;
        (*p).MaximumBuffers = 128;
        (*p).LoggerNameOffset = std::mem::size_of::<EVENT_TRACE_PROPERTIES>() as u32;
    }
    buf
}

fn control(session: &str, code: EVENT_TRACE_CONTROL) {
    let name = wide(session);
    let mut p = properties(session);
    unsafe {
        let _ = ControlTraceW(
            CONTROLTRACE_HANDLE::default(),
            PCWSTR(name.as_ptr()),
            p.as_mut_ptr() as *mut EVENT_TRACE_PROPERTIES,
            code,
        );
    }
}

pub fn flush(state: &FpsState) {
    if state.active.load(Ordering::SeqCst) {
        control(state.session, EVENT_TRACE_CONTROL_FLUSH);
    }
}

pub fn stop_if_owner(state: &FpsState) {
    if state.active.load(Ordering::SeqCst) {
        control(state.session, EVENT_TRACE_CONTROL_STOP);
    }
}
pub fn start(state: Arc<FpsState>) {
    if state.active.load(Ordering::SeqCst) {
        return;
    }
    if !win::is_elevated() {
        *state.error.lock().unwrap() = "Precisa abrir como administrador".into();
        return;
    }
    let _ = STATE.set(state.clone());
    control(state.session, EVENT_TRACE_CONTROL_STOP);
    let session = state.session;
    let name = wide(session);
    let mut handle = CONTROLTRACE_HANDLE::default();
    let mut p = properties(session);
    let r = unsafe { StartTraceW(&mut handle, PCWSTR(name.as_ptr()), p.as_mut_ptr() as *mut EVENT_TRACE_PROPERTIES) };
    if r != ERROR_SUCCESS {
        *state.error.lock().unwrap() = format!("Falha ao iniciar o rastreamento (erro {})", r.0);
        return;
    }

    let providers: [(GUID, u64, &[u16]); 3] =
        [(DXGI, 0x8000_0000_0000_0002, &[42, 55]), (D3D9, 0x8000_0000_0000_0002, &[1]), (DXGKRNL, 0x0800_0001, &[184])];
    for (guid, keyword, ids) in providers {
        let mut filter = IdFilter { filter_in: 1, reserved: 0, count: ids.len() as u16, events: [0; 2] };
        filter.events[..ids.len()].copy_from_slice(ids);
        let mut desc = EVENT_FILTER_DESCRIPTOR {
            Ptr: &filter as *const IdFilter as u64,
            Size: (4 + ids.len() * 2) as u32,
            Type: EVENT_FILTER_TYPE_EVENT_ID,
        };
        let params = ENABLE_TRACE_PARAMETERS {
            Version: ENABLE_TRACE_PARAMETERS_VERSION_2,
            EnableFilterDesc: &mut desc,
            FilterDescCount: 1,
            ..Default::default()
        };
        unsafe {
            let _ = EnableTraceEx2(
                handle,
                &guid,
                EVENT_CONTROL_CODE_ENABLE_PROVIDER.0,
                TRACE_LEVEL_INFORMATION as u8,
                keyword,
                0,
                0,
                Some(&params),
            );
        }
    }

    state.active.store(true, Ordering::SeqCst);
    state.error.lock().unwrap().clear();
    std::thread::Builder::new()
        .name("fps-etw".into())
        .spawn(move || unsafe {
            let mut name = wide(session);
            let mut log = EVENT_TRACE_LOGFILEW {
                LoggerName: PWSTR(name.as_mut_ptr()),
                ..Default::default()
            };
            log.Anonymous1.ProcessTraceMode =
                PROCESS_TRACE_MODE_REAL_TIME | PROCESS_TRACE_MODE_EVENT_RECORD | PROCESS_TRACE_MODE_RAW_TIMESTAMP;
            log.Anonymous2.EventRecordCallback = Some(on_event);
            let consumer = OpenTraceW(&mut log);
            if consumer.Value != u64::MAX {
                let _ = ProcessTrace(&[consumer], None, None);
                let _ = CloseTrace(consumer);
            } else {
                *state.error.lock().unwrap() = "Falha ao abrir o rastreamento".into();
            }
            state.active.store(false, Ordering::SeqCst);
        })
        .ok();
}
