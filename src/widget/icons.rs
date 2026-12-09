//! Ikon asli berkas/aplikasi/folder lewat shell Windows -> berkas PNG (untuk Dock).
//! Hanya dikompilasi dengan fitur `dock`; kalau gagal dikompilasi, widget lain tetap terbuild tanpa Dock.

use std::path::Path;
use windows::core::{HSTRING, Interface};
use windows::Win32::Foundation::{HWND, SIZE};
use windows::Win32::Graphics::Gdi::{
    DeleteObject, GetDC, GetDIBits, GetObjectW, ReleaseDC, BITMAP, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
    HGDIOBJ,
};
use windows::Win32::System::Com::IBindCtx;
use windows::Win32::UI::Shell::{IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_BIGGERSIZEOK, SIIGBF_ICONONLY};

/// Ambil ikon `path` ukuran sekitar `size` piksel dan simpan sebagai PNG di `out`.
pub fn save_icon_png(path: &Path, size: u32, out: &Path) -> Result<(), String> {
    unsafe {
        let target = path.to_string_lossy();
        let factory: IShellItemImageFactory = if crate::bridge::is_shell_app(&target) {
            crate::bridge::shell_app(&target)?.cast().map_err(|e| format!("shell: {e}"))?
        } else {
            SHCreateItemFromParsingName(&HSTRING::from(target.as_ref()), None::<&IBindCtx>)
                .map_err(|e| format!("shell: {e}"))?
        };
        let hbmp = factory
            .GetImage(SIZE { cx: size as i32, cy: size as i32 }, SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK)
            .map_err(|e| format!("ikon: {e}"))?;

        let mut bm = BITMAP::default();
        let got = GetObjectW(
            HGDIOBJ(hbmp.0),
            std::mem::size_of::<BITMAP>() as i32,
            Some(&mut bm as *mut BITMAP as *mut core::ffi::c_void),
        );
        if got == 0 || bm.bmWidth <= 0 || bm.bmHeight <= 0 {
            let _ = DeleteObject(HGDIOBJ(hbmp.0));
            return Err("bitmap ikon tidak terbaca".into());
        }
        let (w, h) = (bm.bmWidth, bm.bmHeight);

        let mut bi = BITMAPINFO::default();
        bi.bmiHeader = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h, // atas ke bawah
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        };
        let mut buf = vec![0u8; (w as usize) * (h as usize) * 4];
        let hdc = GetDC(HWND::default());
        let lines = GetDIBits(
            hdc,
            hbmp,
            0,
            h as u32,
            Some(buf.as_mut_ptr() as *mut core::ffi::c_void),
            &mut bi,
            DIB_RGB_COLORS,
        );
        ReleaseDC(HWND::default(), hdc);
        let _ = DeleteObject(HGDIOBJ(hbmp.0));
        if lines == 0 {
            return Err("gagal membaca piksel ikon".into());
        }

        // BGRA -> RGBA. Kalau tidak ada alfa sama sekali (bitmap tanpa kanal alfa) jadikan buram.
        let any_alpha = buf.chunks_exact(4).any(|p| p[3] != 0);
        // Heuristik "premultiplied": semua warna <= alfa dan ada piksel semi-transparan.
        let premult = any_alpha
            && buf.chunks_exact(4).all(|p| p[0] <= p[3] && p[1] <= p[3] && p[2] <= p[3])
            && buf.chunks_exact(4).any(|p| p[3] != 0 && p[3] != 255);
        for p in buf.chunks_exact_mut(4) {
            let (b, g, r, a) = (p[0], p[1], p[2], p[3]);
            let a = if any_alpha { a } else { 255 };
            let un = |c: u8| -> u8 {
                if premult && a > 0 {
                    ((c as u32 * 255) / a as u32).min(255) as u8
                } else {
                    c
                }
            };
            p[0] = un(r);
            p[1] = un(g);
            p[2] = un(b);
            p[3] = a;
        }
        let img = image::RgbaImage::from_raw(w as u32, h as u32, buf).ok_or_else(|| "ukuran ikon tidak cocok".to_string())?;
        img.save(out).map_err(|e| format!("simpan ikon: {e}"))?;
    }
    Ok(())
}
