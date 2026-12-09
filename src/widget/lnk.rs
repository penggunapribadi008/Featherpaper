//! Membuat pintasan (.lnk) ke sebuah aplikasi. Dipakai Rak: aplikasi yang dimasukkan ke rak menjadi pintasan,
//! file aslinya tidak dipindahkan. Hanya dikompilasi dengan fitur `lnk`; tanpa itu Rak memindahkan file seperti dulu.

use std::path::Path;

use windows::core::{Interface, PCWSTR};
use windows::Win32::System::Com::{CoCreateInstance, IPersistFile, CLSCTX_INPROC_SERVER};
use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};

fn wide(p: &Path) -> Vec<u16> {
    p.to_string_lossy().encode_utf16().chain(std::iter::once(0)).collect()
}

/// Buat `dst` (.lnk) yang menunjuk ke `target`. Ikon pintasan = ikon aplikasi.
pub fn create(target: &Path, dst: &Path) -> Result<(), String> {
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).map_err(|e| e.to_string())?;
        let t = wide(target);
        link.SetPath(PCWSTR(t.as_ptr())).map_err(|e| e.to_string())?;
        if let Some(dir) = target.parent() {
            let d = wide(dir);
            let _ = link.SetWorkingDirectory(PCWSTR(d.as_ptr()));
        }
        let pf: IPersistFile = link.cast().map_err(|e| e.to_string())?;
        let o = wide(dst);
        pf.Save(PCWSTR(o.as_ptr()), true).map_err(|e| e.to_string())
    }
}
