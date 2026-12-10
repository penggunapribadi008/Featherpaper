// Featherpaper engine 0.4.0
//
// Yang dikerjakan:
//   1. Bikin satu jendela per monitor, ditempel di belakang ikon desktop (trik WorkerW).
//   2. Video diputar loop di tiap jendela oleh mpv (hardware decoding).
//   3. Pause otomatis per monitor kalau ada jendela yang menutupi seluruh monitor itu
//      (fullscreen exclusive dan borderless diperlakukan sama).
//
// Pemakaian:
//   featherpaper.exe <wallpaper-monitor-1> [<wallpaper-monitor-2> ...] [--pause-all] [--free-on-pause]
//                    [--pause-battery] [--scale fill|fit|stretch] [--volume 0-100] [--mpv C:\path\mpv.exe]
//   Satu file untuk satu monitor (urut dari kiri ke kanan). "-" = monitor itu dikosongkan.
//   Kalau file lebih sedikit dari monitor, file terakhir dipakai untuk sisanya.
//   Biasanya dijalankan oleh featherpaper-ui.exe, bukan manual.
//
// Catatan: mpv.exe dicari di folder yang sama dengan featherpaper.exe, lalu di PATH.

use std::fs::OpenOptions;
use std::io::Write;
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
mod live_frost;
mod live_frost_worker;
use std::time::{Duration, Instant};

use windows::core::{w, GUID, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::JobObjects::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::RemoteDesktop::WTSRegisterSessionNotification;
use windows::Win32::System::Power::{
    GetSystemPowerStatus, RegisterPowerSettingNotification, POWERBROADCAST_SETTING,
    SYSTEM_POWER_STATUS,
};
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// GUID_CONSOLE_DISPLAY_STATE (status layar: 0 mati, 1 nyala, 2 redup). Ditulis manual karena
/// tidak tersedia di modul Power pada crate windows 0.58.
const GUID_CONSOLE_DISPLAY_STATE: GUID = GUID::from_u128(0x6FE69556_704A_47A0_8F24_C28D936FDA47);

/// Toleransi (piksel) saat membandingkan ukuran jendela dengan ukuran monitor.
const TOLERANCE: i32 = 2;

/// Kelas jendela yang selalu diabaikan saat mendeteksi fullscreen
/// (desktop, taskbar, overlay yang tampil terus, dan jendela wallpaper kita sendiri).
const IGNORED_CLASSES: &[&str] = &[
    "Progman",
    "WorkerW",
    "Shell_TrayWnd",
    "Shell_SecondaryTrayWnd",
    "FeatherpaperWall",
    "CEF-OSC-WIDGET",
    "FeatherpaperTray",
];

/// Dengan --free-on-pause: berapa lama wallpaper harus pause sebelum proses mpv ditutup.
const FREE_AFTER: Duration = Duration::from_secs(10);

static DIRTY: AtomicBool = AtomicBool::new(true);
static QUIT: AtomicBool = AtomicBool::new(false);
/// Pause manual lewat menu tray.
static MANUAL_PAUSE: AtomicBool = AtomicBool::new(false);
/// Layar sedang mati (dari notifikasi daya Windows; dipakai dengan --pause-screen-off).
static SCREEN_OFF: AtomicBool = AtomicBool::new(false);
/// Sesi Windows sedang terkunci (Win+L, dipakai dengan --pause-lock).
static SESSION_LOCKED: AtomicBool = AtomicBool::new(false);
/// Id pesan "TaskbarCreated" (dikirim Windows saat Explorer restart; ikon tray harus dipasang lagi).
static TASKBAR_MSG: AtomicU32 = AtomicU32::new(0);

const WM_TRAY: u32 = WM_APP + 1;
const TRAY_OPEN: usize = 1;
const TRAY_PAUSE: usize = 2;
const TRAY_EXIT: usize = 3;

/// Pesan perubahan sesi (WTSRegisterSessionNotification) dan kodenya.
const WM_WTSSESSION_CHANGE: u32 = 0x02B1;
const WTS_SESSION_LOCK: usize = 7;
const WTS_SESSION_UNLOCK: usize = 8;

/// Job Object: semua proses mpv ikut mati kalau featherpaper.exe berhenti (termasuk di-kill paksa).
unsafe fn make_job() -> Option<HANDLE> {
    let job = CreateJobObjectW(None, PCWSTR::null()).ok()?;
    let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
    SetInformationJobObject(
        job,
        JobObjectExtendedLimitInformation,
        &info as *const _ as *const core::ffi::c_void,
        std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
    )
    .ok()?;
    Some(job) // handle sengaja tidak ditutup selama program hidup
}

fn assign_job(job: Option<HANDLE>, child: &Child) {
    if let Some(j) = job {
        unsafe {
            let _ = AssignProcessToJobObject(j, HANDLE(child.as_raw_handle() as _));
        }
    }
}

// ---------------------------------------------------------------------------
// Ikon tray (jendela tersembunyi + menu klik kanan)
// ---------------------------------------------------------------------------

fn open_ui() {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let _ = Command::new(dir.join("featherpaper-ui.exe")).spawn();
        }
    }
}

unsafe fn show_tray_menu(hwnd: HWND) {
    let Ok(menu) = CreatePopupMenu() else { return };
    let paused = MANUAL_PAUSE.load(Ordering::Relaxed);
    let _ = AppendMenuW(menu, MF_STRING, TRAY_OPEN, w!("Buka Featherpaper"));
    let _ = AppendMenuW(
        menu,
        if paused { MF_STRING | MF_CHECKED } else { MF_STRING },
        TRAY_PAUSE,
        w!("Pause wallpaper"),
    );
    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
    let _ = AppendMenuW(menu, MF_STRING, TRAY_EXIT, w!("Keluar"));

    let mut pt = POINT::default();
    let _ = GetCursorPos(&mut pt);
    let _ = SetForegroundWindow(hwnd); // supaya menu tertutup saat klik di luar
    let cmd = TrackPopupMenu(
        menu,
        TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY,
        pt.x,
        pt.y,
        0,
        hwnd,
        None,
    );
    let _ = PostMessageW(hwnd, WM_NULL, WPARAM(0), LPARAM(0));
    let _ = DestroyMenu(menu);

    match cmd.0 as usize {
        TRAY_OPEN => open_ui(),
        TRAY_PAUSE => {
            MANUAL_PAUSE.fetch_xor(true, Ordering::SeqCst);
            DIRTY.store(true, Ordering::Relaxed);
        }
        TRAY_EXIT => QUIT.store(true, Ordering::SeqCst),
        _ => {}
    }
}

unsafe extern "system" fn tray_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let taskbar_msg = TASKBAR_MSG.load(Ordering::Relaxed);
    if taskbar_msg != 0 && msg == taskbar_msg {
        // Explorer restart: pasang ulang ikon tray.
        let hinst: HINSTANCE = GetModuleHandleW(PCWSTR::null()).unwrap_or_default().into();
        let _ = tray_add(hwnd, hinst);
        return LRESULT(0);
    }
    match msg {
        // Notifikasi status layar: Data[0] = 0 mati, 1 menyala, 2 diredupkan.
        WM_POWERBROADCAST => {
            if wparam.0 == 0x8013 && lparam.0 != 0 {
                // 0x8013 = PBT_POWERSETTINGCHANGE
                let pbs = &*(lparam.0 as *const POWERBROADCAST_SETTING);
                if pbs.PowerSetting == GUID_CONSOLE_DISPLAY_STATE {
                    SCREEN_OFF.store(pbs.Data[0] == 0, Ordering::Relaxed);
                    DIRTY.store(true, Ordering::Relaxed);
                }
            }
            LRESULT(1)
        }
        // Sesi dikunci / dibuka: dipakai dengan --pause-lock.
        WM_WTSSESSION_CHANGE => {
            match wparam.0 {
                WTS_SESSION_LOCK => SESSION_LOCKED.store(true, Ordering::Relaxed),
                WTS_SESSION_UNLOCK => SESSION_LOCKED.store(false, Ordering::Relaxed),
                _ => {}
            }
            DIRTY.store(true, Ordering::Relaxed);
            LRESULT(0)
        }
        WM_TRAY => {
            match (lparam.0 as u32) & 0xFFFF {
                WM_RBUTTONUP => show_tray_menu(hwnd),
                WM_LBUTTONDBLCLK => open_ui(),
                _ => {}
            }
            LRESULT(0)
        }
        // taskkill tanpa /F mengirim WM_CLOSE: berhenti dengan rapi (ikon tray ikut hilang).
        WM_CLOSE => {
            QUIT.store(true, Ordering::SeqCst);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe fn tray_add(hwnd: HWND, hinst: HINSTANCE) -> NOTIFYICONDATAW {
    let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
    nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd = hwnd;
    nid.uID = 1;
    nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    nid.uCallbackMessage = WM_TRAY;
    // Ikon aplikasi ditanam sebagai resource nomor 1 (lihat build.rs).
    nid.hIcon = LoadIconW(hinst, PCWSTR(1usize as *const u16)).unwrap_or_default();
    let tip: Vec<u16> = "Featherpaper".encode_utf16().collect();
    nid.szTip[..tip.len()].copy_from_slice(&tip);
    let _ = Shell_NotifyIconW(NIM_ADD, &nid);
    nid
}

/// Jalankan ulang engine dengan argumen yang sama (dipakai saat susunan monitor berubah).
fn restart_self() {
    if let Ok(exe) = std::env::current_exe() {
        let _ = Command::new(exe)
            .args(std::env::args().skip(1))
            .creation_flags(0x0800_0000) // tanpa jendela console
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    }
}

/// Cetak pesan error lalu tunggu Enter, supaya jendela console tidak langsung menutup
/// (penting kalau exe dibuka dengan klik ganda).
fn fail(msg: &str) {
    eprintln!("{msg}");
    eprintln!();
    eprintln!("Tekan Enter untuk menutup...");
    let mut line = String::new();
    let _ = std::io::stdin().read_line(&mut line);
}

// ---------------------------------------------------------------------------
// Pemutar (satu mpv per monitor)
// ---------------------------------------------------------------------------

struct Wall {
    index: usize,
    hwnd: HWND,
    video: String,
    /// None = proses mpv sedang ditutup (mode --free-on-pause) untuk membebaskan RAM.
    child: Option<Child>,
    pipe: String,
    paused: bool,
    frost_active: Arc<AtomicBool>,
    /// Sejak kapan wallpaper ini pause (untuk --free-on-pause).
    paused_since: Option<Instant>,
    opts: PlayOpts,
}

/// Opsi pemutaran yang sama untuk tiap monitor (kecuali suara: hanya satu monitor).
#[derive(Clone)]
struct PlayOpts {
    /// "fill" (isi penuh, sisi dipotong), "fit" (utuh, ada bingkai hitam), "stretch" (diregangkan).
    scale: String,
    volume: u32,
    /// Hanya satu monitor yang mengeluarkan suara.
    audio: bool,
    /// Batas FPS (0 = asli, tanpa batas). Memakai filter fps mpv.
    fps: u32,
}

/// True kalau laptop sedang memakai baterai (tidak tercolok).
fn on_battery() -> bool {
    unsafe {
        let mut st = SYSTEM_POWER_STATUS::default();
        GetSystemPowerStatus(&mut st).is_ok() && st.ACLineStatus == 0
    }
}

impl Wall {
    /// Kirim perintah pause/resume ke mpv lewat named pipe.
    /// Return true kalau berhasil (atau tidak ada perubahan).
    fn set_paused(&mut self, pause: bool) -> bool {
        if self.paused == pause {
            return true;
        }
        if is_html(&self.video) {
            // Wallpaper HTML: sembunyikan jendela wall. Widget host melihat induknya tersembunyi lalu
            // mematikan render (CPU/GPU turun); saat ditampilkan lagi ia lanjut.
            unsafe {
                let _ = ShowWindow(self.hwnd, if pause { SW_HIDE } else { SW_SHOW });
            }
            self.paused = pause;
            return true;
        }
        let cmd = format!(
            "{{\"command\":[\"set_property\",\"pause\",{}]}}\n",
            if pause { "true" } else { "false" }
        );
        if let Ok(mut f) = OpenOptions::new().write(true).open(&self.pipe) {
            if f.write_all(cmd.as_bytes()).is_ok() {
                self.paused = pause;
                return true;
            }
        }
        false // pipe belum siap; dicoba lagi di siklus berikutnya
    }
}

/// Wallpaper HTML (file .html/.htm) dimainkan oleh featherpaper-widget.exe, bukan mpv.
fn is_html(path: &str) -> bool {
    let p = path.to_lowercase();
    p.ends_with(".html") || p.ends_with(".htm")
}

/// Jalankan featherpaper-widget.exe dalam mode wallpaper: WebView2 jadi jendela anak dari jendela wall.
fn spawn_html(html: &str, hwnd: HWND) -> std::io::Result<Child> {
    let exe = std::env::current_exe()?.with_file_name("featherpaper-widget.exe");
    if !exe.exists() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "featherpaper-widget.exe tidak ditemukan (build widget belum ikut terpasang)",
        ));
    }
    Command::new(exe)
        .arg("wallpaper")
        .arg(html)
        .arg((hwnd.0 as isize).to_string())
        .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
}

fn spawn_mpv(mpv: &PathBuf, video: &str, hwnd: HWND, pipe: &str, opts: &PlayOpts) -> std::io::Result<Child> {
    if is_html(video) {
        return spawn_html(video, hwnd);
    }
    let mut cmd = Command::new(mpv);
    cmd.arg(format!("--wid={}", hwnd.0 as isize))
        .arg(format!("--input-ipc-server={}", pipe))
        .args([
            // Pangkas fitur mpv yang tidak dipakai wallpaper.
            "--no-config",
            "--load-scripts=no",
            "--ytdl=no",
            "--sid=no",
            "--cache=no",
            "--loop-file=inf",
            "--image-display-duration=inf", // gambar diam tetap tampil
            "--hwdec=auto-safe",
            "--osc=no",
            "--osd-level=0",
            "--input-default-bindings=no",
            "--input-vo-keyboard=no",
            "--cursor-autohide=no",
            "--force-window=yes",
            "--idle=no",
            "--really-quiet",
            "--no-terminal",
            "--scale=bilinear",
            "--dscale=bilinear",
            "--cscale=bilinear",
            "--demuxer-max-bytes=16MiB",
            "--demuxer-max-back-bytes=4MiB",
        ]);
    match opts.scale.as_str() {
        "fit" => {
            cmd.arg("--panscan=0.0");
        }
        "stretch" => {
            cmd.args(["--panscan=0.0", "--keepaspect=no"]);
        }
        _ => {
            cmd.arg("--panscan=1.0"); // fill: isi penuh, sisi berlebih dipotong
        }
    }
    if opts.fps > 0 {
        // Catatan: filter video bisa membuat mpv memakai copy-back decoding (sedikit lebih berat per frame,
        // tapi total beban turun kalau sumbernya 60 fps dan dibatasi 30).
        cmd.arg(format!("--vf=fps={}", opts.fps.clamp(5, 120)));
    }
    if opts.audio {
        cmd.arg(format!("--volume={}", opts.volume.min(100)));
    } else {
        cmd.arg("--no-audio");
    }
    cmd.arg(video)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
}

/// Window procedure untuk jendela wallpaper: cukup serahkan semuanya ke Windows.
unsafe extern "system" fn wall_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

// ---------------------------------------------------------------------------
// Menempelkan jendela ke belakang ikon desktop (WorkerW)
// ---------------------------------------------------------------------------

unsafe extern "system" fn find_workerw_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let out = &mut *(lparam.0 as *mut isize);
    // Jendela yang memegang ikon desktop (SHELLDLL_DefView); WorkerW tepat setelahnya
    // adalah tempat kita menempel.
    if FindWindowExW(hwnd, HWND::default(), w!("SHELLDLL_DefView"), PCWSTR::null()).is_ok() {
        if let Ok(ww) = FindWindowExW(HWND::default(), hwnd, w!("WorkerW"), PCWSTR::null()) {
            *out = ww.0 as isize;
        }
    }
    TRUE
}

unsafe fn find_wallpaper_parent() -> HWND {
    let progman = FindWindowW(w!("Progman"), PCWSTR::null()).unwrap_or_default();

    // Pesan tidak terdokumentasi: minta Explorer membuat WorkerW di belakang ikon.
    let mut result: usize = 0;
    let _ = SendMessageTimeoutW(
        progman,
        0x052C,
        WPARAM(0xD),
        LPARAM(1),
        SMTO_NORMAL,
        1000,
        Some(&mut result as *mut usize),
    );

    let mut ww: isize = 0;
    let _ = EnumWindows(Some(find_workerw_cb), LPARAM(&mut ww as *mut isize as isize));

    if ww == 0 {
        // Susunan baru (Windows 11 24H2): WorkerW menjadi anak dari Progman.
        if let Ok(w) = FindWindowExW(progman, HWND::default(), w!("WorkerW"), PCWSTR::null()) {
            ww = w.0 as isize;
        }
    }
    if ww == 0 {
        ww = progman.0 as isize;
    }
    HWND(ww as _)
}

// ---------------------------------------------------------------------------
// Monitor
// ---------------------------------------------------------------------------

unsafe extern "system" fn monitor_cb(_m: HMONITOR, _dc: HDC, rc: *mut RECT, lparam: LPARAM) -> BOOL {
    let list = &mut *(lparam.0 as *mut Vec<RECT>);
    list.push(*rc);
    TRUE
}

unsafe fn list_monitors() -> Vec<RECT> {
    let mut list: Vec<RECT> = Vec::new();
    let _ = EnumDisplayMonitors(
        HDC::default(),
        None,
        Some(monitor_cb),
        LPARAM(&mut list as *mut Vec<RECT> as isize),
    );
    list.sort_by_key(|r| (r.left, r.top));
    list
}

// ---------------------------------------------------------------------------
// Deteksi jendela yang menutupi seluruh monitor
// ---------------------------------------------------------------------------

struct ScanCtx<'a> {
    monitors: &'a [RECT],
    /// Untuk tiap monitor: Some(judul jendela penutup) kalau tertutup.
    covered: Vec<Option<String>>,
}

fn covers(win: &RECT, mon: &RECT) -> bool {
    win.left <= mon.left + TOLERANCE
        && win.top <= mon.top + TOLERANCE
        && win.right >= mon.right - TOLERANCE
        && win.bottom >= mon.bottom - TOLERANCE
}

unsafe extern "system" fn scan_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let ctx = &mut *(lparam.0 as *mut ScanCtx);

    if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
        return TRUE;
    }

    // Jendela "cloaked" (misalnya app UWP yang tersembunyi, desktop virtual lain) dilewati.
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

    // Overlay "click-through" (misalnya overlay FPS/recorder) dilewati.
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

    for (i, m) in ctx.monitors.iter().enumerate() {
        if ctx.covered[i].is_none() && covers(&r, m) {
            let mut title = [0u16; 128];
            let t = GetWindowTextW(hwnd, &mut title);
            let title = String::from_utf16_lossy(&title[..t.max(0) as usize]);
            ctx.covered[i] = Some(if title.is_empty() { class.clone() } else { title });
        }
    }
    TRUE
}

unsafe fn scan_covered(monitors: &[RECT]) -> Vec<Option<String>> {
    let mut ctx = ScanCtx {
        monitors,
        covered: vec![None; monitors.len()],
    };
    let _ = EnumWindows(Some(scan_cb), LPARAM(&mut ctx as *mut ScanCtx as isize));
    ctx.covered
}

// ---------------------------------------------------------------------------
// Event dari Windows (tanpa polling terus-menerus)
// ---------------------------------------------------------------------------

unsafe extern "system" fn on_event(
    _hook: HWINEVENTHOOK,
    _event: u32,
    hwnd: HWND,
    id_object: i32,
    id_child: i32,
    _thread: u32,
    _time: u32,
) {
    // Hanya peduli perubahan pada jendela (bukan kursor, caret, dsb.).
    if id_object == OBJID_WINDOW.0 && id_child == 0 && !hwnd.is_invalid() {
        DIRTY.store(true, Ordering::Relaxed);
    }
}

// ---------------------------------------------------------------------------
// Main
// ---------------------------------------------------------------------------

fn main() {
    let mut videos: Vec<String> = Vec::new();
    let mut pause_all = false;
    let mut free_on_pause = false;
    let mut pause_battery = false;
    let mut scale = String::from("fill");
    let mut volume: u32 = 0;
    let mut fps: u32 = 0;
    let mut pause_screen_off = false;
    let mut pause_lock = false;
    let mut mpv_arg: Option<String> = None;

    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--pause-all" => pause_all = true,
            "--free-on-pause" => free_on_pause = true,
            "--pause-battery" => pause_battery = true,
            "--scale" => scale = args.next().unwrap_or_else(|| "fill".into()),
            "--volume" => volume = args.next().and_then(|v| v.parse().ok()).unwrap_or(0),
            "--fps" => fps = args.next().and_then(|v| v.parse().ok()).unwrap_or(0),
            "--pause-screen-off" => pause_screen_off = true,
            "--pause-lock" => pause_lock = true,
            "--mpv" => mpv_arg = args.next(),
            _ => videos.push(a),
        }
    }

    if videos.is_empty() {
        fail("Pemakaian: featherpaper.exe <video monitor 1> [<video monitor 2> ...] [--pause-all] [--free-on-pause] [--pause-battery] [--pause-screen-off] [--pause-lock] [--fps 15-120] [--scale fill|fit|stretch] [--volume 0-100] [--mpv <path ke mpv.exe>]\n\nBiasanya engine dijalankan lewat aplikasi Featherpaper (featherpaper-ui.exe).");
        return;
    }

    // Cari mpv.exe: argumen --mpv, lalu folder exe ini, lalu PATH.
    let mpv: PathBuf = match mpv_arg {
        Some(p) => PathBuf::from(p),
        None => {
            let beside = std::env::current_exe()
                .ok()
                .and_then(|p| p.parent().map(|d| d.join("mpv.exe")));
            match beside {
                Some(p) if p.exists() => p,
                _ => PathBuf::from("mpv"),
            }
        }
    };

    let _ = ctrlc::set_handler(|| QUIT.store(true, Ordering::SeqCst));

    let mut walls: Vec<Wall> = Vec::new();
    let monitors: Vec<RECT>;

    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);

        let job = make_job();
        monitors = list_monitors();
        if monitors.is_empty() {
            fail("Tidak ada monitor terdeteksi.");
            return;
        }

        let parent = find_wallpaper_parent();
        let hinst: HINSTANCE = GetModuleHandleW(PCWSTR::null()).unwrap().into();

        let wc = WNDCLASSW {
            lpfnWndProc: Some(wall_proc),
            hInstance: hinst,
            lpszClassName: w!("FeatherpaperWall"),
            ..Default::default()
        };
        RegisterClassW(&wc);

        // Jendela tersembunyi untuk ikon tray.
        let tray_wc = WNDCLASSW {
            lpfnWndProc: Some(tray_proc),
            hInstance: hinst,
            lpszClassName: w!("FeatherpaperTray"),
            ..Default::default()
        };
        RegisterClassW(&tray_wc);
        TASKBAR_MSG.store(RegisterWindowMessageW(w!("TaskbarCreated")), Ordering::Relaxed);
        let tray_hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            w!("FeatherpaperTray"),
            w!("FeatherpaperTray"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            HWND::default(),
            HMENU::default(),
            hinst,
            None,
        )
        .ok();
        let tray_nid = tray_hwnd.map(|h| tray_add(h, hinst));
        if pause_screen_off {
            if let Some(h) = tray_hwnd {
                let _ = RegisterPowerSettingNotification(
                    HANDLE(h.0),
                    &GUID_CONSOLE_DISPLAY_STATE,
                    DEVICE_NOTIFY_WINDOW_HANDLE,
                );
            }
        }

        if pause_lock {
            if let Some(h) = tray_hwnd {
                // NOTIFY_FOR_THIS_SESSION = 0
                let _ = WTSRegisterSessionNotification(h, 0);
            }
        }

        // Koordinat anak WorkerW relatif terhadap pojok kiri-atas desktop virtual.
        let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);

        let mut audio_given = false;
        for (i, m) in monitors.iter().enumerate() {
            let video = videos[i.min(videos.len() - 1)].clone();
            if video == "-" {
                println!("[Monitor {}] dikosongkan", i + 1);
                continue;
            }
            let hwnd = match CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("FeatherpaperWall"),
                w!("Featherpaper"),
                WS_CHILD | WS_VISIBLE | WS_CLIPCHILDREN,
                m.left - vx,
                m.top - vy,
                m.right - m.left,
                m.bottom - m.top,
                parent,
                HMENU::default(),
                hinst,
                None,
            ) {
                Ok(h) => h,
                Err(e) => {
                    eprintln!("[Monitor {}] gagal membuat jendela: {e}", i + 1);
                    continue;
                }
            };

            let pipe = format!(r"\\.\pipe\featherpaper-{}", i);
            let opts = PlayOpts { scale: scale.clone(), volume, audio: volume > 0 && !audio_given, fps };
            match spawn_mpv(&mpv, &video, hwnd, &pipe, &opts) {
                Ok(child) => {
                    if opts.audio {
                        audio_given = true;
                    }
                    assign_job(job, &child);
                    println!(
                        "[Monitor {}] {}x{} -> mpv jalan (pid {})",
                        i + 1,
                        m.right - m.left,
                        m.bottom - m.top,
                        child.id()
                    );
                    let frost_active = Arc::new(AtomicBool::new(true));
                    live_frost_worker::start(i, &video, pipe.clone(), frost_active.clone(), opts.fps, opts.scale.clone());
                    walls.push(Wall { index: i, hwnd, video, child: Some(child), pipe, paused: false, frost_active, paused_since: None, opts });
                }
                Err(e) => {
                    eprintln!("[Monitor {}] gagal menjalankan mpv ({}): {e}", i + 1, mpv.display());
                    let _ = DestroyWindow(hwnd);
                }
            }
        }

        if walls.is_empty() {
            fail("Tidak ada wallpaper yang berjalan. Pastikan mpv.exe ada dan path video benar.");
            return;
        }

        // Hook event: ganti jendela aktif, minimize, pindah/ubah ukuran, tampil/sembunyi, cloak.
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

        println!("Featherpaper jalan. Tekan Ctrl+C untuk keluar.");
        println!(
            "Mode pause: {}{}",
            if pause_all { "semua monitor" } else { "per monitor" },
            if free_on_pause { ", tutup mpv saat pause lama (--free-on-pause)" } else { "" }
        );
        println!("Skala: {scale}, suara: {}, pause saat baterai: {}", if volume > 0 { format!("{volume}%") } else { "mati".into() }, if pause_battery { "ya" } else { "tidak" });
        println!("Batas FPS: {}, pause saat layar mati: {}", if fps > 0 { fps.to_string() } else { "asli".into() }, if pause_screen_off { "ya" } else { "tidak" });

        let mut last = Instant::now() - Duration::from_secs(10);
        let mut changed_count = 0u32;
        let mut restart = false;

        'main: loop {
            // Tidur sampai ada pesan/event, maksimal 2 detik (atau 100 ms kalau ada perubahan tertunda).
            let timeout = if DIRTY.load(Ordering::Relaxed) { 100 } else { 2000 };
            MsgWaitForMultipleObjects(None, BOOL(0), timeout, QS_ALLINPUT);

            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, HWND::default(), 0, 0, PM_REMOVE).as_bool() {
                if msg.message == WM_QUIT {
                    break 'main;
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            if QUIT.load(Ordering::SeqCst) {
                break;
            }

            let due = (DIRTY.load(Ordering::Relaxed) && last.elapsed() > Duration::from_millis(100))
                || last.elapsed() > Duration::from_secs(2);
            if !due {
                continue;
            }
            DIRTY.store(false, Ordering::Relaxed);
            last = Instant::now();

            // Baca ulang ukuran monitor tiap siklus: game exclusive fullscreen yang mengganti
            // resolusi tetap terdeteksi, dan colok/cabut monitor memicu mulai ulang.
            let fresh = list_monitors();
            let same_count = fresh.len() == monitors.len();
            let same = same_count
                && fresh.iter().zip(monitors.iter()).all(|(a, b)| {
                    a.left == b.left && a.top == b.top && a.right == b.right && a.bottom == b.bottom
                });
            let covered = if same_count { scan_covered(&fresh) } else { scan_covered(&monitors) };
            let any_covered = covered.iter().any(|c| c.is_some());

            // Susunan berubah dan tidak sedang tertutup (bukan game): mulai ulang setelah 2 siklus.
            if !same && !any_covered {
                changed_count += 1;
            } else {
                changed_count = 0;
            }
            if changed_count >= 2 {
                println!("Susunan monitor berubah, memulai ulang...");
                restart = true;
                break 'main;
            }
            let manual = MANUAL_PAUSE.load(Ordering::Relaxed);
            let battery = pause_battery && on_battery();
            let screen_off = (pause_screen_off && SCREEN_OFF.load(Ordering::Relaxed))
                || (pause_lock && SESSION_LOCKED.load(Ordering::Relaxed));

            for wall in walls.iter_mut() {
                let want_pause = manual
                    || battery
                    || screen_off
                    || if pause_all {
                        any_covered
                    } else {
                        covered.get(wall.index).map_or(false, |c| c.is_some())
                    };

                // Proses mpv sedang ditutup: jalankan lagi begitu tidak ada lagi yang menutupi.
                if wall.child.is_none() {
                    if !want_pause {
                        match spawn_mpv(&mpv, &wall.video, wall.hwnd, &wall.pipe, &wall.opts) {
                            Ok(child) => {
                                assign_job(job, &child);
                                if is_html(&wall.video) {
                                    let _ = ShowWindow(wall.hwnd, SW_SHOW);
                                }
                                wall.child = Some(child);
                                wall.paused = false;
                                wall.frost_active.store(true, Ordering::Relaxed);
                                wall.paused_since = None;
                                println!("[Monitor {}] RESUME (mpv dijalankan ulang)", wall.index + 1);
                            }
                            Err(e) => eprintln!(
                                "[Monitor {}] gagal menjalankan ulang mpv: {e}",
                                wall.index + 1
                            ),
                        }
                    }
                    continue;
                }

                let before = wall.paused;
                if wall.set_paused(want_pause) && before != wall.paused {
                    if wall.paused {
                        // Judul jendela penutup untuk monitor yang benar.
                        let by_ref: Option<&String> = if pause_all {
                            covered.iter().flatten().next()
                        } else {
                            covered.get(wall.index).and_then(|c| c.as_ref())
                        };
                        let by = by_ref.cloned().unwrap_or_else(|| (if screen_off { "layar mati" } else if battery { "daya baterai" } else { "pause manual" }).to_string());
                        println!("[Monitor {}] PAUSE  (ditutup: {})", wall.index + 1, by);
                    } else {
                        println!("[Monitor {}] RESUME", wall.index + 1);
                    }
                }

                wall.frost_active.store(!wall.paused, Ordering::Relaxed);

                // Hitung lama pause; tutup mpv kalau sudah lama (hanya dengan --free-on-pause).
                if wall.paused {
                    let since = *wall.paused_since.get_or_insert_with(Instant::now);
                    if free_on_pause && since.elapsed() >= FREE_AFTER {
                        if let Some(mut c) = wall.child.take() {
                            let _ = c.kill();
                            let _ = c.wait();
                        }
                        println!("[Monitor {}] mpv ditutup (RAM dibebaskan)", wall.index + 1);
                    }
                } else {
                    wall.paused_since = None;
                }
            }
        }

        // Bersihkan.
        QUIT.store(true, Ordering::Relaxed);
        println!("Keluar...");
        for wall in walls.iter_mut() {
            if let Some(c) = wall.child.as_mut() {
                let _ = c.kill();
                let _ = c.wait();
            }
            let _ = DestroyWindow(wall.hwnd);
        }
        if let Some(nid) = tray_nid.as_ref() {
            let _ = Shell_NotifyIconW(NIM_DELETE, nid);
        }
        if restart {
            restart_self();
        }
    }
}
