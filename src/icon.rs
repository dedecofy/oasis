use windows::core::{Result, PCWSTR};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::{BeginUpdateResourceW, EndUpdateResourceW, UpdateResourceW};
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::gfx::{Gfx, Surface, R};
use crate::theme;
use crate::win::wide;

fn pixels(gfx: &Gfx, size: i32) -> Result<Vec<u32>> {
    let mut s = Surface::new(gfx, size, size)?;
    s.clear();
    let f = size as f32;
    s.paint(gfx, 1.0, (0.0, 0.0), |p| {
        p.gradient(R::new(0.0, 0.0, f, f), f * 0.26, theme::hex(0x2C2C30), theme::BLACK);
        p.icon("palm", f / 2.0, f / 2.0, f * 0.92, theme::WHITE);
    });
    Ok(s
        .pixels()
        .iter()
        .map(|&p| {
            let a = p >> 24;
            if a == 0 {
                return 0;
            }
            let un = |shift: u32| ((((p >> shift) & 255) * 255 / a).min(255)) << shift;
            (a << 24) | un(0) | un(8) | un(16)
        })
        .collect())
}

pub fn create(gfx: &Gfx, size: i32) -> Result<HICON> {
    let data = pixels(gfx, size)?;
    unsafe {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size,
                biHeight: -size,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let color = CreateDIBSection(HDC::default(), &info, DIB_RGB_COLORS, &mut bits, None, 0)?;
        std::ptr::copy_nonoverlapping(data.as_ptr(), bits as *mut u32, data.len());
        let zeros = vec![0u8; ((size as usize + 15) / 16) * 2 * size as usize];
        let mask = CreateBitmap(size, size, 1, 1, Some(zeros.as_ptr() as *const _));
        let icon = CreateIconIndirect(&ICONINFO { fIcon: true.into(), xHotspot: 0, yHotspot: 0, hbmMask: mask, hbmColor: color });
        let _ = DeleteObject(color);
        let _ = DeleteObject(mask);
        icon
    }
}

const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <assemblyIdentity version="1.0.0.0" processorArchitecture="amd64" name="Oasis" type="win32"/>
  <description>Oásis</description>
  <dependency><dependentAssembly><assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/></dependentAssembly></dependency>
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3"><security><requestedPrivileges><requestedExecutionLevel level="asInvoker" uiAccess="false"/></requestedPrivileges></security></trustInfo>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1"><application><supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/></application></compatibility>
  <application xmlns="urn:schemas-microsoft-com:asm.v3"><windowsSettings>
    <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
    <longPathAware xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">true</longPathAware>
  </windowsSettings></application>
</assembly>
"#;

fn res(n: u16) -> PCWSTR {
    PCWSTR(n as usize as *const u16)
}

pub fn stamp(gfx: &Gfx, exe: &str) -> Result<()> {
    const SIZES: [i32; 5] = [16, 24, 32, 48, 64];
    let mut images = Vec::new();
    for size in SIZES {
        let data = pixels(gfx, size)?;
        let mut img = Vec::new();
        for v in [40u32, size as u32, size as u32 * 2] {
            img.extend_from_slice(&v.to_le_bytes());
        }
        img.extend_from_slice(&1u16.to_le_bytes());
        img.extend_from_slice(&32u16.to_le_bytes());
        img.resize(40, 0);
        for y in (0..size as usize).rev() {
            for x in 0..size as usize {
                img.extend_from_slice(&data[y * size as usize + x].to_le_bytes());
            }
        }
        img.resize(img.len() + ((size as usize + 31) / 32) * 4 * size as usize, 0);
        images.push(img);
    }
    let mut group = vec![0u8, 0, 1, 0, SIZES.len() as u8, 0];
    for (i, size) in SIZES.iter().enumerate() {
        group.extend_from_slice(&[*size as u8, *size as u8, 0, 0, 1, 0, 32, 0]);
        group.extend_from_slice(&(images[i].len() as u32).to_le_bytes());
        group.extend_from_slice(&(i as u16 + 1).to_le_bytes());
    }
    unsafe {
        let path = wide(exe);
        let h = BeginUpdateResourceW(PCWSTR(path.as_ptr()), false)?;
        let put = |kind: u16, id: u16, data: &[u8]| {
            UpdateResourceW(h, res(kind), res(id), 0, Some(data.as_ptr() as *const _), data.len() as u32)
        };
        for (i, img) in images.iter().enumerate() {
            put(3, i as u16 + 1, img)?;
        }
        put(14, 1, &group)?;
        put(24, 1, MANIFEST.as_bytes())?;
        EndUpdateResourceW(h, false)?;
    }
    Ok(())
}
