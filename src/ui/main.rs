// Featherpaper UI: library wallpaper, pengaturan, dan kontrol engine.
//
// UI ini hanya mengatur konfigurasi lalu menjalankan featherpaper.exe (engine) di latar
// belakang. Menutup UI tidak menghentikan wallpaper; pakai tombol "Hentikan".
// Konfigurasi disimpan di %APPDATA%\Featherpaper\config.json.
//
// Tampilan mengikuti desain "Warm Sunset Mica" (Stitch). Semua ikon digambar sendiri lewat
// painter (tanpa file gambar/ikon tambahan). Font: Plus Jakarta Sans kalau ada di folder
// `fonts` di samping exe, kalau tidak Segoe UI bawaan Windows.
#![windows_subsystem = "windows"]
#![allow(dead_code)]

use std::collections::{HashMap, HashSet};
use std::f32::consts::PI;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};

use eframe::egui::{self, pos2, vec2, Align2, Color32, FontFamily, FontId, Id, Pos2, Rect, Sense, Stroke, Vec2};
use serde::{Deserialize, Serialize};
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, GetLastError, BOOL, ERROR_ALREADY_EXISTS, HWND, LPARAM, RECT, TRUE, WPARAM};
use windows::Win32::Graphics::Gdi::{EnumDisplayMonitors, HDC, HMONITOR};
use windows::Win32::System::Threading::{CreateMutexW, OpenProcess, TerminateProcess, WaitForSingleObject, PROCESS_ACCESS_RIGHTS, PROCESS_TERMINATE};
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, GetWindowThreadProcessId, PostMessageW, SetForegroundWindow, ShowWindow, SW_RESTORE, WM_CLOSE};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_VALUE: &str = "Featherpaper";
const ICON_PNG: &[u8] = include_bytes!("../../assets/icon-256.png");

// Palet "kertas" krem: latar krem, tinta marun gelap, satu aksen coral.
const CORAL: Color32 = Color32::from_rgb(0xEA, 0x4C, 0x66);
const CORAL_H: Color32 = Color32::from_rgb(0xF2, 0x64, 0x7C);
const CORAL_P: Color32 = Color32::from_rgb(0xD4, 0x3E, 0x58);
const PEACH: Color32 = Color32::from_rgb(0xB3, 0x30, 0x4A); // teks pesan/aksen kecil di atas krem
const BLUSH: Color32 = Color32::from_rgb(0xC9, 0xB5, 0x9A);
const GRAD0: Color32 = CORAL_H;
const BG: Color32 = Color32::from_rgb(0xF4, 0xEB, 0xDD);
const CARD: Color32 = Color32::from_rgb(0xFF, 0xFF, 0xFF);
const CARD_HI: Color32 = Color32::from_rgb(0xEB, 0xDD, 0xC9);
const CHIP: Color32 = Color32::from_rgb(0xEB, 0xDD, 0xC9);
const CHIP_HI: Color32 = Color32::from_rgb(0xDC, 0xC9, 0xAF);
const RULE: Color32 = Color32::from_rgb(0xE3, 0xD4, 0xBF);
const TAN: Color32 = Color32::from_rgb(0xCD, 0xBB, 0xA6);
const ROW: Color32 = Color32::WHITE;
const TEXT: Color32 = Color32::from_rgb(0x2A, 0x11, 0x18);
const MUTED: Color32 = Color32::from_rgb(0x6F, 0x50, 0x46);
const SUBTLE: Color32 = Color32::from_rgb(0x9A, 0x84, 0x78);
const GREEN: Color32 = Color32::from_rgb(0x2E, 0x9E, 0x57);
const DANGER: Color32 = Color32::from_rgb(0xC4, 0x2B, 0x3A);
/// Teks/ikon di atas isian coral: tinta gelap.
const ON_ACCENT: Color32 = Color32::from_rgb(0x2A, 0x11, 0x18);

// Ukuran bingkai jendela
const TITLE_H: f32 = 46.0;
const WIN_RADIUS: f32 = 16.0;

// ---------------------------------------------------------------------------
// Konfigurasi
// ---------------------------------------------------------------------------

#[derive(Serialize, Deserialize, Clone, Default)]
struct Item {
    path: String,
    name: String,
    #[serde(default)]
    fav: bool,
}

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
struct Config {
    library: Vec<Item>,
    /// Wallpaper terpilih untuk tiap monitor (urut kiri ke kanan). None = kosong.
    assigned: Vec<Option<String>>,
    pause_all: bool,
    free_on_pause: bool,
    autostart: bool,
    /// None = konfigurasi lama; pulihkan wallpaper yang sudah dipilih.
    wallpaper_enabled: Option<bool>,
    /// Pause saat laptop memakai baterai.
    pause_battery: bool,
    /// Widget desktop yang diaktifkan.
    widget_todo: bool,
    widget_notes: bool,
    /// Widget Pomodoro (kaca).
    widget_pomodoro: bool,
    /// Widget buatan pengguna yang diaktifkan (nama folder/berkas di widgets\user).
    widgets_on: Vec<String>,
    /// Salinan widget yang dibuat pengguna, mis. "rak~2" (data tiap salinan terpisah).
    widget_instances: Vec<String>,
    /// Matikan efek blur pada widget kaca (blur menambah beban GPU). Default: blur menyala.
    glass_no_blur: bool,
    /// Pause saat layar mati / monitor sleep.
    pause_screen_off: bool,
    /// Pause saat sesi Windows dikunci (Win+L).
    pause_lock: bool,
    /// Batas FPS: 0 = asli (tanpa batas), selain itu 15/24/30/60.
    fps: u32,
    /// "fill" (default, kosong dianggap fill), "fit", atau "stretch".
    scale: String,
    /// 0 = tanpa suara. Suara hanya keluar dari satu monitor.
    volume: u32,
}

fn config_path() -> PathBuf {
    let base = std::env::var("APPDATA").unwrap_or_else(|_| ".".into());
    PathBuf::from(base).join("Featherpaper").join("config.json")
}

fn load_config() -> Config {
    std::fs::read_to_string(config_path())
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn save_config(cfg: &Config) {
    let p = config_path();
    if let Some(dir) = p.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(t) = serde_json::to_string_pretty(cfg) {
        // Pembaca supervisor tidak boleh melihat JSON yang baru ditulis sebagian.
        let tmp = p.with_extension(format!("{}.tmp", std::process::id()));
        if std::fs::write(&tmp, t).is_ok() {
            if let Err(e) = std::fs::rename(&tmp, &p) {
                session_log(&format!("Gagal menyimpan konfigurasi: {e}"));
                let _ = std::fs::remove_file(tmp);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Sistem: monitor, engine, autostart
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct Mon {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    primary: bool,
}

unsafe extern "system" fn mon_cb(_m: HMONITOR, _dc: HDC, rc: *mut RECT, lparam: LPARAM) -> BOOL {
    let list = &mut *(lparam.0 as *mut Vec<RECT>);
    list.push(*rc);
    TRUE
}

/// Daftar monitor, urut dari kiri ke kanan (sama dengan urutan di engine).
fn list_monitors() -> Vec<Mon> {
    let mut list: Vec<RECT> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(HDC::default(), None, Some(mon_cb), LPARAM(&mut list as *mut Vec<RECT> as isize));
    }
    list.sort_by_key(|r| (r.left, r.top));
    let mons: Vec<Mon> = list
        .iter()
        .map(|r| Mon { x: r.left, y: r.top, w: r.right - r.left, h: r.bottom - r.top, primary: r.left == 0 && r.top == 0 })
        .collect();
    if mons.is_empty() {
        vec![Mon { x: 0, y: 0, w: 1920, h: 1080, primary: true }]
    } else {
        mons
    }
}

fn exe_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_default()
}

/// Hentikan engine: minta berhenti dengan rapi dulu (ikon tray ikut hilang), paksa kalau perlu.
fn stop_engine() {
    let _ = Command::new("taskkill")
        .args(["/IM", "featherpaper.exe"])
        .creation_flags(CREATE_NO_WINDOW)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    for _ in 0..10 {
        if !engine_running() {
            return;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    let _ = Command::new("taskkill")
        .args(["/F", "/IM", "featherpaper.exe"])
        .creation_flags(CREATE_NO_WINDOW)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

fn widget_exe() -> PathBuf {
    exe_dir().join("featherpaper-widget.exe")
}

/// Jalankan satu widget desktop ("todo", "notes", atau "pomodoro"). Satu nama = satu jendela (dijaga oleh widget-nya).
fn start_widget(name: &str) -> Result<(), String> {
    let exe = widget_exe();
    if !exe.exists() {
        return Err("featherpaper-widget.exe tidak ditemukan. Build widget belum ikut terpasang.".into());
    }
    Command::new(exe)
        .arg(name)
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Gagal menjalankan widget: {e}"))
}

/// Tutup widget: minta berhenti dengan rapi dulu, paksa kalau tidak mau. Jalan di thread terpisah.
/// Folder sementara untuk pratinjau langsung (PNG hasil potretan program widget + berkas `alive`).
/// Folder tanda "widget ditutup lewat tombol X" yang ditulis program widget.
fn widgets_run_dir() -> PathBuf {
    let base = std::env::var("APPDATA").unwrap_or_else(|_| ".".into());
    PathBuf::from(base).join("Featherpaper").join("widgets").join("run")
}

/// Matikan saklar widget yang ditutup pengguna lewat tombol X-nya (supaya tidak menyala lagi saat Windows start).
/// Hasil true kalau konfigurasi berubah.
fn sync_closed_widgets(cfg: &mut Config) -> bool {
    let Ok(rd) = std::fs::read_dir(widgets_run_dir()) else { return false };
    let mut changed = false;
    for e in rd.flatten() {
        let p = e.path();
        if p.extension().map_or(false, |x| x == "closed") {
            if let Some(stem) = p.file_stem().map(|s| s.to_string_lossy().to_string()) {
                if widget_is_on(cfg, &stem) {
                    set_widget_on(cfg, &stem, false);
                    changed = true;
                }
            }
            // Persist OFF before removing marker so the supervisor cannot resurrect it.
            if changed { save_config(cfg); }
            if let Some(stem) = p.file_stem().and_then(|s| s.to_str()) {
                if !widget_is_on(&load_config(), stem) { let _ = std::fs::remove_file(&p); }
            }
        }
    }
    changed
}

fn preview_dir() -> PathBuf {
    std::env::temp_dir().join("FeatherpaperPreview")
}

/// Jalankan program widget dalam mode pratinjau: ia memotret widget sungguhan ke PNG tiap 0,5 detik
/// selama berkas `alive` di folder pratinjau terus diperbarui. Aman dipanggil berulang (satu proses per widget).
#[allow(dead_code)]
fn start_preview(name: &str) {
    let exe = widget_exe();
    if !exe.exists() {
        return;
    }
    let out = preview_dir().join(format!("{name}.png"));
    let _ = Command::new(exe)
        .arg("--preview")
        .arg(name)
        .arg(out)
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

fn widget_window(name: &str) -> Option<HWND> {
    let title = HSTRING::from(format!("FeatherpaperWidget-{name}"));
    unsafe { FindWindowW(w!("FeatherpaperWidget"), &title).ok() }
}

fn session_log(msg: &str) {
    use std::io::Write;
    let dir = widgets_run_dir();
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("session.log")) {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs();
        let _ = writeln!(f, "[{now}] {msg}");
    }
}

fn stop_widget(name: String) {
    // Capture the original process handle BEFORE spawning the worker. Never kill a new
    // instance by searching for the same title after a delay.
    let Some(hwnd) = widget_window(&name) else { return };
    let mut pid = 0u32;
    let handle = unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 { return; }
        let h = OpenProcess(PROCESS_TERMINATE | PROCESS_ACCESS_RIGHTS(0x0010_0000), false, pid).ok();
        let _ = PostMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
        h.map(|h| h.0 as usize)
    };
    std::thread::spawn(move || {
        if let Some(raw) = handle {
            unsafe {
                let h = windows::Win32::Foundation::HANDLE(raw as *mut core::ffi::c_void);
                if WaitForSingleObject(h, 2100).0 == 258 {
                    session_log(&format!("Widget {name} tidak merespons; hentikan proses lama {pid}"));
                    let _ = TerminateProcess(h, 1);
                    let _ = WaitForSingleObject(h, 1000);
                }
                let _ = CloseHandle(h);
            }
        }
        if name == "dock" && !widget_is_on(&load_config(), "dock") && widget_window("dock").is_none() {
            let _ = Command::new(widget_exe()).arg("--restore-taskbar")
                .creation_flags(CREATE_NO_WINDOW).stdout(Stdio::null()).stderr(Stdio::null()).status();
        }
    });
}

/// Widget bawaan. todo/notes/pomodoro punya bendera sendiri di Config; yang lain disimpan di `widgets_on`.
const BUILTIN_WIDGETS: [&str; 8] = ["todo", "notes", "pomodoro", "rak", "rak-mini", "journal", "clock", "dock"];

fn widget_is_on(cfg: &Config, name: &str) -> bool {
    match name {
        "todo" => cfg.widget_todo,
        "notes" => cfg.widget_notes,
        "pomodoro" => cfg.widget_pomodoro,
        _ => cfg.widgets_on.iter().any(|n| n == name),
    }
}

fn set_widget_on(cfg: &mut Config, name: &str, on: bool) {
    match name {
        "todo" => cfg.widget_todo = on,
        "notes" => cfg.widget_notes = on,
        "pomodoro" => cfg.widget_pomodoro = on,
        _ => {
            cfg.widgets_on.retain(|n| n != name);
            if on {
                cfg.widgets_on.push(name.to_string());
            }
        }
    }
}

/// Folder widget buatan pengguna: %APPDATA%\Featherpaper\widgets\user (tidak hilang saat update).
fn user_widgets_dir() -> PathBuf {
    let base = std::env::var("APPDATA").unwrap_or_else(|_| ".".into());
    PathBuf::from(base).join("Featherpaper").join("widgets").join("user")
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

/// Folder data sebuah widget Rak di Dokumen\Featherpaper ("rak~2" -> "Rak-2", "rak-mini" -> "RakMini").
fn rak_data_dir(name: &str) -> Option<String> {
    let (base, inst) = match name.split_once('~') {
        Some((b, i)) => (b, Some(i)),
        None => (name, None),
    };
    let mut d = match base {
        "rak" => "Rak".to_string(),
        "rak-mini" => "RakMini".to_string(),
        _ => return None,
    };
    if let Some(i) = inst {
        d.push('-');
        d.push_str(i);
    }
    Some(d)
}

/// Folder data widget (sama dengan yang dipakai program widget): Dokumen\Featherpaper.
fn widget_data_root() -> PathBuf {
    let home = std::env::var("USERPROFILE").unwrap_or_default();
    let docs = PathBuf::from(&home).join("Documents");
    if !home.is_empty() && docs.exists() {
        docs.join("Featherpaper")
    } else {
        PathBuf::from(std::env::var("APPDATA").unwrap_or_default()).join("Featherpaper").join("data")
    }
}

/// Nama rak buatan pengguna (ditulis oleh widget Rak ke `.label.txt`). Kosong = pakai nama bawaan.
fn read_rak_label(name: &str) -> String {
    let Some(dir) = rak_data_dir(name) else { return String::new() };
    let t = std::fs::read_to_string(widget_data_root().join(dir).join(".label.txt")).unwrap_or_default();
    t.lines().next().unwrap_or("").trim().chars().take(40).collect()
}

#[derive(Clone)]
struct WidgetInfo {
    name: String,
    title: String,
    desc: String,
    preview: Option<PathBuf>,
    /// Buatan pengguna (bisa dihapus) atau bawaan.
    user: bool,
    /// File HTML yang dibuka (index.html untuk widget berbentuk folder).
    html: PathBuf,
    /// Nama widget dasar (sama dengan `name` kecuali untuk salinan, mis. "rak" untuk "rak~2").
    base: String,
    /// Widget ini boleh disalin (meta fp-multi="1").
    multi: bool,
    /// Ini salinan buatan pengguna dari widget bawaan.
    inst: bool,
}

fn widget_info(name: &str, html: &Path, user: bool) -> WidgetInfo {
    let text = std::fs::read_to_string(html).unwrap_or_default();
    let title = meta_content(&text, "fp-title").unwrap_or_else(|| name.to_string());
    let desc = meta_content(&text, "fp-desc").unwrap_or_default();
    let png = html.with_extension("png");
    let preview = if png.exists() { Some(png) } else { None };
    let multi = !user && meta_content(&text, "fp-multi").as_deref() == Some("1");
    WidgetInfo { name: name.to_string(), title, desc, preview, user, html: html.to_path_buf(), base: name.to_string(), multi, inst: false }
}

/// Baca daftar widget: yang bawaan (folder widgets di samping exe) lalu milik pengguna.
fn scan_widgets(instances: &[String]) -> Vec<WidgetInfo> {
    let mut out: Vec<WidgetInfo> = Vec::new();
    for name in BUILTIN_WIDGETS {
        let html = exe_dir().join("widgets").join(format!("{name}.html"));
        if html.exists() {
            let info = widget_info(name, &html, false);
            out.push(info.clone());
            if info.multi {
                // Salinan yang dibuat pengguna ikut ditampilkan tepat setelah widget dasarnya.
                let prefix = format!("{name}~");
                for inst_name in instances.iter().filter(|n| n.starts_with(&prefix)) {
                    let mut c = info.clone();
                    c.name = inst_name.clone();
                    c.title = format!("{} {}", info.title, &inst_name[prefix.len()..]);
                    c.inst = true;
                    out.push(c);
                }
            }
        }
    }
    if let Ok(rd) = std::fs::read_dir(user_widgets_dir()) {
        let mut found: Vec<WidgetInfo> = Vec::new();
        for e in rd.flatten() {
            let path = e.path();
            if path.is_dir() {
                let idx = path.join("index.html");
                if idx.exists() {
                    let name = e.file_name().to_string_lossy().to_string();
                    if out.iter().any(|w| w.name == name) { continue; }
                    let mut info = widget_info(&name, &idx, true);
                    let pv = path.join("preview.png");
                    if pv.exists() {
                        info.preview = Some(pv);
                    }
                    found.push(info);
                }
            } else if path.extension().map_or(false, |x| x.eq_ignore_ascii_case("html")) {
                let name = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                if !name.is_empty() && !out.iter().any(|w| w.name == name) {
                    found.push(widget_info(&name, &path, true));
                }
            }
        }
        found.sort_by(|a, b| a.name.cmp(&b.name));
        out.extend(found);
    }
    out
}

/// Nama aman untuk nama berkas/folder dan judul jendela: huruf kecil, angka, - dan _.
fn safe_widget_name(s: &str) -> String {
    let mut out: String = s
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c.to_ascii_lowercase() } else { '-' })
        .collect();
    out = out.trim_matches('-').to_string();
    if out.is_empty() {
        out = "widget".into();
    }
    out
}

/// Salinan widget bawaan di folder pengguna (hasil impor lama: "<nama>-user", atau nama yang sama).
fn is_builtin_duplicate(name: &str) -> bool {
    BUILTIN_WIDGETS.iter().any(|b| name == *b || name == format!("{b}-user"))
}

/// Hapus berkas widget buatan pengguna (hanya di dalam folder widget pengguna).
fn delete_user_widget_files(info: &WidgetInfo) {
    let root = user_widgets_dir();
    if !info.html.starts_with(&root) {
        return;
    }
    let is_index = info.html.file_name().map_or(false, |f| f == "index.html");
    if is_index {
        if let Some(dir) = info.html.parent() {
            if dir != root.as_path() {
                let _ = std::fs::remove_dir_all(dir);
            }
        }
    } else {
        let _ = std::fs::remove_file(&info.html);
        let _ = std::fs::remove_file(info.html.with_extension("png"));
    }
}

/// Salin satu file .html (dan .png di sampingnya sebagai preview) ke folder widget pengguna.
fn import_widget_html(src: &Path) -> Result<String, String> {
    let stem = src.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let name = safe_widget_name(&stem);
    if BUILTIN_WIDGETS.contains(&name.as_str()) {
        return Err("Nama itu dipakai widget bawaan, jadi tidak perlu ditambahkan lagi. Ganti nama berkasnya kalau ini widget lain.".into());
    }
    let dir = user_widgets_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("Gagal membuat folder widget: {e}"))?;
    std::fs::copy(src, dir.join(format!("{name}.html"))).map_err(|e| format!("Gagal menyalin widget: {e}"))?;
    let png = src.with_extension("png");
    if png.exists() {
        let _ = std::fs::copy(&png, dir.join(format!("{name}.png")));
    }
    Ok(name)
}

fn copy_dir_all(src: &Path, dst: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for e in std::fs::read_dir(src)? {
        let e = e?;
        let to = dst.join(e.file_name());
        if e.file_type()?.is_dir() {
            copy_dir_all(&e.path(), &to)?;
        } else {
            std::fs::copy(e.path(), &to)?;
        }
    }
    Ok(())
}

/// Salin satu folder widget (harus punya index.html; preview.png opsional) ke folder widget pengguna.
fn import_widget_folder(src: &Path) -> Result<String, String> {
    if !src.join("index.html").exists() {
        return Err("Folder itu tidak punya index.html.".into());
    }
    let raw = src.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let name = safe_widget_name(&raw);
    if BUILTIN_WIDGETS.contains(&name.as_str()) {
        return Err("Nama folder itu dipakai widget bawaan. Ganti nama foldernya dulu.".into());
    }
    let dst = user_widgets_dir().join(&name);
    copy_dir_all(src, &dst).map_err(|e| format!("Gagal menyalin folder widget: {e}"))?;
    Ok(name)
}

/// Potong teks dengan "…" supaya muat dalam lebar tertentu.
fn fit_text(p: &egui::Painter, s: &str, font: FontId, max_w: f32) -> String {
    if text_w(p, s, font.clone()) <= max_w {
        return s.to_string();
    }
    let mut chars: Vec<char> = s.chars().collect();
    while !chars.is_empty() {
        chars.pop();
        let mut t: String = chars.iter().collect();
        t.push('…');
        if text_w(p, &t, font.clone()) <= max_w {
            return t;
        }
    }
    "…".to_string()
}

fn engine_running() -> bool {
    Command::new("tasklist")
        .args(["/FI", "IMAGENAME eq featherpaper.exe", "/NH"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).to_lowercase().contains("featherpaper.exe"))
        .unwrap_or(false)
}

/// Jalankan engine sesuai konfigurasi. Ok(true) = jalan, Ok(false) = belum ada wallpaper dipilih.
fn start_engine(cfg: &Config, n_mon: usize) -> Result<bool, String> {
    let videos: Vec<String> = (0..n_mon)
        .map(|i| {
            cfg.assigned
                .get(i)
                .cloned()
                .flatten()
                .filter(|p| std::path::Path::new(p).exists())
                .unwrap_or_else(|| "-".to_string())
        })
        .collect();
    if videos.iter().all(|v| v == "-") {
        return Ok(false);
    }
    let mut cmd = Command::new(exe_dir().join("featherpaper.exe"));
    cmd.args(&videos);
    if cfg.pause_all {
        cmd.arg("--pause-all");
    }
    if cfg.free_on_pause {
        cmd.arg("--free-on-pause");
    }
    if cfg.pause_battery {
        cmd.arg("--pause-battery");
    }
    if cfg.pause_screen_off {
        cmd.arg("--pause-screen-off");
    }
    if cfg.pause_lock {
        cmd.arg("--pause-lock");
    }
    if cfg.fps > 0 {
        cmd.arg("--fps").arg(cfg.fps.clamp(15, 120).to_string());
    }
    let scale = match cfg.scale.as_str() {
        "fit" => "fit",
        "stretch" => "stretch",
        _ => "fill",
    };
    cmd.arg("--scale").arg(scale);
    if cfg.volume > 0 {
        cmd.arg("--volume").arg(cfg.volume.min(100).to_string());
    }
    let dir = widgets_run_dir();
    let _ = std::fs::create_dir_all(&dir);
    let stderr = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("wallpaper.log"))
        .map(Stdio::from).unwrap_or_else(|_| Stdio::null());
    cmd.creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(stderr)
        .spawn()
        .map(|_| true)
        .map_err(|e| format!("gagal menjalankan engine: {e}"))
}

/// Restore saved desktop session on launch, login, and installer upgrade.
fn restore_session() {
    // Login, installer and UI launch may overlap. Only one restore session runs at once.
    let Ok(guard) = (unsafe { CreateMutexW(None, false, w!("Local\\FeatherpaperRestoreSession")) }) else { return; };
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        unsafe { let _ = CloseHandle(guard); }
        return;
    }
    let cfg = load_config();
    if cfg.wallpaper_enabled != Some(false) && !engine_running() {
        match start_engine(&cfg, list_monitors().len()) {
            Ok(true) => session_log("Wallpaper dipulihkan"),
            Ok(false) => session_log("Tidak ada wallpaper valid yang dipilih"),
            Err(e) => session_log(&e),
        }
    }
    // Dedicated lightweight process; its mutex prevents duplicate supervisors.
    match std::env::current_exe().and_then(|exe| Command::new(exe)
        .arg("--widget-supervisor").creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn()) {
        Ok(_) => {},
        Err(e) => session_log(&format!("Gagal menjalankan supervisor: {e}")),
    }
    unsafe { let _ = CloseHandle(guard); }
}

/// Only restart widgets that are explicitly enabled, never those closed with X.
/// A missing window is not proof of a crash; allow startup time and use backoff.
fn widget_supervisor() {
    let guard = unsafe { CreateMutexW(None, false, w!("Local\\FeatherpaperWidgetSupervisor")) };
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS || guard.is_err() { return; }
    session_log("Supervisor widget aktif");
    let mut attempts: HashMap<String, (Instant, u32)> = HashMap::new();
    loop {
        let cfg = load_config();
        // Independent safety net: do not leave Windows without a taskbar during
        // retry backoff, including when Dock was closed or killed unexpectedly.
        let marker = config_path().with_file_name("taskbar-state.txt");
        if marker.exists() && widget_window("dock").is_none() {
            let _ = Command::new(widget_exe()).arg("--restore-taskbar").creation_flags(CREATE_NO_WINDOW)
                .stdout(Stdio::null()).stderr(Stdio::null()).status();
        }
        let mut names: Vec<String> = BUILTIN_WIDGETS.iter().filter(|n| widget_is_on(&cfg, n)).map(|n| n.to_string()).collect();
        names.extend(cfg.widgets_on.iter().filter(|n| !BUILTIN_WIDGETS.contains(&n.as_str())).cloned());
        names.sort(); names.dedup();
        attempts.retain(|n, _| names.contains(n));
        for name in names {
            if widgets_run_dir().join(format!("{name}.closed")).exists() { continue; }
            if widget_window(&name).is_some() {
                if attempts.get(&name).map_or(false, |(t, _)| t.elapsed() >= Duration::from_secs(30)) { attempts.remove(&name); }
                continue;
            }
            let retry = attempts.get(&name).map_or(true, |(t, count)| t.elapsed() >= Duration::from_secs(if *count < 3 { 15 } else { 120 }));
            if !retry { continue; }
            // Re-read immediately before launch, in case the user just switched it off.
            if !widget_is_on(&load_config(), &name) || widgets_run_dir().join(format!("{name}.closed")).exists() { continue; }
            let count = attempts.get(&name).map_or(1, |(_, c)| c.saturating_add(1));
            attempts.insert(name.clone(), (Instant::now(), count));
            match start_widget(&name) {
                Ok(()) => session_log(&format!("Mulai/pulihkan widget {name} (percobaan {count})")),
                Err(e) => session_log(&format!("{name}: {e}")),
            }
            // Avoid a burst of WebView2 initializations after login/upgrade.
            std::thread::sleep(Duration::from_millis(500));
        }
        std::thread::sleep(Duration::from_secs(3));
    }
}

fn set_autostart(on: bool) -> std::io::Result<()> {
    use winreg::{enums::*, RegKey};
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let (key, _) = hkcu.create_subkey(RUN_KEY)?;
    if on {
        let exe = std::env::current_exe()?;
        key.set_value(RUN_VALUE, &format!("\"{}\" --autostart", exe.display()))
    } else {
        match key.delete_value(RUN_VALUE) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }
}

// ---------------------------------------------------------------------------
// Thumbnail (frame pertama diambil lewat mpv, disimpan kecil di %APPDATA%)
// ---------------------------------------------------------------------------

fn thumbs_dir() -> PathBuf {
    config_path().parent().map(|d| d.join("thumbs")).unwrap_or_default()
}

fn thumb_path(item_path: &str) -> PathBuf {
    let h = item_path
        .bytes()
        .fold(0xcbf29ce484222325u64, |a, b| (a ^ b as u64).wrapping_mul(0x100000001b3));
    // Akhiran -v2: thumbnail lama (320x180, aliasing) tidak dipakai lagi dan dibuat ulang dengan kualitas lebih baik.
    thumbs_dir().join(format!("{h:016x}-v2.png"))
}

/// Ambil satu frame dengan mpv, kecilkan (Lanczos) ke maksimal 640x360, simpan sebagai PNG.
fn make_thumb(item_path: &str) {
    if is_html(item_path) {
        return; // tidak ada frame yang bisa diambil mpv dari halaman web
    }
    let out = thumb_path(item_path);
    if out.exists() {
        return;
    }
    let tmp = thumbs_dir().join(format!("tmp_{}", out.file_stem().unwrap_or_default().to_string_lossy()));
    let _ = std::fs::create_dir_all(&tmp);
    let _ = Command::new(exe_dir().join("mpv.exe"))
        .args([
            "--no-config",
            "--no-audio",
            "--hwdec=no",
            "--start=10%",
            "--frames=1",
            "--vo=image",
            "--vo-image-format=png",
            "--really-quiet",
            "--no-terminal",
        ])
        .arg(format!("--vo-image-outdir={}", tmp.display()))
        .arg(item_path)
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    if let Ok(bytes) = std::fs::read(tmp.join("00000001.png")) {
        if let Ok(img) = image::load_from_memory(&bytes) {
            // resize + Lanczos3 (bukan thumbnail(): algoritma cepatnya menimbulkan tepi bergerigi/pecah). Tidak diperbesar.
            let (iw, ih) = (img.width(), img.height());
            let small = if iw > 640 || ih > 360 { img.resize(640, 360, image::imageops::FilterType::Lanczos3) } else { img };
            let _ = small.save(&out);
        }
    }
    let _ = std::fs::remove_dir_all(&tmp);
}

fn path_hash(s: &str) -> u64 {
    s.bytes().fold(0xcbf29ce484222325u64, |a, b| (a ^ b as u64).wrapping_mul(0x100000001b3))
}

/// Folder salinan wallpaper milik aplikasi. File asli boleh dihapus; wallpaper tetap jalan dari sini.
fn library_dir() -> PathBuf {
    config_path().parent().map(|d| d.join("library")).unwrap_or_default()
}

fn in_library(p: &str) -> bool {
    Path::new(p).starts_with(library_dir())
}

fn cache_dest(orig: &str) -> PathBuf {
    let ext = Path::new(orig)
        .extension()
        .map(|e| e.to_string_lossy().to_string())
        .unwrap_or_default();
    library_dir().join(format!("{:016x}.{}", path_hash(orig), ext))
}

/// Salin file ke folder library. Mengembalikan path salinan.
fn import_file(orig: &str) -> Result<String, String> {
    let dest = cache_dest(orig);
    if dest.exists() {
        return Ok(dest.to_string_lossy().to_string());
    }
    std::fs::create_dir_all(library_dir()).map_err(|e| format!("gagal membuat folder library: {e}"))?;
    let tmp = dest.with_extension("part");
    std::fs::copy(orig, &tmp).map_err(|e| format!("gagal menyalin file: {e}"))?;
    std::fs::rename(&tmp, &dest).map_err(|e| format!("gagal menyimpan salinan: {e}"))?;
    Ok(dest.to_string_lossy().to_string())
}

/// Ambil beberapa detik pertama sebagai deretan frame kecil (untuk preview di kartu).
fn make_preview(item_path: &str) -> Vec<egui::ColorImage> {
    if is_html(item_path) {
        return Vec::new();
    }
    let tmp = thumbs_dir().join(format!("pv_{:016x}", path_hash(item_path)));
    let _ = std::fs::remove_dir_all(&tmp);
    let _ = std::fs::create_dir_all(&tmp);
    let is_img = kind_of(item_path) == 2;
    let mut cmd = Command::new(exe_dir().join("mpv.exe"));
    cmd.args([
        "--no-config",
        "--no-audio",
        "--hwdec=no",
        "--untimed",
        "--really-quiet",
        "--no-terminal",
        "--vo=image",
        "--vo-image-format=png",
    ]);
    if is_img {
        cmd.args(["--frames=1", "--vf=scale=480:-2"]);
    } else {
        cmd.args(["--frames=36", "--vf=fps=10,scale=420:-2"]);
    }
    let _ = cmd
        .arg(format!("--vo-image-outdir={}", tmp.display()))
        .arg(item_path)
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    let mut files: Vec<PathBuf> = std::fs::read_dir(&tmp)
        .map(|rd| {
            rd.filter_map(|e| e.ok())
                .map(|e| e.path())
                .filter(|p| p.extension().and_then(|x| x.to_str()) == Some("png"))
                .collect()
        })
        .unwrap_or_default();
    files.sort();
    let mut out = Vec::new();
    for fpath in files.into_iter().take(36) {
        if let Ok(bytes) = std::fs::read(&fpath) {
            if let Ok(img) = image::load_from_memory(&bytes) {
                let img = img.to_rgba8();
                let (w, h) = (img.width() as usize, img.height() as usize);
                out.push(egui::ColorImage::from_rgba_unmultiplied([w, h], img.as_raw()));
            }
        }
    }
    let _ = std::fs::remove_dir_all(&tmp);
    out
}

/// Buat thumbnail untuk daftar file satu per satu di thread latar, lalu minta UI menggambar ulang.
fn spawn_thumbs(paths: Vec<String>, ctx: egui::Context) {
    if paths.is_empty() {
        return;
    }
    std::thread::spawn(move || {
        for p in paths {
            make_thumb(&p);
            ctx.request_repaint();
        }
    });
}

// ---------------------------------------------------------------------------
// Aplikasi
// ---------------------------------------------------------------------------

/// Buang karakter yang tidak ada di font (emoji, simbol) dan rapikan spasi.
fn clean_name(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric() || c.is_ascii_punctuation() || *c == ' ')
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn shorten(s: &str, max: usize) -> String {
    if s.chars().count() > max {
        s.chars().take(max.saturating_sub(1)).collect::<String>() + "…"
    } else {
        s.to_string()
    }
}

fn file_info(path: &str) -> String {
    let ext = Path::new(path)
        .extension()
        .map(|e| e.to_string_lossy().to_uppercase())
        .unwrap_or_default();
    match std::fs::metadata(path) {
        Ok(m) => {
            let mb = m.len() as f64 / 1_048_576.0;
            if mb >= 1.0 {
                format!("{ext} · {mb:.0} MB")
            } else {
                format!("{ext} · {:.0} KB", m.len() as f64 / 1024.0)
            }
        }
        Err(_) => ext,
    }
}

/// Wallpaper web (.html/.htm): tidak disalin ke library karena halaman memuat file lain di folder aslinya.
fn is_html(path: &str) -> bool {
    let p = path.to_lowercase();
    p.ends_with(".html") || p.ends_with(".htm")
}

/// 0 = video, 1 = GIF, 2 = gambar, 3 = web (HTML).
fn kind_of(path: &str) -> u8 {
    let ext = Path::new(path)
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "gif" => 1,
        "jpg" | "jpeg" | "png" | "bmp" | "webp" => 2,
        "html" | "htm" => 3,
        _ => 0,
    }
}

type Thumb = (egui::TextureHandle, f32, f32);

// ---------------------------------------------------------------------------
// Alat gambar: warna, bentuk, gradasi
// ---------------------------------------------------------------------------

fn a(c: Color32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), alpha)
}

fn lerp_c(x: Color32, y: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let l = |p: u8, q: u8| (p as f32 + (q as f32 - p as f32) * t).round() as u8;
    Color32::from_rgba_premultiplied(l(x.r(), y.r()), l(x.g(), y.g()), l(x.b(), y.b()), l(x.a(), y.a()))
}

fn f(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}
fn fb(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semibold".into()))
}
fn fm(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}

fn text_w(p: &egui::Painter, text: &str, font: FontId) -> f32 {
    p.layout_no_wrap(text.to_string(), font, TEXT).size().x
}

/// Teks satu baris yang dipotong dengan "…" kalau melebihi lebar.
fn trunc_galley(p: &egui::Painter, text: &str, font: FontId, color: Color32, max_w: f32) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::single_section(text.to_string(), egui::text::TextFormat::simple(font, color));
    job.wrap = egui::text::TextWrapping {
        max_width: max_w.max(10.0),
        max_rows: 1,
        break_anywhere: true,
        overflow_character: Some('…'),
    };
    p.layout_job(job)
}

fn draw_trunc(p: &egui::Painter, pos: Pos2, text: &str, font: FontId, color: Color32, max_w: f32) {
    let g = trunc_galley(p, text, font, color, max_w);
    p.galley(pos, g, color);
}

/// Titik-titik tepi persegi bersudut membulat (urutan sudut: kiri-atas, kanan-atas, kanan-bawah, kiri-bawah).
fn rounded_points(r: Rect, c: [f32; 4], seg: usize) -> Vec<Pos2> {
    let mut v = Vec::new();
    let corners = [
        (pos2(r.min.x + c[0], r.min.y + c[0]), PI, c[0]),
        (pos2(r.max.x - c[1], r.min.y + c[1]), 1.5 * PI, c[1]),
        (pos2(r.max.x - c[2], r.max.y - c[2]), 0.0, c[2]),
        (pos2(r.min.x + c[3], r.max.y - c[3]), 0.5 * PI, c[3]),
    ];
    for (center, a0, rad) in corners {
        if rad <= 0.0 {
            v.push(center);
            continue;
        }
        for i in 0..=seg {
            let ang = a0 + 0.5 * PI * (i as f32) / (seg as f32);
            v.push(center + vec2(ang.cos(), ang.sin()) * rad);
        }
    }
    v
}

/// Isi poligon cembung dengan warna per titik (gradasi) dan/atau tekstur. Dasarnya kipas segitiga dari pusat.
fn fill_poly(
    p: &egui::Painter,
    pts: &[Pos2],
    tex: Option<(egui::TextureId, Rect, Rect)>, // (id, uv, rect tujuan)
    color: &dyn Fn(Pos2) -> Color32,
) {
    if pts.len() < 3 {
        return;
    }
    let mut mesh = match tex {
        Some((id, _, _)) => egui::Mesh::with_texture(id),
        None => egui::Mesh::default(),
    };
    let uv_of = |pos: Pos2| -> Pos2 {
        match tex {
            Some((_, uv, dest)) => {
                let tx = (pos.x - dest.min.x) / dest.width();
                let ty = (pos.y - dest.min.y) / dest.height();
                pos2(uv.min.x + tx * uv.width(), uv.min.y + ty * uv.height())
            }
            None => egui::epaint::WHITE_UV,
        }
    };
    let n = pts.len();
    let mut cx = 0.0;
    let mut cy = 0.0;
    for q in pts {
        cx += q.x;
        cy += q.y;
    }
    let center = pos2(cx / n as f32, cy / n as f32);
    mesh.vertices.push(egui::epaint::Vertex { pos: center, uv: uv_of(center), color: color(center) });
    for q in pts {
        mesh.vertices.push(egui::epaint::Vertex { pos: *q, uv: uv_of(*q), color: color(*q) });
    }
    for i in 0..n {
        mesh.add_triangle(0, (1 + i) as u32, (1 + (i + 1) % n) as u32);
    }
    p.add(egui::Shape::mesh(mesh));
}

fn hand(ui: &egui::Ui, resp: &egui::Response) {
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
}

/// Cincin fokus untuk navigasi keyboard (Tab, lalu Enter/Spasi): terlihat di atas semua latar.
fn focus_ring(p: &egui::Painter, resp: &egui::Response, rad: f32) {
    if resp.has_focus() {
        p.rect_stroke(resp.rect.expand(3.0), rad + 3.0, Stroke::new(2.5_f32, TEXT));
    }
}

// ---------------------------------------------------------------------------
// Ikon (digambar dengan painter di kotak 24x24)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq)]
enum Ic {
    Library,
    Display,
    Heart,
    HeartFill,
    Sliders,
    Search,
    Plus,
    Upload,
    Trash,
    Play,
    Pause,
    Next,
    Prev,
    Volume,
    VolumeOff,
    Gauge,
    Battery,
    Power,
    Gamepad,
    Info,
    Gear,
    Chip,
    Grid,
    Scale,
    PauseBars,
    BatteryPlus,
    PlayOutline,
    Check,
    Stop,
}

fn arc_pts(c: Pos2, r: f32, a0: f32, a1: f32, n: usize) -> Vec<Pos2> {
    (0..=n)
        .map(|i| {
            let t = a0 + (a1 - a0) * i as f32 / n as f32;
            c + vec2(t.cos(), t.sin()) * r
        })
        .collect()
}

fn draw_icon(p: &egui::Painter, c: Pos2, size: f32, ic: Ic, col: Color32) {
    let s = size / 24.0;
    let pt = |x: f32, y: f32| pos2(c.x + (x - 12.0) * s, c.y + (y - 12.0) * s);
    let st = Stroke::new((1.7 * s).max(1.1), col);
    let line = |pts: &[(f32, f32)]| {
        let v: Vec<Pos2> = pts.iter().map(|(x, y)| pt(*x, *y)).collect();
        p.add(egui::Shape::line(v, st));
    };
    let rect = |x0: f32, y0: f32, x1: f32, y1: f32| Rect::from_min_max(pt(x0, y0), pt(x1, y1));
    match ic {
        Ic::Library => {
            p.rect_stroke(rect(3.5, 5.0, 20.5, 19.0), 3.0 * s, st);
            p.circle_stroke(pt(9.0, 10.0), 1.6 * s, st);
            line(&[(4.0, 17.0), (9.5, 12.5), (13.0, 15.5), (16.0, 13.0), (20.0, 16.5)]);
        }
        Ic::Display => {
            p.rect_stroke(rect(3.0, 4.5, 21.0, 16.5), 2.5 * s, st);
            line(&[(12.0, 16.5), (12.0, 20.0)]);
            line(&[(8.0, 20.0), (16.0, 20.0)]);
        }
        Ic::Heart | Ic::HeartFill => {
            let hs = size / 36.0;
            let pts: Vec<Pos2> = (0..48)
                .map(|i| {
                    let t = i as f32 / 48.0 * 2.0 * PI;
                    let x = 16.0 * t.sin().powi(3);
                    let y = -(13.0 * t.cos() - 5.0 * (2.0 * t).cos() - 2.0 * (3.0 * t).cos() - (4.0 * t).cos());
                    pos2(c.x + x * hs, c.y + (y - 2.5) * hs)
                })
                .collect();
            if ic == Ic::HeartFill {
                fill_poly(p, &pts, None, &|_| col);
            } else {
                p.add(egui::Shape::closed_line(pts, st));
            }
        }
        Ic::Sliders => {
            line(&[(4.0, 7.0), (20.0, 7.0)]);
            line(&[(4.0, 12.0), (20.0, 12.0)]);
            line(&[(4.0, 17.0), (20.0, 17.0)]);
            for (x, y) in [(15.0, 7.0), (8.5, 12.0), (16.0, 17.0)] {
                p.circle_filled(pt(x, y), 2.9 * s, BG);
                p.circle_stroke(pt(x, y), 2.4 * s, st);
            }
        }
        Ic::Search => {
            p.circle_stroke(pt(10.5, 10.5), 6.0 * s, st);
            line(&[(15.0, 15.0), (20.0, 20.0)]);
        }
        Ic::Plus => {
            line(&[(12.0, 5.0), (12.0, 19.0)]);
            line(&[(5.0, 12.0), (19.0, 12.0)]);
        }
        Ic::Upload => {
            line(&[(12.0, 16.0), (12.0, 5.0)]);
            line(&[(8.0, 9.0), (12.0, 5.0), (16.0, 9.0)]);
            line(&[(5.0, 15.0), (5.0, 19.0), (19.0, 19.0), (19.0, 15.0)]);
        }
        Ic::Trash => {
            line(&[(4.5, 7.0), (19.5, 7.0)]);
            line(&[(9.0, 7.0), (9.0, 4.5), (15.0, 4.5), (15.0, 7.0)]);
            line(&[(6.5, 7.0), (7.5, 20.0), (16.5, 20.0), (17.5, 7.0)]);
        }
        Ic::Play => {
            p.add(egui::Shape::convex_polygon(vec![pt(8.0, 5.0), pt(8.0, 19.0), pt(19.5, 12.0)], col, Stroke::NONE));
        }
        Ic::Pause => {
            p.rect_filled(rect(6.5, 5.0, 10.5, 19.0), 1.2 * s, col);
            p.rect_filled(rect(13.5, 5.0, 17.5, 19.0), 1.2 * s, col);
        }
        Ic::Next => {
            p.add(egui::Shape::convex_polygon(vec![pt(6.0, 6.0), pt(6.0, 18.0), pt(15.0, 12.0)], col, Stroke::NONE));
            p.rect_filled(rect(16.5, 6.0, 19.0, 18.0), 1.0 * s, col);
        }
        Ic::Prev => {
            p.add(egui::Shape::convex_polygon(vec![pt(18.0, 6.0), pt(18.0, 18.0), pt(9.0, 12.0)], col, Stroke::NONE));
            p.rect_filled(rect(5.0, 6.0, 7.5, 18.0), 1.0 * s, col);
        }
        Ic::Volume | Ic::VolumeOff => {
            let poly: Vec<Pos2> = [(4.0, 10.0), (8.0, 10.0), (13.0, 5.5), (13.0, 18.5), (8.0, 14.0), (4.0, 14.0)]
                .iter()
                .map(|(x, y)| pt(*x, *y))
                .collect();
            p.add(egui::Shape::closed_line(poly, st));
            if ic == Ic::Volume {
                let arc = arc_pts(pt(13.0, 12.0), 5.0 * s, -0.75, 0.75, 8);
                p.add(egui::Shape::line(arc, st));
                let arc2 = arc_pts(pt(13.0, 12.0), 8.5 * s, -0.7, 0.7, 10);
                p.add(egui::Shape::line(arc2, st));
            } else {
                line(&[(16.5, 9.5), (21.0, 14.5)]);
                line(&[(21.0, 9.5), (16.5, 14.5)]);
            }
        }
        Ic::Gauge => {
            let arc = arc_pts(pt(12.0, 15.0), 8.5 * s, PI, 2.0 * PI, 16);
            p.add(egui::Shape::line(arc, st));
            line(&[(12.0, 15.0), (16.0, 9.5)]);
            p.circle_filled(pt(12.0, 15.0), 1.4 * s, col);
        }
        Ic::Battery => {
            p.rect_stroke(rect(2.5, 7.5, 19.0, 16.5), 2.0 * s, st);
            p.rect_filled(rect(19.8, 10.5, 21.8, 13.5), 0.8 * s, col);
            p.rect_filled(rect(5.0, 10.0, 12.0, 14.0), 0.8 * s, col);
        }
        Ic::Power => {
            let arc = arc_pts(pt(12.0, 13.0), 7.0 * s, -PI / 2.0 + 0.75, -PI / 2.0 + 2.0 * PI - 0.75, 20);
            p.add(egui::Shape::line(arc, st));
            line(&[(12.0, 4.0), (12.0, 12.0)]);
        }
        Ic::Gamepad => {
            p.rect_stroke(rect(2.5, 7.5, 21.5, 17.5), 5.0 * s, st);
            line(&[(8.0, 10.5), (8.0, 14.5)]);
            line(&[(6.0, 12.5), (10.0, 12.5)]);
            p.circle_filled(pt(15.5, 11.2), 1.1 * s, col);
            p.circle_filled(pt(18.0, 13.8), 1.1 * s, col);
        }
        Ic::Check => {
            line(&[(5.0, 12.5), (10.0, 17.5), (19.0, 7.0)]);
        }
        Ic::Gear => {
            let mut pts: Vec<Pos2> = Vec::new();
            for k in 0..8 {
                let base = k as f32 * PI / 4.0;
                for (da, r) in [(-0.30_f32, 7.4_f32), (-0.19, 9.6), (0.19, 9.6), (0.30, 7.4)] {
                    let ang = base + da;
                    pts.push(pt(12.0 + r * ang.cos(), 12.0 + r * ang.sin()));
                }
            }
            p.add(egui::Shape::closed_line(pts, st));
            p.circle_stroke(pt(12.0, 12.0), 3.2 * s, st);
        }
        Ic::Chip => {
            p.rect_stroke(rect(6.5, 6.5, 17.5, 17.5), 2.5 * s, st);
            p.rect_stroke(rect(9.5, 9.5, 14.5, 14.5), 1.0 * s, st);
            for v in [9.0_f32, 12.0, 15.0] {
                line(&[(v, 3.5), (v, 6.5)]);
                line(&[(v, 17.5), (v, 20.5)]);
                line(&[(3.5, v), (6.5, v)]);
                line(&[(17.5, v), (20.5, v)]);
            }
        }
        Ic::Grid => {
            for (x, y) in [(3.5_f32, 3.5_f32), (13.5, 3.5), (3.5, 13.5), (13.5, 13.5)] {
                p.rect_stroke(rect(x, y, x + 7.0, y + 7.0), 2.2 * s, st);
            }
        }
        Ic::Scale => {
            p.rect_stroke(rect(3.0, 4.0, 21.0, 17.0), 2.5 * s, st);
            line(&[(12.0, 17.0), (12.0, 20.5)]);
            line(&[(8.0, 20.5), (16.0, 20.5)]);
            line(&[(8.0, 11.0), (8.0, 8.0), (11.0, 8.0)]);
            line(&[(16.0, 10.0), (16.0, 13.0), (13.0, 13.0)]);
        }
        Ic::PauseBars => {
            p.rect_stroke(rect(6.0, 4.0, 10.5, 20.0), 2.0 * s, st);
            p.rect_stroke(rect(13.5, 4.0, 18.0, 20.0), 2.0 * s, st);
        }
        Ic::BatteryPlus => {
            p.rect_stroke(rect(5.0, 6.5, 19.0, 20.5), 3.0 * s, st);
            p.rect_filled(rect(9.5, 3.5, 14.5, 6.5), 1.0 * s, col);
            line(&[(12.0, 10.5), (12.0, 16.5)]);
            line(&[(9.0, 13.5), (15.0, 13.5)]);
        }
        Ic::PlayOutline => {
            let v: Vec<Pos2> = [(8.0_f32, 5.0_f32), (8.0, 19.0), (19.0, 12.0)].iter().map(|(x, y)| pt(*x, *y)).collect();
            p.add(egui::Shape::closed_line(v, st));
        }
        Ic::Stop => {
            p.rect_filled(rect(6.5, 6.5, 17.5, 17.5), 2.5 * s, col);
        }
        Ic::Info => {
            p.circle_stroke(pt(12.0, 12.0), 8.5 * s, st);
            line(&[(12.0, 11.0), (12.0, 16.5)]);
            p.circle_filled(pt(12.0, 7.8), 1.0 * s, col);
        }
    }
}

// ---------------------------------------------------------------------------
// Widget buatan sendiri
// ---------------------------------------------------------------------------

fn btn_w(p: &egui::Painter, label: &str, icon: bool, pad: f32) -> f32 {
    pad * 2.0 + if icon { 26.0 } else { 0.0 } + text_w(p, label, fb(13.5))
}

/// Tombol utama: coral rata, teks tinta.
fn gradient_button_at(ui: &mut egui::Ui, rect: Rect, id: Id, label: &str, icon: Option<Ic>) -> egui::Response {
    let resp = ui.interact(rect, id, Sense::click());
    hand(ui, &resp);
    let p = ui.painter().clone();
    let rad = rect.height() / 2.0;
    let down = resp.is_pointer_button_down_on();
    let fill = if down {
        CORAL_P
    } else if resp.hovered() {
        CORAL_H
    } else {
        CORAL
    };
    let r = rect;
    p.rect_filled(r, rad, fill);
    let g = p.layout_no_wrap(label.to_string(), fb(13.5), ON_ACCENT);
    let iw = if icon.is_some() { 26.0 } else { 0.0 };
    let mut x = r.center().x - (iw + g.size().x) / 2.0;
    if let Some(ic) = icon {
        draw_icon(&p, pos2(x + 9.0, r.center().y), 18.0, ic, ON_ACCENT);
        x += iw;
    }
    p.galley(pos2(x, r.center().y - g.size().y / 2.0), g, ON_ACCENT);
    focus_ring(&p, &resp, rad);
    resp
}

/// Tombol sekunder: tepi tinta 2px, isi transparan.
fn ghost_button_at(ui: &mut egui::Ui, rect: Rect, id: Id, label: &str, icon: Option<Ic>) -> egui::Response {
    let resp = ui.interact(rect, id, Sense::click());
    hand(ui, &resp);
    let p = ui.painter().clone();
    let rad = rect.height() / 2.0;
    let down = resp.is_pointer_button_down_on();
    let bg = if down {
        a(TEXT, 40)
    } else if resp.hovered() {
        a(TEXT, 22)
    } else {
        a(TEXT, 0)
    };
    let r = rect;
    p.rect_filled(r, rad, bg);
    p.rect_stroke(r, rad, Stroke::new(2.0_f32, TEXT));
    let g = p.layout_no_wrap(label.to_string(), fb(13.5), TEXT);
    let iw = if icon.is_some() { 26.0 } else { 0.0 };
    let mut x = r.center().x - (iw + g.size().x) / 2.0;
    if let Some(ic) = icon {
        draw_icon(&p, pos2(x + 9.0, r.center().y), 17.0, ic, TEXT);
        x += iw;
    }
    p.galley(pos2(x, r.center().y - g.size().y / 2.0), g, TEXT);
    focus_ring(&p, &resp, rad);
    resp
}

/// Tombol lembut lebar (mis. "Hentikan" di sidebar): putih transparan, sudut besar.
fn soft_button_at(ui: &mut egui::Ui, rect: Rect, id: Id, label: &str, icon: Option<Ic>) -> egui::Response {
    let resp = ui.interact(rect, id, Sense::click());
    hand(ui, &resp);
    let p = ui.painter().clone();
    let bg = if resp.hovered() { a(Color32::WHITE, 30) } else { a(Color32::WHITE, 20) };
    p.rect_filled(rect, 14.0, bg);
    p.rect_stroke(rect, 14.0, Stroke::new(1.0, a(Color32::WHITE, 14)));
    let g = p.layout_no_wrap(label.to_string(), fb(14.0), TEXT);
    let iw = if icon.is_some() { 30.0 } else { 0.0 };
    let mut x = rect.center().x - (iw + g.size().x) / 2.0;
    if let Some(ic) = icon {
        draw_icon(&p, pos2(x + 10.0, rect.center().y), 20.0, ic, TEXT);
        x += iw;
    }
    p.galley(pos2(x, rect.center().y - g.size().y / 2.0), g, TEXT);
    focus_ring(&p, &resp, 14.0);
    resp
}

/// Satu pilihan dalam deretan pilihan (Isi / Ukur / Rangkap): aktif = pil tinta, lainnya = polos.
fn seg_at(ui: &mut egui::Ui, rect: Rect, id: Id, label: &str, active: bool) -> egui::Response {
    let resp = ui.interact(rect, id, Sense::click());
    hand(ui, &resp);
    let p = ui.painter().clone();
    let rad = rect.height() / 2.0;
    if active {
        p.rect_filled(rect, rad, TEXT);
        p.text(rect.center(), Align2::CENTER_CENTER, label, fb(13.0), BG);
    } else {
        if resp.hovered() {
            p.rect_filled(rect, rad, CHIP_HI);
        }
        p.text(rect.center(), Align2::CENTER_CENTER, label, f(13.0), TEXT);
    }
    focus_ring(&p, &resp, rad);
    resp
}

/// Latar jendela: dasar maroon, cahaya lembut di beberapa sudut, panel sidebar melayang.
/// Semua dipotong mengikuti sudut membulat jendela (jendela transparan).
fn clip_convex(subject: &[Pos2], clip: &[Pos2]) -> Vec<Pos2> {
    let mut out: Vec<Pos2> = subject.to_vec();
    let n = clip.len();
    for i in 0..n {
        if out.is_empty() {
            break;
        }
        let (p0, p1) = (clip[i], clip[(i + 1) % n]);
        let side = |q: Pos2| (p1.x - p0.x) * (q.y - p0.y) - (p1.y - p0.y) * (q.x - p0.x);
        let input = std::mem::take(&mut out);
        let m = input.len();
        for j in 0..m {
            let cur = input[j];
            let prev = input[(j + m - 1) % m];
            let (sc, sp) = (side(cur), side(prev));
            let cross = |prev: Pos2, cur: Pos2, sp: f32, sc: f32| -> Pos2 {
                let t = sp / (sp - sc);
                prev + (cur - prev) * t
            };
            if sc >= 0.0 {
                if sp < 0.0 {
                    out.push(cross(prev, cur, sp, sc));
                }
                out.push(cur);
            } else if sp >= 0.0 {
                out.push(cross(prev, cur, sp, sc));
            }
        }
    }
    out
}

/// Cahaya bulat yang memudar ke tepi (susunan lingkaran transparan), dipotong ke bentuk jendela.
fn glow(p: &egui::Painter, clip: &[Pos2], center: Pos2, r: f32, col: Color32, peak: u8) {
    let steps = 20usize;
    let per = ((peak as f32) / steps as f32).round().max(1.0) as u8;
    for k in 0..steps {
        let t = k as f32 / steps as f32;
        let rr = r * (1.0 - t * 0.92);
        let ring: Vec<Pos2> = (0..48)
            .map(|i| {
                let ang = i as f32 / 48.0 * 2.0 * PI;
                center + vec2(ang.cos(), ang.sin()) * rr
            })
            .collect();
        let poly = clip_convex(&ring, clip);
        if poly.len() >= 3 {
            p.add(egui::Shape::convex_polygon(poly, a(col, per), Stroke::NONE));
        }
    }
}

fn paint_window_bg(ctx: &egui::Context, full: Rect, rad: f32) {
    let p = ctx.layer_painter(egui::LayerId::background());
    let outline = rounded_points(full, [rad; 4], 10);
    fill_poly(&p, &outline, None, &|_| BG);
    p.add(egui::Shape::closed_line(outline, Stroke::new(1.0_f32, RULE)));
}

/// Tombol aksi mengambang (FAB) bulat dengan gradasi dan halo.
fn fab_at(ui: &mut egui::Ui, rect: Rect, id: Id) -> egui::Response {
    let resp = ui.interact(rect, id, Sense::click());
    hand(ui, &resp);
    let p = ui.painter().clone();
    let rad = rect.width() / 2.0;
    let boost = if resp.hovered() { 1.5_f32 } else { 1.0_f32 };
    for (g, al) in [(8.0_f32, 5.0_f32), (4.0, 9.0), (2.0, 14.0)] {
        p.rect_filled(rect.expand(g), rad + g, a(CORAL, (al * boost) as u8));
    }
    let pts = rounded_points(rect, [rad; 4], 14);
    let (x0, y0, tot) = (rect.left(), rect.top(), rect.width() + rect.height());
    let dim = if resp.is_pointer_button_down_on() { 0.12 } else { 0.0 };
    fill_poly(&p, &pts, None, &|q| lerp_c(lerp_c(GRAD0, CORAL, ((q.x - x0) + (q.y - y0)) / tot), Color32::BLACK, dim));
    draw_icon(&p, rect.center(), 26.0, Ic::Plus, ON_ACCENT);
    focus_ring(&p, &resp, rad);
    resp
}

/// Susunan monitor sesuai posisi dan orientasi aslinya, diperkecil agar muat di kotak max_w x max_h.
/// Mengembalikan kotak tiap monitor (relatif ke pojok kiri-atas) dan ukuran total.
fn mon_layout(mons: &[Mon], max_w: f32, max_h: f32) -> (Vec<Rect>, Vec2) {
    if mons.is_empty() {
        return (Vec::new(), Vec2::ZERO);
    }
    let min_x = mons.iter().map(|m| m.x).min().unwrap_or(0) as f32;
    let min_y = mons.iter().map(|m| m.y).min().unwrap_or(0) as f32;
    let max_x = mons.iter().map(|m| m.x + m.w).max().unwrap_or(1) as f32;
    let max_y = mons.iter().map(|m| m.y + m.h).max().unwrap_or(1) as f32;
    let bw = (max_x - min_x).max(1.0);
    let bh = (max_y - min_y).max(1.0);
    let sc = (max_w / bw).min(max_h / bh);
    let rects: Vec<Rect> = mons
        .iter()
        .map(|m| {
            Rect::from_min_size(
                pos2((m.x as f32 - min_x) * sc, (m.y as f32 - min_y) * sc),
                vec2(m.w as f32 * sc, m.h as f32 * sc),
            )
            .shrink(0.75)
        })
        .collect();
    (rects, vec2(bw * sc, bh * sc))
}

/// Chip filter: tinggi 32, aktif = latar coral transparan + tepi coral.
fn chip_at(ui: &mut egui::Ui, rect: Rect, id: Id, label: &str, active: bool) -> egui::Response {
    let resp = ui.interact(rect, id, Sense::click());
    hand(ui, &resp);
    let p = ui.painter().clone();
    if active {
        p.rect_filled(rect, 8.0, a(CORAL, 46));
        p.rect_stroke(rect, 8.0, Stroke::new(1.0, CORAL));
    } else {
        p.rect_filled(rect, 8.0, a(Color32::WHITE, if resp.hovered() { 16 } else { 10 }));
        p.rect_stroke(rect, 8.0, Stroke::new(1.0, a(BLUSH, 28)));
    }
    p.text(rect.center(), Align2::CENTER_CENTER, label, f(13.0), if active { TEXT } else { MUTED });
    focus_ring(&p, &resp, 8.0);
    resp
}

/// Susun chip berderet dan lipat ke baris baru. Mengembalikan posisi relatif tiap chip dan tinggi total.
fn flow_layout(p: &egui::Painter, labels: &[String], max_w: f32, h: f32, gap: f32) -> (Vec<Rect>, f32) {
    let mut out = Vec::new();
    let (mut x, mut y) = (0.0f32, 0.0f32);
    for l in labels {
        let wd = (text_w(p, l, f(13.0)) + 26.0).min(max_w);
        if x > 0.0 && x + wd > max_w {
            x = 0.0;
            y += h + gap;
        }
        out.push(Rect::from_min_size(pos2(x, y), vec2(wd, h)));
        x += wd + gap;
    }
    (out, y + h)
}

/// Saklar geser: hidup = coral, mati = tan, kenop putih.
fn toggle_at(ui: &mut egui::Ui, rect: Rect, id: Id, on: &mut bool) -> bool {
    let resp = ui.interact(rect, id, Sense::click());
    hand(ui, &resp);
    let mut changed = false;
    if resp.clicked() {
        *on = !*on;
        changed = true;
    }
    let t = ui.ctx().animate_bool(id, *on);
    let p = ui.painter().clone();
    let rad = rect.height() / 2.0;
    p.rect_filled(rect, rad, lerp_c(TAN, CORAL, t));
    let r = rad - 3.5;
    let cx = egui::lerp((rect.left() + r + 3.5)..=(rect.right() - r - 3.5), t);
    p.circle_filled(pos2(cx, rect.center().y + 1.0), r + 0.5, a(TEXT, 45));
    p.circle_filled(pos2(cx, rect.center().y), r, Color32::WHITE);
    focus_ring(&p, &resp, rad);
    changed
}

/// Slider 0-100. Mengembalikan (nilai berubah, pengguna selesai mengatur).
fn slider_at(ui: &mut egui::Ui, rect: Rect, id: Id, val: &mut u32) -> (bool, bool) {
    let resp = ui.interact(rect, id, Sense::click_and_drag());
    hand(ui, &resp);
    let track = Rect::from_center_size(rect.center(), vec2(rect.width() - 14.0, 6.0));
    let mut changed = false;
    if resp.is_pointer_button_down_on() || resp.dragged() {
        if let Some(pp) = resp.interact_pointer_pos() {
            let t = ((pp.x - track.left()) / track.width()).clamp(0.0, 1.0);
            let nv = (t * 100.0).round() as u32;
            if nv != *val {
                *val = nv;
                changed = true;
            }
        }
    }
    let p = ui.painter().clone();
    let t = *val as f32 / 100.0;
    let kx = track.left() + track.width() * t;
    p.rect_filled(track, 3.0, CHIP_HI);
    if t > 0.0 {
        p.rect_filled(Rect::from_min_max(track.min, pos2(kx, track.max.y)), 3.0, CORAL);
    }
    let big = if resp.hovered() || resp.dragged() { 10.0 } else { 9.0 };
    p.circle_filled(pos2(kx, track.center().y + 1.0), big + 0.5, a(TEXT, 45));
    p.circle_filled(pos2(kx, track.center().y), big, Color32::WHITE);
    p.circle_stroke(pos2(kx, track.center().y), big, Stroke::new(2.0_f32, TEXT));
    focus_ring(&p, &resp, 14.0);
    (changed, resp.drag_stopped() || resp.clicked())
}

/// Gambar monitor kecil (lanskap atau potret) dengan kaki, berpusat di `c`.
fn mon_glyph(p: &egui::Painter, c: Pos2, w: f32, h: f32, col: Color32, fill: Option<Color32>) {
    let r = Rect::from_center_size(c - vec2(0.0, 1.5), vec2(w, h));
    if let Some(fc) = fill {
        p.rect_filled(r, 2.0, fc);
    }
    p.rect_stroke(r, 2.0, Stroke::new(1.6_f32, col));
    p.line_segment(
        [pos2(c.x - w * 0.28, r.bottom() + 2.5), pos2(c.x + w * 0.28, r.bottom() + 2.5)],
        Stroke::new(1.6_f32, col),
    );
}

/// Lencana kecil di atas thumbnail ("Display 1"). Mengembalikan lebarnya.
fn paint_pill(p: &egui::Painter, pos: Pos2, text: &str) -> f32 {
    let g = p.layout_no_wrap(text.to_string(), fb(12.0), PEACH);
    let size = g.size() + vec2(26.0, 8.0);
    let r = Rect::from_min_size(pos, size);
    p.rect_filled(r, size.y / 2.0, a(Color32::BLACK, 175));
    p.rect_stroke(r, size.y / 2.0, Stroke::new(1.0, a(CORAL, 90)));
    p.circle_filled(pos2(pos.x + 11.0, pos.y + size.y / 2.0), 3.0, CORAL);
    p.galley(pos + vec2(19.0, 4.0), g, PEACH);
    size.x
}

/// Gambar thumbnail (dipotong tengah, sudut atas membulat) atau gradasi hangat dengan label.
fn paint_thumb(p: &egui::Painter, rect: Rect, round: [f32; 4], thumb: Option<&Thumb>, label: &str, seed: &str) {
    let pts = rounded_points(rect, round, 8);
    match thumb {
        Some((tex, tw, th)) => {
            let target = rect.width() / rect.height();
            let (mut u, mut v) = (1.0f32, 1.0f32);
            if tw / th > target {
                u = target * th / tw;
            } else {
                v = tw / (target * th);
            }
            let uv = Rect::from_min_max(pos2(0.5 - u / 2.0, 0.5 - v / 2.0), pos2(0.5 + u / 2.0, 0.5 + v / 2.0));
            fill_poly(p, &pts, Some((tex.id(), uv, rect)), &|_| Color32::WHITE);
        }
        None => {
            let h = seed.bytes().fold(0u32, |acc, b| acc.wrapping_mul(31).wrapping_add(b as u32));
            let c1 = Color32::from_rgb(0x5A + (h % 30) as u8, 0x2C + (h / 7 % 24) as u8, 0x3A + (h / 13 % 24) as u8);
            let c2 = Color32::from_rgb(0x2A, 0x1E, 0x2A);
            let (y0, hh) = (rect.top(), rect.height());
            fill_poly(p, &pts, None, &|q| lerp_c(c1, c2, (q.y - y0) / hh));
            if !label.is_empty() {
                p.text(rect.center(), Align2::CENTER_CENTER, label, fm(15.0), a(Color32::WHITE, 150));
            }
        }
    }
}


// ---------------------------------------------------------------------------
// Kartu & baris pengaturan
// ---------------------------------------------------------------------------

const PANEL_PAD: f32 = 20.0;

/// Satu kelompok pengaturan: label kecil tebal di atas, panel putih bersudut bulat berisi baris-baris.
fn group<R>(ui: &mut egui::Ui, label: &str, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let p = ui.painter().clone();
    let wd = ui.available_width();
    let (lr, _) = ui.allocate_exact_size(vec2(wd, 30.0), Sense::hover());
    p.text(pos2(lr.left() + 6.0, lr.bottom() - 6.0), Align2::LEFT_BOTTOM, label, fb(12.5), MUTED);
    let idx = p.add(egui::Shape::Noop);
    let top = ui.cursor().top();
    let out = add(ui);
    let bottom = ui.cursor().top();
    let panel = Rect::from_min_max(pos2(lr.left(), top), pos2(lr.left() + wd, bottom));
    p.set(
        idx,
        egui::Shape::Vec(vec![
            egui::Shape::rect_filled(panel, 16.0, CARD),
            egui::Shape::rect_stroke(panel, 16.0, Stroke::new(1.0_f32, RULE)),
        ]),
    );
    ui.add_space(10.0);
    out
}

/// Dasar satu baris pengaturan: judul, penjelasan, garis pemisah tipis di atas (kecuali baris pertama).
/// `right_w` = lebar kontrol di kanan.
fn row_base(ui: &mut egui::Ui, title: &str, desc: &str, right_w: f32, first: bool) -> Rect {
    let wd = ui.available_width();
    let p = ui.painter().clone();
    let gt = p.layout_no_wrap(title.to_string(), fb(14.5), TEXT);
    let gd = p.layout(desc.to_string(), f(12.5), MUTED, (wd - PANEL_PAD * 2.0 - right_w - 24.0).max(120.0));
    let total = gt.size().y + 3.0 + gd.size().y;
    let h = (total + 30.0).max(64.0);
    let (rect, _) = ui.allocate_exact_size(vec2(wd, h), Sense::hover());
    if !first {
        p.line_segment(
            [pos2(rect.left() + PANEL_PAD, rect.top()), pos2(rect.right() - PANEL_PAD, rect.top())],
            Stroke::new(1.0_f32, RULE),
        );
    }
    let ty = rect.center().y - total / 2.0;
    let dy = ty + gt.size().y + 3.0;
    p.galley(pos2(rect.left() + PANEL_PAD, ty), gt, TEXT);
    p.galley(pos2(rect.left() + PANEL_PAD, dy), gd, MUTED);
    rect
}

fn setting_row(ui: &mut egui::Ui, title: &str, desc: &str, on: &mut bool, first: bool) -> bool {
    let rect = row_base(ui, title, desc, 56.0, first);
    let tr = Rect::from_center_size(pos2(rect.right() - PANEL_PAD - 23.0, rect.center().y), vec2(46.0, 26.0));
    toggle_at(ui, tr, Id::new(("toggle", title)), on)
}

fn setting_row_choice(ui: &mut egui::Ui, title: &str, desc: &str, options: &[(&str, &str)], cur: &mut String, first: bool) -> bool {
    let p = ui.painter().clone();
    let ws: Vec<f32> = options.iter().map(|(_, l)| text_w(&p, l, fb(13.0)) + 34.0).collect();
    let total: f32 = ws.iter().sum::<f32>() + 4.0 * (options.len() as f32 - 1.0);
    let rect = row_base(ui, title, desc, total, first);
    let mut changed = false;
    let current: String = (if cur.is_empty() { "fill" } else { cur.as_str() }).to_string();
    let mut x = rect.right() - PANEL_PAD - total;
    let track = Rect::from_min_size(pos2(x - 4.0, rect.center().y - 19.0), vec2(total + 8.0, 38.0));
    p.rect_filled(track, 19.0, CHIP);
    for (i, (key, label)) in options.iter().enumerate() {
        let r = Rect::from_min_size(pos2(x, rect.center().y - 15.0), vec2(ws[i], 30.0));
        if seg_at(ui, r, Id::new(("choice", title, *key)), label, current == *key).clicked() && current != *key {
            *cur = key.to_string();
            changed = true;
        }
        x += ws[i] + 4.0;
    }
    changed
}

fn setting_row_slider(ui: &mut egui::Ui, title: &str, desc: &str, val: &mut u32, first: bool) -> (bool, bool) {
    let rect = row_base(ui, title, desc, 330.0, first);
    let label = if *val == 0 { "Senyap".to_string() } else { format!("{}%", *val) };
    let p = ui.painter().clone();
    p.text(pos2(rect.right() - PANEL_PAD, rect.center().y), Align2::RIGHT_CENTER, label, fb(13.5), if *val == 0 { MUTED } else { TEXT });
    let sr = Rect::from_center_size(pos2(rect.right() - PANEL_PAD - 66.0 - 14.0 - 110.0, rect.center().y), vec2(220.0, 28.0));
    slider_at(ui, sr, Id::new(("slider", title)), val)
}

// ---------------------------------------------------------------------------
// Aplikasi
// ---------------------------------------------------------------------------

#[derive(PartialEq, Clone, Copy)]
enum Page {
    Library,
    Widgets,
    Settings,
}

enum Ev {
    Applied(Result<bool, String>, Vec<String>),
    Stopped,
    Running(bool),
    Preview(String, Vec<egui::ColorImage>),
    Imported(String, Result<String, String>),
}

enum Act {
    Assign(usize, Option<usize>), // (item, monitor; None = semua)
    Remove(usize),
    Preview(usize),
    Release(usize), // lepas dari semua monitor
}

struct App {
    cfg: Config,
    mons: Vec<Mon>,
    n_mon: usize,
    page: Page,
    running: bool,
    busy: bool,
    reapply: bool,
    pending: bool,
    msg: String,
    msg_at: Instant,
    icon: egui::TextureHandle,
    ctx: egui::Context,
    /// Cache thumbnail: path wallpaper -> (tekstur, lebar, tinggi).
    thumbs: HashMap<String, Thumb>,
    /// Teks info per file, mis. "MP4 · 48 MB".
    info: HashMap<String, String>,
    /// 0 = semua, 1 = video, 2 = GIF, 3 = gambar.
    filter: u8,
    query: String,
    /// Monitor yang dikendalikan bar player (0-based).
    focus: usize,
    tx: Sender<Ev>,
    rx: Receiver<Ev>,
    last_poll: Instant,
    polling: bool,
    drop_hover: bool,
    /// Kartu yang menu "..."-nya sedang terbuka.
    menu: Option<usize>,
    /// Wallpaper yang sedang di-preview di kartunya, frame-nya, dan waktu mulai.
    preview: Option<String>,
    pv_loading: bool,
    pv_frames: Vec<Thumb>,
    pv_start: Instant,
    /// File yang sedang disalin ke folder library (path asli).
    importing: HashSet<String>,
    /// Daftar widget (bawaan + buatan pengguna) dan preview-nya.
    widgets: Vec<WidgetInfo>,
    widget_thumbs: HashMap<String, Thumb>,
    widgets_scanned: bool,
    /// Pratinjau langsung: kapan terakhir berkas `alive` ditulis, kapan terakhir PNG dicek, dan waktu ubah tiap PNG.
    preview_beat: Instant,
    preview_check: Instant,
    /// Tombol + (FAB) di halaman Widget: menu Tambah Rak / Rak mini terbuka.
    fab_open: bool,
    /// Nama rak yang diberikan pengguna (dibaca dari folder data Rak), per nama widget.
    widget_labels: HashMap<String, String>,
    labels_check: Instant,
    closed_check: Instant,
    preview_stamp: HashMap<String, std::time::SystemTime>,
    previews_spawned: bool,
}

fn decode_icon() -> (Vec<u8>, usize, usize) {
    let img = image::load_from_memory(ICON_PNG).expect("ikon rusak").to_rgba8();
    let (w, h) = (img.width() as usize, img.height() as usize);
    (img.into_raw(), w, h)
}

/// Logo untuk title bar (digambar 24 pt). egui tidak membuat mipmap, jadi PNG 256 px yang dikecilkan langsung
/// terlihat bergerigi/pecah. Dikecilkan lebih dulu dengan Lanczos ke 96 px (cukup tajam sampai skala layar 300%).
fn decode_icon_small() -> (Vec<u8>, usize, usize) {
    let img = image::load_from_memory(ICON_PNG).expect("ikon rusak");
    let img = img.resize(96, 96, image::imageops::FilterType::Lanczos3).to_rgba8();
    let (w, h) = (img.width() as usize, img.height() as usize);
    (img.into_raw(), w, h)
}

/// Pasang font: Plus Jakarta Sans (folder `fonts` di samping exe) kalau ada, kalau tidak Segoe UI.
fn setup_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let win = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into());
    let wf = PathBuf::from(&win).join("Fonts");
    let own = exe_dir().join("fonts");
    let load = |cands: &[PathBuf]| -> Option<Vec<u8>> { cands.iter().find_map(|p| std::fs::read(p).ok()) };
    let regular = load(&[own.join("PlusJakartaSans-Regular.ttf"), wf.join("segoeui.ttf")]);
    let semibold = load(&[own.join("PlusJakartaSans-SemiBold.ttf"), wf.join("seguisb.ttf")]);
    let mono = load(&[wf.join("consola.ttf")]);

    let base_prop = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let base_mono = fonts.families.get(&FontFamily::Monospace).cloned().unwrap_or_default();

    let mut prop = base_prop.clone();
    if let Some(b) = regular {
        fonts.font_data.insert("ui-regular".to_string(), egui::FontData::from_owned(b));
        prop.insert(0, "ui-regular".to_string());
    }
    let mut semi = prop.clone();
    if let Some(b) = semibold {
        fonts.font_data.insert("ui-semibold".to_string(), egui::FontData::from_owned(b));
        semi.insert(0, "ui-semibold".to_string());
    }
    let mut mon = base_mono;
    if let Some(b) = mono {
        fonts.font_data.insert("ui-mono".to_string(), egui::FontData::from_owned(b));
        mon.insert(0, "ui-mono".to_string());
    }
    fonts.families.insert(FontFamily::Proportional, prop);
    fonts.families.insert(FontFamily::Name("semibold".into()), semi);
    fonts.families.insert(FontFamily::Monospace, mon);
    ctx.set_fonts(fonts);
}

fn setup_style(ctx: &egui::Context) {
    let mut v = egui::Visuals::light();
    v.panel_fill = BG;
    v.window_fill = CARD;
    v.extreme_bg_color = Color32::WHITE;
    v.override_text_color = Some(TEXT);
    v.selection.bg_fill = a(CORAL, 70);
    v.selection.stroke = Stroke::new(1.0, TEXT);
    v.hyperlink_color = PEACH;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, a(BLUSH, 30));
    ctx.set_visuals(v);
    ctx.style_mut(|s| {
        s.spacing.item_spacing = vec2(10.0, 10.0);
        s.text_styles.insert(egui::TextStyle::Body, f(14.0));
        s.text_styles.insert(egui::TextStyle::Button, f(14.0));
        s.text_styles.insert(egui::TextStyle::Small, f(12.0));
        s.visuals.interact_cursor = None;
    });
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        setup_fonts(&cc.egui_ctx);
        setup_style(&cc.egui_ctx);
        let (rgba, w, h) = decode_icon_small();
        let icon = cc.egui_ctx.load_texture(
            "icon",
            egui::ColorImage::from_rgba_unmultiplied([w, h], &rgba),
            egui::TextureOptions::LINEAR,
        );
        let mons = list_monitors();
        let n_mon = mons.len();
        let mut cfg = load_config();
        cfg.assigned.resize(n_mon.max(cfg.assigned.len()), None);
        let missing: Vec<String> = cfg
            .library
            .iter()
            .filter(|i| !thumb_path(&i.path).exists())
            .map(|i| i.path.clone())
            .collect();
        spawn_thumbs(missing, cc.egui_ctx.clone());
        let (tx, rx) = channel();
        let mut app = App {
            cfg,
            mons,
            n_mon,
            page: Page::Library,
            running: engine_running(),
            busy: false,
            reapply: false,
            pending: false,
            msg: String::new(),
            msg_at: Instant::now(),
            icon,
            ctx: cc.egui_ctx.clone(),
            thumbs: HashMap::new(),
            info: HashMap::new(),
            filter: 0,
            query: String::new(),
            focus: 0,
            tx,
            rx,
            last_poll: Instant::now(),
            polling: false,
            drop_hover: false,
            menu: None,
            preview: None,
            pv_loading: false,
            pv_frames: Vec::new(),
            pv_start: Instant::now(),
            importing: HashSet::new(),
            widgets: Vec::new(),
            widget_thumbs: HashMap::new(),
            widgets_scanned: false,
            preview_beat: Instant::now() - Duration::from_secs(10),
            preview_check: Instant::now() - Duration::from_secs(10),
            fab_open: false,
            widget_labels: HashMap::new(),
            labels_check: Instant::now() - Duration::from_secs(10),
            closed_check: Instant::now() - Duration::from_secs(10),
            preview_stamp: HashMap::new(),
            previews_spawned: false,
        };
        app.migrate();
        app
    }

    fn say(&mut self, m: impl Into<String>) {
        self.msg = m.into();
        self.msg_at = Instant::now();
    }

    /// Muat thumbnail yang sudah jadi ke tekstur (dipanggil tiap frame; murah kalau sudah ada).
    fn load_thumbs(&mut self) {
        for item in &self.cfg.library {
            if !self.info.contains_key(&item.path) {
                self.info.insert(item.path.clone(), file_info(&item.path));
            }
            if self.thumbs.contains_key(&item.path) {
                continue;
            }
            let tp = thumb_path(&item.path);
            if !Path::new(&tp).exists() {
                continue;
            }
            if let Ok(bytes) = std::fs::read(&tp) {
                if let Ok(img) = image::load_from_memory(&bytes) {
                    let img = img.to_rgba8();
                    let (w, h) = (img.width() as usize, img.height() as usize);
                    let tex = self.ctx.load_texture(
                        format!("thumb-{}", item.path),
                        egui::ColorImage::from_rgba_unmultiplied([w, h], img.as_raw()),
                        egui::TextureOptions::LINEAR,
                    );
                    self.thumbs.insert(item.path.clone(), (tex, w as f32, h as f32));
                }
            }
        }
    }

    fn save(&self) {
        save_config(&self.cfg);
    }

    fn add_path(&mut self, path: PathBuf) {
        let p = path.to_string_lossy().to_string();
        let dest = cache_dest(&p).to_string_lossy().to_string();
        if self.cfg.library.iter().any(|i| i.path == p || i.path == dest) {
            return;
        }
        let name = path
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| p.clone());
        self.cfg.library.push(Item { path: p.clone(), name, fav: false });
        if is_html(&p) {
            // Tetap menunjuk file asli (folder berisi aset halaman); tanpa salinan dan tanpa thumbnail.
            self.save();
            return;
        }
        self.importing.insert(p.clone());
        self.save();
        spawn_thumbs(vec![p.clone()], self.ctx.clone());
        self.spawn_import(p);
    }

    /// Salin file ke folder library di thread latar.
    fn spawn_import(&self, orig: String) {
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let r = import_file(&orig);
            let _ = tx.send(Ev::Imported(orig, r));
            ctx.request_repaint();
        });
    }

    /// Saat start: buang salinan yatim, dan salin wallpaper lama (yang masih menunjuk file asli) ke library.
    fn migrate(&mut self) {
        let keep: HashSet<String> = self
            .cfg
            .library
            .iter()
            .map(|i| i.path.to_lowercase())
            .collect();
        if let Ok(rd) = std::fs::read_dir(library_dir()) {
            for e in rd.flatten() {
                let pth = e.path();
                if !keep.contains(&pth.to_string_lossy().to_lowercase()) {
                    let _ = std::fs::remove_file(pth);
                }
            }
        }
        let todo: Vec<String> = self
            .cfg
            .library
            .iter()
            .filter(|i| !in_library(&i.path) && !is_html(&i.path) && Path::new(&i.path).exists())
            .map(|i| i.path.clone())
            .collect();
        for p in todo {
            self.importing.insert(p.clone());
            self.spawn_import(p);
        }
    }

    /// Mulai atau hentikan preview di kartu (tidak menerapkan wallpaper).
    fn toggle_preview(&mut self, idx: usize) {
        let path = self.cfg.library[idx].path.clone();
        if self.preview.as_deref() == Some(path.as_str()) {
            self.preview = None;
            self.pv_frames.clear();
            self.pv_loading = false;
            return;
        }
        self.preview = Some(path.clone());
        self.pv_frames.clear();
        self.pv_loading = true;
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let imgs = make_preview(&path);
            let _ = tx.send(Ev::Preview(path, imgs));
            ctx.request_repaint();
        });
    }

    fn pick_files(&mut self) {
        if let Some(files) = rfd::FileDialog::new()
            .add_filter(
                "Video, GIF, gambar, web (HTML)",
                &["mp4", "webm", "mkv", "mov", "avi", "gif", "jpg", "jpeg", "png", "bmp", "webp", "html", "htm"],
            )
            .pick_files()
        {
            for f in files {
                self.add_path(f);
            }
        }
    }

    /// Terapkan konfigurasi: hentikan engine lama lalu jalankan yang baru, di thread latar (UI tidak macet).
    fn apply(&mut self) {
        if self.busy {
            self.reapply = true;
            return;
        }
        self.mons = list_monitors();
        self.n_mon = self.mons.len();
        if self.cfg.assigned.len() < self.n_mon {
            self.cfg.assigned.resize(self.n_mon, None);
        }
        let missing: Vec<String> = (0..self.n_mon)
            .filter(|&i| self.cfg.assigned[i].as_deref().map_or(false, |p| !Path::new(p).exists()))
            .map(|i| (i + 1).to_string())
            .collect();
        self.pending = false;
        self.busy = true;
        self.cfg.wallpaper_enabled = Some(true);
        self.save();
        let cfg = self.cfg.clone();
        let n = self.n_mon;
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            stop_engine();
            std::thread::sleep(Duration::from_millis(400));
            let r = start_engine(&cfg, n);
            let _ = tx.send(Ev::Applied(r, missing));
            ctx.request_repaint();
        });
    }

    fn stop(&mut self) {
        if self.busy {
            return;
        }
        self.cfg.wallpaper_enabled = Some(false);
        self.save();
        self.busy = true;
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            stop_engine();
            let _ = tx.send(Ev::Stopped);
            ctx.request_repaint();
        });
    }

    fn poll(&mut self, ctx: &egui::Context) {
        while let Ok(ev) = self.rx.try_recv() {
            match ev {
                Ev::Applied(res, missing) => {
                    self.busy = false;
                    match res {
                        Ok(true) => {
                            self.running = true;
                            if !missing.is_empty() {
                                self.say(format!("Diterapkan, tapi file untuk Monitor {} tidak ditemukan (dikosongkan).", missing.join(", ")));
                            }
                        }
                        Ok(false) => {
                            self.running = false;
                            if missing.is_empty() {
                                self.say("Belum ada wallpaper yang dipilih untuk monitor mana pun.");
                            } else {
                                self.say(format!("File untuk Monitor {} tidak ditemukan. Pilih wallpaper lain.", missing.join(", ")));
                            }
                        }
                        Err(e) => {
                            self.running = false;
                            self.say(e);
                        }
                    }
                    if self.reapply {
                        self.reapply = false;
                        self.apply();
                    }
                }
                Ev::Stopped => {
                    self.busy = false;
                    self.running = false;
                    if self.reapply {
                        self.reapply = false;
                        self.apply();
                    }
                }
                Ev::Preview(path, imgs) => {
                    if self.preview.as_deref() == Some(path.as_str()) {
                        self.pv_frames.clear();
                        for (i, img) in imgs.into_iter().enumerate() {
                            let (w, h) = (img.size[0] as f32, img.size[1] as f32);
                            let tex = self.ctx.load_texture(format!("pv-{i}"), img, egui::TextureOptions::LINEAR);
                            self.pv_frames.push((tex, w, h));
                        }
                        self.pv_loading = false;
                        self.pv_start = Instant::now();
                        if self.pv_frames.is_empty() {
                            self.preview = None;
                            self.say("Preview gagal dibuat.");
                        }
                    }
                }
                Ev::Imported(old, res) => {
                    self.importing.remove(&old);
                    match res {
                        Ok(new) => {
                            if new != old {
                                for it in self.cfg.library.iter_mut() {
                                    if it.path == old {
                                        it.path = new.clone();
                                    }
                                }
                                for slot in self.cfg.assigned.iter_mut() {
                                    if slot.as_deref() == Some(old.as_str()) {
                                        *slot = Some(new.clone());
                                    }
                                }
                                if let Some(t) = self.thumbs.remove(&old) {
                                    self.thumbs.insert(new.clone(), t);
                                }
                                self.info.remove(&old);
                                if self.preview.as_deref() == Some(old.as_str()) {
                                    self.preview = Some(new.clone());
                                }
                                let (o, n) = (thumb_path(&old), thumb_path(&new));
                                if o.exists() && !n.exists() {
                                    let _ = std::fs::copy(&o, &n);
                                }
                                let _ = std::fs::remove_file(&o);
                                spawn_thumbs(vec![new], self.ctx.clone());
                                self.save();
                            }
                        }
                        Err(e) => {
                            self.cfg.library.retain(|i| i.path != old);
                            self.save();
                            self.say(e);
                        }
                    }
                }
                Ev::Running(b) => {
                    self.polling = false;
                    if !self.busy {
                        self.running = b;
                    }
                }
            }
        }
        // Cek berkala apakah engine masih hidup (mis. ditutup lewat menu tray).
        if !self.busy && !self.polling && self.last_poll.elapsed() > Duration::from_secs(8) {
            self.polling = true;
            self.last_poll = Instant::now();
            let tx = self.tx.clone();
            let c = ctx.clone();
            std::thread::spawn(move || {
                let _ = tx.send(Ev::Running(engine_running()));
                c.request_repaint();
            });
        }
        if !self.msg.is_empty() && self.msg_at.elapsed() > Duration::from_secs(6) {
            self.msg.clear();
        }
        ctx.request_repaint_after(Duration::from_secs(if self.msg.is_empty() { 5 } else { 1 }));
    }

    fn assign(&mut self, item: usize, mon: Option<usize>) {
        let path = self.cfg.library[item].path.clone();
        let n = self.n_mon;
        self.cfg.assigned.resize(n.max(self.cfg.assigned.len()), None);
        match mon {
            Some(m) => self.cfg.assigned[m] = Some(path),
            None => {
                for slot in self.cfg.assigned.iter_mut().take(n) {
                    *slot = Some(path.clone());
                }
            }
        }
        self.save();
        self.apply();
    }

    fn item_name(&self, path: &str) -> String {
        self.cfg
            .library
            .iter()
            .find(|i| i.path == path)
            .map(|i| clean_name(&i.name))
            .unwrap_or_else(|| "(file hilang)".into())
    }

    // -----------------------------------------------------------------------
    // Bingkai jendela
    // -----------------------------------------------------------------------

    fn title_bar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let bar = ui.max_rect();
        let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        let drag = ui.interact(bar, Id::new("titlebar_drag"), Sense::click_and_drag());
        if drag.drag_started() {
            ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        if drag.double_clicked() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
        }
        let p = ui.painter().clone();

        // Kiri: ikon dan nama.
        let icon_r = Rect::from_center_size(pos2(bar.left() + 30.0, bar.center().y), vec2(24.0, 24.0));
        p.image(
            self.icon.id(),
            icon_r,
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
            Color32::WHITE,
        );
        p.text(pos2(bar.left() + 50.0, bar.center().y), Align2::LEFT_CENTER, "Featherpaper", fb(14.0), TEXT);

        // Tengah: tab Studio | Pengaturan (aktif = isi tinta, teks krem).
        let tabs = [(Page::Library, "Studio"), (Page::Widgets, "Widget"), (Page::Settings, "Pengaturan")];
        let tws: Vec<f32> = tabs.iter().map(|(_, l)| text_w(&p, l, fb(13.5)) + 40.0).collect();
        let total: f32 = tws.iter().sum::<f32>() + 4.0;
        let tray = Rect::from_center_size(bar.center(), vec2(total + 8.0, 38.0));
        p.rect_filled(tray, 19.0, CHIP);
        let mut tx = tray.left() + 4.0;
        for (i, (page, label)) in tabs.iter().enumerate() {
            let r = Rect::from_min_size(pos2(tx, tray.center().y - 15.0), vec2(tws[i], 30.0));
            let resp = ui.interact(r, Id::new(("tab", *label)), Sense::click());
            hand(ui, &resp);
            let sel = self.page == *page;
            if sel {
                p.rect_filled(r, 15.0, TEXT);
            } else if resp.hovered() {
                p.rect_filled(r, 15.0, CHIP_HI);
            }
            p.text(
                r.center(),
                Align2::CENTER_CENTER,
                *label,
                if sel { fb(13.5) } else { f(13.5) },
                if sel { BG } else { TEXT },
            );
            focus_ring(&p, &resp, 15.0);
            if resp.clicked() {
                if *page == Page::Widgets && self.page != Page::Widgets {
                    self.widgets_scanned = false; // daftar dibaca ulang tiap halaman dibuka
                    self.previews_spawned = false; // dan proses pratinjau dijalankan lagi
                }
                self.page = *page;
            }
            tx += tws[i] + 4.0;
        }

        // Kanan: minimize, maximize, tutup.
        for (k, kind) in [(0usize, 2u8), (1, 1), (2, 0)] {
            let r = Rect::from_min_size(pos2(bar.right() - 46.0 * (k as f32 + 1.0) - 6.0, bar.top()), vec2(46.0, bar.height()));
            let resp = ui.interact(r, Id::new(("cap", kind)), Sense::click());
            hand(ui, &resp);
            let resp = resp.on_hover_text(match kind {
                2 => "Tutup",
                1 => if maximized { "Pulihkan" } else { "Maksimalkan" },
                _ => "Minimalkan",
            });
            if resp.hovered() {
                let fill = if kind == 2 { DANGER } else { a(TEXT, 26) };
                p.rect_filled(r.shrink2(vec2(4.0, 8.0)), 8.0, fill);
            }
            let c = r.center();
            let ink = if kind == 2 && resp.hovered() { Color32::WHITE } else { TEXT };
            let st = Stroke::new(1.3_f32, ink);
            match kind {
                0 => {
                    p.line_segment([c + vec2(-5.0, 0.0), c + vec2(5.0, 0.0)], st);
                }
                1 => {
                    p.rect_stroke(Rect::from_center_size(c, Vec2::splat(10.0)), 2.0, st);
                }
                _ => {
                    p.line_segment([c + vec2(-5.0, -5.0), c + vec2(5.0, 5.0)], st);
                    p.line_segment([c + vec2(-5.0, 5.0), c + vec2(5.0, -5.0)], st);
                }
            }
            focus_ring(&p, &resp, 8.0);
            if resp.clicked() {
                match kind {
                    2 => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                    1 => ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized)),
                    _ => ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true)),
                }
            }
        }
    }

    // -----------------------------------------------------------------------
    // Header halaman (ikon besar, judul, penjelasan, tombol tambah)
    // -----------------------------------------------------------------------

    fn page_header(&mut self, ui: &mut egui::Ui, _ic: Ic, title: &str, sub: &str, studio: bool) {
        let wd = ui.available_width();
        let (rect, _) = ui.allocate_exact_size(vec2(wd, 72.0), Sense::hover());
        let p = ui.painter().clone();
        p.text(pos2(rect.left() + 2.0, rect.top()), Align2::LEFT_TOP, title, fb(30.0), TEXT);
        p.text(pos2(rect.left() + 2.0, rect.top() + 44.0), Align2::LEFT_TOP, sub, f(13.5), MUTED);
        let mut add_clicked = false;
        let mut toggle = false;
        if studio {
            let h = 40.0;
            let cy = rect.top() + 24.0;
            // Paling kanan: Tambah (utama).
            let bw = btn_w(&p, "Tambah", true, 20.0);
            let br = Rect::from_center_size(pos2(rect.right() - bw / 2.0 - 4.0, cy), vec2(bw, h));
            if gradient_button_at(ui, br, Id::new("add_btn"), "Tambah", Some(Ic::Plus)).clicked() {
                add_clicked = true;
            }
            // Hentikan (sekunder) atau Terapkan (utama).
            let (tl, tic) = if self.running { ("Hentikan", Ic::Stop) } else { ("Terapkan", Ic::PlayOutline) };
            let tw = btn_w(&p, tl, true, 20.0);
            let tr = Rect::from_center_size(pos2(br.left() - 10.0 - tw / 2.0, cy), vec2(tw, h));
            let resp = if self.running {
                ghost_button_at(ui, tr, Id::new("hdr_toggle"), tl, Some(tic))
            } else {
                gradient_button_at(ui, tr, Id::new("hdr_toggle"), tl, Some(tic))
            };
            if resp.clicked() && !self.busy {
                toggle = true;
            }
            // Status.
            let (dot, status) = if self.busy {
                (PEACH, "Menerapkan…")
            } else if self.running {
                (CORAL, "Wallpaper aktif")
            } else {
                (SUBTLE, "Wallpaper berhenti")
            };
            let pw = text_w(&p, status, f(12.5)) + 44.0;
            let pr = Rect::from_center_size(pos2(tr.left() - 10.0 - pw / 2.0, cy), vec2(pw, 32.0));
            p.rect_filled(pr, 16.0, CHIP);
            p.circle_filled(pos2(pr.left() + 16.0, pr.center().y), 4.5, dot);
            p.text(pos2(pr.left() + 29.0, pr.center().y), Align2::LEFT_CENTER, status, f(12.5), TEXT);
        }
        if !self.msg.is_empty() {
            let g = p.layout_no_wrap(self.msg.clone(), f(12.5), PEACH);
            p.galley(pos2(rect.left() + 4.0, rect.bottom() + 4.0), g, PEACH);
            ui.add_space(22.0);
        }
        if add_clicked {
            self.pick_files();
        }
        if toggle {
            if self.running {
                self.stop();
            } else {
                self.apply();
            }
        }
    }

    // -----------------------------------------------------------------------
    // Halaman Library
    // -----------------------------------------------------------------------

    fn library_page(&mut self, ui: &mut egui::Ui) {
        self.page_header(ui, Ic::Grid, "Koleksi kamu", "Wallpaper live untuk tiap monitor. Klik kartu untuk melihat preview.", true);
        ui.add_space(12.0);
        self.load_thumbs();
        let p = ui.painter().clone();
        let empty = self.cfg.library.is_empty();

        // Kosong: satu ajakan sederhana.
        if empty {
            ui.add_space(40.0);
            let (dz, _) = ui.allocate_exact_size(vec2(ui.available_width(), 200.0), Sense::hover());
            let hot = self.drop_hover;
            p.rect_filled(dz, 20.0, if hot { a(CORAL, 40) } else { CARD });
            p.rect_stroke(dz, 20.0, Stroke::new(if hot { 2.0_f32 } else { 1.0_f32 }, if hot { CORAL } else { BLUSH }));
            let c = dz.center();
            p.text(pos2(c.x, c.y - 34.0), Align2::CENTER_CENTER, "Belum ada wallpaper", fb(18.0), TEXT);
            p.text(pos2(c.x, c.y - 6.0), Align2::CENTER_CENTER, "Seret file video, GIF, atau gambar ke sini", f(13.0), MUTED);
            let br = Rect::from_center_size(pos2(c.x, c.y + 40.0), vec2(150.0, 36.0));
            if ghost_button_at(ui, br, Id::new("browse_empty"), "Pilih file", None).clicked() {
                self.pick_files();
            }
            return;
        }

        // Pencarian hanya muncul kalau koleksi sudah banyak.
        if self.cfg.library.len() > 8 {
            let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::hover());
            let sr = Rect::from_min_size(pos2(row.left(), row.top() + 1.0), vec2(280.0_f32.min(row.width()), 32.0));
            p.rect_filled(sr, 16.0, CARD);
            draw_icon(&p, pos2(sr.left() + 20.0, sr.center().y), 16.0, Ic::Search, MUTED);
            let te_rect = Rect::from_min_max(pos2(sr.left() + 36.0, sr.top() + 3.0), pos2(sr.right() - 12.0, sr.bottom() - 3.0));
            let te = ui.put(
                te_rect,
                egui::TextEdit::singleline(&mut self.query)
                    .hint_text("Cari...")
                    .frame(false)
                    .desired_width(te_rect.width()),
            );
            let focused = te.has_focus();
            p.rect_stroke(sr, 16.0, Stroke::new(if focused { 1.5_f32 } else { 1.0_f32 }, if focused { TEXT } else { RULE }));
            ui.add_space(14.0);
        } else {
            self.query.clear();
        }

        let q = self.query.trim().to_lowercase();
        let visible: Vec<usize> = (0..self.cfg.library.len())
            .filter(|&i| q.is_empty() || self.cfg.library[i].name.to_lowercase().contains(&q))
            .collect();
        if visible.is_empty() {
            ui.add_space(30.0);
            ui.vertical_centered(|ui| {
                ui.label(egui::RichText::new("Tidak ada yang cocok.").color(MUTED));
            });
            return;
        }

        let thumbs = &self.thumbs;
        let pv_frames = &self.pv_frames;
        let importing = &self.importing;
        let mons = &self.mons;
        let n = self.n_mon;
        let pv_path = self.preview.clone();
        let pv_loading = self.pv_loading;
        let pv_idx = if pv_frames.is_empty() {
            0
        } else {
            ((self.pv_start.elapsed().as_secs_f32() * 10.0) as usize) % pv_frames.len()
        };
        let assigned = self.cfg.assigned.clone();
        let items = self.cfg.library.clone();
        let mut act: Option<Act> = None;
        let mut menu = self.menu;
        let ptr = ui.input(|i| i.pointer.hover_pos());

        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            let avail_w = ui.available_width() - 4.0;
            let gap = 22.0;
            let cols = (((avail_w + gap) / (250.0 + gap)).floor() as usize).max(1);
            let card_w = ((avail_w - gap * (cols as f32 - 1.0)) / cols as f32).floor();
            let pad = 10.0;
            let img_w = card_w - pad * 2.0;
            let img_h = (img_w * 0.75).round();
            let info_h = 58.0;
            let card_h = pad + img_h + info_h;
            let rows = (visible.len() + cols - 1) / cols;
            let (area, _) = ui.allocate_exact_size(vec2(avail_w, rows as f32 * (card_h + gap) + 150.0), Sense::hover());
            let clip = ui.clip_rect();
            let p = ui.painter().clone();
            let rad = 14.0;
            let mut menu_draw: Option<(usize, Rect, Vec<bool>)> = None;

            for (k, &idx) in visible.iter().enumerate() {
                let item = &items[idx];
                let (r, c) = (k / cols, k % cols);
                let min = area.min + vec2(c as f32 * (card_w + gap), r as f32 * (card_h + gap));
                let rect = Rect::from_min_size(min, vec2(card_w, card_h));
                let img = Rect::from_min_size(rect.min + vec2(pad, pad), vec2(img_w, img_h));
                let hov = ptr.map_or(false, |q| rect.contains(q));
                let used: Vec<bool> = (0..n)
                    .map(|m| assigned.get(m).and_then(|v| v.as_deref()) == Some(item.path.as_str()))
                    .collect();
                let active = used.iter().any(|u| *u);
                let importing_now = importing.contains(&item.path);
                let missing = !importing_now && !Path::new(&item.path).exists();
                let can_use = !missing && !importing_now;
                let previewing = pv_path.as_deref() == Some(item.path.as_str());
                let name = clean_name(&item.name);
                let kind = match kind_of(&item.path) {
                    1 => "GIF",
                    2 => "Gambar",
                    3 => "Web",
                    _ => "Video",
                };

                // Klik kartu = lihat preview (tidak langsung diterapkan). Didaftarkan dulu, tombol di atasnya menyusul.
                let body = ui.interact(rect, Id::new(("card", idx)), Sense::click());
                hand(ui, &body);
                let body = body.on_hover_text(name.clone());
                if body.clicked() && can_use {
                    act = Some(Act::Preview(idx));
                }

                // Kartu putih bergaya cetakan: bayangan, isi putih, tepi.
                for (g, al) in [(7.0_f32, 6_u8), (4.0, 9), (1.5, 14)] {
                    p.rect_filled(rect.expand(g).translate(vec2(0.0, 3.0)), rad + g, a(TEXT, al));
                }
                p.rect_filled(rect, rad, CARD);
                let bs = if previewing {
                    Stroke::new(3.0_f32, TEXT)
                } else if hov {
                    Stroke::new(1.5_f32, BLUSH)
                } else {
                    Stroke::new(1.0_f32, RULE)
                };
                p.rect_stroke(rect, rad, bs);
                focus_ring(&p, &body, rad);

                let ext = Path::new(&item.path)
                    .extension()
                    .map(|e| e.to_string_lossy().to_uppercase())
                    .unwrap_or_default();
                let tex: Option<&Thumb> = if previewing && !pv_frames.is_empty() {
                    pv_frames.get(pv_idx)
                } else {
                    thumbs.get(&item.path)
                };
                paint_thumb(&p, img, [8.0; 4], tex, &ext, &item.name);

                if previewing && pv_loading {
                    let g = p.layout_no_wrap("Memuat preview…".to_string(), fb(12.5), Color32::WHITE);
                    let pr = Rect::from_center_size(img.center(), g.size() + vec2(28.0, 14.0));
                    p.rect_filled(pr, pr.height() / 2.0, a(TEXT, 200));
                    p.galley(pr.center() - g.size() / 2.0, g, Color32::WHITE);
                }

                if missing || importing_now {
                    let lab = if missing { "File hilang" } else { "Menyalin…" };
                    let tw = text_w(&p, lab, fb(12.5));
                    let chip = Rect::from_min_size(img.min + vec2(10.0, 10.0), vec2(tw + 24.0, 26.0));
                    p.rect_filled(chip, 13.0, a(TEXT, 210));
                    p.text(chip.center(), Align2::CENTER_CENTER, lab, fb(12.5), Color32::WHITE);
                }

                // Tombol hapus merah di kiri bawah gambar: muncul saat hover atau fokus.
                let bd = 32.0;
                let tr = Rect::from_center_size(pos2(img.left() + 12.0 + bd / 2.0, img.bottom() - 12.0 - bd / 2.0), Vec2::splat(bd));
                let resp = ui.interact(tr, Id::new(("remove", idx)), Sense::click());
                hand(ui, &resp);
                let resp = resp.on_hover_text("Hapus dari library");
                if hov || resp.has_focus() {
                    let tc = tr.center();
                    p.circle_filled(tc + vec2(0.0, 1.5), bd / 2.0 + 0.5, a(TEXT, 60));
                    p.circle_filled(tc, bd / 2.0, if resp.hovered() { CORAL_P } else { DANGER });
                    draw_icon(&p, tc, 15.0, Ic::Trash, Color32::WHITE);
                    focus_ring(&p, &resp, bd / 2.0);
                }
                if resp.clicked() {
                    act = Some(Act::Remove(idx));
                }

                // Satu tombol monitor di kanan info. Aktif = coral + nomor monitor yang memakai wallpaper ini.
                let digits = used
                    .iter()
                    .enumerate()
                    .filter(|(_, u)| **u)
                    .map(|(i, _)| (i + 1).to_string())
                    .collect::<Vec<_>>()
                    .join(" ");
                let bh = 34.0;
                let gw = if active { (text_w(&p, &digits, fb(12.5)) + 12.0).max(22.0) } else { 18.0 };
                let gh = if active { 17.0 } else { 12.0 };
                let bw = if active { gw + 26.0 } else { 40.0 };
                let mb = Rect::from_center_size(pos2(rect.right() - pad - 2.0 - bw / 2.0, img.bottom() + info_h / 2.0), vec2(bw, bh));
                let mresp = ui.interact(mb, Id::new(("monbtn", idx)), Sense::click());
                hand(ui, &mresp);
                let mresp = mresp.on_hover_text(if active {
                    format!("Dipakai di monitor {}. Ubah monitor", digits)
                } else {
                    "Pakai di monitor".to_string()
                });
                let open_here = menu == Some(idx);
                let mfill = if active {
                    if mresp.hovered() || open_here { CORAL_H } else { CORAL }
                } else if mresp.hovered() || open_here {
                    CHIP_HI
                } else {
                    CHIP
                };
                p.rect_filled(mb, 10.0, mfill);
                if open_here {
                    p.rect_stroke(mb, 10.0, Stroke::new(2.0_f32, TEXT));
                }
                if active {
                    mon_glyph(&p, mb.center(), gw, gh, ON_ACCENT, None);
                    p.text(mb.center() + vec2(0.0, -1.5), Align2::CENTER_CENTER, &digits, fb(12.5), ON_ACCENT);
                } else {
                    mon_glyph(&p, mb.center(), gw, gh, TEXT, None);
                }
                focus_ring(&p, &mresp, 10.0);
                if mresp.clicked() && can_use {
                    menu = if open_here { None } else { Some(idx) };
                }
                if open_here {
                    menu_draw = Some((idx, mb, used.clone()));
                }

                // Nama dan jenis di kiri.
                let tx = rect.left() + pad + 2.0;
                let max_w = (mb.left() - 10.0 - tx).max(40.0);
                draw_trunc(&p, pos2(tx, img.bottom() + 10.0), &name, fb(14.0), TEXT, max_w);
                p.text(pos2(tx, img.bottom() + 32.0), Align2::LEFT_TOP, kind, f(12.0), MUTED);
            }

            // Menu "Pakai di" digambar paling akhir supaya berada di atas kartu lain.
            if let Some((idx, anchor, used)) = menu_draw {
                let any_used = used.iter().any(|u| *u);
                // (jenis: 0 monitor, 1 semua, 2 lepas; nomor; nama; keterangan; vertikal; dipakai)
                let mut entries: Vec<(u8, usize, String, String, bool, bool)> = Vec::new();
                for m in 0..n.max(1).min(6) {
                    let (w, h) = mons.get(m).map(|x| (x.w, x.h)).unwrap_or((0, 0));
                    let vert = h > w;
                    let sub = if w > 0 {
                        format!("{}×{}{}", w, h, if vert { ", vertikal" } else { "" })
                    } else {
                        String::new()
                    };
                    entries.push((0, m, format!("Monitor {}", m + 1), sub, vert, used.get(m).copied().unwrap_or(false)));
                }
                if n > 1 {
                    entries.push((1, 0, "Semua monitor".to_string(), String::new(), false, used.len() > 1 && used.iter().all(|u| *u)));
                }
                if any_used {
                    entries.push((2, 0, "Lepas dari monitor".to_string(), String::new(), false, false));
                }
                let (mw, eh_m, eh_s, head) = (292.0_f32, 50.0_f32, 40.0_f32, 32.0_f32);
                let mh = 8.0 + head + entries.iter().map(|e| if e.0 == 0 { eh_m } else { eh_s }).sum::<f32>() + 6.0;
                let mx = (anchor.right() - mw).max(area.left());
                let mut my = anchor.bottom() + 6.0;
                if my + mh > clip.bottom() - 4.0 && anchor.top() - 6.0 - mh >= clip.top() {
                    my = anchor.top() - 6.0 - mh;
                }
                let mr = Rect::from_min_size(pos2(mx, my), vec2(mw, mh));
                for (g, al) in [(8.0_f32, 8_u8), (4.0, 12), (1.5, 18)] {
                    p.rect_filled(mr.expand(g).translate(vec2(0.0, 3.0)), 14.0 + g, a(TEXT, al));
                }
                p.rect_filled(mr, 14.0, CARD);
                p.rect_stroke(mr, 14.0, Stroke::new(1.0_f32, RULE));
                p.text(pos2(mr.left() + 18.0, mr.top() + 8.0 + head / 2.0), Align2::LEFT_CENTER, "Pakai di", fb(12.0), MUTED);
                let mut y = mr.top() + 8.0 + head;
                for (i, (kind, m, label, sub, vert, checked)) in entries.iter().enumerate() {
                    let eh = if *kind == 0 { eh_m } else { eh_s };
                    let er = Rect::from_min_size(pos2(mr.left() + 6.0, y), vec2(mw - 12.0, eh));
                    y += eh;
                    if *kind == 2 {
                        p.line_segment(
                            [pos2(er.left() + 10.0, er.top() - 1.0), pos2(er.right() - 10.0, er.top() - 1.0)],
                            Stroke::new(1.0_f32, RULE),
                        );
                    }
                    let resp = ui.interact(er, Id::new(("menu_item", i)), Sense::click());
                    hand(ui, &resp);
                    if resp.hovered() {
                        p.rect_filled(er, 9.0, CHIP);
                    }
                    focus_ring(&p, &resp, 9.0);
                    let cy = er.center().y;
                    if *kind == 0 {
                        let (gw, gh) = if *vert { (11.0, 17.0) } else { (19.0, 12.0) };
                        mon_glyph(&p, pos2(er.left() + 26.0, cy), gw, gh, TEXT, if *checked { Some(a(CORAL, 70)) } else { None });
                        p.text(pos2(er.left() + 50.0, cy - 8.0), Align2::LEFT_CENTER, label, fb(13.5), TEXT);
                        if !sub.is_empty() {
                            p.text(pos2(er.left() + 50.0, cy + 9.0), Align2::LEFT_CENTER, sub, f(11.5), MUTED);
                        }
                    } else {
                        let col = if *kind == 2 { DANGER } else { TEXT };
                        p.text(pos2(er.left() + 16.0, cy), Align2::LEFT_CENTER, label, fb(13.5), col);
                    }
                    if *checked {
                        draw_icon(&p, pos2(er.right() - 20.0, cy), 16.0, Ic::Check, TEXT);
                    }
                    if resp.clicked() {
                        act = Some(match *kind {
                            0 => Act::Assign(idx, Some(*m)),
                            1 => Act::Assign(idx, None),
                            _ => Act::Release(idx),
                        });
                        menu = None;
                    }
                }
                let pressed = ui.input(|i| i.pointer.any_pressed());
                let ppos = ui.input(|i| i.pointer.interact_pos());
                if pressed {
                    if let Some(q) = ppos {
                        if !mr.contains(q) && !anchor.contains(q) {
                            menu = None;
                        }
                    }
                }
                if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    menu = None;
                }
            }
        });
        self.menu = menu;

        match act {
            Some(Act::Preview(idx)) => self.toggle_preview(idx),
            Some(Act::Assign(idx, m)) => self.assign(idx, m),
            Some(Act::Release(idx)) => {
                self.menu = None;
                let path = self.cfg.library[idx].path.clone();
                for slot in self.cfg.assigned.iter_mut() {
                    if slot.as_deref() == Some(path.as_str()) {
                        *slot = None;
                    }
                }
                self.save();
                self.apply();
            }
            Some(Act::Remove(idx)) => {
                self.menu = None;
                let path = self.cfg.library.remove(idx).path;
                if self.preview.as_deref() == Some(path.as_str()) {
                    self.preview = None;
                    self.pv_frames.clear();
                    self.pv_loading = false;
                }
                self.thumbs.remove(&path);
                self.info.remove(&path);
                self.importing.remove(&path);
                let _ = std::fs::remove_file(thumb_path(&path));
                if in_library(&path) {
                    let _ = std::fs::remove_file(&path);
                }
                let mut was_active = false;
                for slot in self.cfg.assigned.iter_mut() {
                    if slot.as_deref() == Some(path.as_str()) {
                        *slot = None;
                        was_active = true;
                    }
                }
                self.save();
                if was_active {
                    self.apply();
                }
            }
            None => {}
        }
    }

    /// Tombol tambah mengambang di kanan bawah.
    fn fab(&mut self, ui: &mut egui::Ui) {
        let r = ui.max_rect();
        let rect = Rect::from_center_size(pos2(r.right() - 28.0, r.bottom() - 56.0), Vec2::splat(56.0));
        if fab_at(ui, rect, Id::new("fab_add")).on_hover_text("Tambah wallpaper").clicked() {
            self.pick_files();
        }
    }

    // -----------------------------------------------------------------------
    // Halaman Pengaturan
    // -----------------------------------------------------------------------

    // -----------------------------------------------------------------------
    // Halaman Widget
    // -----------------------------------------------------------------------

    fn rescan_widgets(&mut self) {
        // Rescan is read-only. Never delete imported widgets or stop them merely
        // because the user navigated to this page.
        let insts = self.cfg.widget_instances.clone();
        self.widgets = scan_widgets(&insts);
        self.widgets_scanned = true;
        self.widget_thumbs.clear();
        self.preview_stamp.clear();
        self.previews_spawned = false; // widget baru ikut dipratinjau
    }

    /// Pratinjau langsung: jaga proses pratinjau tetap hidup dan muat PNG terbarunya jadi tekstur kartu.
    #[allow(dead_code)]
    fn refresh_previews(&mut self, ctx: &egui::Context) {
        let dir = preview_dir();
        let _ = std::fs::create_dir_all(&dir);
        // Detak jantung: proses pratinjau keluar sendiri kalau berkas ini berhenti diperbarui (tab ditutup, UI mati).
        if self.preview_beat.elapsed() >= Duration::from_secs(1) {
            let _ = std::fs::write(dir.join("alive"), "1");
            self.preview_beat = Instant::now();
        }
        if !self.previews_spawned {
            let _ = std::fs::write(dir.join("alive"), "1");
            self.preview_beat = Instant::now();
            for w in self.widgets.iter().filter(|w| !w.inst) {
                start_preview(&w.name);
            }
            self.previews_spawned = true;
        }
        if self.preview_check.elapsed() >= Duration::from_millis(400) {
            self.preview_check = Instant::now();
            for w in self.widgets.iter().filter(|w| !w.inst) {
                let path = dir.join(format!("{}.png", w.name));
                let Ok(modified) = std::fs::metadata(&path).and_then(|m| m.modified()) else { continue };
                if self.preview_stamp.get(&w.name) == Some(&modified) {
                    continue;
                }
                let Ok(bytes) = std::fs::read(&path) else { continue };
                let Ok(img) = image::load_from_memory(&bytes) else { continue };
                let mut img = img.to_rgba8();
                // Potret widget (ukuran piksel asli jendela) lebih besar dari kartu. egui tanpa mipmap menampilkannya
                // bergerigi, jadi dikecilkan lebih dulu (Triangle = rata-rata area, tanpa aliasing).
                if img.width() > 360 {
                    let nh = ((img.height() as f32) * 360.0 / img.width() as f32).round().max(1.0) as u32;
                    img = image::imageops::resize(&img, 360, nh, image::imageops::FilterType::Triangle);
                }
                let (iw, ih) = (img.width() as usize, img.height() as usize);
                let color = egui::ColorImage::from_rgba_unmultiplied([iw, ih], img.as_raw());
                match self.widget_thumbs.get_mut(&w.name) {
                    Some((tex, tw, th)) if *tw as usize == iw && *th as usize == ih => {
                        tex.set(color, egui::TextureOptions::LINEAR);
                    }
                    _ => {
                        let tex = ctx.load_texture(format!("wg-{}", w.name), color, egui::TextureOptions::LINEAR);
                        self.widget_thumbs.insert(w.name.clone(), (tex, iw as f32, ih as f32));
                    }
                }
                self.preview_stamp.insert(w.name.clone(), modified);
            }
        }
        ctx.request_repaint_after(Duration::from_millis(500));
    }

    fn import_widget_file(&mut self) {
        let Some(file) = rfd::FileDialog::new().add_filter("Widget (HTML)", &["html", "htm"]).pick_file() else {
            return;
        };
        match import_widget_html(&file) {
            Ok(name) => {
                self.rescan_widgets();
                self.say(format!("Widget \"{name}\" ditambahkan. Nyalakan dengan saklarnya."));
            }
            Err(e) => self.say(e),
        }
    }

    fn import_widget_dir(&mut self) {
        let Some(dir) = rfd::FileDialog::new().pick_folder() else {
            return;
        };
        match import_widget_folder(&dir) {
            Ok(name) => {
                self.rescan_widgets();
                self.say(format!("Widget \"{name}\" ditambahkan. Nyalakan dengan saklarnya."));
            }
            Err(e) => self.say(e),
        }
    }

    /// Buat salinan baru dari widget bawaan yang boleh disalin (mis. rak~2). Datanya terpisah dari widget dasar.
    fn add_widget_instance(&mut self, base: &str) {
        let mut n = 2;
        loop {
            let cand = format!("{base}~{n}");
            if !self.cfg.widget_instances.contains(&cand) {
                self.cfg.widget_instances.push(cand);
                break;
            }
            n += 1;
        }
        self.save();
        self.rescan_widgets();
    }

    /// Hapus salinan (folder datanya di Dokumen\Featherpaper tidak dihapus).
    fn remove_widget_instance(&mut self, name: &str) {
        set_widget_on(&mut self.cfg, name, false);
        self.cfg.widget_instances.retain(|n| n != name);
        self.save();
        stop_widget(name.to_string());
        self.rescan_widgets();
    }

    /// Hapus widget buatan pengguna (hanya di dalam folder widget pengguna).
    fn remove_widget(&mut self, name: &str) {
        let Some(info) = self.widgets.iter().find(|w| w.name == name && w.user).cloned() else {
            return;
        };
        set_widget_on(&mut self.cfg, name, false);
        self.save();
        stop_widget(name.to_string());
        delete_user_widget_files(&info);
        self.rescan_widgets();
    }

    fn widgets_page(&mut self, ui: &mut egui::Ui) {
        if !self.widgets_scanned {
            self.rescan_widgets();
        }
        // Nama rak (yang bisa diganti pengguna di widget-nya) dibaca ulang tiap detik supaya daftar ini selalu sama.
        if self.labels_check.elapsed() >= Duration::from_millis(1000) {
            self.labels_check = Instant::now();
            let names: Vec<String> = self.widgets.iter().map(|w| w.name.clone()).collect();
            for n in names {
                let l = read_rak_label(&n);
                self.widget_labels.insert(n, l);
            }
        }
        ui.ctx().request_repaint_after(Duration::from_millis(1000));
        self.page_header(ui, Ic::Grid, "Widget", "Pasang widget ke desktop. Mau Rak atau Rak mini baru? Pakai tombol + di kanan bawah.", false);
        ui.add_space(6.0);

        let p = ui.painter().clone();
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::hover());
        let w1 = btn_w(&p, "Tambah widget", true, 20.0);
        let r1 = Rect::from_min_size(row.min, vec2(w1, 40.0));
        let w2 = btn_w(&p, "Dari folder", false, 20.0);
        let r2 = Rect::from_min_size(pos2(r1.right() + 10.0, row.top()), vec2(w2, 40.0));
        let w3 = btn_w(&p, "Buka folder widget", false, 20.0);
        let r3 = Rect::from_min_size(pos2(r2.right() + 10.0, row.top()), vec2(w3, 40.0));
        let add_file = gradient_button_at(ui, r1, Id::new("wg_add"), "Tambah widget", Some(Ic::Plus)).clicked();
        let add_dir = ghost_button_at(ui, r2, Id::new("wg_add_dir"), "Dari folder", None).clicked();
        let open_dir = ghost_button_at(ui, r3, Id::new("wg_open_dir"), "Buka folder widget", None).clicked();
        ui.add_space(16.0);

        if add_file {
            self.import_widget_file();
        }
        if add_dir {
            self.import_widget_dir();
        }
        if open_dir {
            let dir = user_widgets_dir();
            let _ = std::fs::create_dir_all(&dir);
            let _ = Command::new("explorer").arg(&dir).spawn();
        }

        if self.widgets.is_empty() {
            ui.add_space(30.0);
            ui.vertical_centered(|ui| {
                ui.label(egui::RichText::new("Belum ada widget. Klik Tambah widget untuk memasang.").color(MUTED));
            });
            return;
        }

        let items = self.widgets.clone();
        let on: Vec<bool> = items.iter().map(|w| widget_is_on(&self.cfg, &w.name)).collect();
        let labels = self.widget_labels.clone();
        let mut toggle: Option<(String, bool)> = None;
        let mut remove: Option<String> = None;
        let mut add_inst: Option<String> = None;
        let mut remove_inst: Option<String> = None;
        let can_rak = self.widgets.iter().any(|w| w.name == "rak" && w.multi);
        let can_mini = self.widgets.iter().any(|w| w.name == "rak-mini" && w.multi);
        let ptr = ui.input(|i| i.pointer.hover_pos());

        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            let avail_w = ui.available_width() - 4.0;
            let gap = 16.0;
            // Kotak-kotak: 5 kolom di jendela lebar, 4 kolom di jendela sempit. Tanpa pratinjau.
            let cols: usize = if avail_w >= 900.0 { 5 } else { 4 };
            let card_w = ((avail_w - gap * (cols as f32 - 1.0)) / cols as f32).floor();
            let pad = 14.0;
            let card_h = 132.0;
            let rows = (items.len() + cols - 1) / cols;
            let (area, _) = ui.allocate_exact_size(vec2(avail_w, rows as f32 * (card_h + gap) + 90.0), Sense::hover());
            let p = ui.painter().clone();
            let rad = 14.0;

            for (k, w) in items.iter().enumerate() {
                let (r, c) = (k / cols, k % cols);
                let min = area.min + vec2(c as f32 * (card_w + gap), r as f32 * (card_h + gap));
                let rect = Rect::from_min_size(min, vec2(card_w, card_h));
                let hov = ptr.map_or(false, |q| rect.contains(q));

                for (g, al) in [(7.0_f32, 6_u8), (4.0, 9), (1.5, 14)] {
                    p.rect_filled(rect.expand(g).translate(vec2(0.0, 3.0)), rad + g, a(TEXT, al));
                }
                p.rect_filled(rect, rad, CARD);
                let border = if on[k] {
                    Stroke::new(2.0_f32, CORAL)
                } else if hov {
                    Stroke::new(1.5_f32, BLUSH)
                } else {
                    Stroke::new(1.0_f32, RULE)
                };
                p.rect_stroke(rect, rad, border);

                // Kotak ikon + nama. Nama rak = nama yang diberikan pengguna di widget-nya (kalau ada).
                let chip = Rect::from_min_size(rect.min + vec2(pad, pad), vec2(40.0, 40.0));
                p.rect_filled(chip, 12.0, if on[k] { a(CORAL, 46) } else { CHIP });
                draw_icon(&p, chip.center(), 22.0, Ic::Grid, if on[k] { CORAL } else { SUBTLE });
                let shown = labels.get(&w.name).filter(|l| !l.is_empty()).cloned().unwrap_or_else(|| w.title.clone());
                let kind = match w.base.as_str() {
                    "rak" => "Rak",
                    "rak-mini" => "Rak mini",
                    _ if w.user => "Buatan pengguna",
                    _ => "Bawaan",
                };
                let tx = chip.right() + 12.0;
                let name_w = rect.right() - pad - tx;
                let title = fit_text(&p, &shown, fb(14.5), name_w);
                p.text(pos2(tx, chip.top() + 1.0), Align2::LEFT_TOP, title, fb(14.5), TEXT);
                p.text(pos2(tx, chip.top() + 22.0), Align2::LEFT_TOP, kind, f(11.5), SUBTLE);

                let dy = chip.bottom() + 10.0;
                let max_w = card_w - pad * 2.0;
                let desc = fit_text(&p, &w.desc, f(12.0), max_w);
                p.text(pos2(rect.left() + pad, dy), Align2::LEFT_TOP, desc, f(12.0), MUTED);
                if !w.desc.is_empty() {
                    let tip_r = Rect::from_min_size(pos2(rect.left(), chip.top()), vec2(card_w, 70.0));
                    let tip = ui.interact(tip_r, Id::new(("wg_tip", w.name.as_str())), Sense::hover());
                    tip.on_hover_text(w.desc.clone());
                }

                // Baris bawah: hapus di kiri (rak tambahan / widget buatan pengguna), saklar di kanan.
                let cy = rect.bottom() - 22.0;
                let tr = Rect::from_center_size(pos2(rect.right() - pad - 23.0, cy), vec2(46.0, 26.0));
                let mut v = on[k];
                if toggle_at(ui, tr, Id::new(("wg_toggle", w.name.as_str())), &mut v) {
                    toggle = Some((w.name.clone(), v));
                }
                if w.inst || w.user {
                    let hr = Rect::from_min_size(pos2(rect.left() + pad - 4.0, cy - 12.0), vec2(80.0, 24.0));
                    let hresp = ui.interact(hr, Id::new(("wg_del", w.name.as_str())), Sense::click());
                    hand(ui, &hresp);
                    let col = if hresp.hovered() { DANGER } else { MUTED };
                    p.text(hr.center(), Align2::CENTER_CENTER, if w.inst { "Hapus rak" } else { "Hapus" }, f(12.5), col);
                    if hresp.clicked() {
                        if w.inst {
                            remove_inst = Some(w.name.clone());
                        } else {
                            remove = Some(w.name.clone());
                        }
                    }
                }
            }
        });

        // Tombol + di kanan bawah: tambah Rak atau Rak mini baru (bukan salinan; datanya terpisah dan kosong).
        let mut fab_open = self.fab_open;
        if can_rak || can_mini {
            egui::Area::new(Id::new("wg_fab"))
                .order(egui::Order::Foreground)
                .anchor(Align2::RIGHT_BOTTOM, vec2(-28.0, -28.0))
                .show(ui.ctx(), |ui| {
                    ui.with_layout(egui::Layout::top_down(egui::Align::Max), |ui| {
                        if fab_open {
                            for (label, base, ok) in [("Rak mini", "rak-mini", can_mini), ("Rak", "rak", can_rak)] {
                                if !ok {
                                    continue;
                                }
                                let (r, resp) = ui.allocate_exact_size(vec2(150.0, 40.0), Sense::click());
                                hand(ui, &resp);
                                let pp = ui.painter();
                                for (g, al) in [(5.0_f32, 8_u8), (2.0, 14)] {
                                    pp.rect_filled(r.expand(g).translate(vec2(0.0, 2.0)), 20.0 + g, a(TEXT, al));
                                }
                                pp.rect_filled(r, 20.0, if resp.hovered() { CHIP } else { CARD });
                                pp.rect_stroke(r, 20.0, Stroke::new(1.0_f32, RULE));
                                pp.text(r.center(), Align2::CENTER_CENTER, format!("Tambah {label}"), f(13.5), TEXT);
                                if resp.clicked() {
                                    add_inst = Some(base.to_string());
                                    fab_open = false;
                                }
                                ui.add_space(8.0);
                            }
                        }
                        let (r, resp) = ui.allocate_exact_size(vec2(56.0, 56.0), Sense::click());
                        hand(ui, &resp);
                        let pp = ui.painter();
                        for (g, al) in [(8.0_f32, 8_u8), (4.0, 14), (1.5, 22)] {
                            pp.circle_filled(r.center() + vec2(0.0, 3.0), 28.0 + g, a(TEXT, al));
                        }
                        pp.circle_filled(r.center(), 28.0, if resp.hovered() { BLUSH } else { CORAL });
                        draw_icon(pp, r.center(), 26.0, Ic::Plus, ON_ACCENT);
                        resp.clone().on_hover_text("Tambah Rak atau Rak mini");
                        if resp.clicked() {
                            fab_open = !fab_open;
                        }
                    });
                });
        }
        self.fab_open = fab_open;

        if let Some((name, turn_on)) = toggle {
            if turn_on {
                let _ = std::fs::remove_file(widgets_run_dir().join(format!("{name}.closed")));
                match start_widget(&name) {
                    Ok(()) => {
                        set_widget_on(&mut self.cfg, &name, true);
                        self.save();
                    }
                    Err(e) => self.say(e),
                }
            } else {
                set_widget_on(&mut self.cfg, &name, false);
                self.save();
                stop_widget(name.clone());
            }
        }
        if let Some(name) = remove {
            self.remove_widget(&name);
        }
        if let Some(base) = add_inst {
            self.add_widget_instance(&base);
        }
        if let Some(name) = remove_inst {
            self.remove_widget_instance(&name);
        }
    }

    fn settings_page(&mut self, ui: &mut egui::Ui) {
        self.page_header(ui, Ic::Gear, "Pengaturan", "Atur cara wallpaper tampil dan seberapa hemat ia berjalan.", false);
        ui.add_space(4.0);
        let mut changed = false;
        let mut engine_changed = false;
        let mut autostart_err: Option<String> = None;
        let mut vol_finished = false;
        let cfg = &mut self.cfg;

        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.set_max_width(720.0);
            ui.spacing_mut().item_spacing.y = 0.0;
            group(ui, "Tampilan", |ui| {
                engine_changed |= setting_row_choice(
                    ui,
                    "Skala",
                    "Cara wallpaper mengisi layar.",
                    &[("fill", "Isi"), ("fit", "Ukur"), ("stretch", "Rangkap")],
                    &mut cfg.scale,
                    true,
                );
                let mut fps_key: String = match cfg.fps {
                    0 => "0".into(),
                    n => n.to_string(),
                };
                if setting_row_choice(
                    ui,
                    "Batas FPS",
                    "Asli = ikut video. Batas lebih rendah menghemat GPU, tapi gerak jadi kurang mulus.",
                    &[("0", "Asli"), ("60", "60"), ("30", "30"), ("15", "15")],
                    &mut fps_key,
                    false,
                ) {
                    cfg.fps = fps_key.parse().unwrap_or(0);
                    engine_changed = true;
                }
                let (ch, fin) = setting_row_slider(ui, "Volume", "Suara hanya keluar dari monitor pertama.", &mut cfg.volume, false);
                if ch {
                    changed = true;
                }
                if fin {
                    vol_finished = true;
                }
            });
            group(ui, "Hemat daya", |ui| {
                engine_changed |= setting_row(ui, "Pause semua monitor", "Matikan untuk pause hanya monitor yang tertutup.", &mut cfg.pause_all, true);
                engine_changed |= setting_row(ui, "Pause saat pakai baterai", "Untuk laptop.", &mut cfg.pause_battery, false);
                engine_changed |= setting_row(ui, "Pause saat layar mati", "Berhenti memutar saat monitor tidur atau dimatikan.", &mut cfg.pause_screen_off, false);
                engine_changed |= setting_row(ui, "Pause saat Windows dikunci", "Berhenti memutar saat kamu menekan Win+L.", &mut cfg.pause_lock, false);
                engine_changed |= setting_row(ui, "Hemat RAM", "Tutup pemutar saat pause lama. Ada jeda sekitar 1 detik saat lanjut.", &mut cfg.free_on_pause, false);
            });
            group(ui, "Sistem", |ui| {
                let mut on = cfg.autostart;
                if setting_row(ui, "Jalan saat Windows start", "Wallpaper langsung diputar tanpa membuka jendela ini.", &mut on, true) {
                    match set_autostart(on) {
                        Ok(()) => {
                            cfg.autostart = on;
                            changed = true;
                        }
                        Err(e) => autostart_err = Some(format!("Gagal mengatur autostart: {e}")),
                    }
                }
            });
            group(ui, "Widget", |ui| {
                let mut blur = !cfg.glass_no_blur;
                if setting_row(ui, "Blur pada widget kaca", "Blur rounded pada widget Windows 10 (1809+) dan Windows 11. Dock tetap tanpa blur. Jika compositor tidak mendukung, gunakan tint transparan. Berlaku saat widget dijalankan ulang.", &mut blur, true) {
                    cfg.glass_no_blur = !blur;
                    changed = true;
                }
            });
            ui.add_space(24.0);
        });

        if let Some(e) = autostart_err {
            self.say(e);
        }
        if engine_changed {
            changed = true;
            self.pending = true;
        }
        if vol_finished {
            self.pending = true;
        }
        if changed || vol_finished {
            self.save();
        }
    }

    // -----------------------------------------------------------------------
    // Bar bawah (hanya muncul kalau ada perubahan belum diterapkan)
    // -----------------------------------------------------------------------

    fn pending_bar(&mut self, ui: &mut egui::Ui) {
        let avail = ui.available_width();
        let bw = avail;
        let (full, _) = ui.allocate_exact_size(vec2(avail, 52.0), Sense::hover());
        let bar = Rect::from_min_size(full.min + vec2(0.0, 4.0), vec2(bw, 44.0));
        let p = ui.painter().clone();
        p.rect_filled(bar, 12.0, CARD_HI);
        p.text(pos2(bar.left() + 16.0, bar.center().y), Align2::LEFT_CENTER, "Perubahan belum diterapkan.", f(13.5), TEXT);
        let label = "Terapkan";
        let b = btn_w(&p, label, false, 20.0);
        let br = Rect::from_center_size(pos2(bar.right() - 8.0 - b / 2.0, bar.center().y), vec2(b, 32.0));
        if gradient_button_at(ui, br, Id::new("apply_pending"), label, None).clicked() {
            self.apply();
        }
    }
}

impl eframe::App for App {
    // Jendela transparan: sudut membulat digambar sendiri di paint_window_bg.
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0, 0.0, 0.0, 0.0]
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll(ctx);
        if self.closed_check.elapsed() >= Duration::from_millis(1500) {
            self.closed_check = Instant::now();
            if sync_closed_widgets(&mut self.cfg) {
                // Di dalam `update` (impl eframe::App) `self.save()` akan memanggil App::save milik eframe, jadi simpan langsung.
                save_config(&self.cfg);
            }
        }
        if !self.pv_frames.is_empty() {
            ctx.request_repaint_after(Duration::from_millis(100));
        }

        // Seret-lepas file ke jendela = tambah ke library.
        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect());
        for p in dropped {
            self.add_path(p);
        }
        self.drop_hover = ctx.input(|i| !i.raw.hovered_files.is_empty());

        let full = ctx.screen_rect();
        let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        paint_window_bg(ctx, full, if maximized { 0.0 } else { WIN_RADIUS });

        egui::TopBottomPanel::top("title")
            .exact_height(TITLE_H)
            .frame(egui::Frame::none())
            .show_separator_line(false)
            .show(ctx, |ui| self.title_bar(ui, ctx));

        if self.page == Page::Settings && self.pending {
            egui::TopBottomPanel::bottom("bottom")
                .exact_height(68.0)
                .frame(egui::Frame::none().inner_margin(egui::Margin { left: 36.0, right: 36.0, top: 4.0, bottom: 20.0 }))
                .show_separator_line(false)
                .show(ctx, |ui| self.pending_bar(ui));
        }

        egui::CentralPanel::default()
            .frame(egui::Frame::none().inner_margin(egui::Margin { left: 36.0, right: 36.0, top: 8.0, bottom: 0.0 }))
            .show(ctx, |ui| match self.page {
                Page::Library => self.library_page(ui),
                Page::Widgets => self.widgets_page(ui),
                Page::Settings => self.settings_page(ui),
            });
    }
}

fn main() -> eframe::Result<()> {
    if std::env::args().any(|a| a == "--widget-supervisor") {
        widget_supervisor();
        return Ok(());
    }
    // Mode autostart juga dipakai installer; tidak membuka jendela UI.
    if std::env::args().any(|a| a == "--autostart") {
        let mut cfg = load_config();
        if sync_closed_widgets(&mut cfg) { save_config(&cfg); }
        restore_session();
        return Ok(());
    }

    // Satu jendela saja: kalau sudah ada, munculkan yang lama lalu keluar.
    let _guard = unsafe { CreateMutexW(None, false, w!("Local\\FeatherpaperUiSingleton")) };
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        unsafe {
            if let Ok(hwnd) = FindWindowW(PCWSTR::null(), w!("Featherpaper")) {
                let _ = ShowWindow(hwnd, SW_RESTORE);
                let _ = SetForegroundWindow(hwnd);
            }
        }
        return Ok(());
    }

    let mut cfg = load_config();
    if sync_closed_widgets(&mut cfg) { save_config(&cfg); }
    restore_session();
    let (rgba, w, h) = decode_icon();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Featherpaper")
            .with_decorations(false) // title bar digambar sendiri (lihat title_bar)
            .with_transparent(true) // sudut membulat digambar sendiri (lihat paint_window_bg)
            .with_inner_size([1120.0, 700.0])
            .with_min_inner_size([800.0, 420.0])
            .with_icon(egui::IconData { rgba, width: w as u32, height: h as u32 }),
        ..Default::default()
    };
    eframe::run_native("Featherpaper", options, Box::new(|cc| Ok(Box::new(App::new(cc)))))
}
