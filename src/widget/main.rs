// Featherpaper widget host 1.1.1
//
// Satu proses = satu widget: jendela tanpa bingkai berisi WebView2 yang membuka widgets\<nama>.html.
// Pemakaian:
//   featherpaper-widget.exe <nama>                      widget desktop (todo | notes | pomodoro, atau widget pengguna di
//                                                        %APPDATA%\Featherpaper\widgets\user)
//   featherpaper-widget.exe wallpaper <file.html> <hwnd>  wallpaper HTML: jendela anak dari jendela wall milik
//                                                        engine (hwnd), dijalankan oleh featherpaper.exe.
// Widget biasanya dijalankan oleh featherpaper-ui.exe (Pengaturan > Widget).
//
// - Geser jendela: halaman mengirim pesan "drag" (lihat header di file HTML).
// - Tutup: halaman mengirim pesan "close".
// - Posisi tersimpan di %APPDATA%\Featherpaper\widgets\<nama>.pos.
// - Data widget (localStorage) disimpan di %APPDATA%\Featherpaper\widgets\webview-data (dipakai bersama
//   semua widget, jadi proses browser WebView2 ikut dibagi dan RAM tidak berlipat).
// - Widget kaca: halaman yang memasang <meta name="fp-glass" content="1"> mendapat jendela transparan
//   (latar WebView2 bening + blur-behind Windows). Sudut dibulatkan lewat region di Windows 10.
// - Saat jendela widget tertutup jendela fullscreen/borderless di monitornya, render widget dimatikan
//   (SetIsVisible(false)). Widget bertema waktu mengirim pesan alarm|... supaya bunyi dan notifikasi
//   tetap muncul dari proses ini walau halamannya sedang diredam.
// - Error ditulis ke %APPDATA%\Featherpaper\widgets\error.log (karena tidak ada jendela console).

#![windows_subsystem = "windows"]

use std::cell::{Cell, RefCell};
use std::io::Write;
use std::path::PathBuf;
use std::sync::mpsc;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicIsize, AtomicU32, Ordering};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};
use std::sync::OnceLock;

use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::{
    take_pwstr, CapturePreviewCompletedHandler, CoreWebView2EnvironmentOptions,
    CreateCoreWebView2ControllerCompletedHandler, CreateCoreWebView2EnvironmentCompletedHandler,
    WebMessageReceivedEventHandler,
};
use windows::core::{w, Interface, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DwmSetWindowAttribute, DWMWA_CLOAKED, DWMWINDOWATTRIBUTE};
use windows::Win32::Graphics::Gdi::{EnumDisplayMonitors, HDC, HMONITOR, MonitorFromPoint, CombineRgn, CreateRectRgn, CreateRoundRectRgn, DeleteObject, RGN_OR, GetMonitorInfoW, MonitorFromWindow, SetWindowRgn, MONITORINFO, MONITOR_DEFAULTTONEAREST};
use windows::Win32::UI::Accessibility::{SetWinEventHook, HWINEVENTHOOK};
use windows::Win32::UI::Shell::{SHCreateMemStream, Shell_NotifyIconW, NIF_ICON, NIF_INFO, NIF_TIP, NIIF_INFO, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW};
use windows::Win32::System::Com::{CoInitializeEx, IStream, COINIT_APARTMENTTHREADED, STATFLAG_NONAME, STATSTG, STREAM_SEEK_SET};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::HiDpi::{GetDpiForSystem, GetDpiForWindow, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, GetAsyncKeyState};
use windows::Win32::UI::WindowsAndMessaging::*;

mod bridge;
mod backdrop;
#[cfg(feature = "dock")]
mod icons;
#[cfg(feature = "taskbar")]
mod taskbar;
#[cfg(feature = "lnk")]
mod lnk;

static NAME: OnceLock<String> = OnceLock::new();
#[cfg(feature = "taskbar")]
static SYSTEM_REPLY: Mutex<Option<serde_json::Value>> = Mutex::new(None);
#[cfg(feature = "taskbar")]
static SYSTEM_BUSY: AtomicBool = AtomicBool::new(false);
/// Mode wallpaper: HWND jendela wall milik engine (0 = mode widget biasa).
static PARENT: AtomicIsize = AtomicIsize::new(0);

const TIMER_WALL: usize = 1;
const TIMER_COVER: usize = 2;
const TIMER_TICK: usize = 3;
const TIMER_BEEP: usize = 4;
const TIMER_TRAY: usize = 5;
const TIMER_PREVIEW: usize = 6;
const TIMER_DOCK_OUTSIDE: usize = 7;
const TIMER_WIDGET_CLOSE: usize = 8;
const TIMER_DOCK_PRESENCE: usize = 9;
const TIMER_MINI_OUTSIDE: usize = 10;
static MINI_OUTSIDE_DOWN: AtomicBool = AtomicBool::new(false);
static ROUND_OK: AtomicBool = AtomicBool::new(false);
thread_local! {
    static ROUND_SIZE: Cell<Option<(i32,i32,i32)>> = const { Cell::new(None) };
}
static WIDGET_CLOSING: AtomicBool = AtomicBool::new(false);
static DOCK_PANEL_OPEN: AtomicBool = AtomicBool::new(false);
static DOCK_CHILDREN: Mutex<Vec<(usize, std::process::Child)>> = Mutex::new(Vec::new());
static DOCK_MON_RECT: Mutex<Option<(i32,i32,i32,i32)>> = Mutex::new(None);
static DOCK_GAP: Mutex<Option<RECT>> = Mutex::new(None);
static DOCK_IN_GAP: AtomicBool = AtomicBool::new(false);
static DOCK_MANAGER_OPEN: AtomicBool = AtomicBool::new(false);
static WIDGET_BLUR: AtomicBool = AtomicBool::new(false);
static POSITION_LOCKED: AtomicBool = AtomicBool::new(false);
thread_local! {
    static DOCK_REGION: Cell<Option<[i32; 13]>> = const { Cell::new(None) };
}

/// Toleransi (piksel) saat membandingkan ukuran jendela dengan ukuran monitor.
const TOLERANCE: i32 = 2;
/// Kelas jendela yang diabaikan saat mendeteksi fullscreen.
const IGNORED_CLASSES: &[&str] = &[
    "Progman",
    "WorkerW",
    "Shell_TrayWnd",
    "Shell_SecondaryTrayWnd",
    "FeatherpaperWall",
    "FeatherpaperTray",
    "FeatherpaperWidget",
    "FeatherpaperBackdrop",
    "CEF-OSC-WIDGET",
];

/// HWND jendela widget (dipakai oleh hook event).
static MAIN_HWND: AtomicIsize = AtomicIsize::new(0);
/// Widget sedang tertutup jendela fullscreen (render dimatikan).
static COVERED: AtomicBool = AtomicBool::new(false);
/// Radius sudut (CSS px); scale mengikuti DPI saat region dibuat.
static ROUND_R: AtomicI32 = AtomicI32::new(0);
static TICKS: AtomicU32 = AtomicU32::new(0);
static BEEPS_LEFT: AtomicU32 = AtomicU32::new(0);
static BEEP_CODE: AtomicU32 = AtomicU32::new(0x40);
/// Mode pratinjau: widget dijalankan di jendela tersembunyi dan dipotret berkala ke berkas PNG
/// (dipakai kartu di tab Widget). Pesan dari halaman, alarm, dan penyimpanan posisi dimatikan.
static PREVIEW: AtomicBool = AtomicBool::new(false);
/// Widget selalu di atas (Dock): disembunyikan saat monitornya tertutup aplikasi fullscreen.
static TOPMOST: AtomicBool = AtomicBool::new(false);
/// Blur kaca boleh dinyalakan (widget kaca, blur tidak dimatikan di Pengaturan, bukan pratinjau).
static BLUR_ALLOWED: AtomicBool = AtomicBool::new(false);
/// Dock menggantikan taskbar: penempatan "bottom-center" memakai tepi bawah monitor (bukan area kerja,
/// karena area kerja sudah dikurangi ruang AppBar milik Dock sendiri).
static DOCK_FULL: AtomicBool = AtomicBool::new(false);
/// Posisi asli widget ringkas (Rak mini) sebelum membesar; dipakai untuk kembali saat mengecil dan untuk save_pos.
static SAVED_POS: Mutex<Option<(i32, i32)>> = Mutex::new(None);
/// Posisi jendela persis setelah Rak mini membesar. Selisihnya dengan posisi sekarang = seberapa jauh pengguna
/// menggeser rak yang sedang terbuka; selisih itu ikut diterapkan ke tile saat rak ditutup.
static EXP_POS: Mutex<Option<(i32, i32)>> = Mutex::new(None);

/// Posisi tile Rak mini untuk `r` (posisi jendela sekarang): posisi tile semula digeser sejauh rak digeser.
fn tile_pos(r: &RECT) -> (i32, i32) {
    let saved = SAVED_POS.lock().ok().and_then(|g| *g);
    let exp = EXP_POS.lock().ok().and_then(|g| *g);
    match (saved, exp) {
        (Some((sx, sy)), Some((ex, ey))) => (sx + (r.left - ex), sy + (r.top - ey)),
        (Some(p), None) => p,
        _ => (r.left, r.top),
    }
}
static PREVIEW_OUT: OnceLock<PathBuf> = OnceLock::new();
static PREVIEW_TICKS: AtomicU32 = AtomicU32::new(0);
static CAPTURING: AtomicBool = AtomicBool::new(false);
static ICON_ADDED: AtomicBool = AtomicBool::new(false);
static ALARM: Mutex<Option<Alarm>> = Mutex::new(None);

/// Alarm yang diminta halaman (Pomodoro, countdown). Waktu dalam milidetik sejak epoch (sama dengan Date.now()).
struct Alarm {
    when_ms: u64,
    /// 0 = tanpa bunyi; 1..5 = jenis bunyi bawaan Windows (lihat beep_code).
    sound: u32,
    notify: bool,
    /// Berapa kali bunyi diulang (1..10).
    repeat: u32,
    title: String,
    text: String,
}

thread_local! {
    static CTRL: RefCell<Option<ICoreWebView2Controller>> = const { RefCell::new(None) };
}

fn data_root() -> PathBuf {
    let base = std::env::var("APPDATA").unwrap_or_else(|_| ".".into());
    PathBuf::from(base).join("Featherpaper").join("widgets")
}

fn log_error(msg: &str) {
    let dir = data_root();
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("error.log")) {
        let _ = writeln!(f, "[{}] {}", NAME.get().map(|s| s.as_str()).unwrap_or("?"), msg);
    }
}

fn pos_file() -> PathBuf {
    data_root().join(format!("{}.pos", NAME.get().map(|s| s.as_str()).unwrap_or("widget")))
}

fn load_pos() -> Option<(i32, i32)> {
    let t = std::fs::read_to_string(pos_file()).ok()?;
    let mut it = t.trim().split(',');
    let x = it.next()?.trim().parse().ok()?;
    let y = it.next()?.trim().parse().ok()?;
    Some((x, y))
}

unsafe fn save_pos(hwnd: HWND) {
    let mut r = RECT::default();
    if GetWindowRect(hwnd, &mut r).is_ok() {
        let _ = std::fs::create_dir_all(data_root());
        // Kalau widget ringkas sedang membesar, simpan posisi tile aslinya, bukan posisi panel.
        let (x, y) = tile_pos(&r);
        let _ = std::fs::write(pos_file(), format!("{x},{y}"));
    }
}

// ---------------------------------------------------------------------------
// Efek kaca (blur-behind lewat SetWindowCompositionAttribute, tidak terdokumentasi tapi dipakai luas)
// ---------------------------------------------------------------------------

#[repr(C)]
struct AccentPolicy {
    state: u32,
    flags: u32,
    color: u32,
    anim: u32,
}

#[repr(C)]
struct CompositionAttrData {
    attr: i32,
    data: *mut core::ffi::c_void,
    size: usize,
}

#[link(name = "user32")]
extern "system" {
    /// 0x40 = MB_ICONASTERISK (bunyi "informasi" bawaan Windows).
    fn MessageBeep(utype: u32) -> BOOL;
}

/// Alamat fungsi dari DLL yang sudah dimuat. Dipakai untuk API yang tidak ada di import library
/// (SetWindowCompositionAttribute) supaya tidak terjadi error linker.
unsafe fn dll_proc(dll: &str, name: &[u8]) -> Option<unsafe extern "system" fn() -> isize> {
    let module = GetModuleHandleW(&HSTRING::from(dll)).ok()?;
    GetProcAddress(module, windows::core::PCSTR(name.as_ptr()))
}

#[repr(C)]
struct OsVersionInfo {
    size: u32,
    major: u32,
    minor: u32,
    build: u32,
    platform: u32,
    csd: [u16; 128],
}

type RtlGetVersionFn = unsafe extern "system" fn(*mut OsVersionInfo) -> i32;
type SetCompositionAttrFn = unsafe extern "system" fn(HWND, *mut CompositionAttrData) -> BOOL;

/// Nomor build Windows (Windows 11 = 22000 ke atas). 0 kalau gagal dibaca.
fn windows_build() -> u32 {
    unsafe {
        let mut v = OsVersionInfo {
            size: std::mem::size_of::<OsVersionInfo>() as u32,
            major: 0,
            minor: 0,
            build: 0,
            platform: 0,
            csd: [0; 128],
        };
        match dll_proc("ntdll.dll", b"RtlGetVersion\0") {
            Some(addr) => {
                let f: RtlGetVersionFn = std::mem::transmute(addr);
                if f(&mut v) == 0 {
                    v.build
                } else {
                    0
                }
            }
            None => 0,
        }
    }
}

/// Lightweight native blur on Windows 10. Avoid Acrylic state 4 on Windows 10:
/// it can block interactive window movement. Windows 11 22H2+ removed legacy
/// blur, so only there try modern acrylic. Neither path guarantees DWM output.
unsafe fn apply_accent(hwnd: HWND, on: bool) -> bool {
    let Some(addr) = dll_proc("user32.dll", b"SetWindowCompositionAttribute\0") else { return false; };
    let f: SetCompositionAttrFn = std::mem::transmute(addr);
    let apply = |mut accent: AccentPolicy| {
        let mut data = CompositionAttrData {
            attr: 19,
            data: (&mut accent as *mut AccentPolicy).cast(),
            size: std::mem::size_of::<AccentPolicy>(),
        };
        f(hwnd, &mut data).as_bool()
    };
    if !on {
        return apply(AccentPolicy { state: 2, flags: 0, color: 0x0100_0000, anim: 0 });
    }
    let build = windows_build();
    if build < 22621 {
        // No tint from DWM; the widget CSS owns glass darkness independently.
        if apply(AccentPolicy { state: 3, flags: 0, color: 0, anim: 0 }) { return true; }
    } else if apply(AccentPolicy { state: 4, flags: 2, color: 0x10202020, anim: 0 }) {
        return true;
    }
    // No heavy acrylic fallback on Windows 10. Keep transparency if unsupported.
    let _ = apply(AccentPolicy { state: 2, flags: 0, color: 0x0100_0000, anim: 0 });
    false
}

unsafe fn refresh_widget_backdrop(hwnd: HWND) {
    let mut rect = RECT::default();
    let shape = if WIDGET_BLUR.load(Ordering::Relaxed) && ROUND_OK.load(Ordering::Relaxed) && GetClientRect(hwnd,&mut rect).is_ok() {
        let scale = GetDpiForWindow(hwnd).max(96) as f32 / 96.0;
        Some(backdrop::Shape {rect, radius:(ROUND_R.load(Ordering::Relaxed) as f32 * scale).round() as i32})
    } else { None };
    backdrop::set(hwnd,[shape,None]);
}

/// Clip every standalone glass widget (including liquid widgets) to the CSS
/// radius. Cache dimensions so moving the window never rebuilds its GDI region.
unsafe fn apply_round_region(hwnd: HWND) {
    let logical = ROUND_R.load(Ordering::Relaxed);
    if logical <= 0 { return; }
    let mut rc = RECT::default();
    if GetClientRect(hwnd, &mut rc).is_err() { ROUND_OK.store(false, Ordering::Relaxed); return; }
    // The GDI region only trims invisible outer corners. Leave a few CSS pixels
    // around the visible rounded curve so WebView2 antialiasing owns the edge.
    let logical = if BLUR_ALLOWED.load(Ordering::Relaxed) { logical } else { (logical - 4).max(1) };
    let r = (logical as f32 * GetDpiForWindow(hwnd).max(96) as f32 / 96.0).round() as i32;
    let key = (rc.right, rc.bottom, r);
    if ROUND_SIZE.with(|last| last.get() == Some(key)) { return; }
    ROUND_OK.store(false, Ordering::Relaxed);
    if rc.right <= 0 || rc.bottom <= 0 { ROUND_SIZE.with(|last| last.set(None)); return; }
    // SetWindowRgn takes ownership only after success. Set the cache before
    // calling Win32 because region changes may send synchronous messages.
    let rgn = CreateRoundRectRgn(0, 0, rc.right, rc.bottom, r * 2, r * 2);
    if rgn.is_invalid() { ROUND_SIZE.with(|last| last.set(None)); return; }
    ROUND_SIZE.with(|last| last.set(Some(key)));
    if SetWindowRgn(hwnd, rgn, true) == 0 {
        ROUND_SIZE.with(|last| last.set(None));
        let _ = DeleteObject(rgn);
        log_error("Failed to clip widget glass to rounded region");
        return;
    }
    ROUND_OK.store(true, Ordering::Relaxed);
}

/// Blur dinyalakan kecuali pengguna mematikannya di Pengaturan (config.json: glass_no_blur).
fn blur_enabled() -> bool {
    let base = std::env::var("APPDATA").unwrap_or_default();
    let p = PathBuf::from(base).join("Featherpaper").join("config.json");
    std::fs::read_to_string(p)
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|v| v.get("glass_no_blur").and_then(|b| b.as_bool()))
        .map_or(true, |no_blur| !no_blur)
}

// ---------------------------------------------------------------------------
// Deteksi jendela yang menutupi monitor widget (fullscreen, borderless, exclusive)
// ---------------------------------------------------------------------------

struct Scan {
    mon: RECT,
    covered: bool,
}

fn covers(win: &RECT, mon: &RECT) -> bool {
    win.left <= mon.left + TOLERANCE
        && win.top <= mon.top + TOLERANCE
        && win.right >= mon.right - TOLERANCE
        && win.bottom >= mon.bottom - TOLERANCE
}

unsafe extern "system" fn scan_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let ctx = &mut *(lparam.0 as *mut Scan);
    if hwnd != GetForegroundWindow() || !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() || IsZoomed(hwnd).as_bool() {
        return TRUE;
    }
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
    // Overlay click-through (overlay FPS, recorder) dilewati.
    let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
    if ex & WS_EX_TRANSPARENT.0 != 0 {
        return TRUE;
    }
    let mut cls = [0u16; 64];
    let n = GetClassNameW(hwnd, &mut cls);
    let class = String::from_utf16_lossy(&cls[..n.max(0) as usize]);
    if IGNORED_CLASSES.contains(&class.as_str()) {
        return TRUE;
    }
    let mut r = RECT::default();
    if GetWindowRect(hwnd, &mut r).is_err() {
        return TRUE;
    }
    if covers(&r, &ctx.mon) {
        ctx.covered = true;
        return FALSE; // sudah ketemu, berhenti mencari
    }
    TRUE
}

/// Cek apakah monitor tempat widget berada sedang tertutup; matikan atau hidupkan render widget kalau berubah.
unsafe fn update_cover(hwnd: HWND) {
    if PARENT.load(Ordering::Relaxed) != 0 {
        return; // mode wallpaper: engine yang mengatur pause
    }
    let mon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
    let mut mi = MONITORINFO::default();
    mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
    if !GetMonitorInfoW(mon, &mut mi).as_bool() {
        return;
    }
    let mut ctx = Scan { mon: mi.rcMonitor, covered: false };
    let _ = EnumWindows(Some(scan_cb), LPARAM(&mut ctx as *mut Scan as isize));
    if COVERED.swap(ctx.covered, Ordering::Relaxed) != ctx.covered {
        let visible = !ctx.covered;
        if TOPMOST.load(Ordering::Relaxed) {
            let _ = ShowWindow(hwnd, if ctx.covered { SW_HIDE } else { SW_SHOWNOACTIVATE });
        }
        CTRL.with(|c| {
            if let Some(ctrl) = c.borrow().as_ref() {
                let _ = ctrl.SetIsVisible(visible);
            }
        });

    }
}

/// Dipanggil Windows tiap ada perubahan jendela; cek sebenarnya ditunda 150 ms (debounce) lewat timer.
unsafe extern "system" fn on_event(
    _hook: HWINEVENTHOOK,
    _event: u32,
    hwnd: HWND,
    id_object: i32,
    id_child: i32,
    _thread: u32,
    _time: u32,
) {
    if id_object == OBJID_WINDOW.0 && id_child == 0 && !hwnd.is_invalid() {
        #[cfg(feature = "taskbar")]
        if _event == EVENT_OBJECT_SHOW && dock_is_primary() {
            taskbar::hide_reopened_taskbar(hwnd);
        }
        let m = MAIN_HWND.load(Ordering::Relaxed);
        if m != 0 {
            let _ = SetTimer(HWND(m as *mut core::ffi::c_void), TIMER_COVER, 150, None);
        }
    }
}

// ---------------------------------------------------------------------------
// Alarm (bunyi + notifikasi), tetap jalan walau halaman widget sedang diredam
// ---------------------------------------------------------------------------

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

fn put_wide<const N: usize>(dst: &mut [u16; N], s: &str) {
    for (i, c) in s.encode_utf16().take(N - 1).enumerate() {
        dst[i] = c;
    }
}

/// Kode MessageBeep: 1 info, 2 peringatan, 3 kesalahan, 4 tanya, selain itu bunyi standar.
fn beep_code(kind: u32) -> u32 {
    match kind {
        1 => 0x40,
        2 => 0x30,
        3 => 0x10,
        4 => 0x20,
        _ => 0,
    }
}

/// Format pesan dari halaman: "alarm|clear" atau
/// "alarm|<epoch_ms>|<bunyi 0..5>|<notifikasi 0/1>|<ulang>|<judul>|<teks>".
fn set_alarm(rest: &str) {
    let mut g = ALARM.lock().unwrap_or_else(|e| e.into_inner());
    if rest == "clear" {
        *g = None;
        return;
    }
    let mut it = rest.splitn(6, '|');
    let when = it.next().and_then(|v| v.trim().parse::<f64>().ok());
    let sound = it.next().and_then(|v| v.trim().parse::<u32>().ok()).unwrap_or(0);
    let notify = it.next() == Some("1");
    let repeat = it.next().and_then(|v| v.trim().parse::<u32>().ok()).unwrap_or(3).clamp(1, 10);
    let title = it.next().unwrap_or("Featherpaper").to_string();
    let text = it.next().unwrap_or("").to_string();
    if let Some(w) = when {
        *g = Some(Alarm { when_ms: w as u64, sound, notify, repeat, title, text });
    }
}

unsafe fn tray_data(hwnd: HWND) -> NOTIFYICONDATAW {
    let hinst: HINSTANCE = GetModuleHandleW(PCWSTR::null()).unwrap_or_default().into();
    let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
    nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd = hwnd;
    nid.uID = 77;
    nid.hIcon = LoadIconW(hinst, PCWSTR(1usize as *const u16)).unwrap_or_default();
    if nid.hIcon.is_invalid() {
        nid.hIcon = LoadIconW(HINSTANCE::default(), IDI_APPLICATION).unwrap_or_default();
    }
    nid
}

/// Notifikasi lewat balon ikon tray (Windows 10/11 menampilkannya sebagai toast dan menyimpannya di pusat notifikasi).
/// Di game fullscreen exclusive toast bisa tidak muncul; pesannya tetap menunggu di pusat notifikasi.
unsafe fn show_balloon(hwnd: HWND, title: &str, text: &str) {
    let mut nid = tray_data(hwnd);
    nid.uFlags = NIF_ICON | NIF_TIP | NIF_INFO;
    put_wide(&mut nid.szTip, "Featherpaper");
    put_wide(&mut nid.szInfoTitle, title);
    put_wide(&mut nid.szInfo, text);
    nid.dwInfoFlags = NIIF_INFO;
    let op = if ICON_ADDED.load(Ordering::Relaxed) { NIM_MODIFY } else { NIM_ADD };
    if Shell_NotifyIconW(op, &nid).as_bool() {
        ICON_ADDED.store(true, Ordering::Relaxed);
    }
    // Ikon sementara dihapus lagi setelah 15 detik supaya tray tidak kotor.
    let _ = SetTimer(hwnd, TIMER_TRAY, 15000, None);
}

unsafe fn remove_balloon_icon(hwnd: HWND) {
    if ICON_ADDED.swap(false, Ordering::Relaxed) {
        let mut nid = tray_data(hwnd);
        nid.uFlags = NIF_ICON;
        let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
    }
}

unsafe fn fire_alarm(hwnd: HWND, a: &Alarm) {
    if a.sound > 0 {
        let code = beep_code(a.sound);
        BEEP_CODE.store(code, Ordering::Relaxed);
        let _ = MessageBeep(code);
        let left = a.repeat.saturating_sub(1);
        BEEPS_LEFT.store(left, Ordering::Relaxed);
        if left > 0 {
            let _ = SetTimer(hwnd, TIMER_BEEP, 800, None);
        }
    }
    if a.notify {
        show_balloon(hwnd, &a.title, &a.text);
    }
}

unsafe fn check_alarm(hwnd: HWND) {
    let due = {
        let mut g = ALARM.lock().unwrap_or_else(|e| e.into_inner());
        let is_due = g.as_ref().map_or(false, |a| now_ms() >= a.when_ms);
        if is_due {
            g.take()
        } else {
            None
        }
    };
    if let Some(a) = due {
        fire_alarm(hwnd, &a);
    }
}

// ---------------------------------------------------------------------------
// Jembatan halaman <-> host (lihat bridge.rs). Halaman mengirim "b|<json>", host membalas
// lewat PostWebMessageAsString dengan {"id":..,"ok":true,"data":..} atau {"id":..,"ok":false,"error":".."}.
// ---------------------------------------------------------------------------

/// Jalur berkas yang diseret ke halaman (halaman memakai postMessageWithAdditionalObjects).
unsafe fn dropped_paths(args: &ICoreWebView2WebMessageReceivedEventArgs) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let Ok(args2) = args.cast::<ICoreWebView2WebMessageReceivedEventArgs2>() else {
        return out;
    };
    let Ok(col) = args2.AdditionalObjects() else {
        return out;
    };
    let mut n: u32 = 0;
    if col.Count(&mut n).is_err() {
        return out;
    }
    for i in 0..n {
        if let Ok(obj) = col.GetValueAtIndex(i) {
            if let Ok(file) = obj.cast::<ICoreWebView2File>() {
                let mut p = PWSTR::null();
                if file.Path(&mut p).is_ok() {
                    out.push(take_pwstr(p));
                }
            }
        }
    }
    out
}

/// Ubah ukuran jendela widget (dalam piksel 96-DPI), posisi kiri-atas tetap.
/// Ubah ukuran jendela widget (piksel 96-DPI) dan, kalau diminta, tempatkan di area kerja monitor:
/// mode 1 = tengah bawah (di atas taskbar, jarak `margin`), mode 2 = tengah layar, 0 = posisi kiri-atas tetap.
unsafe fn place_window(hwnd: HWND, w: i32, h: i32, mode: i32, margin: i32) -> Result<(), String> {
    let scale = GetDpiForWindow(hwnd).max(96) as f32 / 96.0;
    let pw = (w.clamp(60, 3000) as f32 * scale) as i32;
    let ph = (h.clamp(if is_dock(){8}else{30}, 1600) as f32 * scale) as i32;
    let mut r = RECT::default();
    GetWindowRect(hwnd, &mut r).map_err(|e| e.to_string())?;
    let old_saved = SAVED_POS.lock().ok().and_then(|g| *g);
    let old_exp = EXP_POS.lock().ok().and_then(|g| *g);
    let (mut x, mut y) = (r.left, r.top);
    if mode == 4 {
        // Mengecil: tile kembali ke posisi semula, digeser sejauh rak digeser pengguna saat terbuka.
        let (tx, ty) = tile_pos(&r);
        let had = SAVED_POS.lock().ok().map_or(false, |g| g.is_some());
        if had {
            x = tx;
            y = ty;
            let mon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
            let mut mi = MONITORINFO::default();
            mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
            if GetMonitorInfoW(mon, &mut mi).as_bool() {
                let wa = mi.rcWork;
                x = x.min(wa.right - pw).max(wa.left); // tile tidak boleh keluar dari layar
                y = y.min(wa.bottom - ph).max(wa.top);
            }
        }
        if let Ok(mut g) = SAVED_POS.lock() {
            *g = None;
        }
        if let Ok(mut g) = EXP_POS.lock() {
            *g = None;
        }
    } else if mode == 3 {
        // Membesar: tile tetap di sudut kiri-atasnya, tetapi panel digeser supaya tidak keluar dari area kerja monitor.
        if let Ok(mut g) = SAVED_POS.lock() {
            if g.is_none() {
                *g = Some((r.left, r.top));
            }
        }
        let mon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let mut mi = MONITORINFO::default();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(mon, &mut mi).as_bool() {
            let wa = mi.rcWork;
            if x + pw > wa.right {
                x = (r.right - pw).max(wa.left); // sejajarkan sisi kanan dengan tile
                if x + pw > wa.right {
                    x = wa.right - pw;
                }
            }
            if y + ph > wa.bottom {
                y = (r.bottom - ph).max(wa.top);
                if y + ph > wa.bottom {
                    y = wa.bottom - ph;
                }
            }
            x = x.max(wa.left);
            y = y.max(wa.top);
        }
        if let Ok(mut g) = EXP_POS.lock() {
            *g = Some((x, y));
        }
    } else if mode != 0 {
        let mon = if is_dock() && !PREVIEW.load(Ordering::Relaxed) {dock_monitor(hwnd)} else {MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST)};
        let mut mi = MONITORINFO::default();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(mon, &mut mi).as_bool() {
            let wa = if mode == 1 && DOCK_FULL.load(Ordering::Relaxed) { mi.rcMonitor } else { mi.rcWork };
            x = wa.left + ((wa.right - wa.left) - pw) / 2;
            y = if mode == 1 {
                wa.bottom - ph - (margin.max(0) as f32 * scale) as i32
            } else {
                wa.top + ((wa.bottom - wa.top) - ph) / 2
            };
        }
    }
    if (r.left,r.top,r.right-r.left,r.bottom-r.top) != (x,y,pw,ph) {
        if let Err(e) = SetWindowPos(hwnd, HWND::default(), x, y, pw, ph, SWP_NOZORDER | SWP_NOACTIVATE) {
            if let Ok(mut g) = SAVED_POS.lock() { *g = old_saved; }
            if let Ok(mut g) = EXP_POS.lock() { *g = old_exp; }
            return Err(e.to_string());
        }
    }
    Ok(())
}

/// Only the built-in dock may resize its native popup frame or change the shell.
fn dock_index() -> Option<usize> {
    let name = NAME.get()?;
    if name == "dock" { Some(0) } else { name.strip_prefix("dock~monitor-")?.parse::<usize>().ok().filter(|i| *i>0) }
}
fn is_dock() -> bool { dock_index().is_some() }
fn dock_is_primary() -> bool { dock_index()==Some(0) }
unsafe extern "system" fn dock_monitor_cb(_mon: HMONITOR, _dc: HDC, rc: *mut RECT, lp: LPARAM) -> BOOL {
    (&mut *(lp.0 as *mut Vec<RECT>)).push(*rc);
    TRUE
}
unsafe fn dock_monitors() -> Vec<RECT> {
    let mut mons=Vec::<RECT>::new();
    let _=EnumDisplayMonitors(HDC::default(),None,Some(dock_monitor_cb),LPARAM(&mut mons as *mut _ as isize));
    mons.sort_by_key(|r| (if r.left==0 && r.top==0 {0} else {1},r.left,r.top));
    mons
}
unsafe fn dock_monitor(hwnd: HWND) -> HMONITOR {
    if let Some(r)=dock_index().and_then(|i| dock_monitors().get(i).copied()) {
        return MonitorFromPoint(POINT{x:r.left+(r.right-r.left)/2,y:r.top+(r.bottom-r.top)/2},MONITOR_DEFAULTTONEAREST);
    }
    MonitorFromWindow(hwnd,MONITOR_DEFAULTTONEAREST)
}
fn dock_instance_name(i:usize)->String { if i==0 {"dock".into()} else {format!("dock~monitor-{i}")} }
unsafe fn dock_window(i:usize)->Option<HWND> {
    FindWindowW(w!("FeatherpaperWidget"),&HSTRING::from(format!("FeatherpaperWidget-{}",dock_instance_name(i)))).ok()
}
/// A successful native dockframe call proves initialization, regardless of
/// compact height, DPI, or the auto-hide strip. Windows removes properties
/// when the HWND is destroyed, so a crashed dock cannot remain marked ready.
unsafe fn dock_all_ready() -> bool {
    let mons=dock_monitors();
    !mons.is_empty() && mons.iter().enumerate().all(|(i,r)| {
        let Some(hwnd)=dock_window(i) else {return false;};
        let mut wr=RECT::default();
        let target=MonitorFromPoint(POINT{x:r.left+(r.right-r.left)/2,y:r.top+(r.bottom-r.top)/2},MONITOR_DEFAULTTONEAREST);
        !GetPropW(hwnd, w!("FeatherpaperDockFrameReady")).0.is_null()
            && GetWindowRect(hwnd,&mut wr).is_ok() && wr.bottom>wr.top && wr.right>wr.left
            && MonitorFromWindow(hwnd,MONITOR_DEFAULTTONEAREST)==target
    })
}
fn post_widget_event(event: &str) -> bool {
    let message = HSTRING::from(serde_json::json!({"event":event}).to_string());
    CTRL.with(|c| {
        let webview = c.borrow().as_ref().and_then(|ctrl| unsafe { ctrl.CoreWebView2() }.ok());
        webview.is_some_and(|wv| unsafe { wv.PostWebMessageAsString(&message) }.is_ok())
    })
}
/// The main dock supervises one sibling process per additional monitor; siblings never own Explorer's saved state.
unsafe fn dock_monitor_tick(hwnd:HWND) {
    let Some(i)=dock_index() else{return;};
    let mons=dock_monitors();
    if i>0 && (dock_window(0).is_none() || i>=mons.len()) {
        #[cfg(feature="taskbar")]
        if dock_window(0).is_none() {taskbar::restore_taskbar();}
        let _=PostMessageW(hwnd,WM_CLOSE,WPARAM(0),LPARAM(0));return;
    }
    if i==0 {
        if let Ok(mut children)=DOCK_CHILDREN.lock() {
            children.retain_mut(|(index,child)| {
                if *index>=mons.len() {if let Some(w)=dock_window(*index){let _=PostMessageW(w,WM_CLOSE,WPARAM(0),LPARAM(0));}return false;}
                matches!(child.try_wait(),Ok(None))
            });
            for n in 1..mons.len() {
                if dock_window(n).is_some() || children.iter().any(|(index,_)| *index==n) {continue;}
                if let Ok(exe)=std::env::current_exe() {
                    if let Ok(child)=std::process::Command::new(exe).arg(dock_instance_name(n)).spawn(){children.push((n,child));}
                }
            }
        }
    }
    if let Some(r)=mons.get(i) {
        let current=(r.left,r.top,r.right,r.bottom);
        let changed=DOCK_MON_RECT.lock().map(|mut old| {let change=*old!=Some(current);*old=Some(current);change}).unwrap_or(false);
        if changed {post_widget_event("dock-monitor-changed");}
    }
}

unsafe fn dock_limits(hwnd: HWND) -> Result<serde_json::Value, String> {
    let mon = dock_monitor(hwnd);
    let mut mi = MONITORINFO::default();
    mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
    if !GetMonitorInfoW(mon, &mut mi).as_bool() { return Err("monitor tidak ditemukan".into()); }
    let scale = GetDpiForWindow(hwnd).max(96) as f32 / 96.0;
    Ok(serde_json::json!({"w": ((mi.rcMonitor.right-mi.rcMonitor.left) as f32/scale) as i32,
        "h": ((mi.rcMonitor.bottom-mi.rcMonitor.top) as f32/scale) as i32, "managerOpen": dock_manager_visible()}))
}

unsafe fn dock_manager_visible() -> bool {
    FindWindowW(w!("FeatherpaperWidget"), w!("FeatherpaperWidget-dock-manager"))
        .is_ok_and(|window| IsWindowVisible(window).as_bool())
}

unsafe fn dock_presence(hwnd: HWND) {
    let manager = dock_manager_visible();
    if DOCK_MANAGER_OPEN.swap(manager, Ordering::Relaxed) != manager {
        post_widget_event(if manager { "dock-manager-open" } else { "dock-manager-closed" });
    }
    let mut cursor = POINT::default();
    let mut window = RECT::default();
    let gap = GetCursorPos(&mut cursor).is_ok() && GetWindowRect(hwnd, &mut window).is_ok()
        && DOCK_GAP.lock().ok().and_then(|gap| *gap).is_some_and(|gap| {
            (gap.left..gap.right).contains(&(cursor.x - window.left))
                && (gap.top..gap.bottom).contains(&(cursor.y - window.top))
        });
    if DOCK_IN_GAP.swap(gap, Ordering::Relaxed) != gap {
        post_widget_event(if gap { "dock-gap-enter" } else { "dock-gap-leave" });
    }
}

unsafe fn dock_frame(hwnd: HWND, req: &serde_json::Value) -> Result<serde_json::Value, String> {
    let n = |key: &str, max: i64| req.get(key).and_then(|v| v.as_i64()).unwrap_or(0).clamp(0,max) as i32;
    let w = n("w",3000); let h = n("h",1600); let bw = n("barW",3000).min(w); let bh = n("barH",200).min(h);
    let pw = n("popW",3000).min(w); let ph = n("popH",1400).min(h-bh);
    let min_h=if req["strip"].as_bool()==Some(true) && req["liquid"].as_bool()==Some(true){8}else{30};
    if w < 60 || h < min_h || bw < 60 || bh < min_h { return Err("ukuran dock tidak valid".into()); }
    // Dock has a fixed tint-only composition policy, set at creation.
    // Never change the DWM policy during ordinary frame updates.
    place_window(hwnd,w,h,1,n("margin",60))?;
    // Alpha composition is configured at window creation; do not reset DWM on every click.
    let mut rc = RECT::default(); GetClientRect(hwnd,&mut rc).map_err(|e| e.to_string())?;
    let scale = GetDpiForWindow(hwnd).max(96) as f32 / 96.0;
    let px = |x: i32| (x as f32*scale).round() as i32;
    let left = (rc.right-px(bw))/2;
    let liquid = req.get("liquid").and_then(|v|v.as_bool()).unwrap_or(false);
    let strip = liquid && req.get("strip").and_then(|v|v.as_bool()).unwrap_or(false);
    let moving = req["moving"].as_bool().unwrap_or(false);
    let offset = n("barOffset",60);
    let bar_bottom = rc.bottom-px(offset);
    if let Ok(mut gap) = DOCK_GAP.lock() {
        *gap = (liquid && !strip && offset > 0).then_some(RECT {
            left, right: left + px(bw), top: bar_bottom, bottom: rc.bottom,
        });
    }
    // Cache the actual client-space geometry, not merely the JS request.
    // Identical shell/panel refreshes must not invalidate the entire HWND.
    let shift = req.get("popX").and_then(|v|v.as_i64()).unwrap_or(0).clamp(-1500,1500) as i32;
    let pop_radius = n("popRadius",30);
    let key = [rc.right,rc.bottom,px(bw),px(bh),px(pw),px(ph),px(shift),px(offset),px(pop_radius),liquid as i32,strip as i32,moving as i32,GetDpiForWindow(hwnd) as i32];
    if !DOCK_REGION.with(|old| old.get() == Some(key)) {
        let bar = if strip {
            CreateRectRgn((left-px(bw*17/100)).max(0),rc.bottom-px(8),(left+px(bw+bw*17/100)).min(rc.right)+1,rc.bottom+1)
        } else if liquid && moving {
            CreateRectRgn((left-px(bw*17/100)).max(0),bar_bottom-px(bh), (left+px(bw+bw*17/100)).min(rc.right)+1,rc.bottom+1)
        } else {
            let diameter = 2 * px(((bh as f32 * 0.44).round() as i32 - 4).max(1));
            CreateRoundRectRgn(left.max(0),bar_bottom-px(bh), (left+px(bw)).min(rc.right)+1,bar_bottom+1,diameter,diameter)
        };
        if bar.is_invalid() { return Err("region dock gagal".into()); }
        if pw>0 && ph>0 {
            let x = ((rc.right-px(pw))/2+px(shift)).clamp(0,(rc.right-px(pw)).max(0));
            let pop_bottom=bar_bottom-px(bh+10);
            let pop_top=(pop_bottom-px(ph)).max(0);
            let diameter = 2 * px((pop_radius - 4).max(1));
            let pop = CreateRoundRectRgn(x,pop_top,x+px(pw)+1,pop_bottom+1,diameter,diameter);
            if pop.is_invalid() { let _ = DeleteObject(bar); return Err("region panel gagal dibuat".into()); }
            let _ = CombineRgn(bar,bar,pop,RGN_OR);
            let _ = DeleteObject(pop);
        }
        if SetWindowRgn(hwnd,bar,true) == 0 { let _ = DeleteObject(bar); return Err("region dock gagal diterapkan".into()); }
        DOCK_REGION.with(|old| old.set(Some(key)));
    }
    if GetPropW(hwnd, w!("FeatherpaperDockFrameReady")).0.is_null() {
        SetPropW(hwnd, w!("FeatherpaperDockFrameReady"), HANDLE(1usize as *mut _))
            .map_err(|e| format!("Gagal menandai Dock siap: {e}"))?;
    }
    let open=pw>0 && ph>0;
    if DOCK_PANEL_OPEN.swap(open,Ordering::Relaxed)!=open {
        if open {let _=SetTimer(hwnd,TIMER_DOCK_OUTSIDE,65,None);} else {let _=KillTimer(hwnd,TIMER_DOCK_OUTSIDE);}
    }
    Ok(serde_json::json!({}))
}

/// Menu klik kanan native di dekat kursor. Hasil: {"id": nomor item yang dipilih, 0 = batal}.
unsafe fn show_menu(hwnd: HWND, req: &serde_json::Value) -> serde_json::Value {
    let Ok(menu) = CreatePopupMenu() else {
        return serde_json::json!({ "id": 0 });
    };
    if let Some(items) = req.get("items").and_then(|v| v.as_array()) {
        for it in items {
            if it.get("sep").and_then(|v| v.as_bool()).unwrap_or(false) {
                let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
                continue;
            }
            let id = it.get("id").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
            let label = it.get("label").and_then(|v| v.as_str()).unwrap_or("");
            if id > 0 {
                let _ = AppendMenuW(menu, MF_STRING, id, &HSTRING::from(label));
            }
        }
    }
    let mut pt = POINT::default();
    let _ = GetCursorPos(&mut pt);
    let _ = SetForegroundWindow(hwnd); // supaya menu tertutup saat klik di luar
    let cmd = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY | TPM_BOTTOMALIGN, pt.x, pt.y, 0, hwnd, None);
    let _ = DestroyMenu(menu);
    serde_json::json!({ "id": cmd.0 })
}

#[cfg(feature = "taskbar")]
unsafe fn taskbar_op(hwnd: HWND, req: &serde_json::Value) -> Result<serde_json::Value, String> {
    taskbar::call(hwnd, req)
}
#[cfg(not(feature = "taskbar"))]
unsafe fn taskbar_op(_hwnd: HWND, _req: &serde_json::Value) -> Result<serde_json::Value, String> {
    Err("fitur taskbar tidak ikut terbuild".to_string())
}

unsafe fn handle_bridge(hwnd: HWND, sender: Option<&ICoreWebView2>, args: &ICoreWebView2WebMessageReceivedEventArgs, js: &str) {
    let req: serde_json::Value = match serde_json::from_str(js) {
        Ok(v) => v,
        Err(_) => return,
    };
    let id = req.get("id").cloned().unwrap_or(serde_json::Value::Null);
    let op = req.get("op").and_then(|v| v.as_str()).unwrap_or("").to_string();
    #[cfg(feature = "taskbar")]
    if op == "system" && is_dock() && bridge::ALLOW_LAUNCH.load(Ordering::Relaxed) {
        let cmd=req.get("cmd").and_then(|v|v.as_str()).unwrap_or("");
        if matches!(cmd,"tray_radios"|"tray_radio_set"|"notification_list"|"notification_clear"|"tray_list"|"tray_prepare"|"audio_list"|"audio_select"|"volume_set"|"wifi_scan"|"wifi_connect"|"wifi_disconnect"|"bluetooth_list"|"brightness_get"|"brightness_set") {
            if SYSTEM_BUSY.swap(true,Ordering::AcqRel) {
                if let Some(wv)=sender {let reply=serde_json::json!({"id":id,"ok":false,"error":"Kontrol sistem sedang bekerja. Coba lagi."});let _=wv.PostWebMessageAsString(&HSTRING::from(reply.to_string()));}
                return;
            }
            let raw=hwnd.0 as isize;
            std::thread::spawn(move || {
                use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};
                let apartment = unsafe {CoInitializeEx(None, COINIT_MULTITHREADED)}.is_ok();
                let reply=match taskbar::system_action(&req) {Ok(v)=>serde_json::json!({"id":id,"ok":true,"data":v}),Err(e)=>serde_json::json!({"id":id,"ok":false,"error":e})};
                if apartment {unsafe {CoUninitialize()};}
                if let Ok(mut slot)=SYSTEM_REPLY.lock(){*slot=Some(reply);}
                unsafe { let _=PostMessageW(HWND(raw as *mut core::ffi::c_void),WM_APP+0x32,WPARAM(0),LPARAM(0)); }
            });
            return;
        }
    }
    let result: Result<serde_json::Value, String> = if op == "resize" {
        let w = req.get("w").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
        let h = req.get("h").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
        let mode = match req.get("place").and_then(|v| v.as_str()).unwrap_or("") {
            "bottom-center" => 1,
            "center" => 2,
            "expand" => 3,
            "collapse" => 4,
            _ => 0,
        };
        let margin = req.get("margin").and_then(|v| v.as_i64()).unwrap_or(14) as i32;
        let glass_resize = !is_dock() && BLUR_ALLOWED.load(Ordering::Relaxed) && ROUND_R.load(Ordering::Relaxed) > 0;
        if glass_resize { backdrop::pause(hwnd); }
        let resized = place_window(hwnd, w, h, mode, margin);
        if glass_resize {
            apply_round_region(hwnd);
            refresh_widget_backdrop(hwnd);
            backdrop::resume(hwnd);
        }
        resized.map(|_| {
            if NAME.get().is_some_and(|name| name.split('~').next() == Some("rak-mini")) {
                if mode == 3 {
                    // Ignore the mouse button that initiated opening. Only a NEW
                    // outside press can close the expanded rack.
                    MINI_OUTSIDE_DOWN.store(GetAsyncKeyState(1)<0 || GetAsyncKeyState(2)<0, Ordering::Relaxed);
                    let _ = SetTimer(hwnd,TIMER_MINI_OUTSIDE,50,None);
                } else if mode == 4 { let _ = KillTimer(hwnd,TIMER_MINI_OUTSIDE); }
            }
            serde_json::json!({})
        })
    } else if matches!(op.as_str(), "docklimits" | "dockframe") && is_dock() && bridge::ALLOW_LAUNCH.load(Ordering::Relaxed) {
        if op == "docklimits" { dock_limits(hwnd) } else { dock_frame(hwnd,&req) }
    } else if op == "blur" {
        // {"on": true/false}: hanya berlaku kalau blur memang diizinkan untuk widget ini.
        let on = req.get("on").and_then(|v| v.as_bool()).unwrap_or(true);
        if BLUR_ALLOWED.load(Ordering::Relaxed) && !is_dock() {
            WIDGET_BLUR.store(on,Ordering::Relaxed);
            refresh_widget_backdrop(hwnd);
        }
        Ok(serde_json::json!({}))
    } else if op == "menu" && bridge::ALLOW_LAUNCH.load(Ordering::Relaxed) {
        Ok(show_menu(hwnd, &req))
    } else if matches!(op.as_str(), "winlist" | "winact" | "winclose" | "winpreview" | "startmenu" | "taskbar" | "reserve" | "system") {
        // Dock sebagai pengganti taskbar (app terbuka, sembunyikan taskbar asli, AppBar). Butuh izin launch.
        if is_dock() && bridge::ALLOW_LAUNCH.load(Ordering::Relaxed) {
            taskbar_op(hwnd, &req)
        } else {
            Err("izin launch diperlukan".to_string())
        }
    } else if op == "dropOpen" {
        #[cfg(feature = "taskbar")]
        if is_dock() && bridge::ALLOW_LAUNCH.load(Ordering::Relaxed) {
            taskbar::open_drop(&req, &dropped_paths(args))
        } else {
            Err("Dock tidak dapat membuka file untuk aplikasi ini".into())
        }
        #[cfg(not(feature = "taskbar"))]
        Err("Fitur drag ke aplikasi tidak ikut terbuild".into())
    } else if op == "drop" || op == "dropPaths" {
        let dropped = dropped_paths(args);
        bridge::call(&req, &dropped)
    } else {
        bridge::call(&req, &[])
    };
    let reply = match result {
        Ok(v) => serde_json::json!({ "id": id, "ok": true, "data": v }),
        Err(e) => serde_json::json!({ "id": id, "ok": false, "error": e }),
    };
    if let Some(wv) = sender {
        let _ = wv.PostWebMessageAsString(&HSTRING::from(reply.to_string()));
    }
}

// ---------------------------------------------------------------------------
// Mode pratinjau: potret halaman widget ke PNG tiap 500 ms selama UI masih "hidup"
// (UI memperbarui berkas `alive` di folder yang sama; kalau berhenti, proses ini keluar sendiri).
// ---------------------------------------------------------------------------

fn preview_alive() -> bool {
    let Some(out) = PREVIEW_OUT.get() else { return true };
    let alive = out.parent().map(|d| d.join("alive")).unwrap_or_default();
    match std::fs::metadata(&alive).and_then(|m| m.modified()) {
        Ok(t) => t.elapsed().map_or(true, |e| e.as_secs() < 8),
        Err(_) => false,
    }
}

unsafe fn read_stream(stream: &IStream) -> Option<Vec<u8>> {
    let mut stat = STATSTG::default();
    stream.Stat(&mut stat, STATFLAG_NONAME).ok()?;
    let len = stat.cbSize as usize;
    if len == 0 || len > 32 * 1024 * 1024 {
        return None;
    }
    stream.Seek(0, STREAM_SEEK_SET, None).ok()?;
    let mut buf = vec![0u8; len];
    let mut read: u32 = 0;
    let hr = stream.Read(buf.as_mut_ptr() as *mut core::ffi::c_void, len as u32, Some(&mut read));
    if hr.is_err() {
        return None;
    }
    buf.truncate(read as usize);
    Some(buf)
}

unsafe fn capture_preview() {
    if CAPTURING.swap(true, Ordering::Relaxed) {
        return; // pemotretan sebelumnya belum selesai
    }
    if let Some(out) = PREVIEW_OUT.get() {
        let webview = CTRL.with(|c| c.borrow().as_ref().and_then(|ctrl| ctrl.CoreWebView2().ok()));
        if let Some(wv) = webview {
            // Aliran memori kosong sebagai tujuan hasil potret (SHCreateMemStream ada di Win32::UI::Shell).
            if let Some(stream) = SHCreateMemStream(None) {
                let target = stream.clone();
                let done = CapturePreviewCompletedHandler::wait_for_async_operation(
                    Box::new(move |handler| {
                        wv.CapturePreview(COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG, &target, &handler)
                            .map_err(webview2_com::Error::WindowsError)
                    }),
                    Box::new(|error_code| error_code),
                );
                if done.is_ok() {
                    if let Some(bytes) = read_stream(&stream) {
                        // Tulis ke berkas sementara lalu ganti nama supaya UI tidak pernah membaca berkas setengah jadi.
                        let tmp = out.with_extension("tmp");
                        if std::fs::write(&tmp, &bytes).is_ok() {
                            let _ = std::fs::rename(&tmp, out);
                        }
                    }
                }
            }
        }
    }
    CAPTURING.store(false, Ordering::Relaxed);
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        #[cfg(feature = "taskbar")]
        taskbar::SHOW_DOCK_START => {
            if is_dock() && DOCK_FULL.load(Ordering::Relaxed) {
                let mut point = POINT::default();
                let target = if wparam.0 == 0 && GetCursorPos(&mut point).is_ok() {
                    dock_monitors().iter().position(|r| {
                        (r.left..r.right).contains(&point.x) && (r.top..r.bottom).contains(&point.y)
                    }).and_then(|index| dock_window(index)).unwrap_or(hwnd)
                } else {
                    hwnd
                };
                if target == hwnd {
                    let _ = SetForegroundWindow(hwnd);
                    post_widget_event("feather-start");
                } else {
                    let _ = PostMessageW(target, taskbar::SHOW_DOCK_START, WPARAM(1), LPARAM(0));
                }
            }
            LRESULT(0)
        }
        #[cfg(feature = "taskbar")]
        m if m == WM_APP + 0x31 => { if wparam.0 == 1 { taskbar::refresh_reserve(hwnd); } LRESULT(0) }
        #[cfg(feature = "taskbar")]
        m if m == WM_APP+0x32 => {
            let reply=SYSTEM_REPLY.lock().ok().and_then(|mut slot|slot.take());
            SYSTEM_BUSY.store(false,Ordering::Release);
            if let Some(reply)=reply {CTRL.with(|c| {if let Some(wv)=c.borrow().as_ref().and_then(|ctrl|ctrl.CoreWebView2().ok()) {let _=wv.PostWebMessageAsString(&HSTRING::from(reply.to_string()));}});}
            LRESULT(0)
        }
        WM_SIZE => {
            CTRL.with(|c| {
                if let Some(ctrl) = c.borrow().as_ref() {
                    let mut r = RECT::default();
                    let _ = GetClientRect(hwnd, &mut r);
                    let _ = ctrl.SetBounds(r);
                }
            });
            apply_round_region(hwnd);
            if !is_dock() && ROUND_R.load(Ordering::Relaxed) > 0 {
                refresh_widget_backdrop(hwnd);
            }
            LRESULT(0)
        }

        // Mode wallpaper: ikuti jendela wall milik engine (tutup kalau engine sudah hilang, samakan ukuran,
        // dan matikan render saat wall disembunyikan engine karena tertutup jendela lain).
        WM_TIMER => {
            match wparam.0 {
                TIMER_WALL => {
                    let p = PARENT.load(Ordering::Relaxed);
                    if p != 0 {
                        let parent = HWND(p as *mut core::ffi::c_void);
                        if !IsWindow(parent).as_bool() {
                            let _ = DestroyWindow(hwnd);
                            return LRESULT(0);
                        }
                        let mut pr = RECT::default();
                        let mut mr = RECT::default();
                        if GetClientRect(parent, &mut pr).is_ok() && GetClientRect(hwnd, &mut mr).is_ok() {
                            if pr.right != mr.right || pr.bottom != mr.bottom {
                                let _ = MoveWindow(hwnd, 0, 0, pr.right, pr.bottom, true);
                            }
                        }
                        let visible = IsWindowVisible(parent).as_bool();
                        CTRL.with(|c| {
                            if let Some(ctrl) = c.borrow().as_ref() {
                                let _ = ctrl.SetIsVisible(visible);
                            }
                        });
                    }
                }
                TIMER_COVER => {
                    let _ = KillTimer(hwnd, TIMER_COVER);
                    update_cover(hwnd);
                }
                TIMER_MINI_OUTSIDE => {
                    let pressed = GetAsyncKeyState(1)<0 || GetAsyncKeyState(2)<0;
                    let previous = MINI_OUTSIDE_DOWN.swap(pressed, Ordering::Relaxed);
                    if pressed && !previous {
                        let mut pt=POINT::default();
                        if GetCursorPos(&mut pt).is_ok() {
                            let hit=WindowFromPoint(pt);
                            if hit!=hwnd && GetAncestor(hit,GA_ROOT)!=hwnd { post_widget_event("mini-outside"); }
                        }
                    }
                }
                TIMER_DOCK_OUTSIDE => {
                    if is_dock() && DOCK_PANEL_OPEN.load(Ordering::Relaxed) && (GetAsyncKeyState(1)<0 || GetAsyncKeyState(2)<0) {
                        let mut pt=POINT::default();
                        if GetCursorPos(&mut pt).is_ok() {
                            let hit=WindowFromPoint(pt);
                            if hit!=hwnd && GetAncestor(hit,GA_ROOT)!=hwnd {post_widget_event("dock-outside");}
                        }
                    }
                }
                TIMER_TICK => {
                    check_alarm(hwnd);
                    if is_dock() {dock_monitor_tick(hwnd);}
                    #[cfg(feature = "taskbar")]
                    if is_dock() { taskbar::tick(hwnd); }
                    // Cadangan kalau ada event yang terlewat: cek ulang tiap 5 detik.
                    if TICKS.fetch_add(1, Ordering::Relaxed) % 5 == 4 {
                        update_cover(hwnd);
                    }
                }
                TIMER_BEEP => {
                    let left = BEEPS_LEFT.load(Ordering::Relaxed);
                    if left > 0 {
                        let _ = MessageBeep(BEEP_CODE.load(Ordering::Relaxed));
                        BEEPS_LEFT.store(left - 1, Ordering::Relaxed);
                    }
                    if left <= 1 {
                        let _ = KillTimer(hwnd, TIMER_BEEP);
                    }
                }
                TIMER_TRAY => {
                    let _ = KillTimer(hwnd, TIMER_TRAY);
                    remove_balloon_icon(hwnd);
                }
                TIMER_WIDGET_CLOSE => {
                    let _ = KillTimer(hwnd, TIMER_WIDGET_CLOSE);
                    let _ = DestroyWindow(hwnd);
                }
                TIMER_DOCK_PRESENCE => { dock_presence(hwnd); }
                TIMER_PREVIEW => {
                    if !preview_alive() {
                        let _ = PostMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
                    } else if PREVIEW_TICKS.fetch_add(1, Ordering::Relaxed) >= 3 {
                        // 3 tik pertama (sekitar 1,5 detik) dilewati supaya halaman sempat termuat.
                        capture_preview();
                    }
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_ENTERSIZEMOVE => {
            if !is_dock() && ROUND_R.load(Ordering::Relaxed) > 0 { backdrop::pause(hwnd); }
            LRESULT(0)
        }
        WM_EXITSIZEMOVE => {
            if !is_dock() && ROUND_R.load(Ordering::Relaxed) > 0 {
                apply_round_region(hwnd);
                refresh_widget_backdrop(hwnd);
                backdrop::resume(hwnd);
            }
            save_pos(hwnd);
            LRESULT(0)
        }
        WM_CLOSE => {
            let animated = !PREVIEW.load(Ordering::Relaxed)
                && (is_dock() || NAME.get().is_some_and(|name| matches!(name.split('~').next(), Some("rak" | "rak-mini"))));
            if animated && wparam.0 == 0 {
                if WIDGET_CLOSING.swap(true, Ordering::Relaxed) {
                    return LRESULT(0);
                }
                if post_widget_event("widget-close") && SetTimer(hwnd, TIMER_WIDGET_CLOSE, 1750, None) != 0 {
                    return LRESULT(0);
                }
            }
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        WM_DESTROY => {
            backdrop::close();
            if PARENT.load(Ordering::Relaxed) == 0 && !PREVIEW.load(Ordering::Relaxed) {
                if dock_is_primary() {for i in 1..dock_monitors().len() {if let Some(w)=dock_window(i){let _=PostMessageW(w,WM_CLOSE,WPARAM(0),LPARAM(0));}}}
                save_pos(hwnd);
                remove_balloon_icon(hwnd);
                #[cfg(feature = "taskbar")]
                taskbar::cleanup(hwnd); // lepas AppBar dan kembalikan taskbar Windows asli
            }
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

/// Isi atribut content dari <meta name="key" content="...">; None kalau tidak ada.
fn meta_content(html: &str, key: &str) -> Option<String> {
    let pat = format!("name=\"{key}\"");
    let at = html.find(&pat)?;
    let start = html[..at].rfind("<meta").unwrap_or(0);
    let end = html[at..].find('>').map(|e| at + e)?;
    let tag = &html[start..end];
    let c = tag.find("content=\"")? + "content=\"".len();
    let rest = &tag[c..];
    let q = rest.find('"')?;
    Some(rest[..q].to_string())
}

/// Ukuran dari <meta name="fp-size" content="320x400"> (piksel 96-DPI), dibatasi 120..1400.
fn parse_size(t: &str) -> Option<(i32, i32)> {
    let (w, h) = t.trim().split_once(['x', 'X'])?;
    let w: i32 = w.trim().parse().ok()?;
    let h: i32 = h.trim().parse().ok()?;
    Some((w.clamp(120, 1400), h.clamp(120, 1400)))
}

/// Ukuran dasar (dalam piksel 96-DPI) dan posisi awal tiap widget.
fn defaults(name: &str) -> (i32, i32, i32, i32) {
    // (lebar, tinggi, offset kiri dari tepi kanan layar, y)
    match name {
        "notes" => (340, 380, 760, 60),
        "pomodoro" => (320, 400, 1880, 60),
        _ => (340, 480, 380, 60), // todo
    }
}

/// "rak~2" -> ("rak", "2"). Id salinan hanya boleh huruf, angka, '-' dan '_' (selain itu dianggap tanpa salinan).
fn split_name(name: &str) -> (String, String) {
    match name.split_once('~') {
        Some((b, i)) if !i.is_empty() && i.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') => {
            (b.to_string(), i.to_string())
        }
        Some((b, _)) => (b.to_string(), String::new()),
        None => (name.to_string(), String::new()),
    }
}

/// Tanda "ditutup pengguna": UI membacanya untuk mematikan saklar widget ini di tab Widget.
fn write_closed_marker() {
    let name = if is_dock() {"dock"} else {NAME.get().map(|s| s.as_str()).unwrap_or("widget")};
    let dir = data_root().join("run");
    if std::fs::create_dir_all(&dir).is_ok() {
        let _ = std::fs::write(dir.join(format!("{name}.closed")), "1");
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    // Darurat: `featherpaper-widget.exe --restore-taskbar` mengembalikan taskbar Windows yang disembunyikan Dock.
    if args.get(1).map(|a| a.as_str()) == Some("--restore-taskbar") {
        #[cfg(feature = "taskbar")]
        unsafe {
            taskbar::restore_taskbar();
        }
        return Ok(());
    }
    // Mode pratinjau: `featherpaper-widget.exe --preview <nama> <berkas.png>`. Urutan ini disengaja: versi lama program
    // ini membaca "--preview" sebagai nama widget, tidak menemukannya, lalu keluar tanpa membuka jendela apa pun.
    let preview_mode = args.get(1).map(|s| s.as_str()) == Some("--preview");
    let name = if preview_mode {
        args.get(2).cloned().unwrap_or_default()
    } else {
        args.get(1).cloned().unwrap_or_else(|| "todo".into())
    };
    let _ = NAME.set(name.clone());
    let wallpaper_mode = name == "wallpaper";
    let preview_out: Option<PathBuf> = if preview_mode && !wallpaper_mode { args.get(3).map(PathBuf::from) } else { None };
    // Nama bisa berupa salinan: "<dasar>~<id>" (misalnya rak~2). Berkas dan meta diambil dari <dasar>.
    let (base_name, inst) = split_name(&name);
    let preview = preview_out.is_some();
    if let Some(out) = &preview_out {
        let _ = PREVIEW_OUT.set(out.clone());
        PREVIEW.store(true, Ordering::Relaxed);
    }

    let exe_dir = std::env::current_exe()?.parent().map(|p| p.to_path_buf()).unwrap_or_default();
    let (html, parent_raw): (PathBuf, isize) = if wallpaper_mode {
        let h = PathBuf::from(std::env::args().nth(2).ok_or("argumen wallpaper: <file.html> <hwnd>")?);
        let p: isize = std::env::args().nth(3).ok_or("hwnd induk tidak diberikan")?.parse()?;
        (h, p)
    } else {
        if name.is_empty() || name.contains('/') || name.contains('\\') || name.contains("..") {
            return Err("nama widget tidak valid".into());
        }
        // Cari: widget bawaan (widgets\<nama>.html di samping exe), lalu widget pengguna
        // (%APPDATA%\Featherpaper\widgets\user\<nama>.html atau <nama>\index.html).
        let user_dir = data_root().join("user");
        let candidates = [
            exe_dir.join("widgets").join(format!("{base_name}.html")),
            user_dir.join(format!("{base_name}.html")),
            user_dir.join(&base_name).join("index.html"),
        ];
        let found = candidates.iter().find(|c| c.exists()).cloned();
        (found.unwrap_or_else(|| candidates[0].clone()), 0)
    };
    if !html.exists() {
        return Err(format!("file HTML tidak ditemukan: {}", html.display()).into());
    }
    let file_url = format!(
        "file:///{}",
        html.to_string_lossy().replace('\\', "/").replace(' ', "%20")
    );
    // Widget kaca: halaman menandai diri dengan <meta name="fp-glass" content="1">.
    let html_text = std::fs::read_to_string(&html).unwrap_or_default();
    let glass = !wallpaper_mode && html_text.contains("name=\"fp-glass\"");
    let meta_size = meta_content(&html_text, "fp-size").and_then(|t| parse_size(&t));
    // Izin dan penempatan dari <meta>: fp-perm="launch", fp-topmost="1", fp-anchor="bottom-center|center", fp-margin.
    let perm_launch = !preview
        && meta_content(&html_text, "fp-perm").map_or(false, |t| t.split(',').any(|x| x.trim() == "launch"));
    bridge::ALLOW_LAUNCH.store(perm_launch, Ordering::Relaxed);
    let topmost = !preview && !wallpaper_mode && meta_content(&html_text, "fp-topmost").as_deref() == Some("1");
    TOPMOST.store(topmost, Ordering::Relaxed);
    let anchor_mode = if preview {
        0
    } else {
        match meta_content(&html_text, "fp-anchor").as_deref() {
            Some("bottom-center") => 1,
            Some("center") => 2,
            _ => 0,
        }
    };
    let anchor_margin: i32 = meta_content(&html_text, "fp-margin").and_then(|t| t.trim().parse().ok()).unwrap_or(14);
    let liquid_surface = base_name == "dock" || meta_content(&html_text, "fp-surface").as_deref() == Some("liquid");
    // Windows 10 accent blur can extend beyond SetWindowRgn. Prefer a true
    // transparent tint there, never a fake capture or a second window.
    // Dock is tint-only on all Windows versions for stable resizing.
    let blur = glass && base_name != "dock" && windows_build() >= 22000 && blur_enabled();
    BLUR_ALLOWED.store(blur && !preview, Ordering::Relaxed);
    // Halaman kaca diberi tahu apakah blur aktif (?blur=1) supaya ia memilih tingkat tint yang pas.
    let mut query: Vec<String> = Vec::new();
    if preview {
        // Halaman tahu ia sedang dipratinjau (?preview=1): latar contoh, data contoh, tanpa menulis apa pun.
        query.push("blur=1".into());
        query.push("preview=1".into());
    } else if glass {
        query.push(format!("blur={}", if blur { 1 } else { 0 }));
    }
    if !inst.is_empty() {
        query.push(format!("inst={inst}"));
    }
    let file_url = if query.is_empty() { file_url } else { format!("{file_url}?{}", query.join("&")) };

    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;

        // Satu widget per nama (wallpaper: satu proses per monitor, tanpa pembatas).
        let _guard = if wallpaper_mode {
            None
        } else {
            let mutex_name = HSTRING::from(if preview {
                format!("Local\\FeatherpaperPreview-{name}")
            } else {
                format!("Local\\FeatherpaperWidget-{name}")
            });
            let g = CreateMutexW(None, false, &mutex_name);
            if windows::Win32::Foundation::GetLastError() == ERROR_ALREADY_EXISTS {
                return Ok(());
            }
            Some(g)
        };

        #[cfg(feature = "taskbar")]
        if name == "dock" && !preview { taskbar::restore_taskbar(); }
        let hinst: HINSTANCE = GetModuleHandleW(PCWSTR::null())?.into();
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wnd_proc),
            hInstance: hinst,
            hCursor: LoadCursorW(HINSTANCE::default(), IDC_ARROW)?,
            lpszClassName: w!("FeatherpaperWidget"),
            ..Default::default()
        };
        RegisterClassW(&wc);

        let hwnd = if wallpaper_mode {
            // Jendela anak dari jendela wall milik engine (lintas proses, sama seperti mpv --wid).
            let parent = HWND(parent_raw as *mut core::ffi::c_void);
            let mut pr = RECT::default();
            GetClientRect(parent, &mut pr)?;
            PARENT.store(parent_raw, Ordering::Relaxed);
            let h = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("FeatherpaperWidget"),
                w!("FeatherpaperWallpaperHtml"),
                WS_CHILD | WS_VISIBLE | WS_CLIPCHILDREN,
                0,
                0,
                pr.right,
                pr.bottom,
                parent,
                HMENU::default(),
                hinst,
                None,
            )?;
            SetTimer(h, TIMER_WALL, 500, None);
            h
        } else {
        // Ukuran mengikuti skala layar; posisi awal di kanan atas, posisi tersimpan dipakai kalau ada.
        let scale = GetDpiForSystem() as f32 / 96.0;
        let (mut bw, mut bh, off_x, off_y) = defaults(&base_name);
        if let Some((mw, mh)) = meta_size {
            bw = mw;
            bh = mh;
        }
        let (ww, wh) = ((bw as f32 * scale) as i32, (bh as f32 * scale) as i32);
        let sw = GetSystemMetrics(SM_CXVIRTUALSCREEN);
        let sh = GetSystemMetrics(SM_CYVIRTUALSCREEN);
        let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
        let (mut x, mut y) = load_pos().unwrap_or((
            GetSystemMetrics(SM_CXSCREEN) - (off_x as f32 * scale) as i32,
            (off_y as f32 * scale) as i32,
        ));
        // Jaga supaya tidak keluar dari desktop virtual (misalnya monitor dicabut).
        x = x.clamp(vx, (vx + sw - 80).max(vx));
        y = y.clamp(vy, (vy + sh - 80).max(vy));
        if is_dock() && !preview {
            if let Some(m)=dock_index().and_then(|i|dock_monitors().get(i).copied()) {
                x=m.left+((m.right-m.left-ww)/2).max(0);
                y=(m.bottom-wh-18).max(m.top);
            }
        }
        if preview {
            // Pratinjau: jendela di luar layar (kiri desktop virtual), tidak mengganggu pengguna.
            x = vx - ww - 400;
            y = vy;
        }

        let title = HSTRING::from(if preview {
            format!("FeatherpaperPreview-{name}")
        } else {
            format!("FeatherpaperWidget-{name}")
        });
        let hwnd = CreateWindowExW(
            if preview { WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE } else { WS_EX_TOOLWINDOW },
            w!("FeatherpaperWidget"),
            &title,
            WS_POPUP | WS_VISIBLE | WS_CLIPCHILDREN,
            x,
            y,
            ww,
            wh,
            HWND::default(),
            HMENU::default(),
            hinst,
            None,
        )?;

        // Sudut membulat (Windows 11; di Windows 10 diabaikan). 33 = DWMWA_WINDOW_CORNER_PREFERENCE, 2 = bulat.
        let pref: i32 = if base_name == "dock" { 1 } else { 2 };
        if liquid_surface {
            let no_border: u32 = 0xffff_fffe; // DWMWA_COLOR_NONE
            let _ = DwmSetWindowAttribute(hwnd, DWMWINDOWATTRIBUTE(34),
                &no_border as *const u32 as *const core::ffi::c_void,
                std::mem::size_of::<u32>() as u32);
        }
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWINDOWATTRIBUTE(33),
            &pref as *const i32 as *const core::ffi::c_void,
            std::mem::size_of::<i32>() as u32,
        );
            if anchor_mode != 0 {
                let _ = place_window(hwnd, bw, bh, anchor_mode, anchor_margin);
            }
            if topmost {
                let _ = SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            }
            if glass && !preview {
                // Standard redirected HWND: initialize alpha before attaching WebView2.
                backdrop::set(hwnd, [None, None]);
                // CSS radius: liquid 22px, legacy 20px. Dock has a dynamic union.
                // Set the shape BEFORE enabling native blur, including rak-mini.
                if base_name != "dock" {
                    ROUND_R.store(if liquid_surface { 22 } else { 20 }, Ordering::Relaxed);
                    apply_round_region(hwnd);
                    if blur && base_name != "rak-mini" {
                        WIDGET_BLUR.store(true,Ordering::Relaxed);
                        refresh_widget_backdrop(hwnd);
                    }
                }
            }
            hwnd
        };

        // --- WebView2 ---
        let data_dir = data_root().join(if preview { "webview-preview" } else { "webview-data" });
        let _ = std::fs::create_dir_all(&data_dir);
        let data_dir = HSTRING::from(data_dir.to_string_lossy().as_ref());

        let environment = {
            let (tx, rx) = mpsc::channel();
            CreateCoreWebView2EnvironmentCompletedHandler::wait_for_async_operation(
                Box::new(move |handler| {
                    let options = CoreWebView2EnvironmentOptions::default();
                    CreateCoreWebView2EnvironmentWithOptions(
                        PCWSTR::null(),
                        &data_dir,
                        &ICoreWebView2EnvironmentOptions::from(options),
                        &handler,
                    )
                    .map_err(webview2_com::Error::WindowsError)
                }),
                Box::new(move |error_code, environment| {
                    error_code?;
                    tx.send(environment.ok_or_else(|| windows::core::Error::from(E_POINTER)))
                        .expect("send over mpsc channel");
                    Ok(())
                }),
            )
            .map_err(|_| "WebView2 gagal dibuat".to_string())?;
            rx.recv().map_err(|_| "WebView2 terputus".to_string())??
        };

        let controller = {
            let (tx, rx) = mpsc::channel();
            CreateCoreWebView2ControllerCompletedHandler::wait_for_async_operation(
                Box::new(move |handler| {
                    environment
                        .CreateCoreWebView2Controller(hwnd, &handler)
                        .map_err(webview2_com::Error::WindowsError)
                }),
                Box::new(move |error_code, controller| {
                    error_code?;
                    tx.send(controller.ok_or_else(|| windows::core::Error::from(E_POINTER)))
                        .expect("send over mpsc channel");
                    Ok(())
                }),
            )
            .map_err(|_| "WebView2 gagal dibuat".to_string())?;
            rx.recv().map_err(|_| "WebView2 terputus".to_string())??
        };

        let webview = controller.CoreWebView2()?;
        let settings = webview.Settings()?;
        let _ = settings.SetAreDefaultContextMenusEnabled(false);
        let _ = settings.SetAreDevToolsEnabled(false);
        let _ = settings.SetIsStatusBarEnabled(false);
        let _ = settings.SetIsZoomControlEnabled(false);
        if base_name == "dock" {
            let _ = controller.SetZoomFactor(1.0);
            if let Ok(c3) = controller.cast::<ICoreWebView2Controller3>() {
                let _ = c3.SetShouldDetectMonitorScaleChanges(true);
            }
        }

        let mut r = RECT::default();
        GetClientRect(hwnd, &mut r)?;
        controller.SetBounds(r)?;
        controller.SetIsVisible(true)?;
        if wallpaper_mode {
            // Latar hitam sebelum halaman selesai dimuat (supaya tidak berkedip putih).
            if let Ok(c2) = controller.cast::<ICoreWebView2Controller2>() {
                let _ = c2.SetDefaultBackgroundColor(COREWEBVIEW2_COLOR { A: 255, R: 0, G: 0, B: 0 });
            }
        } else if preview {
            // Pratinjau: latar gelap solid; halaman melukis latar contoh sendiri.
            if let Ok(c2) = controller.cast::<ICoreWebView2Controller2>() {
                let _ = c2.SetDefaultBackgroundColor(COREWEBVIEW2_COLOR { A: 255, R: 40, G: 46, B: 70 });
            }
        } else if glass {
            // Widget kaca: latar WebView2 bening supaya blur jendela terlihat.
            if let Ok(c2) = controller.cast::<ICoreWebView2Controller2>() {
                let _ = c2.SetDefaultBackgroundColor(COREWEBVIEW2_COLOR { A: 0, R: 0, G: 0, B: 0 });
            }
        }

        // Pesan dari halaman: "drag" (geser jendela) dan "close" (tutup widget).
        // Tipe token ditentukan dari parameter add_WebMessageReceived (berbeda antar versi webview2-com).
        let mut token = Default::default();
        webview.add_WebMessageReceived(
            &WebMessageReceivedEventHandler::create(Box::new(move |sender, args| {
                if let Some(args) = args {
                    let mut msg = PWSTR::null();
                    if args.TryGetWebMessageAsString(&mut msg).is_ok() {
                        let text = take_pwstr(msg);
                        if PREVIEW.load(Ordering::Relaxed) {
                            // Pratinjau hanya menampilkan: semua pesan dari halaman diabaikan.
                        } else if text == "lock|1" || text == "lock|0" {
                            POSITION_LOCKED.store(text == "lock|1", Ordering::Relaxed);
                        } else if text == "drag" && !POSITION_LOCKED.load(Ordering::Relaxed) {
                            let glass_drag = !is_dock() && BLUR_ALLOWED.load(Ordering::Relaxed) && ROUND_R.load(Ordering::Relaxed) > 0;
                            if glass_drag { backdrop::pause(hwnd); }
                            let _ = ReleaseCapture();
                            SendMessageW(hwnd, WM_NCLBUTTONDOWN, WPARAM(HTCAPTION as usize), LPARAM(0));
                            if glass_drag { backdrop::resume(hwnd); }
                        } else if matches!(text.as_str(), "close" | "close-animated") {
                            if text == "close" {
                                write_closed_marker();
                                if is_dock() && !dock_is_primary() {if let Some(main)=dock_window(0){let _=PostMessageW(main,WM_CLOSE,WPARAM(0),LPARAM(0));}}
                            }
                            let _ = PostMessageW(hwnd, WM_CLOSE, WPARAM(1), LPARAM(0));
                        } else if let Some(rest) = text.strip_prefix("alarm|") {
                            set_alarm(rest);
                        } else if let Some(js) = text.strip_prefix("b|") {
                            handle_bridge(hwnd, sender.as_ref(), &args, js);
                        }
                    }
                }
                Ok(())
            })),
            &mut token,
        )?;

        let mut url = file_url;
        if wallpaper_mode {
            // Peta folder HTML ke alamat virtual https supaya fetch(), modul ES, dan file lokal lain bisa dimuat
            // (di file:// semuanya diblokir). Kalau pemetaan gagal, pakai file:// biasa.
            if let (Some(dir), Some(file)) = (html.parent(), html.file_name()) {
                let mapped = webview
                    .cast::<ICoreWebView2_3>()
                    .and_then(|wv3| {
                        wv3.SetVirtualHostNameToFolderMapping(
                            &HSTRING::from("featherpaper.wallpaper"),
                            &HSTRING::from(dir.to_string_lossy().as_ref()),
                            COREWEBVIEW2_HOST_RESOURCE_ACCESS_KIND_ALLOW,
                        )
                    })
                    .is_ok();
                if mapped {
                    url = format!(
                        "https://featherpaper.wallpaper/{}",
                        file.to_string_lossy().replace(' ', "%20")
                    );
                }
            }
        }
        webview.Navigate(&HSTRING::from(url))?;
        CTRL.with(|c| *c.borrow_mut() = Some(controller));

        if preview {
            let _ = SetTimer(hwnd, TIMER_PREVIEW, 500, None);
        } else if !wallpaper_mode {
            // Deteksi tertutup fullscreen berbasis event (ganti jendela aktif, minimize, pindah, tampil/sembunyi, cloak).
            MAIN_HWND.store(hwnd.0 as isize, Ordering::Relaxed);
            let ranges = [
                (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
                (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND),
                (EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_LOCATIONCHANGE),
                (EVENT_OBJECT_SHOW, EVENT_OBJECT_HIDE),
                (EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED),
            ];
            for (lo, hi) in ranges {
                let _ = SetWinEventHook(
                    lo,
                    hi,
                    HMODULE::default(),
                    Some(on_event),
                    0,
                    0,
                    WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
                );
            }
            let _ = SetTimer(hwnd, TIMER_TICK, 1000, None);
            if is_dock() { let _ = SetTimer(hwnd, TIMER_DOCK_PRESENCE, 100, None); }
            let _ = SetTimer(hwnd, TIMER_COVER, 400, None);
        }

        #[cfg(feature = "taskbar")]
        let start_hook = if dock_is_primary() && !preview {
            taskbar::install_start_hook(hwnd, HMODULE(hinst.0)).ok()
        } else {
            None
        };
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, HWND::default(), 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        #[cfg(feature = "taskbar")]
        if let Some(hook) = start_hook {
            let _ = UnhookWindowsHookEx(hook);
        }
    }
    Ok(())
}

fn main() {
    std::panic::set_hook(Box::new(|info| log_error(&format!("panic: {info}"))));
    if let Err(e) = run() {
        log_error(&e.to_string());
        std::process::exit(1);
    }
}

#[cfg(test)]
mod dock_frame_tests {
    use super::*;

    #[test]
    fn window_bounds_follow_open_close_and_hide() {
        unsafe {
            let _ = NAME.set("dock".to_string());
            let hwnd = CreateWindowExW(WS_EX_TOOLWINDOW, w!("STATIC"), w!("Dock frame test"),
                WS_POPUP, 0, 0, 1, 1, None, None, GetModuleHandleW(None).unwrap(), None).unwrap();
            let scale = GetDpiForWindow(hwnd).max(96) as f32 / 96.0;
            for (width, height, popup, strip) in [(640,78,false,false),(790,628,true,false),
                (640,78,false,false),(858,8,false,true)] {
                dock_frame(hwnd,&serde_json::json!({"w":width,"h":height,"barW":640,"barH":78,
                    "liquid":true,"strip":strip,"popW":if popup {790}else{0},
                    "popH":if popup {540}else{0},"popRadius":22})).unwrap();
                let mut rect=RECT::default();
                GetWindowRect(hwnd,&mut rect).unwrap();
                assert!(!GetPropW(hwnd, w!("FeatherpaperDockFrameReady")).0.is_null());
                assert_eq!((rect.right-rect.left,rect.bottom-rect.top),
                    ((width as f32*scale) as i32,(height as f32*scale) as i32));
            }
            DestroyWindow(hwnd).unwrap();
        }
    }
}
