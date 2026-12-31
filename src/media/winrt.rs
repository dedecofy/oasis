use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use windows::core::Interface;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session, GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};
use windows::Storage::Streams::DataReader;
use windows::Win32::Foundation::{BOOL, HWND, LPARAM, TRUE};
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::Media::Audio::Endpoints::{IAudioEndpointVolume, IAudioMeterInformation};
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

use super::{announce, app_name, from_title, is_media, tone, Cmd, Media, ART, BROWSERS, PLAYERS, UNNAMED};
use crate::plat::{post as wake, Wake};
use crate::win;

fn output() -> Option<IMMDevice> {
    unsafe {
        let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        e.GetDefaultAudioEndpoint(eRender, eMultimedia).ok()
    }
}

fn artwork(session: &Session) -> Option<Vec<u8>> {
    let props = session.TryGetMediaPropertiesAsync().ok()?.get().ok()?;
    let stream = props.Thumbnail().ok()?.OpenReadAsync().ok()?.get().ok()?;
    let size = stream.Size().ok()?;
    if size == 0 || size > 8_000_000 {
        return None;
    }
    let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0).ok()?).ok()?;
    reader.LoadAsync(size as u32).ok()?.get().ok()?;
    let mut data = vec![0u8; size as usize];
    reader.ReadBytes(&mut data).ok()?;
    unsafe {
        let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
        let s = wic.CreateStream().ok()?;
        s.InitializeFromMemory(&data).ok()?;
        let dec = wic.CreateDecoderFromStream(&s, std::ptr::null(), WICDecodeMetadataCacheOnDemand).ok()?;
        let frame = dec.GetFrame(0).ok()?;
        let (mut w, mut h) = (0u32, 0u32);
        frame.GetSize(&mut w, &mut h).ok()?;
        let side = w.min(h).max(1);
        let crop = wic.CreateBitmapClipper().ok()?;
        let square = WICRect { X: ((w - side) / 2) as i32, Y: ((h - side) / 2) as i32, Width: side as i32, Height: side as i32 };
        crop.Initialize(&frame, &square).ok()?;
        let scaler = wic.CreateBitmapScaler().ok()?;
        scaler.Initialize(&crop, ART, ART, WICBitmapInterpolationModeFant).ok()?;
        let conv = wic.CreateFormatConverter().ok()?;
        conv.Initialize(
            &scaler,
            &GUID_WICPixelFormat32bppPBGRA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeCustom,
        )
        .ok()?;
        let mut out = vec![0u8; (ART * ART * 4) as usize];
        conv.CopyPixels(std::ptr::null(), ART * 4, &mut out).ok()?;
        Some(out)
    }
}

#[derive(Default)]
pub struct Meter {
    info: Option<IAudioMeterInformation>,
    opened: Option<Instant>,
}

impl Meter {
    pub fn peak(&mut self) -> f32 {
        if self.opened.map_or(true, |t| t.elapsed() > Duration::from_secs(5)) {
            self.opened = Some(Instant::now());
            self.info = output().and_then(|d| unsafe { d.Activate(CLSCTX_ALL, None) }.ok());
        }
        self.info.as_ref().and_then(|m| unsafe { m.GetPeakValue() }.ok()).unwrap_or(0.0)
    }
}

#[derive(Clone)]
struct Playing {
    session: Option<Session>,
    title: String,
    artist: String,
    app: String,
    playing: bool,
    time: Option<(f32, f32, Instant)>,
}

fn timeline(session: &Session, playing: bool) -> Option<(f32, f32, Instant)> {
    let t = session.GetTimelineProperties().ok()?;
    let secs = |v: i64| v as f32 / 10_000_000.0;
    let len = secs(t.EndTime().ok()?.Duration - t.StartTime().ok()?.Duration);
    if len < 1.0 {
        return None;
    }
    let mut pos = secs(t.Position().ok()?.Duration);
    if playing {
        let now = unsafe { GetSystemTimeAsFileTime() };
        let now = ((now.dwHighDateTime as i64) << 32) | now.dwLowDateTime as i64;
        let since = secs(now - t.LastUpdatedTime().ok()?.UniversalTime);
        if (0.0..86_400.0).contains(&since) {
            pos += since;
        }
    }
    Some((pos.clamp(0.0, len), len, Instant::now()))
}

fn look(session: Session) -> Option<Playing> {
    let p = session.TryGetMediaPropertiesAsync().ok()?.get().ok()?;
    let title = p.Title().unwrap_or_default().to_string();
    let artist = p.Artist().unwrap_or_default().to_string();
    let id = session.SourceAppUserModelId().map(|a| a.to_string()).unwrap_or_default();
    if !is_media(&id, &title, &artist) {
        return None;
    }
    let playing = session.GetPlaybackInfo().and_then(|i| i.PlaybackStatus()).map(|x| x == Status::Playing).unwrap_or(false);
    let time = timeline(&session, playing);
    Some(Playing { session: Some(session), title, artist, app: app_name(&id), playing, time })
}

fn pick(manager: &Manager) -> Option<Playing> {
    let current = manager.GetCurrentSession().ok().and_then(look);
    if current.as_ref().is_some_and(|n| n.playing) {
        return current;
    }
    let mut paused = current;
    for other in manager.GetSessions().ok().into_iter().flatten().filter_map(look) {
        if other.playing {
            return Some(other);
        }
        paused = paused.or(Some(other));
    }
    paused
}

fn sounding(sessions: &IAudioSessionManager2) -> Option<String> {
    unsafe {
        let list = sessions.GetSessionEnumerator().ok()?;
        for i in 0..list.GetCount().ok()? {
            let Ok(control) = list.GetSession(i) else { continue };
            if control.GetState() != Ok(AudioSessionStateActive) {
                continue;
            }
            let loud = control.cast::<IAudioMeterInformation>().and_then(|m| m.GetPeakValue()).unwrap_or(0.0) > 0.0008;
            let Ok(pid) = control.cast::<IAudioSessionControl2>().and_then(|c| c.GetProcessId()) else { continue };
            if loud {
                let name = win::process_name(pid).to_lowercase();
                if PLAYERS.iter().any(|p| p.0 == name) {
                    return Some(name);
                }
            }
        }
    }
    None
}

unsafe extern "system" fn collect_title(hwnd: HWND, data: LPARAM) -> BOOL {
    let (exe, titles) = &mut *(data.0 as *mut (String, Vec<String>));
    if IsWindowVisible(hwnd).as_bool() {
        let mut buf = [0u16; 512];
        if GetWindowTextW(hwnd, &mut buf) > 0 {
            let mut pid = 0;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if win::process_name(pid).to_lowercase() == *exe {
                titles.push(win::from_wide(&buf));
            }
        }
    }
    TRUE
}

fn by_sound(exe: &str) -> Playing {
    let mut found = (exe.to_string(), Vec::<String>::new());
    unsafe {
        let _ = EnumWindows(Some(collect_title), LPARAM(&mut found as *mut _ as isize));
    }
    let at = PLAYERS.iter().position(|p| p.0 == exe).unwrap_or(0);
    let (name, browser) = (PLAYERS[at].1, at < BROWSERS);
    let named = found.1.iter().find_map(|t| from_title(t, browser)).filter(|(t, a)| is_media(name, t, a));
    let (title, artist) = named.unwrap_or_else(|| (format!("{UNNAMED}{name}"), String::new()));
    Playing { session: None, title, artist, app: name.to_string(), playing: true, time: None }
}

fn media_key(cmd: Cmd) {
    let key = match cmd {
        Cmd::Next => VK_MEDIA_NEXT_TRACK,
        Cmd::Prev => VK_MEDIA_PREV_TRACK,
        _ => VK_MEDIA_PLAY_PAUSE,
    };
    let event = |flags| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: key, dwFlags: flags, ..Default::default() } },
    };
    unsafe {
        SendInput(&[event(KEYBD_EVENT_FLAGS(0)), event(KEYEVENTF_KEYUP)], std::mem::size_of::<INPUT>() as i32);
    }
}

struct Sound {
    level: Option<IAudioEndpointVolume>,
    sessions: Option<IAudioSessionManager2>,
}

impl Sound {
    fn open() -> Sound {
        let device = output();
        let level = device.as_ref().and_then(|d| unsafe { d.Activate(CLSCTX_ALL, None) }.ok());
        let sessions = device.as_ref().and_then(|d| unsafe { d.Activate(CLSCTX_ALL, None) }.ok());
        Sound { level, sessions }
    }
}

fn command(cmd: Cmd, session: Option<&Session>, sound: &Sound, shared: &Mutex<Media>) {
    match cmd {
        Cmd::Volume(v) => {
            if let Some(e) = &sound.level {
                let v = v.clamp(0.0, 1.0);
                unsafe {
                    let _ = e.SetMasterVolumeLevelScalar(v, std::ptr::null());
                    let _ = e.SetMute(v <= 0.0, std::ptr::null());
                }
                let mut m = shared.lock().unwrap();
                (m.volume, m.muted) = (v, v <= 0.0);
            }
        }
        Cmd::Mute => {
            if let Some(e) = &sound.level {
                let mut m = shared.lock().unwrap();
                m.muted = !m.muted;
                let _ = unsafe { e.SetMute(m.muted, std::ptr::null()) };
            }
        }
        _ => {
            let op = session.and_then(|s| match cmd {
                Cmd::Next => s.TrySkipNextAsync().ok(),
                Cmd::Prev => s.TrySkipPreviousAsync().ok(),
                _ => s.TryTogglePlayPauseAsync().ok(),
            });
            if !op.and_then(|o| o.get().ok()).unwrap_or(false) {
                media_key(cmd);
            }
        }
    }
}

pub fn run(shared: Arc<Mutex<Media>>, rx: Receiver<Cmd>, notify: isize) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    let post = || wake(notify, Wake::Media);
    let connect = || Manager::RequestAsync().and_then(|a| a.get()).ok();
    let mut manager = connect();
    let mut last_connect = Instant::now();
    let mut sound = Sound::open();
    let mut last_media = Instant::now() - Duration::from_secs(5);
    let mut last_device = Instant::now();
    let mut first = true;
    let mut announced = (String::new(), String::new());
    let mut heard: Option<(String, Instant)> = None;
    let mut now: Option<Playing> = None;
    let mut waiting_art = 0;
    loop {
        match rx.recv_timeout(Duration::from_millis(200)) {
            Ok(first_cmd) => {
                let mut list = vec![first_cmd];
                while let Ok(c) = rx.try_recv() {
                    if matches!((list.last(), c), (Some(Cmd::Volume(_)), Cmd::Volume(_))) {
                        list.pop();
                    }
                    list.push(c);
                }
                for c in list {
                    command(c, now.as_ref().and_then(|n| n.session.as_ref()), &sound, &shared);
                    if matches!(c, Cmd::PlayPause | Cmd::Next | Cmd::Prev) {
                        last_media = Instant::now() - Duration::from_millis(800);
                    }
                }
                post();
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }

        if last_device.elapsed() > Duration::from_secs(5) {
            last_device = Instant::now();
            sound = Sound::open();
        }
        if let Some(v) = &sound.level {
            let level = unsafe { v.GetMasterVolumeLevelScalar() }.unwrap_or(0.0);
            let muted = unsafe { v.GetMute() }.map(|b| b.as_bool()).unwrap_or(false);
            let mut m = shared.lock().unwrap();
            if (m.volume - level).abs() > 0.005 || m.muted != muted {
                m.volume = level;
                m.muted = muted;
                if !first {
                    m.volume_seq += 1;
                    drop(m);
                    post();
                }
            }
        }

        if last_media.elapsed() < Duration::from_millis(1000) {
            continue;
        }
        last_media = Instant::now();
        let wait = if manager.is_none() { 5 } else { 60 };
        if last_connect.elapsed() > Duration::from_secs(wait) {
            last_connect = Instant::now();
            manager = connect().or(manager);
        }
        now = manager.as_ref().and_then(pick);
        if now.as_ref().is_some_and(|n| n.playing) {
            heard = None;
        } else {
            if let Some(exe) = sound.sessions.as_ref().and_then(sounding) {
                heard = Some((exe, Instant::now()));
            }
            heard = heard.filter(|h| h.1.elapsed() < Duration::from_secs(6));
            if let Some((exe, at)) = &heard {
                let guess = by_sound(exe);
                let fading = now.as_ref().is_some_and(|n| n.app == guess.app) && at.elapsed() > Duration::from_millis(900);
                if !fading {
                    now = Some(guess);
                }
            }
        }

        let (track, state) = {
            let m = shared.lock().unwrap();
            match &now {
                Some(n) => (!m.has || m.title != n.title || m.artist != n.artist, m.playing != n.playing || m.app != n.app),
                None => (false, m.has),
            }
        };
        let retry = !track && waiting_art > 0;
        let art = match &now {
            Some(n) if track || retry => n.session.as_ref().and_then(artwork).map(Arc::new),
            _ => None,
        };
        waiting_art = if art.is_some() { 0 } else if track { 8 } else { waiting_art - i32::from(retry) };
        let tint = art.as_ref().and_then(|a| tone(a));
        let late = retry && art.is_some();
        let mut m = shared.lock().unwrap();
        match &now {
            Some(n) => {
                m.has = true;
                if track {
                    if announce(&mut announced, &n.title, &n.artist, n.playing) && !first {
                        m.track_seq += 1;
                    }
                    m.title = n.title.clone();
                    m.artist = n.artist.clone();
                    m.art = art;
                    m.tint = tint;
                } else if late {
                    m.art = art;
                    m.tint = tint;
                }
                m.app = n.app.clone();
                m.playing = n.playing;
                m.time = n.time;
            }
            None => {
                m.has = false;
                m.playing = false;
                m.title.clear();
                m.artist.clear();
                m.art = None;
                m.tint = None;
                m.time = None;
            }
        }
        drop(m);
        if track || state || late {
            post();
        }
        first = false;
    }
}
