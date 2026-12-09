//! Dock sebagai pengganti taskbar Windows (v1.1.2).
//! - `winlist`: daftar jendela yang akan tampil di taskbar (aplikasi yang sedang dibuka) + cocokkan dengan item Dock.
//! - `winact` / `winclose`: tampilkan, minimalkan, atau tutup jendela.
//! - `taskbar`: sembunyikan taskbar Windows asli (pengaturan semula disimpan di berkas dan dipulihkan saat keluar).
//! - `reserve`: sisakan ruang di bawah layar (AppBar) supaya jendela yang di-maximize tidak menutupi Dock.
//! - `startmenu`: kirim tombol Windows (Menu Start asli).
//! Hanya dikompilasi dengan fitur `taskbar`; kalau gagal dikompilasi, Dock tetap terbuild tanpa bagian ini.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{Mutex, OnceLock};

use serde_json::{json, Value};
use windows::core::{Interface, PCWSTR, PWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST};
use windows::Win32::Storage::FileSystem::WIN32_FIND_DATAW;
use windows::Win32::System::Com::{CoCreateInstance, IPersistFile, CLSCTX_INPROC_SERVER, STGM_READ};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{keybd_event, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP};
use windows::Win32::UI::Shell::{IShellLinkW, SHAppBarMessage, ShellLink, APPBARDATA};
use windows::Win32::UI::WindowsAndMessaging::*;

/// Jendela terakhir yang aktif selain Dock sendiri (saat Dock diklik, Dock yang jadi foreground).
static LAST_FG: AtomicIsize = AtomicIsize::new(0);
/// Taskbar asli disembunyikan oleh proses ini.
static HIDDEN_BY_US: AtomicBool = AtomicBool::new(false);
/// Dock terdaftar sebagai AppBar.
static APPBAR_ON: AtomicBool = AtomicBool::new(false);
static PIN_CACHE: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();

/// Kelas jendela yang bukan aplikasi (tidak tampil di taskbar).
const SKIP_CLASSES: &[&str] = &[
    "Progman",
    "WorkerW",
    "Shell_TrayWnd",
    "Shell_SecondaryTrayWnd",
    "FeatherpaperWall",
    "FeatherpaperTray",
    "FeatherpaperWidget",
    "CEF-OSC-WIDGET",
    "Windows.UI.Core.CoreWindow",
];

fn hwnd_from(h: i64) -> HWND {
    HWND(h as isize as *mut core::ffi::c_void)
}

unsafe fn class_of(hwnd: HWND) -> String {
    let mut cls = [0u16; 128];
    let n = GetClassNameW(hwnd, &mut cls);
    String::from_utf16_lossy(&cls[..n.max(0) as usize])
}

unsafe fn title_of(hwnd: HWND) -> String {
    let mut t = [0u16; 256];
    let n = GetWindowTextW(hwnd, &mut t);
    String::from_utf16_lossy(&t[..n.max(0) as usize])
}

/// Jalur .exe dari proses pemilik jendela (huruf kecil). Kosong kalau tidak bisa dibaca.
unsafe fn exe_of(hwnd: HWND) -> String {
    let mut pid: u32 = 0;
    GetWindowThreadProcessId(hwnd, Some(&mut pid));
    if pid == 0 {
        return String::new();
    }
    let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
        return String::new();
    };
    let mut buf = [0u16; 1024];
    let mut len: u32 = buf.len() as u32;
    let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len).is_ok();
    let _ = CloseHandle(h);
    if !ok {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..len as usize]).to_lowercase()
}

struct RawWin {
    h: isize,
    title: String,
    exe: String,
    min: bool,
}

unsafe extern "system" fn enum_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let out = &mut *(lparam.0 as *mut Vec<RawWin>);
    if !IsWindowVisible(hwnd).as_bool() {
        return TRUE;
    }
    // Aturan taskbar: tanpa pemilik dan bukan tool window, atau memakai WS_EX_APPWINDOW.
    let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
    let app = ex & WS_EX_APPWINDOW.0 != 0;
    if ex & WS_EX_TOOLWINDOW.0 != 0 && !app {
        return TRUE;
    }
    if ex & WS_EX_NOACTIVATE.0 != 0 && !app {
        return TRUE;
    }
    if GetWindowLongPtrW(hwnd, GWLP_HWNDPARENT) != 0 && !app {
        return TRUE; // jendela milik jendela lain (dialog)
    }
    // Jendela UWP di desktop virtual lain / belum aktif ditandai cloaked.
    let mut cloaked: u32 = 0;
    let _ = DwmGetWindowAttribute(
        hwnd,
        DWMWA_CLOAKED,
        &mut cloaked as *mut u32 as *mut core::ffi::c_void,
        std::mem::size_of::<u32>() as u32,
    );
    if cloaked != 0 {
        return TRUE;
    }
    let class = class_of(hwnd);
    if SKIP_CLASSES.contains(&class.as_str()) {
        return TRUE;
    }
    let title = title_of(hwnd);
    if title.trim().is_empty() {
        return TRUE;
    }
    out.push(RawWin { h: hwnd.0 as isize, title, exe: exe_of(hwnd), min: IsIconic(hwnd).as_bool() });
    TRUE
}

fn norm(p: &str) -> String {
    p.replace('/', "\\").to_lowercase()
}

/// Target pintasan .lnk (jalur .exe, huruf kecil). Kosong kalau tidak ada jalur (mis. aplikasi Store).
unsafe fn lnk_target(path: &str) -> String {
    let link: IShellLinkW = match CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER) {
        Ok(l) => l,
        Err(_) => return String::new(),
    };
    let Ok(pf) = link.cast::<IPersistFile>() else {
        return String::new();
    };
    let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
    if pf.Load(PCWSTR(wide.as_ptr()), STGM_READ).is_err() {
        return String::new();
    }
    let mut buf = [0u16; 520];
    if link.GetPath(&mut buf, std::ptr::null_mut::<WIN32_FIND_DATAW>(), 0).is_err() {
        return String::new();
    }
    let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    norm(&String::from_utf16_lossy(&buf[..n]))
}

/// Jalur .exe yang diwakili item Dock: .exe itu sendiri, atau target pintasan. Hasil di-cache.
unsafe fn pin_exe(path: &str) -> String {
    let cache = PIN_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(g) = cache.lock() {
        if let Some(v) = g.get(path) {
            return v.clone();
        }
    }
    let low = norm(path);
    let exe = if low.ends_with(".exe") {
        low
    } else if low.ends_with(".lnk") {
        lnk_target(path)
    } else {
        String::new()
    };
    if let Ok(mut g) = cache.lock() {
        g.insert(path.to_string(), exe.clone());
    }
    exe
}

unsafe fn winlist(req: &Value) -> Result<Value, String> {
    // Jendela terakhir yang aktif selain widget Featherpaper.
    let fg = GetForegroundWindow();
    if !fg.is_invalid() && class_of(fg) != "FeatherpaperWidget" {
        LAST_FG.store(fg.0 as isize, Ordering::Relaxed);
    }
    let last = LAST_FG.load(Ordering::Relaxed);

    let pins: Vec<String> = req
        .get("pins")
        .and_then(|v| v.as_array())
        .map(|a| a.iter().filter_map(|x| x.as_str()).map(|s| pin_exe(s)).collect())
        .unwrap_or_default();

    let mut raw: Vec<RawWin> = Vec::new();
    let _ = EnumWindows(Some(enum_cb), LPARAM(&mut raw as *mut Vec<RawWin> as isize));

    let wins: Vec<Value> = raw
        .iter()
        .map(|w| {
            let pin = if w.exe.is_empty() { -1 } else { pins.iter().position(|p| !p.is_empty() && *p == w.exe).map_or(-1, |i| i as i64) };
            json!({ "h": w.h as i64, "t": w.title, "e": w.exe, "m": w.min, "a": w.h == last && !w.min, "pin": pin })
        })
        .collect();
    Ok(json!({ "wins": wins }))
}

unsafe fn winact(req: &Value) -> Result<Value, String> {
    let h = req.get("h").and_then(|v| v.as_i64()).ok_or("h kosong")?;
    let hwnd = hwnd_from(h);
    if !IsWindow(hwnd).as_bool() {
        return Err("jendela sudah tertutup".into());
    }
    let mode = req.get("mode").and_then(|v| v.as_str()).unwrap_or("toggle");
    let active = h as isize == LAST_FG.load(Ordering::Relaxed);
    if IsIconic(hwnd).as_bool() {
        let _ = ShowWindow(hwnd, SW_RESTORE);
        let _ = SetForegroundWindow(hwnd);
    } else if mode == "toggle" && active {
        let _ = ShowWindow(hwnd, SW_MINIMIZE);
    } else {
        let _ = SetForegroundWindow(hwnd);
    }
    Ok(json!({}))
}

unsafe fn winclose(req: &Value) -> Result<Value, String> {
    let h = req.get("h").and_then(|v| v.as_i64()).ok_or("h kosong")?;
    let _ = PostMessageW(hwnd_from(h), WM_CLOSE, WPARAM(0), LPARAM(0));
    Ok(json!({}))
}

// ---------------------------------------------------------------------------
// Taskbar Windows asli
// ---------------------------------------------------------------------------

fn marker() -> PathBuf {
    PathBuf::from(std::env::var("APPDATA").unwrap_or_default()).join("Featherpaper").join("taskbar-state.txt")
}

unsafe extern "system" fn tray_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let out = &mut *(lparam.0 as *mut Vec<isize>);
    let c = class_of(hwnd);
    if c == "Shell_TrayWnd" || c == "Shell_SecondaryTrayWnd" {
        out.push(hwnd.0 as isize);
    }
    TRUE
}

unsafe fn tray_windows() -> Vec<HWND> {
    let mut v: Vec<isize> = Vec::new();
    let _ = EnumWindows(Some(tray_cb), LPARAM(&mut v as *mut Vec<isize> as isize));
    v.into_iter().map(|h| HWND(h as *mut core::ffi::c_void)).collect()
}

fn new_abd() -> APPBARDATA {
    let mut d = APPBARDATA::default();
    d.cbSize = std::mem::size_of::<APPBARDATA>() as u32;
    d
}

/// Sembunyikan taskbar asli: nyalakan auto-hide (supaya ruang kerja dibebaskan) lalu sembunyikan jendelanya.
/// Keadaan semula disimpan di `%APPDATA%\Featherpaper\taskbar-state.txt`.
pub unsafe fn hide_taskbar() {
    let mut d = new_abd();
    let state = SHAppBarMessage(4, &mut d) as u32; // ABM_GETSTATE
    let m = marker();
    if !m.exists() {
        if let Some(dir) = m.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(&m, state.to_string());
    }
    d.lParam = LPARAM((state | 1) as isize); // ABS_AUTOHIDE
    SHAppBarMessage(10, &mut d); // ABM_SETSTATE
    for w in tray_windows() {
        let _ = ShowWindow(w, SW_HIDE);
    }
    HIDDEN_BY_US.store(true, Ordering::Relaxed);
}

/// Kembalikan taskbar asli ke keadaan semula. Aman dipanggil kapan pun (tidak berbuat apa-apa kalau tidak ada penanda).
pub unsafe fn restore_taskbar() {
    let m = marker();
    let Ok(t) = std::fs::read_to_string(&m) else {
        HIDDEN_BY_US.store(false, Ordering::Relaxed);
        return;
    };
    let state: u32 = t.trim().parse().unwrap_or(2); // 2 = ABS_ALWAYSONTOP
    let mut d = new_abd();
    d.lParam = LPARAM(state as isize);
    SHAppBarMessage(10, &mut d); // ABM_SETSTATE
    for w in tray_windows() {
        let _ = ShowWindow(w, SW_SHOWNOACTIVATE);
    }
    let _ = std::fs::remove_file(&m);
    HIDDEN_BY_US.store(false, Ordering::Relaxed);
}

/// Daftarkan Dock sebagai AppBar di tepi bawah monitor supaya jendela yang di-maximize berhenti di atas Dock.
/// `height_px` = tinggi ruang yang disisakan (piksel fisik).
unsafe fn reserve(hwnd: HWND, on: bool, height_px: i32) {
    let mut d = new_abd();
    d.hWnd = hwnd;
    if !on {
        if APPBAR_ON.swap(false, Ordering::Relaxed) {
            SHAppBarMessage(1, &mut d); // ABM_REMOVE
        }
        return;
    }
    if !APPBAR_ON.swap(true, Ordering::Relaxed) {
        d.uCallbackMessage = WM_APP + 0x31;
        SHAppBarMessage(0, &mut d); // ABM_NEW
    }
    let mon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
    let mut mi = MONITORINFO::default();
    mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
    if !GetMonitorInfoW(mon, &mut mi).as_bool() {
        return;
    }
    let m = mi.rcMonitor;
    d.uEdge = 3; // ABE_BOTTOM
    d.rc = RECT { left: m.left, top: m.bottom - height_px, right: m.right, bottom: m.bottom };
    SHAppBarMessage(2, &mut d); // ABM_QUERYPOS
    d.rc.top = d.rc.bottom - height_px;
    SHAppBarMessage(3, &mut d); // ABM_SETPOS
}

/// Dipanggil saat jendela Dock ditutup: lepas AppBar dan kembalikan taskbar asli.
pub unsafe fn cleanup(hwnd: HWND) {
    reserve(hwnd, false, 0);
    if HIDDEN_BY_US.load(Ordering::Relaxed) {
        restore_taskbar();
    }
}

pub unsafe fn call(hwnd: HWND, req: &Value) -> Result<Value, String> {
    match req.get("op").and_then(|v| v.as_str()).unwrap_or("") {
        "winlist" => winlist(req),
        "winact" => winact(req),
        "winclose" => winclose(req),
        "startmenu" => {
            // Tombol Windows ditekan lalu dilepas: membuka Menu Start asli.
            keybd_event(0x5B, 0, KEYBD_EVENT_FLAGS(0), 0);
            keybd_event(0x5B, 0, KEYEVENTF_KEYUP, 0);
            Ok(json!({}))
        }
        "taskbar" => {
            let hide = req.get("hide").and_then(|v| v.as_bool()).unwrap_or(false);
            crate::DOCK_FULL.store(hide, Ordering::Relaxed);
            if hide {
                hide_taskbar();
            } else {
                restore_taskbar();
                reserve(hwnd, false, 0);
            }
            Ok(json!({}))
        }
        "reserve" => {
            let on = req.get("on").and_then(|v| v.as_bool()).unwrap_or(false);
            let h96 = req.get("h").and_then(|v| v.as_i64()).unwrap_or(0).clamp(0, 600) as f32;
            let scale = windows::Win32::UI::HiDpi::GetDpiForSystem() as f32 / 96.0;
            reserve(hwnd, on, (h96 * scale) as i32);
            Ok(json!({}))
        }
        other => Err(format!("perintah taskbar tidak dikenal: {other}")),
    }
}
