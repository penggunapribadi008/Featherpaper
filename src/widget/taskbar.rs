//! Dock sebagai pengganti taskbar Windows (v1.1.2).
//! - `winlist`: daftar jendela yang akan tampil di taskbar (aplikasi yang sedang dibuka) + cocokkan dengan item Dock.
//! - `winact` / `winclose`: tampilkan, minimalkan, atau tutup jendela.
//! - `taskbar`: sembunyikan taskbar Windows asli (pengaturan semula disimpan di berkas dan dipulihkan saat keluar).
//! - `reserve`: sisakan ruang di bawah layar (AppBar) supaya jendela yang di-maximize tidak menutupi Dock.
//! - `startmenu`: kirim tombol Windows (Menu Start asli).
//! Hanya dikompilasi dengan fitur `taskbar`; kalau gagal dikompilasi, Dock tetap terbuild tanpa bagian ini.

use std::collections::HashMap;
use std::path::PathBuf;
use std::os::windows::process::CommandExt;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicI32, Ordering};
use std::sync::{Mutex, OnceLock};

use serde_json::{json, Value};
use windows::core::{w, BSTR, Interface, GUID, PCWSTR, PWSTR, VARIANT};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{
    DwmGetWindowAttribute, DwmQueryThumbnailSourceSize, DwmRegisterThumbnail,
    DwmUnregisterThumbnail, DwmUpdateThumbnailProperties, DWM_THUMBNAIL_PROPERTIES,
    DWM_TNP_OPACITY, DWM_TNP_RECTDESTINATION, DWM_TNP_VISIBLE, DWMWA_CLOAKED,
};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST};
use windows::Win32::Storage::FileSystem::WIN32_FIND_DATAW;
use windows::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, IPersistFile, CLSCTX_INPROC_SERVER,
    COINIT_MULTITHREADED, STGM_READ,
};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    keybd_event, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT,
    KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP, KEYEVENTF_EXTENDEDKEY, VIRTUAL_KEY,
};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationInvokePattern, TreeScope_Descendants,
    UIA_AutomationIdPropertyId, UIA_InvokePatternId, UIA_NamePropertyId,
};
use windows::Win32::UI::Shell::{IShellLinkW, SHAppBarMessage, ShellLink, APPBARDATA};
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow, PROPERTYKEY};
use windows::Win32::UI::WindowsAndMessaging::*;

/// Jendela terakhir yang aktif selain Dock sendiri (saat Dock diklik, Dock yang jadi foreground).
static LAST_FG: AtomicIsize = AtomicIsize::new(0);
/// Taskbar asli disembunyikan oleh proses ini.
static HIDDEN_BY_US: AtomicBool = AtomicBool::new(false);
/// Dock terdaftar sebagai AppBar.
static APPBAR_ON: AtomicBool = AtomicBool::new(false);
static RESERVED_HEIGHT: AtomicI32 = AtomicI32::new(0);
pub(crate) const SHOW_DOCK_START: u32 = WM_APP + 0x33;
static START_HOST: AtomicIsize = AtomicIsize::new(0);
static WIN_TAP: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

pub(crate) unsafe fn install_start_hook(hwnd: HWND, module: HMODULE) -> windows::core::Result<HHOOK> {
    START_HOST.store(hwnd.0 as isize, Ordering::Relaxed);
    SetWindowsHookExW(WH_KEYBOARD_LL, Some(start_key_hook), module, 0)
}

unsafe extern "system" fn start_key_hook(code: i32, message: WPARAM, raw: LPARAM) -> LRESULT {
    if code != HC_ACTION as i32 || !crate::DOCK_FULL.load(Ordering::Relaxed) {
        WIN_TAP.store(0, Ordering::Relaxed);
        return CallNextHookEx(None, code, message, raw);
    }
    let key = &*(raw.0 as *const KBDLLHOOKSTRUCT);
    if key.flags.contains(LLKHF_INJECTED) {
        return CallNextHookEx(None, code, message, raw);
    }
    let down = matches!(message.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
    let is_win = matches!(key.vkCode, 0x5b | 0x5c);
    const CHORD: u32 = u32::MAX;
    let pending = WIN_TAP.load(Ordering::Relaxed);
    if down && is_win && pending == 0 {
        use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
        let modified = [0x10, 0x11, 0x12, 0x5b, 0x5c].iter().any(|vk| GetAsyncKeyState(*vk) < 0);
        WIN_TAP.store(if modified { CHORD } else { key.vkCode }, Ordering::Relaxed);
    } else if down && pending != 0 && (!is_win || pending != key.vkCode) {
        WIN_TAP.store(CHORD, Ordering::Relaxed);
    } else if !down && is_win {
        WIN_TAP.store(0, Ordering::Relaxed);
        if pending == key.vkCode {
            // Mask the native Start activation, then release the same Win key once.
            // Shortcuts retain their physical Win key events.
            let input = |vk, flags| INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT { wVk: VIRTUAL_KEY(vk), dwFlags: flags, ..Default::default() },
                },
            };
            let events = [
                input(0xe8, KEYBD_EVENT_FLAGS(0)),
                input(0xe8, KEYEVENTF_KEYUP),
                input(key.vkCode as u16, KEYEVENTF_KEYUP | KEYEVENTF_EXTENDEDKEY),
            ];
            if SendInput(&events, std::mem::size_of::<INPUT>() as i32) == events.len() as u32 {
                let host = HWND(START_HOST.load(Ordering::Relaxed) as *mut _);
                let _ = PostMessageW(host, SHOW_DOCK_START, WPARAM(0), LPARAM(0));
                return LRESULT(1);
            }
        }
    }
    CallNextHookEx(None, code, message, raw)
}

pub(crate) unsafe fn open_drop(req: &Value, dropped: &[String]) -> Result<Value, String> {
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::IShellItem2;

    let target = req["target"].as_str().unwrap_or_default();
    let exe = if crate::bridge::is_shell_app(target) {
        let item: IShellItem2 = crate::bridge::shell_app(target)?.cast().map_err(|e| e.to_string())?;
        const LINK_TARGET: PROPERTYKEY = PROPERTYKEY {
            fmtid: GUID::from_u128(0xb9b4b3fc_2b51_4a42_b5d8_324146afcf25),
            pid: 2,
        };
        let name = item.GetString(&LINK_TARGET).map_err(|_| {
            "Arahkan file ke ikon sampai aplikasinya muncul, lalu jatuhkan file di jendela aplikasi.".to_string()
        })?;
        let path = name.to_string();
        CoTaskMemFree(Some(name.0.cast()));
        path.map_err(|e| e.to_string())?
    } else if target.to_ascii_lowercase().ends_with(".lnk") {
        lnk_target(target)
    } else {
        target.to_owned()
    };
    let exe = std::path::Path::new(&exe);
    if !exe.is_absolute() || !exe.is_file() || !exe.extension().is_some_and(|suffix| suffix.eq_ignore_ascii_case("exe")) {
        return Err("Aplikasi ini tidak menerima file langsung dari Dock. Jatuhkan file di jendela aplikasinya.".into());
    }
    let files: Vec<&str> = dropped.iter().filter_map(|file| {
        let path = std::path::Path::new(file);
        (path.is_absolute() && path.is_file()).then_some(file.as_str())
    }).collect();
    if files.is_empty() { return Err("File dari drag-and-drop tidak ditemukan".into()); }
    std::process::Command::new(exe).args(files).spawn().map_err(|e| e.to_string())?;
    Ok(json!({}))
}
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

unsafe fn window_app_id(hwnd: HWND) -> Option<String> {
    const KEY: PROPERTYKEY = PROPERTYKEY {
        fmtid: GUID::from_u128(0x9f4c2855_9f79_4b39_a8d0_e1d42de1d5f3),
        pid: 5,
    };
    let store: IPropertyStore = SHGetPropertyStoreForWindow(hwnd).ok()?;
    let value = store.GetValue(&KEY).ok()?;
    let text = value.to_string();
    (!text.is_empty()).then_some(text)
}

/// Jalur proses dan identitas paket yang dipakai untuk mengelompokkan jendela.
unsafe fn process_app(hwnd: HWND) -> (String, Option<String>) {
    let mut pid: u32 = 0;
    GetWindowThreadProcessId(hwnd, Some(&mut pid));
    if pid == 0 {
        return (String::new(), None);
    }
    let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
        return (String::new(), None);
    };
    let mut buf = [0u16; 1024];
    let mut len: u32 = buf.len() as u32;
    let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len).is_ok();
    let exe = if ok { String::from_utf16_lossy(&buf[..len as usize]).to_lowercase() } else { String::new() };
    len = buf.len() as u32;
    let app = if GetApplicationUserModelId(h, &mut len, PWSTR(buf.as_mut_ptr())) == ERROR_SUCCESS && len > 1 {
        Some(String::from_utf16_lossy(&buf[..len as usize - 1]))
    } else {
        None
    };
    let _ = CloseHandle(h);
    (exe, app)
}

struct RawWin {
    h: isize,
    title: String,
    exe: String,
    app: Option<String>,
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
    let (exe, package) = process_app(hwnd);
    let app = window_app_id(hwnd).or(package).map(|id| format!("{}\\{}", crate::bridge::APPS_FOLDER, id.to_lowercase()));
    out.push(RawWin { h: hwnd.0 as isize, title, exe, app, min: IsIconic(hwnd).as_bool() });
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
    let exe = if low.starts_with(crate::bridge::APPS_FOLDER) || low.ends_with(".exe") {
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
            let pin = w.app.as_ref().and_then(|app| pins.iter().position(|p| p == app))
                .or_else(|| pins.iter().position(|p| !p.is_empty() && *p == w.exe))
                .map_or(-1, |i| i as i64);
            json!({ "h": w.h as i64, "t": w.title, "e": w.exe, "app": w.app, "m": w.min, "a": w.h == last && !w.min, "pin": pin })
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
    let fg=GetForegroundWindow();
    let active = fg == hwnd || (class_of(fg)=="FeatherpaperWidget" && h as isize == LAST_FG.load(Ordering::Relaxed));
    if IsIconic(hwnd).as_bool() {
        let _ = ShowWindow(hwnd, SW_RESTORE);
        if !SetForegroundWindow(hwnd).as_bool() { return Err("Windows menolak aktivasi jendela".into()); }
    } else if mode == "toggle" && active {
        let _ = ShowWindow(hwnd, SW_MINIMIZE);
    } else {
        if !SetForegroundWindow(hwnd).as_bool() { return Err("Windows menolak aktivasi jendela".into()); }
    }
    Ok(json!({}))
}

unsafe fn winclose(req: &Value) -> Result<Value, String> {
    let h = req.get("h").and_then(|v| v.as_i64()).ok_or("h kosong")?;
    let hwnd=hwnd_from(h);
    if !IsWindow(hwnd).as_bool() { return Err("jendela sudah tertutup".into()); }
    PostMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0)).map_err(|e|e.to_string())?;
    Ok(json!({}))
}

thread_local! {
    static WINDOW_PREVIEWS: std::cell::RefCell<Vec<isize>> = const { std::cell::RefCell::new(Vec::new()) };
}

unsafe fn clear_previews() {
    WINDOW_PREVIEWS.with(|entries| {
        for thumbnail in entries.borrow_mut().drain(..) {
            let _ = DwmUnregisterThumbnail(thumbnail);
        }
    });
}

unsafe fn window_previews(dock: HWND, req: &Value) -> Result<Value, String> {
    clear_previews();
    let Some(cards) = req.get("cards").and_then(Value::as_array) else { return Ok(json!({})) };
    let scale = windows::Win32::UI::HiDpi::GetDpiForWindow(dock).max(96) as f64 / 96.0;
    let mut client = RECT::default();
    GetClientRect(dock, &mut client).map_err(|e| e.to_string())?;
    let mut shown = Vec::new();
    for card in cards.iter().take(32) {
        let Some(id) = card.get("h").and_then(Value::as_i64) else { continue };
        let source = hwnd_from(id);
        if source == dock || !IsWindow(source).as_bool() { continue; }
        let px = |key: &str, limit: i32| {
            ((card[key].as_f64().unwrap_or_default() * scale).round() as i32).clamp(0, limit)
        };
        let left = px("left", client.right);
        let top = px("top", client.bottom);
        let width = px("right", client.right) - left;
        let height = px("bottom", client.bottom) - top;
        if width < 16 || height < 16 { continue; }
        let Ok(thumbnail) = DwmRegisterThumbnail(dock, source) else { continue };
        let result = DwmQueryThumbnailSourceSize(thumbnail).and_then(|size| {
            let ratio = (width as f64 / size.cx.max(1) as f64).min(height as f64 / size.cy.max(1) as f64);
            let w = (size.cx as f64 * ratio).round() as i32;
            let h = (size.cy as f64 * ratio).round() as i32;
            let x = left + (width - w) / 2;
            let y = top + (height - h) / 2;
            let properties = DWM_THUMBNAIL_PROPERTIES {
                dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_VISIBLE | DWM_TNP_OPACITY,
                rcDestination: RECT { left: x, top: y, right: x + w, bottom: y + h },
                opacity: 255,
                fVisible: TRUE,
                ..Default::default()
            };
            DwmUpdateThumbnailProperties(thumbnail, &properties)
        });
        if result.is_ok() {
            WINDOW_PREVIEWS.with(|entries| entries.borrow_mut().push(thumbnail));
            shown.push(id);
        } else {
            let _ = DwmUnregisterThumbnail(thumbnail);
        }
    }
    Ok(json!({ "shown": shown }))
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

unsafe fn primary_tray() -> Option<HWND> {
    FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null()).ok()
}

unsafe fn set_tray_state(tray: HWND, state: u32) {
    let mut d = new_abd();
    d.hWnd = tray;
    d.lParam = LPARAM(state as isize);
    SHAppBarMessage(10, &mut d); // ABM_SETSTATE requires hWnd
}

unsafe fn hide_tray_window(window: HWND) {
    if !IsWindowVisible(window).as_bool() { return; }
    let _ = ShowWindow(window, SW_HIDE);
    if IsWindowVisible(window).as_bool() {
        let _ = SetWindowPos(window, HWND::default(), 0, 0, 0, 0,
            SWP_HIDEWINDOW | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
    }
}

/// Sembunyikan taskbar asli: nyalakan auto-hide (supaya ruang kerja dibebaskan) lalu sembunyikan jendelanya.
/// Keadaan semula disimpan di `%APPDATA%\Featherpaper\taskbar-state.txt`.
pub unsafe fn hide_taskbar() -> Result<(), String> {
    if !crate::dock_all_ready() { return Err("Menunggu Dock pada semua monitor siap".into()); }
    let primary = primary_tray().ok_or("Menunggu taskbar Explorer siap")?;
    let trays = tray_windows();
    if trays.is_empty() { return Err("Menunggu taskbar Explorer siap".into()); }
    let mut d = new_abd();
    d.hWnd = primary;
    let state = SHAppBarMessage(4, &mut d) as u32; // ABM_GETSTATE
    let m = marker();
    if !m.exists() {
        if let Some(dir) = m.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        std::fs::write(&m, state.to_string()).map_err(|e| e.to_string())?;
    }
    if state & 1 == 0 { set_tray_state(primary, state | 1); } // ABS_AUTOHIDE
    HIDDEN_BY_US.store(true, Ordering::Relaxed);
    for &w in &trays { hide_reopened_taskbar(w); }
    // ShowWindow's return value means previous visibility, not success.
    // Verify the actual HWND visibility instead of reporting success blindly.
    if trays.iter().any(|&w| IsWindowVisible(w).as_bool() && !tray_temporarily_open(w)) {
        restore_taskbar();
        return Err("Taskbar Windows masih terlihat; Dock akan mencoba lagi".into());
    }
    Ok(())
}

/// Kembalikan taskbar asli ke keadaan semula. Aman dipanggil kapan pun (tidak berbuat apa-apa kalau tidak ada penanda).
pub unsafe fn restore_taskbar() {
    let m = marker();
    let Ok(t) = std::fs::read_to_string(&m) else {
        HIDDEN_BY_US.store(false, Ordering::Relaxed);
        return;
    };
    let state: u32 = t.trim().parse().unwrap_or(2); // 2 = ABS_ALWAYSONTOP
    // Disable the show-event hook's hiding behavior before restoring Explorer.
    HIDDEN_BY_US.store(false, Ordering::Relaxed);
    let Some(primary) = primary_tray() else { return; }; // retain recovery marker during Explorer restart
    set_tray_state(primary, state);
    for w in tray_windows() {
        let _ = RemovePropW(w, w!("FeatherpaperOpeningTray"));
        let _ = ShowWindow(w, SW_SHOWNOACTIVATE);
        if !IsWindowVisible(w).as_bool() {
            let _ = SetWindowPos(w, HWND::default(), 0, 0, 0, 0,
                SWP_SHOWWINDOW | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
        }
    }
    let _ = std::fs::remove_file(&m);
}

/// Daftarkan Dock sebagai AppBar di tepi bawah monitor supaya jendela yang di-maximize berhenti di atas Dock.
/// `height_px` = tinggi ruang yang disisakan (piksel fisik).
unsafe fn reserve(hwnd: HWND, on: bool, height_px: i32) {
    let mut d = new_abd();
    d.hWnd = hwnd;
    if !on {
        RESERVED_HEIGHT.store(0,Ordering::Relaxed);
        if APPBAR_ON.swap(false, Ordering::Relaxed) {
            SHAppBarMessage(1, &mut d); // ABM_REMOVE
        }
        return;
    }
    RESERVED_HEIGHT.store(height_px,Ordering::Relaxed);
    if !APPBAR_ON.swap(true, Ordering::Relaxed) {
        d.uCallbackMessage = WM_APP + 0x31;
        if SHAppBarMessage(0, &mut d)==0 { APPBAR_ON.store(false,Ordering::Relaxed); return; } // ABM_NEW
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

pub unsafe fn refresh_reserve(hwnd: HWND) {
    let h=RESERVED_HEIGHT.load(Ordering::Relaxed); if h>0 { reserve(hwnd,true,h); }
}

unsafe fn overflow_visible() -> bool {
    FindWindowW(w!("TopLevelWindowForOverflowXamlIsland"), PCWSTR::null())
        .is_ok_and(|window| IsWindowVisible(window).as_bool())
}

unsafe fn tray_temporarily_open(window: HWND) -> bool {
    let requested = GetPropW(window, w!("FeatherpaperOpeningTray")).0 as u64;
    if requested == 1 { return overflow_visible(); }
    if requested > 1 {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs();
        return (requested..requested.saturating_add(10)).contains(&now);
    }
    false
}

pub(crate) unsafe fn hide_reopened_taskbar(window: HWND) {
    if !HIDDEN_BY_US.load(Ordering::Relaxed) || !IsWindowVisible(window).as_bool()
        || !matches!(class_of(window).as_str(), "Shell_TrayWnd" | "Shell_SecondaryTrayWnd")
        || tray_temporarily_open(window)
    { return; }
    let _ = RemovePropW(window, w!("FeatherpaperOpeningTray"));
    hide_tray_window(window);
}

/// Reapply after Explorer recreation; do not continually fight a visible native Start/quick panel.
pub unsafe fn tick(hwnd: HWND) {
    if !crate::dock_is_primary() {
        let actual=marker().exists();
        if crate::DOCK_FULL.swap(actual,Ordering::Relaxed)!=actual {
            if !actual {reserve(hwnd,false,0);}
            crate::post_widget_event("dock-shell-changed");
        }
        return;
    }
    if !HIDDEN_BY_US.load(Ordering::Relaxed) {
        if marker().exists() { restore_taskbar(); }
        return;
    }
    if !crate::dock_all_ready() {
        cleanup(hwnd);crate::DOCK_FULL.store(false,Ordering::Relaxed);
        crate::post_widget_event("dock-shell-changed");return;
    }
    // Explorer can recreate its windows or reset its auto-hide state.
    if let Some(primary) = primary_tray() {
        let mut d = new_abd();
        d.hWnd = primary;
        let state = SHAppBarMessage(4, &mut d) as u32;
        if state & 1 == 0 { set_tray_state(primary, state | 1); }
    }
    for window in tray_windows() { hide_reopened_taskbar(window); }
}

// Fixed executable names and argv (no shell interpolation of network names).
fn system_command(exe: &str, args: &[&str]) -> Result<String,String> {
    let output=std::process::Command::new(exe).args(args).creation_flags(0x08000000).output().map_err(|e|e.to_string())?;
    let text=String::from_utf8_lossy(&output.stdout).trim().to_string();
    if !output.status.success() { let error=String::from_utf8_lossy(&output.stderr); return Err(format!("{}: {} {}",exe,text,error.trim())); }
    Ok(text)
}
fn powershell(script: &str) -> Result<String,String> {
    system_command("powershell.exe", &["-NoLogo","-NoProfile","-NonInteractive","-Command",script])
}
fn system_spawn(exe: &str,args: &[&str]) -> Result<Value,String> {
    std::process::Command::new(exe).args(args).creation_flags(0x08000000).spawn().map_err(|e|e.to_string())?;
    Ok(json!({}))
}

#[windows::core::interface("37c994e7-432b-4834-a2f7-dce1f13b834b")]
unsafe trait ITouchKeyboard: windows::core::IUnknown {
    fn toggle(&self, desktop: HWND) -> windows::core::HRESULT;
}

fn show_touch_keyboard() -> Result<Value, String> {
    use windows::Win32::System::Com::CLSCTX_LOCAL_SERVER;
    const TIP: GUID = GUID::from_u128(0x4ce576fa_83dc_4f88_951c_9d0782b4e376);
    let opened = unsafe {
        CoCreateInstance::<_, ITouchKeyboard>(&TIP, None, CLSCTX_LOCAL_SERVER)
            .is_ok_and(|keyboard| keyboard.toggle(GetDesktopWindow()).is_ok())
    };
    if opened { return Ok(json!({})); }
    system_spawn("osk.exe", &[])
}

fn modern_tray() -> bool {
    static MODERN: OnceLock<bool> = OnceLock::new();
    *MODERN.get_or_init(|| {
        winreg::RegKey::predef(winreg::enums::HKEY_LOCAL_MACHINE)
            .open_subkey("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion")
            .and_then(|key| key.get_value::<String, _>("CurrentBuildNumber"))
            .ok()
            .and_then(|value| value.parse::<u32>().ok())
            .is_some_and(|build| build >= 22621)
    })
}

unsafe fn invoke_tray_chevron(taskbar: HWND) -> windows::core::Result<bool> {
    let automation: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
    let root = automation.ElementFromHandle(taskbar)?;
    let tray_icon = VARIANT::from(BSTR::from("SystemTrayIcon"));
    let arrow = VARIANT::from(BSTR::from("\u{e971}"));
    let condition = automation.CreatePropertyCondition(UIA_AutomationIdPropertyId, &tray_icon)?;
    let arrow_condition = automation.CreatePropertyCondition(UIA_NamePropertyId, &arrow)?;
    let icons = root.FindAll(TreeScope_Descendants, &condition)?;
    for index in 0..icons.Length()? {
        let icon = icons.GetElement(index)?;
        let name = icon.CurrentName()?.to_string();
        if name.eq_ignore_ascii_case("Show hidden icons")
            || name.eq_ignore_ascii_case("Tampilkan ikon tersembunyi")
            || icon.FindFirst(TreeScope_Descendants, &arrow_condition).is_ok()
        {
            let invoke: IUIAutomationInvokePattern = icon.GetCurrentPatternAs(UIA_InvokePatternId)?;
            invoke.Invoke()?;
            return Ok(true);
        }
    }
    Ok(false)
}

fn open_native_tray() -> Result<Value, String> {
    unsafe {
        if overflow_visible() { return Ok(json!({"opened":true})); }
        let taskbar = FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null())
            .map_err(|_| "Taskbar Explorer tidak ditemukan".to_string())?;
        CoInitializeEx(None, COINIT_MULTITHREADED).ok().map_err(|e| e.to_string())?;
        let was_hidden = !IsWindowVisible(taskbar).as_bool();
        if was_hidden {
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs();
            let _ = SetPropW(taskbar, w!("FeatherpaperOpeningTray"), HANDLE(now as usize as *mut _));
            let _ = ShowWindow(taskbar, SW_SHOWNOACTIVATE);
        }
        let invoked = invoke_tray_chevron(taskbar);
        CoUninitialize();
        if matches!(invoked, Ok(true)) {
            for _ in 0..12 {
                if overflow_visible() { break; }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
        }
        let opened = overflow_visible();
        if was_hidden {
            if opened {
                let _ = SetPropW(taskbar, w!("FeatherpaperOpeningTray"), HANDLE(1 as *mut _));
            } else {
                let _ = ShowWindow(taskbar, SW_HIDE);
                let _ = RemovePropW(taskbar, w!("FeatherpaperOpeningTray"));
            }
        }
        invoked.map_err(|e| e.to_string())?;
        if !opened { return Err("Panel tray tidak terbuka. Aktifkan ikon panah tray di pengaturan Windows.".into()); }
        Ok(json!({"opened":true}))
    }
}

static LEGACY_TRAY: OnceLock<Mutex<HashMap<String, u32>>> = OnceLock::new();

fn list_legacy_tray() -> Result<Value, String> {
    let out = powershell(include_str!("dock_tray.ps1"))?;
    let result: Value = serde_json::from_str(&out).map_err(|e| format!("Respons tray tidak valid: {e}"))?;
    let entries = result["items"].as_array().ok_or("Daftar tray tidak valid")?;
    let icons = entries.iter().filter_map(|item| {
        Some((item["key"].as_str()?.to_owned(), u32::try_from(item["owner"].as_u64()?).ok()?))
    }).collect();
    *LEGACY_TRAY.get_or_init(|| Mutex::new(HashMap::new())).lock().map_err(|e| e.to_string())? = icons;
    Ok(result)
}

fn click_legacy_tray(req: &Value) -> Result<Value, String> {
    let key = req["key"].as_str().ok_or("Ikon tray tidak valid")?;
    let owner = LEGACY_TRAY.get().and_then(|icons| icons.lock().ok()?.get(key).copied())
        .ok_or("Ikon tray sudah tidak tersedia")?;
    let mut parts = key.split(':');
    let parse_error = "Ikon tray tidak valid";
    let hwnd = usize::from_str_radix(parts.next().ok_or(parse_error)?, 16).map_err(|_| parse_error)?;
    let id = u32::from_str_radix(parts.next().ok_or(parse_error)?, 16).map_err(|_| parse_error)?;
    let callback = u32::from_str_radix(parts.next().ok_or(parse_error)?, 16).map_err(|_| parse_error)?;
    if !(WM_USER..=0xffff).contains(&callback) { return Err(parse_error.into()); }
    let window = HWND(hwnd as *mut _);
    let mut pid = 0;
    let right = req["right"].as_bool().unwrap_or(false);
    let (down, up) = if right { (WM_RBUTTONDOWN, WM_RBUTTONUP) } else { (WM_LBUTTONDOWN, WM_LBUTTONUP) };
    unsafe {
        if GetWindowThreadProcessId(window, Some(&mut pid)) == 0 || pid != owner {
            return Err("Ikon tray sudah tidak tersedia".into());
        }
        let _ = AllowSetForegroundWindow(owner);
        for message in [down, up] {
            PostMessageW(window, callback, WPARAM(id as usize), LPARAM(message as isize))
                .map_err(|e| e.to_string())?;
        }
    }
    Ok(json!({}))
}

fn notifications(clear: bool) -> windows::core::Result<Value> {
    use windows::UI::Notifications::{KnownNotificationBindings, NotificationKinds};
    use windows::UI::Notifications::Management::{UserNotificationListener, UserNotificationListenerAccessStatus};
    let listener = UserNotificationListener::Current()?;
    if listener.GetAccessStatus()? != UserNotificationListenerAccessStatus::Allowed {
        return Ok(json!({"available":false}));
    }
    if clear { listener.ClearNotifications()?; }
    let list = listener.GetNotificationsAsync(NotificationKinds::Toast)?.get()?;
    let binding = KnownNotificationBindings::ToastGeneric()?;
    let mut items = Vec::new();
    for entry in list {
        let Ok(content) = entry.Notification().and_then(|n| n.Visual()).and_then(|v| v.GetBinding(&binding)) else {continue};
        let texts: Vec<String> = content.GetTextElements()?.into_iter()
            .filter_map(|t| t.Text().ok().map(|s|s.to_string())).collect();
        if texts.is_empty() {continue;}
        let app = entry.AppInfo().and_then(|a|a.DisplayInfo()).and_then(|d|d.DisplayName()).unwrap_or_default();
        items.push(json!({"app":app.to_string(),"title":texts[0],"body":texts[1..].join(" ")}));
    }
    Ok(json!({"available":true,"items":items}))
}

pub fn system_action(req: &Value) -> Result<Value,String> {
    let cmd=req.get("cmd").and_then(Value::as_str).unwrap_or("");
    match cmd {
        "notification_list" | "notification_clear" => return notifications(cmd == "notification_clear").map_err(|e| e.to_string()),
        "tray_prepare" => return if modern_tray() { Ok(json!({"native":true})) } else { list_legacy_tray() },
        "tray_list" => return if modern_tray() { open_native_tray() } else { list_legacy_tray() },
        "tray_click" => return click_legacy_tray(req),
        "account" => return Ok(json!({"name":std::env::var("USERNAME").unwrap_or_else(|_| "Akun Windows".into())})),
        "tray_radios" | "tray_radio_set" => {
            use windows::Devices::Radios::{Radio, RadioKind, RadioState, RadioAccessStatus};
            let read_radios = || -> windows::core::Result<Value> {
                let mut values=json!({});
                for radio in Radio::GetRadiosAsync()?.get()? {
                    let key=match radio.Kind()? {RadioKind::WiFi=>"wifi",RadioKind::Bluetooth=>"bt",_=>continue};
                    let mut state=radio.State()?;
                    if cmd=="tray_radio_set" && req["radio"].as_str()==Some(key) {
                        let desired=if req["on"].as_bool()==Some(true){RadioState::On}else{RadioState::Off};
                        if radio.SetStateAsync(desired)?.get()?!=RadioAccessStatus::Allowed {
                            return Err(windows::Win32::Foundation::E_ACCESSDENIED.into());
                        }
                        state=desired;
                    }
                    values[key]=Value::Bool(state==RadioState::On || values[key]==true);
                }
                Ok(values)
            };
            return read_radios().map_err(|e|e.to_string());
        }
        "battery_status" => {
            use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
            let mut status = SYSTEM_POWER_STATUS::default();
            unsafe { GetSystemPowerStatus(&mut status).map_err(|e| e.to_string())?; }
            let percent = (status.BatteryFlag & 128 == 0 && status.BatteryLifePercent <= 100)
                .then_some(status.BatteryLifePercent);
            return Ok(json!({"percent":percent,"present":status.BatteryFlag==255 || status.BatteryFlag & 128 == 0,"plugged":status.ACLineStatus==1}));
        }
        "taskmanager" => return system_spawn("taskmgr.exe", &[]),
        "devicemanager" => return system_spawn("mmc.exe", &["devmgmt.msc"]),
        "diskmanagement" => return system_spawn("mmc.exe", &["diskmgmt.msc"]),
        "explorer" => return system_spawn("explorer.exe", &[]),
        "terminal" => return system_spawn("wt.exe", &[]).or_else(|_| {
            std::process::Command::new("powershell.exe").spawn()
                .map(|_| json!({})).map_err(|e| e.to_string())
        }),
        "touchkeyboard" => return show_touch_keyboard(),
        "lock" => return system_spawn("rundll32.exe", &["user32.dll,LockWorkStation"]),
        "signout" => return system_spawn("shutdown.exe", &["/l"]),
        "restart" => return system_spawn("shutdown.exe", &["/r","/t","0"]),
        "shutdown" => return system_spawn("shutdown.exe", &["/s","/t","0"]),
        "soundpanel" => return system_spawn("control.exe", &["mmsys.cpl"]),
        "mixer" => return system_spawn("explorer.exe", &["ms-settings:apps-volume"]),
        "audio_list" | "audio_select" | "volume_set" => {
            let mut script=include_str!("dock_audio.ps1").to_owned();
            if cmd=="audio_select" {
                let id=req.get("device").and_then(Value::as_str).unwrap_or("");
                if id.is_empty() || id.len()>512 || id.chars().any(|c|c.is_control()) {return Err("ID audio tidak valid".into());}
                script.push_str(&format!("\n[FeatherAudio.Audio]::Select('{}')\n",id.replace('\'',"''")));
            } else if cmd=="volume_set" {
                let v=req.get("value").and_then(Value::as_u64).ok_or("Volume tidak valid")?.min(100);
                script.push_str(&format!("\n[FeatherAudio.Audio]::SetVolume({})\n",v));
            }
            script.push_str("\n[FeatherAudio.Audio]::List() | ConvertTo-Json -Depth 4 -Compress\n");
            let out=powershell(&script)?;
            return serde_json::from_str(&out).map_err(|e|format!("Respons audio tidak valid: {}",e));
        },
        "wifi_scan" => {
            // SSID is a stable technical label in netsh output; no password retrieval.
            let out=system_command("netsh.exe", &["wlan","show","networks","mode=ssid"])?;
            let mut items: Vec<String>=Vec::new();
            for line in out.lines() { if let Some((label,value))=line.trim().split_once(':') {
                let label=label.trim(); let name=value.trim();
                if label.strip_prefix("SSID ").map(|n| n.trim().parse::<u32>().is_ok()).unwrap_or(false) && !name.is_empty() && !items.iter().any(|n|n==name) {items.push(name.to_owned());}
            }}
            if items.is_empty() && !out.contains("SSID") {return Err("Daftar Wi-Fi tidak tersedia. Periksa adaptor dan izin lokasi Windows.".into());}
            return Ok(json!({"items":items}));
        },
        "wifi_connect" => {
            let name=req.get("name").and_then(Value::as_str).unwrap_or("");
            if name.is_empty() || name.chars().any(|c|c.is_control()) {return Err("Nama jaringan tidak valid".into());}
            let profile=format!("name={}",name); let ssid=format!("ssid={}",name);
            system_command("netsh.exe", &["wlan","connect",&profile,&ssid])?;
            return Ok(json!({}));
        },
        "wifi_disconnect" => {system_command("netsh.exe", &["wlan","disconnect"])?;return Ok(json!({}));},
        "bluetooth_list" => {
            let out=powershell("$ErrorActionPreference='Stop'; [Console]::OutputEncoding=[System.Text.Encoding]::UTF8; Get-PnpDevice -Class Bluetooth -PresentOnly | Where-Object {$_.FriendlyName} | Select-Object -ExpandProperty FriendlyName -Unique")?;
            return Ok(json!({"items":out.lines().filter(|s|!s.trim().is_empty()).collect::<Vec<_>>()}));
        },
        "brightness_get" => {
            let out=powershell("$ErrorActionPreference='Stop'; Get-CimInstance -Namespace root/WMI -ClassName WmiMonitorBrightness | Where-Object Active | Select-Object -First 1 -ExpandProperty CurrentBrightness")?;
            let value=out.trim().parse::<u32>().map_err(|_|"Monitor tidak mendukung kontrol WMI".to_string())?;
            return Ok(json!({"value":value.min(100)}));
        },
        "brightness_set" => {
            let v=req.get("value").and_then(Value::as_u64).ok_or("Kecerahan tidak valid")?.min(100);
            let script=format!("$ErrorActionPreference='Stop'; $m=Get-CimInstance -Namespace root/WMI -ClassName WmiMonitorBrightnessMethods | Where-Object Active; if (!$m) {{throw 'Monitor tidak didukung'}}; $m | Invoke-CimMethod -MethodName WmiSetBrightness -Arguments @{{Timeout=[uint32]0;Brightness=[byte]{}}} | Out-Null",v);
            powershell(&script)?;return Ok(json!({"value":v}));
        },
        _=>{}
    }
    let key=match cmd { "taskview"=>Some(0x09), "desktop"=>Some(0x44), "notifications"=>Some(0x4e), "quick"=>Some(0x41), _=>None };
    if let Some(key)=key {
        unsafe { keybd_event(0x5b,0,KEYBD_EVENT_FLAGS(0),0);
        keybd_event(key,0,KEYBD_EVENT_FLAGS(0),0);
        keybd_event(key,0,KEYEVENTF_KEYUP,0);
        keybd_event(0x5b,0,KEYEVENTF_KEYUP,0); }
    } else {
        let uri=match cmd {
            "settings"=>"ms-settings:", "account_settings"=>"ms-settings:yourinfo",
            "sound"=>"ms-settings:sound", "network"=>"ms-settings:network", "wifi"=>"ms-settings:network-wifi",
            "bluetooth"=>"ms-settings:bluetooth", "power"=>"ms-settings:powersleep",
            "airplane"=>"ms-settings:network-airplanemode", "energy"=>"ms-settings:batterysaver",
            "nightlight"=>"ms-settings:nightlight", "accessibility"=>"ms-settings:easeofaccess",
            _=>return Err("aksi sistem tidak dikenal".into())
        };
        std::process::Command::new("explorer.exe").arg(uri).spawn().map_err(|e|e.to_string())?;
    }
    Ok(json!({}))
}

/// Dipanggil saat jendela Dock ditutup: lepas AppBar dan kembalikan taskbar asli.
pub unsafe fn cleanup(hwnd: HWND) {
    clear_previews();
    reserve(hwnd, false, 0);
    if HIDDEN_BY_US.load(Ordering::Relaxed) {
        restore_taskbar();
    }
}

pub unsafe fn call(hwnd: HWND, req: &Value) -> Result<Value, String> {
    match req.get("op").and_then(|v| v.as_str()).unwrap_or("") {
        "winlist" => winlist(req),
        "system" => system_action(req),
        "winact" => winact(req),
        "winclose" => winclose(req),
        "winpreview" => window_previews(hwnd, req),
        "startmenu" => {
            // Tombol Windows ditekan lalu dilepas: membuka Menu Start asli.
            keybd_event(0x5B, 0, KEYBD_EVENT_FLAGS(0), 0);
            keybd_event(0x5B, 0, KEYEVENTF_KEYUP, 0);
            Ok(json!({}))
        }
        "taskbar" => {
            let hide = req.get("hide").and_then(|v| v.as_bool()).unwrap_or(false);
            if hide {
                if crate::dock_is_primary() {
                    if let Err(e) = hide_taskbar() {
                        crate::DOCK_FULL.store(false, Ordering::Relaxed);
                        reserve(hwnd, false, 0);
                        if HIDDEN_BY_US.load(Ordering::Relaxed) { restore_taskbar(); }
                        return Err(e);
                    }
                }
                else if !marker().exists() {return Err("Menunggu taskbar utama disembunyikan".into());}
                crate::DOCK_FULL.store(true, Ordering::Relaxed);
            } else {
                crate::DOCK_FULL.store(false, Ordering::Relaxed);
                reserve(hwnd, false, 0);
                if crate::dock_is_primary() {restore_taskbar();}
            }
            Ok(json!({}))
        }
        "reserve" => {
            let on = req.get("on").and_then(|v| v.as_bool()).unwrap_or(false);
            let h96 = req.get("h").and_then(|v| v.as_i64()).unwrap_or(0).clamp(0, 600) as f32;
            let scale = windows::Win32::UI::HiDpi::GetDpiForWindow(hwnd).max(96) as f32 / 96.0;
            reserve(hwnd, on, (h96 * scale) as i32);
            if on && !APPBAR_ON.load(Ordering::Relaxed) { return Err("registrasi AppBar gagal".into()); }
            Ok(json!({}))
        }
        other => Err(format!("perintah taskbar tidak dikenal: {other}")),
    }
}
