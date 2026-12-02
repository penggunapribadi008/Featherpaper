// Featherpaper widget host 0.3.0
//
// Satu proses = satu widget: jendela tanpa bingkai berisi WebView2 yang membuka widgets\<nama>.html.
// Pemakaian:
//   featherpaper-widget.exe <nama>                      widget desktop (nama: todo | notes)
//   featherpaper-widget.exe wallpaper <file.html> <hwnd>  wallpaper HTML: jendela anak dari jendela wall milik
//                                                        engine (hwnd), dijalankan oleh featherpaper.exe.
// Widget biasanya dijalankan oleh featherpaper-ui.exe (Pengaturan > Widget).
//
// - Geser jendela: halaman mengirim pesan "drag" (lihat header di file HTML).
// - Tutup: halaman mengirim pesan "close".
// - Posisi tersimpan di %APPDATA%\Featherpaper\widgets\<nama>.pos.
// - Data widget (localStorage) disimpan di %APPDATA%\Featherpaper\widgets\webview-data (dipakai bersama
//   semua widget, jadi proses browser WebView2 ikut dibagi dan RAM tidak berlipat).
// - Error ditulis ke %APPDATA%\Featherpaper\widgets\error.log (karena tidak ada jendela console).

#![windows_subsystem = "windows"]

use std::cell::RefCell;
use std::io::Write;
use std::path::PathBuf;
use std::sync::mpsc;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::OnceLock;

use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::{
    take_pwstr, CoreWebView2EnvironmentOptions, CreateCoreWebView2ControllerCompletedHandler,
    CreateCoreWebView2EnvironmentCompletedHandler, WebMessageReceivedEventHandler,
};
use windows::core::{w, Interface, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWINDOWATTRIBUTE};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::HiDpi::{GetDpiForSystem, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
use windows::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture;
use windows::Win32::UI::WindowsAndMessaging::*;

static NAME: OnceLock<String> = OnceLock::new();
/// Mode wallpaper: HWND jendela wall milik engine (0 = mode widget biasa).
static PARENT: AtomicIsize = AtomicIsize::new(0);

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
        let _ = std::fs::write(pos_file(), format!("{},{}", r.left, r.top));
    }
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_SIZE => {
            CTRL.with(|c| {
                if let Some(ctrl) = c.borrow().as_ref() {
                    let mut r = RECT::default();
                    let _ = GetClientRect(hwnd, &mut r);
                    let _ = ctrl.SetBounds(r);
                }
            });
            LRESULT(0)
        }
        // Mode wallpaper: ikuti jendela wall milik engine (tutup kalau engine sudah hilang, samakan ukuran,
        // dan matikan render saat wall disembunyikan engine karena tertutup jendela lain).
        WM_TIMER => {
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
            LRESULT(0)
        }
        WM_EXITSIZEMOVE => {
            save_pos(hwnd);
            LRESULT(0)
        }
        WM_DESTROY => {
            if PARENT.load(Ordering::Relaxed) == 0 {
                save_pos(hwnd);
            }
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

/// Ukuran dasar (dalam piksel 96-DPI) dan posisi awal tiap widget.
fn defaults(name: &str) -> (i32, i32, i32, i32) {
    // (lebar, tinggi, offset kiri dari tepi kanan layar, y)
    match name {
        "notes" => (340, 380, 760, 60),
        _ => (340, 480, 380, 60), // todo
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let name = std::env::args().nth(1).unwrap_or_else(|| "todo".into());
    let _ = NAME.set(name.clone());
    let wallpaper_mode = name == "wallpaper";

    let exe_dir = std::env::current_exe()?.parent().map(|p| p.to_path_buf()).unwrap_or_default();
    let (html, parent_raw): (PathBuf, isize) = if wallpaper_mode {
        let h = PathBuf::from(std::env::args().nth(2).ok_or("argumen wallpaper: <file.html> <hwnd>")?);
        let p: isize = std::env::args().nth(3).ok_or("hwnd induk tidak diberikan")?.parse()?;
        (h, p)
    } else {
        (exe_dir.join("widgets").join(format!("{name}.html")), 0)
    };
    if !html.exists() {
        return Err(format!("file HTML tidak ditemukan: {}", html.display()).into());
    }
    let file_url = format!(
        "file:///{}",
        html.to_string_lossy().replace('\\', "/").replace(' ', "%20")
    );

    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;

        // Satu widget per nama (wallpaper: satu proses per monitor, tanpa pembatas).
        let _guard = if wallpaper_mode {
            None
        } else {
            let mutex_name = HSTRING::from(format!("Local\\FeatherpaperWidget-{name}"));
            let g = CreateMutexW(None, false, &mutex_name);
            if windows::Win32::Foundation::GetLastError() == ERROR_ALREADY_EXISTS {
                return Ok(());
            }
            Some(g)
        };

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
            SetTimer(h, 1, 500, None);
            h
        } else {
        // Ukuran mengikuti skala layar; posisi awal di kanan atas, posisi tersimpan dipakai kalau ada.
        let scale = GetDpiForSystem() as f32 / 96.0;
        let (bw, bh, off_x, off_y) = defaults(&name);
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

        let title = HSTRING::from(format!("FeatherpaperWidget-{name}"));
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW,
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
        let pref: i32 = 2;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWINDOWATTRIBUTE(33),
            &pref as *const i32 as *const core::ffi::c_void,
            std::mem::size_of::<i32>() as u32,
        );
            hwnd
        };

        // --- WebView2 ---
        let data_dir = data_root().join("webview-data");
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
            )?;
            rx.recv().map_err(|_| webview2_com::Error::SendError)??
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
            )?;
            rx.recv().map_err(|_| webview2_com::Error::SendError)??
        };

        let webview = controller.CoreWebView2()?;
        let settings = webview.Settings()?;
        let _ = settings.SetAreDefaultContextMenusEnabled(false);
        let _ = settings.SetAreDevToolsEnabled(false);
        let _ = settings.SetIsStatusBarEnabled(false);
        let _ = settings.SetIsZoomControlEnabled(false);

        let mut r = RECT::default();
        GetClientRect(hwnd, &mut r)?;
        controller.SetBounds(r)?;
        controller.SetIsVisible(true)?;
        if wallpaper_mode {
            // Latar hitam sebelum halaman selesai dimuat (supaya tidak berkedip putih).
            if let Ok(c2) = controller.cast::<ICoreWebView2Controller2>() {
                let _ = c2.SetDefaultBackgroundColor(COREWEBVIEW2_COLOR { A: 255, R: 0, G: 0, B: 0 });
            }
        }

        // Pesan dari halaman: "drag" (geser jendela) dan "close" (tutup widget).
        let mut token = EventRegistrationToken::default();
        webview.add_WebMessageReceived(
            &WebMessageReceivedEventHandler::create(Box::new(move |_webview, args| {
                if let Some(args) = args {
                    let mut msg = PWSTR::null();
                    if args.TryGetWebMessageAsString(&mut msg).is_ok() {
                        match take_pwstr(msg).as_str() {
                            "drag" => {
                                let _ = ReleaseCapture();
                                SendMessageW(hwnd, WM_NCLBUTTONDOWN, WPARAM(HTCAPTION as usize), LPARAM(0));
                            }
                            "close" => {
                                let _ = PostMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
                            }
                            _ => {}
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

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, HWND::default(), 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    Ok(())
}

fn main() {
    if let Err(e) = run() {
        log_error(&e.to_string());
    }
}
