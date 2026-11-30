// Featherpaper prototype 0.0.1
//
// Yang dikerjakan:
//   1. Bikin satu jendela per monitor, ditempel di belakang ikon desktop (trik WorkerW).
//   2. Video diputar loop di tiap jendela oleh mpv (hardware decoding).
//   3. Pause otomatis per monitor kalau ada jendela yang menutupi seluruh monitor itu
//      (fullscreen exclusive dan borderless diperlakukan sama).
//
// Pemakaian:
//   featherpaper.exe C:\path\video.mp4 [--pause-all] [--mpv C:\path\mpv.exe]
//
// Catatan: mpv.exe dicari di folder yang sama dengan featherpaper.exe, lalu di PATH.

use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::WindowsAndMessaging::*;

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
];

static DIRTY: AtomicBool = AtomicBool::new(true);
static QUIT: AtomicBool = AtomicBool::new(false);

// ---------------------------------------------------------------------------
// Pemutar (satu mpv per monitor)
// ---------------------------------------------------------------------------

struct Wall {
    index: usize,
    hwnd: HWND,
    child: Child,
    pipe: String,
    paused: bool,
}

impl Wall {
    /// Kirim perintah pause/resume ke mpv lewat named pipe.
    /// Return true kalau berhasil (atau tidak ada perubahan).
    fn set_paused(&mut self, pause: bool) -> bool {
        if self.paused == pause {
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

fn spawn_mpv(mpv: &PathBuf, video: &str, hwnd: HWND, pipe: &str) -> std::io::Result<Child> {
    Command::new(mpv)
        .arg(format!("--wid={}", hwnd.0 as isize))
        .arg(format!("--input-ipc-server={}", pipe))
        .args([
            "--loop-file=inf",
            "--no-audio",
            "--hwdec=auto-safe",
            "--panscan=1.0", // mode "fill": isi penuh, sisi berlebih dipotong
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
        ])
        .arg(video)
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
    let mut video: Option<String> = None;
    let mut pause_all = false;
    let mut mpv_arg: Option<String> = None;

    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--pause-all" => pause_all = true,
            "--mpv" => mpv_arg = args.next(),
            _ => video = Some(a),
        }
    }

    let Some(video) = video else {
        eprintln!("Pemakaian: featherpaper.exe <video> [--pause-all] [--mpv <path ke mpv.exe>]");
        return;
    };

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

        monitors = list_monitors();
        if monitors.is_empty() {
            eprintln!("Tidak ada monitor terdeteksi.");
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

        // Koordinat anak WorkerW relatif terhadap pojok kiri-atas desktop virtual.
        let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);

        for (i, m) in monitors.iter().enumerate() {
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
            match spawn_mpv(&mpv, &video, hwnd, &pipe) {
                Ok(child) => {
                    println!(
                        "[Monitor {}] {}x{} -> mpv jalan (pid {})",
                        i + 1,
                        m.right - m.left,
                        m.bottom - m.top,
                        child.id()
                    );
                    walls.push(Wall { index: i, hwnd, child, pipe, paused: false });
                }
                Err(e) => {
                    eprintln!("[Monitor {}] gagal menjalankan mpv ({}): {e}", i + 1, mpv.display());
                    let _ = DestroyWindow(hwnd);
                }
            }
        }

        if walls.is_empty() {
            eprintln!("Tidak ada wallpaper yang berjalan. Pastikan mpv.exe ada dan path video benar.");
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
            "Mode pause: {}",
            if pause_all { "semua monitor" } else { "per monitor" }
        );

        let mut last = Instant::now() - Duration::from_secs(10);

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

            let covered = scan_covered(&monitors);
            let any_covered = covered.iter().any(|c| c.is_some());

            for wall in walls.iter_mut() {
                let want_pause = if pause_all {
                    any_covered
                } else {
                    covered[wall.index].is_some()
                };
                let before = wall.paused;
                if wall.set_paused(want_pause) && before != wall.paused {
                    if wall.paused {
                        let by = covered
                            .iter()
                            .flatten()
                            .next()
                            .cloned()
                            .unwrap_or_default();
                        println!("[Monitor {}] PAUSE  (ditutup: {})", wall.index + 1, by);
                    } else {
                        println!("[Monitor {}] RESUME", wall.index + 1);
                    }
                }
            }
        }

        // Bersihkan.
        println!("Keluar...");
        for wall in walls.iter_mut() {
            let _ = wall.child.kill();
            let _ = wall.child.wait();
            let _ = DestroyWindow(wall.hwnd);
        }
    }
}
