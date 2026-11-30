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

use std::collections::HashMap;
use std::f32::consts::PI;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};

use eframe::egui::{self, pos2, vec2, Align2, Color32, FontFamily, FontId, Id, Pos2, Rect, Sense, Stroke, Vec2};
use serde::{Deserialize, Serialize};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{GetLastError, BOOL, ERROR_ALREADY_EXISTS, LPARAM, RECT, TRUE};
use windows::Win32::Graphics::Gdi::{EnumDisplayMonitors, HDC, HMONITOR};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, SetForegroundWindow, ShowWindow, SW_RESTORE};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_VALUE: &str = "Featherpaper";
const ICON_PNG: &[u8] = include_bytes!("../../assets/icon-256.png");

// Palet "Warm Sunset Mica"
const CORAL: Color32 = Color32::from_rgb(0xF0, 0x6A, 0x78);
const PEACH: Color32 = Color32::from_rgb(0xFF, 0xB2, 0x8A);
const BLUSH: Color32 = Color32::from_rgb(0xE8, 0xA5, 0x98);
const GRAD0: Color32 = Color32::from_rgb(0xFF, 0xA0, 0x88);
const BG: Color32 = Color32::from_rgb(0x14, 0x12, 0x14);
const BG_TITLE: Color32 = Color32::from_rgb(0x10, 0x0D, 0x0F);
const SIDEBAR: Color32 = Color32::from_rgb(0x18, 0x15, 0x17);
const CARD: Color32 = Color32::from_rgb(0x24, 0x1F, 0x23);
const CARD_HI: Color32 = Color32::from_rgb(0x2C, 0x26, 0x2B);
const TEXT: Color32 = Color32::from_rgb(0xFF, 0xF8, 0xF5);
const MUTED: Color32 = Color32::from_rgb(0xC5, 0xB4, 0xB8);
const SUBTLE: Color32 = Color32::from_rgb(0x7E, 0x71, 0x76);
const GREEN: Color32 = Color32::from_rgb(0x5E, 0xD6, 0x9A);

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
    /// Pause saat laptop memakai baterai.
    pause_battery: bool,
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
        let _ = std::fs::write(p, t);
    }
}

// ---------------------------------------------------------------------------
// Sistem: monitor, engine, autostart
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct Mon {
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
        .map(|r| Mon { w: r.right - r.left, h: r.bottom - r.top, primary: r.left == 0 && r.top == 0 })
        .collect();
    if mons.is_empty() {
        vec![Mon { w: 1920, h: 1080, primary: true }]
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
    let scale = match cfg.scale.as_str() {
        "fit" => "fit",
        "stretch" => "stretch",
        _ => "fill",
    };
    cmd.arg("--scale").arg(scale);
    if cfg.volume > 0 {
        cmd.arg("--volume").arg(cfg.volume.min(100).to_string());
    }
    cmd.creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| true)
        .map_err(|e| format!("gagal menjalankan engine: {e}"))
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
    thumbs_dir().join(format!("{h:016x}.png"))
}

/// Ambil satu frame dengan mpv, kecilkan ke 320x180, simpan sebagai PNG.
fn make_thumb(item_path: &str) {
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
            let _ = img.thumbnail(320, 180).save(&out);
        }
    }
    let _ = std::fs::remove_dir_all(&tmp);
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

/// 0 = video, 1 = GIF, 2 = gambar.
fn kind_of(path: &str) -> u8 {
    let ext = Path::new(path)
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "gif" => 1,
        "jpg" | "jpeg" | "png" | "bmp" | "webp" => 2,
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
                p.circle_filled(pt(x, y), 2.9 * s, SIDEBAR);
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

/// Tombol utama: gradasi peach ke coral, kilap tipis di tepi atas, halo hangat saat disorot.
fn gradient_button_at(ui: &mut egui::Ui, rect: Rect, id: Id, label: &str, icon: Option<Ic>) -> egui::Response {
    let resp = ui.interact(rect, id, Sense::click());
    hand(ui, &resp);
    let p = ui.painter().clone();
    if resp.hovered() {
        for (g, al) in [(10.0, 12u8), (6.0, 20), (3.0, 32)] {
            p.rect_filled(rect.expand(g), 10.0 + g, a(CORAL, al));
        }
    }
    let pts = rounded_points(rect, [10.0; 4], 8);
    let (x0, wd) = (rect.left(), rect.width());
    let dim = if resp.is_pointer_button_down_on() { 0.12 } else { 0.0 };
    fill_poly(&p, &pts, None, &|q| lerp_c(lerp_c(GRAD0, CORAL, (q.x - x0) / wd), Color32::BLACK, dim));
    p.line_segment(
        [pos2(rect.left() + 10.0, rect.top() + 1.0), pos2(rect.right() - 10.0, rect.top() + 1.0)],
        Stroke::new(1.0, a(Color32::WHITE, 70)),
    );
    let g = p.layout_no_wrap(label.to_string(), fb(13.5), Color32::WHITE);
    let iw = if icon.is_some() { 26.0 } else { 0.0 };
    let mut x = rect.center().x - (iw + g.size().x) / 2.0;
    if let Some(ic) = icon {
        draw_icon(&p, pos2(x + 9.0, rect.center().y), 18.0, ic, Color32::WHITE);
        x += iw;
    }
    p.galley(pos2(x, rect.center().y - g.size().y / 2.0), g, Color32::WHITE);
    resp
}

/// Tombol sekunder: transparan dengan tepi tipis.
fn ghost_button_at(ui: &mut egui::Ui, rect: Rect, id: Id, label: &str, icon: Option<Ic>) -> egui::Response {
    let resp = ui.interact(rect, id, Sense::click());
    hand(ui, &resp);
    let p = ui.painter().clone();
    let bg = if resp.hovered() { a(CORAL, 40) } else { a(PEACH, 20) };
    let bd = if resp.hovered() { a(BLUSH, 100) } else { a(BLUSH, 64) };
    p.rect_filled(rect, 8.0, bg);
    p.rect_stroke(rect, 8.0, Stroke::new(1.0, bd));
    let g = p.layout_no_wrap(label.to_string(), fb(13.0), TEXT);
    let iw = if icon.is_some() { 24.0 } else { 0.0 };
    let mut x = rect.center().x - (iw + g.size().x) / 2.0;
    if let Some(ic) = icon {
        draw_icon(&p, pos2(x + 8.0, rect.center().y), 16.0, ic, TEXT);
        x += iw;
    }
    p.galley(pos2(x, rect.center().y - g.size().y / 2.0), g, TEXT);
    resp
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

/// Saklar geser: trek gradasi saat hidup, kenop putih.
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
    let pts = rounded_points(rect, [rect.height() / 2.0; 4], 10);
    let (x0, wd) = (rect.left(), rect.width());
    let off = Color32::from_rgb(0x3A, 0x33, 0x37);
    fill_poly(&p, &pts, None, &|q| lerp_c(off, lerp_c(GRAD0, CORAL, (q.x - x0) / wd), t));
    let r = rect.height() / 2.0 - 3.5;
    let cx = egui::lerp((rect.left() + r + 3.5)..=(rect.right() - r - 3.5), t);
    p.circle_filled(pos2(cx, rect.center().y + 0.5), r + 0.5, a(Color32::BLACK, 50));
    p.circle_filled(pos2(cx, rect.center().y), r, Color32::from_rgb(0xFF, 0xF3, 0xEE));
    changed
}

/// Slider 0-100. Mengembalikan (nilai berubah, pengguna selesai mengatur).
fn slider_at(ui: &mut egui::Ui, rect: Rect, id: Id, val: &mut u32) -> (bool, bool) {
    let resp = ui.interact(rect, id, Sense::click_and_drag());
    hand(ui, &resp);
    let track = Rect::from_center_size(rect.center(), vec2(rect.width() - 14.0, 4.0));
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
    p.rect_filled(track, 2.0, a(Color32::WHITE, 28));
    if t > 0.0 {
        let fillr = Rect::from_min_max(track.min, pos2(kx, track.max.y));
        let pts = rounded_points(fillr, [2.0; 4], 3);
        let (x0, wd) = (track.left(), track.width());
        fill_poly(&p, &pts, None, &|q| lerp_c(GRAD0, CORAL, (q.x - x0) / wd));
    }
    if resp.hovered() || resp.dragged() {
        p.circle_filled(pos2(kx, track.center().y), 11.0, a(CORAL, 40));
    }
    p.circle_filled(pos2(kx, track.center().y), 7.0, Color32::from_rgb(0xFF, 0xF3, 0xEE));
    p.circle_stroke(pos2(kx, track.center().y), 7.0, Stroke::new(1.5, CORAL));
    (changed, resp.drag_stopped() || resp.clicked())
}

/// Lencana kecil di atas thumbnail ("Display 1"). Mengembalikan lebarnya.
fn paint_pill(p: &egui::Painter, pos: Pos2, text: &str) -> f32 {
    let g = p.layout_no_wrap(text.to_string(), fb(11.5), PEACH);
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

fn card<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let r = egui::Frame::none()
        .fill(CARD)
        .stroke(Stroke::new(1.0, a(BLUSH, 30)))
        .rounding(16.0)
        .inner_margin(20.0)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner;
    ui.add_space(16.0);
    r
}

/// Kepala kartu: kotak ikon, judul, subjudul, dan lencana opsional di kanan.
fn card_header(ui: &mut egui::Ui, ic: Ic, title: &str, subtitle: &str, badge: Option<&str>) {
    let wd = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(wd, 40.0), Sense::hover());
    let p = ui.painter().clone();
    let ib = Rect::from_min_size(rect.min, vec2(40.0, 40.0));
    p.rect_filled(ib, 10.0, a(CORAL, 30));
    p.rect_stroke(ib, 10.0, Stroke::new(1.0, a(CORAL, 70)));
    draw_icon(&p, ib.center(), 20.0, ic, PEACH);
    p.text(pos2(rect.left() + 54.0, rect.top() + 1.0), Align2::LEFT_TOP, title, fb(15.5), TEXT);
    p.text(pos2(rect.left() + 54.0, rect.top() + 23.0), Align2::LEFT_TOP, subtitle, f(12.5), MUTED);
    if let Some(b) = badge {
        let g = p.layout_no_wrap(b.to_string(), fm(11.0), PEACH);
        let br = Rect::from_min_size(pos2(rect.right() - g.size().x - 20.0, rect.top() + 4.0), g.size() + vec2(20.0, 10.0));
        p.rect_stroke(br, br.height() / 2.0, Stroke::new(1.0, a(BLUSH, 90)));
        p.galley(br.min + vec2(10.0, 5.0), g, PEACH);
    }
    ui.add_space(14.0);
}

/// Dasar satu baris pengaturan: latar, judul, penjelasan. `right_w` = lebar yang disisakan untuk kontrol.
fn row_base(ui: &mut egui::Ui, title: &str, desc: &str, right_w: f32) -> Rect {
    let wd = ui.available_width();
    let p = ui.painter().clone();
    let gt = p.layout_no_wrap(title.to_string(), f(14.5), TEXT);
    let gd = p.layout(desc.to_string(), f(12.0), MUTED, (wd - 32.0 - right_w - 16.0).max(120.0));
    let h = (14.0 + gt.size().y + 3.0 + gd.size().y + 14.0).max(58.0);
    let (rect, _) = ui.allocate_exact_size(vec2(wd, h), Sense::hover());
    p.rect_filled(rect, 12.0, a(Color32::WHITE, 8));
    p.rect_stroke(rect, 12.0, Stroke::new(1.0, a(BLUSH, 20)));
    let ty = rect.top() + 14.0;
    let dy = ty + gt.size().y + 3.0;
    p.galley(pos2(rect.left() + 16.0, ty), gt, TEXT);
    p.galley(pos2(rect.left() + 16.0, dy), gd, MUTED);
    ui.add_space(8.0);
    rect
}

fn setting_row(ui: &mut egui::Ui, title: &str, desc: &str, on: &mut bool) -> bool {
    let rect = row_base(ui, title, desc, 44.0);
    let tr = Rect::from_center_size(pos2(rect.right() - 16.0 - 21.0, rect.center().y), vec2(42.0, 24.0));
    toggle_at(ui, tr, Id::new(("toggle", title)), on)
}

fn setting_row_choice(ui: &mut egui::Ui, title: &str, desc: &str, options: &[(&str, &str)], cur: &mut String) -> bool {
    let p = ui.painter().clone();
    let ws: Vec<f32> = options.iter().map(|(_, l)| text_w(&p, l, f(13.0)) + 26.0).collect();
    let total: f32 = ws.iter().sum::<f32>() + 6.0 * (options.len() as f32 - 1.0);
    let rect = row_base(ui, title, desc, total);
    let mut changed = false;
    let current: String = (if cur.is_empty() { "fill" } else { cur.as_str() }).to_string();
    let mut x = rect.right() - 16.0 - total;
    for (i, (key, label)) in options.iter().enumerate() {
        let r = Rect::from_min_size(pos2(x, rect.center().y - 16.0), vec2(ws[i], 32.0));
        if chip_at(ui, r, Id::new(("choice", title, *key)), label, current == *key).clicked() && current != *key {
            *cur = key.to_string();
            changed = true;
        }
        x += ws[i] + 6.0;
    }
    changed
}

fn setting_row_slider(ui: &mut egui::Ui, title: &str, desc: &str, val: &mut u32) -> (bool, bool) {
    let rect = row_base(ui, title, desc, 230.0);
    let label = if *val == 0 { "Senyap".to_string() } else { format!("{}%", *val) };
    let p = ui.painter().clone();
    p.text(pos2(rect.right() - 16.0, rect.center().y), Align2::RIGHT_CENTER, label, fm(12.5), if *val == 0 { SUBTLE } else { PEACH });
    let sr = Rect::from_center_size(pos2(rect.right() - 16.0 - 56.0 - 80.0, rect.center().y), vec2(160.0, 28.0));
    slider_at(ui, sr, Id::new(("slider", title)), val)
}

// ---------------------------------------------------------------------------
// Aplikasi
// ---------------------------------------------------------------------------

#[derive(PartialEq, Clone, Copy)]
enum Page {
    Library,
    Displays,
    Favorites,
    Settings,
}

enum Ev {
    Applied(Result<bool, String>, Vec<String>),
    Stopped,
    Running(bool),
}

enum Act {
    Assign(usize, Option<usize>), // (item, monitor; None = semua)
    Remove(usize),
    Fav(usize),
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
}

fn decode_icon() -> (Vec<u8>, usize, usize) {
    let img = image::load_from_memory(ICON_PNG).expect("ikon rusak").to_rgba8();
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
    let mut v = egui::Visuals::dark();
    v.panel_fill = BG;
    v.window_fill = CARD;
    v.extreme_bg_color = Color32::from_rgb(0x1C, 0x17, 0x1A);
    v.override_text_color = Some(TEXT);
    v.selection.bg_fill = a(CORAL, 90);
    v.selection.stroke = Stroke::new(1.0, PEACH);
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
        let (rgba, w, h) = decode_icon();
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
        App {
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
        }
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
        if self.cfg.library.iter().any(|i| i.path == p) {
            return;
        }
        let name = path
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| p.clone());
        self.cfg.library.push(Item { path: p.clone(), name, fav: false });
        self.save();
        spawn_thumbs(vec![p], self.ctx.clone());
    }

    fn pick_files(&mut self) {
        if let Some(files) = rfd::FileDialog::new()
            .add_filter(
                "Video, GIF, gambar",
                &["mp4", "webm", "mkv", "mov", "avi", "gif", "jpg", "jpeg", "png", "bmp", "webp"],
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
                            if missing.is_empty() {
                                self.say("Wallpaper diterapkan.");
                            } else {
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
                    self.say("Wallpaper dihentikan.");
                    if self.reapply {
                        self.reapply = false;
                        self.apply();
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

    fn step_wallpaper(&mut self, dir: i32) {
        if self.cfg.library.is_empty() {
            return;
        }
        let n = self.cfg.library.len() as i32;
        let focus = self.focus.min(self.n_mon.saturating_sub(1));
        let cur = self
            .cfg
            .assigned
            .get(focus)
            .cloned()
            .flatten()
            .and_then(|p| self.cfg.library.iter().position(|i| i.path == p))
            .map(|i| i as i32)
            .unwrap_or(if dir > 0 { -1 } else { 0 });
        let next = (((cur + dir) % n) + n) % n;
        self.assign(next as usize, Some(focus));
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
        p.line_segment([bar.left_bottom(), bar.right_bottom()], Stroke::new(1.0, a(BLUSH, 22)));

        // Kiri: ikon, nama, versi.
        let icon_r = Rect::from_center_size(pos2(bar.left() + 28.0, bar.center().y), vec2(22.0, 22.0));
        p.image(
            self.icon.id(),
            icon_r,
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
            Color32::WHITE,
        );
        let nm = p.text(pos2(bar.left() + 46.0, bar.center().y), Align2::LEFT_CENTER, "Featherpaper", fb(14.0), TEXT);
        let ver = format!("v{}", env!("CARGO_PKG_VERSION"));
        let vg = p.layout_no_wrap(ver, fm(11.0), MUTED);
        let vr = Rect::from_min_size(pos2(nm.right() + 10.0, bar.center().y - 10.0), vg.size() + vec2(16.0, 6.0));
        p.rect_filled(vr, 10.0, a(Color32::WHITE, 12));
        p.rect_stroke(vr, 10.0, Stroke::new(1.0, a(BLUSH, 40)));
        p.galley(vr.min + vec2(8.0, 3.0), vg, MUTED);

        // Tengah: status engine.
        let status = if self.busy {
            "Menerapkan…".to_string()
        } else if self.running {
            format!("Engine aktif · {} monitor", self.n_mon)
        } else {
            "Engine berhenti".to_string()
        };
        let sg = p.layout_no_wrap(status, fm(12.0), TEXT);
        let pw = sg.size().x + 40.0;
        let pr = Rect::from_center_size(pos2(bar.center().x, bar.center().y), vec2(pw, 26.0));
        if pr.left() > vr.right() + 20.0 && pr.right() < bar.right() - 160.0 {
            p.rect_filled(pr, 13.0, a(Color32::WHITE, 10));
            p.rect_stroke(pr, 13.0, Stroke::new(1.0, a(BLUSH, 40)));
            let dot = if self.busy { PEACH } else if self.running { CORAL } else { SUBTLE };
            p.circle_filled(pos2(pr.left() + 14.0, pr.center().y), 3.5, dot);
            p.galley(pos2(pr.left() + 26.0, pr.center().y - sg.size().y / 2.0), sg, TEXT);
        }

        // Kanan: minimize, maximize, tutup.
        for (k, kind) in [(0usize, 2u8), (1, 1), (2, 0)] {
            let r = Rect::from_min_size(pos2(bar.right() - 46.0 * (k as f32 + 1.0), bar.top()), vec2(46.0, bar.height() - 1.0));
            let resp = ui.interact(r, Id::new(("cap", kind)), Sense::click());
            if resp.hovered() {
                let fill = if kind == 2 { Color32::from_rgb(0xC4, 0x2B, 0x3A) } else { a(Color32::WHITE, 20) };
                p.rect_filled(r, 0.0, fill);
            }
            let c = r.center();
            let st = Stroke::new(1.3, TEXT);
            match kind {
                0 => {
                    p.line_segment([c + vec2(-5.0, 0.0), c + vec2(5.0, 0.0)], st);
                }
                1 => {
                    p.rect_stroke(Rect::from_center_size(c, Vec2::splat(10.0)), 1.0, st);
                }
                _ => {
                    p.line_segment([c + vec2(-5.0, -5.0), c + vec2(5.0, 5.0)], st);
                    p.line_segment([c + vec2(-5.0, 5.0), c + vec2(5.0, -5.0)], st);
                }
            }
            if resp.clicked() {
                match kind {
                    2 => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                    1 => ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized)),
                    _ => ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true)),
                }
            }
        }
    }

    fn sidebar(&mut self, ui: &mut egui::Ui) {
        let p = ui.painter().clone();
        let area = ui.max_rect();
        let wd = ui.available_width();
        ui.add_space(14.0);
        let (lab, _) = ui.allocate_exact_size(vec2(wd, 20.0), Sense::hover());
        p.text(lab.left_center() + vec2(10.0, 0.0), Align2::LEFT_CENTER, "MENU", fm(10.5), SUBTLE);
        ui.add_space(2.0);
        let nfav = self.cfg.library.iter().filter(|i| i.fav).count();
        for (page, label, ic) in [
            (Page::Library, "Library", Ic::Library),
            (Page::Displays, "Displays", Ic::Display),
            (Page::Favorites, "Favorites", Ic::Heart),
            (Page::Settings, "Settings", Ic::Sliders),
        ] {
            let (rect, _) = ui.allocate_exact_size(vec2(wd, 42.0), Sense::hover());
            let resp = ui.interact(rect, Id::new(("nav", label)), Sense::click());
            hand(ui, &resp);
            let selected = self.page == page;
            if selected {
                let pts = rounded_points(rect, [10.0; 4], 6);
                let (x0, ww) = (rect.left(), rect.width());
                fill_poly(&p, &pts, None, &|q| lerp_c(a(CORAL, 52), a(CORAL, 4), (q.x - x0) / ww));
                p.rect_stroke(rect, 10.0, Stroke::new(1.0, a(CORAL, 40)));
                p.rect_filled(
                    Rect::from_center_size(pos2(rect.left() + 1.5, rect.center().y), vec2(3.0, 20.0)),
                    1.5,
                    CORAL,
                );
            } else if resp.hovered() {
                p.rect_filled(rect, 10.0, a(Color32::WHITE, 10));
            }
            let col = if selected { TEXT } else { MUTED };
            draw_icon(&p, pos2(rect.left() + 26.0, rect.center().y), 19.0, ic, if selected { PEACH } else { col });
            p.text(pos2(rect.left() + 46.0, rect.center().y), Align2::LEFT_CENTER, label, if selected { fb(14.0) } else { f(14.0) }, col);
            if page == Page::Favorites && nfav > 0 {
                let g = p.layout_no_wrap(nfav.to_string(), fm(11.0), PEACH);
                let br = Rect::from_center_size(pos2(rect.right() - 20.0, rect.center().y), vec2(g.size().x + 12.0, 18.0));
                p.rect_filled(br, 9.0, a(CORAL, 36));
                p.galley(br.center() - g.size() / 2.0, g, PEACH);
            }
            if resp.clicked() {
                self.page = page;
            }
            ui.add_space(2.0);
        }

        // Bawah: status engine.
        let sr = Rect::from_min_size(pos2(area.left(), area.bottom() - 46.0), vec2(wd, 40.0));
        p.rect_filled(sr, 10.0, a(Color32::WHITE, 9));
        p.rect_stroke(sr, 10.0, Stroke::new(1.0, a(BLUSH, 30)));
        let dot = if self.running { GREEN } else { SUBTLE };
        p.circle_filled(pos2(sr.left() + 16.0, sr.center().y), 4.0, dot);
        p.text(
            pos2(sr.left() + 30.0, sr.center().y),
            Align2::LEFT_CENTER,
            if self.running { "Engine aktif" } else { "Engine berhenti" },
            f(13.0),
            TEXT,
        );
        p.text(pos2(sr.right() - 12.0, sr.center().y), Align2::RIGHT_CENTER, format!("{} MON", self.n_mon), fm(10.5), SUBTLE);
    }

    // -----------------------------------------------------------------------
    // Header halaman (judul, chip monitor, tombol tambah)
    // -----------------------------------------------------------------------

    fn page_header(&mut self, ui: &mut egui::Ui, title: &str, subtitle: &str, add_btn: bool) {
        let wd = ui.available_width();
        let (rect, _) = ui.allocate_exact_size(vec2(wd, 62.0), Sense::hover());
        let p = ui.painter().clone();
        p.text(rect.left_top() + vec2(0.0, 0.0), Align2::LEFT_TOP, title, fb(27.0), TEXT);
        p.text(rect.left_top() + vec2(0.0, 38.0), Align2::LEFT_TOP, subtitle, f(13.0), MUTED);
        let mut x = rect.right();
        let mut add_clicked = false;
        if add_btn {
            let label = "Tambah Wallpaper";
            let bw = btn_w(&p, label, true, 18.0);
            let br = Rect::from_min_size(pos2(x - bw, rect.top() + 6.0), vec2(bw, 38.0));
            if gradient_button_at(ui, br, Id::new("add_btn"), label, Some(Ic::Plus)).clicked() {
                add_clicked = true;
            }
            x -= bw + 14.0;
        }
        if self.page != Page::Settings {
            for m in (0..self.n_mon.min(3)).rev() {
                let name = match self.cfg.assigned.get(m).cloned().flatten() {
                    Some(path) => self.item_name(&path),
                    None => "Kosong".to_string(),
                };
                let tag = p.layout_no_wrap(format!("D{}", m + 1), fm(12.0), PEACH);
                let ng = trunc_galley(&p, &name, f(12.5), MUTED, 120.0);
                let cw = 14.0 + tag.size().x + 8.0 + ng.size().x + 14.0;
                if x - cw < rect.left() + 380.0 {
                    break;
                }
                let r = Rect::from_min_size(pos2(x - cw, rect.top() + 6.0), vec2(cw, 38.0));
                p.rect_filled(r, 10.0, a(Color32::WHITE, 10));
                p.rect_stroke(r, 10.0, Stroke::new(1.0, a(BLUSH, 34)));
                let cy = r.center().y;
                p.galley(pos2(r.left() + 14.0, cy - tag.size().y / 2.0), tag.clone(), PEACH);
                p.galley(pos2(r.left() + 14.0 + tag.size().x + 8.0, cy - ng.size().y / 2.0), ng, MUTED);
                x -= cw + 8.0;
            }
        }
        if !self.msg.is_empty() {
            let g = p.layout_no_wrap(self.msg.clone(), f(12.5), PEACH);
            p.galley(pos2(rect.left(), rect.bottom() + 2.0), g, PEACH);
            ui.add_space(18.0);
        }
        if add_clicked {
            self.pick_files();
        }
    }

    // -----------------------------------------------------------------------
    // Halaman Library / Favorites
    // -----------------------------------------------------------------------

    fn library_page(&mut self, ui: &mut egui::Ui, favs_only: bool) {
        let (title, sub) = if favs_only {
            ("Favorites", "Wallpaper yang kamu tandai dengan ikon hati.")
        } else {
            ("Wallpaper Library", "Kelola wallpaper dan pilih untuk tiap monitor.")
        };
        self.page_header(ui, title, sub, !favs_only);
        ui.add_space(8.0);
        self.load_thumbs();

        // Baris filter + pencarian.
        let base: Vec<usize> = (0..self.cfg.library.len())
            .filter(|&i| !favs_only || self.cfg.library[i].fav)
            .collect();
        let count = |k: u8| -> usize {
            base.iter()
                .filter(|&&i| k == 0 || kind_of(&self.cfg.library[i].path) + 1 == k)
                .count()
        };
        let row_w = ui.available_width();
        let (row, _) = ui.allocate_exact_size(vec2(row_w, 34.0), Sense::hover());
        let p = ui.painter().clone();
        let mut x = row.left();
        for (label, k) in [("Semua", 0u8), ("Video", 1), ("GIF", 2), ("Gambar", 3)] {
            let text = if k == 0 { format!("{label} ({})", count(0)) } else { format!("{label} ({})", count(k)) };
            let wd = text_w(&p, &text, f(13.0)) + 26.0;
            let r = Rect::from_min_size(pos2(x, row.top() + 1.0), vec2(wd, 32.0));
            if chip_at(ui, r, Id::new(("filter", k)), &text, self.filter == k).clicked() {
                self.filter = k;
            }
            x += wd + 8.0;
        }
        let sw = 260.0f32.min((row.right() - x - 12.0).max(150.0));
        let sr = Rect::from_min_size(pos2(row.right() - sw, row.top() + 1.0), vec2(sw, 32.0));
        p.rect_filled(sr, 8.0, Color32::from_rgb(0x1C, 0x17, 0x1A));
        draw_icon(&p, pos2(sr.left() + 18.0, sr.center().y), 16.0, Ic::Search, MUTED);
        let te_rect = Rect::from_min_max(pos2(sr.left() + 34.0, sr.top() + 3.0), pos2(sr.right() - 8.0, sr.bottom() - 3.0));
        let te = ui.put(
            te_rect,
            egui::TextEdit::singleline(&mut self.query)
                .hint_text("Cari wallpaper...")
                .frame(false)
                .desired_width(te_rect.width()),
        );
        let focused = te.has_focus();
        p.rect_stroke(sr, 8.0, Stroke::new(if focused { 1.5 } else { 1.0 }, if focused { CORAL } else { a(BLUSH, 40) }));

        // Area drop file (hanya di Library).
        let empty = self.cfg.library.is_empty();
        let mut browse = false;
        if !favs_only {
            ui.add_space(10.0);
            let dz_h = if empty { 210.0 } else { 56.0 };
            let (dz, _) = ui.allocate_exact_size(vec2(ui.available_width(), dz_h), Sense::hover());
            let hot = self.drop_hover;
            p.rect_filled(dz, 14.0, a(CORAL, if hot { 30 } else { 9 }));
            let line_col = if hot { CORAL } else { a(BLUSH, 90) };
            let r = dz.shrink(1.0);
            let corners = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()];
            for i in 0..4 {
                let (p0, p1) = (corners[i], corners[(i + 1) % 4]);
                let (q0, q1) = {
                    // Sisakan sudut bulat dengan memendekkan ujung garis.
                    let d = (p1 - p0).normalized() * 12.0;
                    (p0 + d, p1 - d)
                };
                p.extend(egui::Shape::dashed_line(&[q0, q1], Stroke::new(1.2, line_col), 6.0, 5.0));
            }
            if empty {
                let c = dz.center();
                let cr = Rect::from_center_size(pos2(c.x, c.y - 44.0), vec2(54.0, 54.0));
                p.rect_filled(cr, 14.0, a(CORAL, 34));
                p.rect_stroke(cr, 14.0, Stroke::new(1.0, a(CORAL, 80)));
                draw_icon(&p, cr.center(), 26.0, Ic::Upload, PEACH);
                p.text(pos2(c.x, c.y + 2.0), Align2::CENTER_CENTER, "Library masih kosong", fb(17.0), TEXT);
                p.text(pos2(c.x, c.y + 26.0), Align2::CENTER_CENTER, "Seret file MP4, WebM, GIF, atau gambar ke jendela ini", f(13.0), MUTED);
                let br = Rect::from_center_size(pos2(c.x, c.y + 62.0), vec2(150.0, 34.0));
                if ghost_button_at(ui, br, Id::new("browse_empty"), "Telusuri file", Some(Ic::Plus)).clicked() {
                    browse = true;
                }
            } else {
                let ib = Rect::from_center_size(pos2(dz.left() + 32.0, dz.center().y), vec2(34.0, 34.0));
                p.rect_filled(ib, 10.0, a(CORAL, 34));
                draw_icon(&p, ib.center(), 18.0, Ic::Upload, PEACH);
                let t = p.text(pos2(dz.left() + 58.0, dz.center().y), Align2::LEFT_CENTER, "Seret file media ke sini", fb(14.0), TEXT);
                if t.right() + 300.0 < dz.right() {
                    p.text(pos2(t.right() + 12.0, dz.center().y), Align2::LEFT_CENTER, "mendukung MP4, WebM, GIF, dan gambar", f(13.0), MUTED);
                }
                let br = Rect::from_center_size(pos2(dz.right() - 64.0, dz.center().y), vec2(100.0, 32.0));
                if ghost_button_at(ui, br, Id::new("browse_btn"), "Telusuri", None).clicked() {
                    browse = true;
                }
            }
        }
        ui.add_space(14.0);

        // Filter tampilan.
        let q = self.query.trim().to_lowercase();
        let visible: Vec<usize> = base
            .iter()
            .copied()
            .filter(|&i| {
                let it = &self.cfg.library[i];
                (self.filter == 0 || kind_of(&it.path) + 1 == self.filter)
                    && (q.is_empty() || it.name.to_lowercase().contains(&q))
            })
            .collect();

        if visible.is_empty() {
            if !empty || favs_only {
                let msg = if favs_only && base.is_empty() {
                    "Belum ada favorit. Tekan ikon hati pada kartu wallpaper."
                } else {
                    "Tidak ada wallpaper yang cocok."
                };
                ui.add_space(30.0);
                ui.vertical_centered(|ui| {
                    ui.label(egui::RichText::new(msg).color(MUTED));
                });
            }
            if browse {
                self.pick_files();
            }
            return;
        }

        // Grid kartu.
        let thumbs = &self.thumbs;
        let infos = &self.info;
        let n = self.n_mon;
        let assigned = self.cfg.assigned.clone();
        let items = self.cfg.library.clone();
        let mut act: Option<Act> = None;
        let ptr = ui.input(|i| i.pointer.hover_pos());

        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            let avail_w = ui.available_width() - 4.0;
            let gap = 20.0;
            let cols = (((avail_w + gap) / (250.0 + gap)).floor() as usize).max(1);
            let card_w = ((avail_w - gap * (cols as f32 - 1.0)) / cols as f32).floor();
            let thumb_h = (card_w * 9.0 / 16.0).round();
            let card_h = thumb_h + 62.0;
            let rows = (visible.len() + cols - 1) / cols;
            let (area, _) = ui.allocate_exact_size(vec2(avail_w, rows as f32 * (card_h + gap) + 90.0), Sense::hover());
            let p = ui.painter().clone();

            for (k, &idx) in visible.iter().enumerate() {
                let item = &items[idx];
                let (r, c) = (k / cols, k % cols);
                let min = area.min + vec2(c as f32 * (card_w + gap), r as f32 * (card_h + gap));
                let rect = Rect::from_min_size(min, vec2(card_w, card_h));
                let trect = Rect::from_min_size(min, vec2(card_w, thumb_h));
                let hov = ptr.map_or(false, |q| rect.contains(q));
                let active = assigned.iter().any(|x| x.as_deref() == Some(item.path.as_str()));
                let missing = !Path::new(&item.path).exists();

                if active {
                    for (g, al) in [(8.0, 10u8), (4.0, 18)] {
                        p.rect_filled(rect.expand(g), 16.0 + g, a(CORAL, al));
                    }
                }
                p.rect_filled(rect, 16.0, if hov { CARD_HI } else { CARD });
                let ext = Path::new(&item.path)
                    .extension()
                    .map(|e| e.to_string_lossy().to_uppercase())
                    .unwrap_or_default();
                paint_thumb(&p, trect, [16.0, 16.0, 0.0, 0.0], thumbs.get(&item.path), &ext, &item.name);
                p.rect_stroke(
                    rect,
                    16.0,
                    Stroke::new(if active { 1.5 } else { 1.0 }, if active { a(PEACH, 120) } else { a(BLUSH, 32) }),
                );

                if hov {
                    let pts = rounded_points(trect, [16.0, 16.0, 0.0, 0.0], 8);
                    fill_poly(&p, &pts, None, &|_| a(Color32::BLACK, 105));
                    let mut labels: Vec<(String, Option<usize>)> =
                        (0..n.min(4)).map(|m| (format!("D{}", m + 1), Some(m))).collect();
                    if n > 1 {
                        labels.push(("Semua".to_string(), None));
                    }
                    let ws: Vec<f32> = labels.iter().map(|(l, _)| (text_w(&p, l, fb(12.5)) + 26.0).max(46.0)).collect();
                    let total: f32 = ws.iter().sum::<f32>() + 6.0 * (labels.len() as f32 - 1.0);
                    let mut x = trect.center().x - total / 2.0;
                    let y = trect.center().y - 15.0;
                    for (i, (l, m)) in labels.iter().enumerate() {
                        let br = Rect::from_min_size(pos2(x, y), vec2(ws[i], 30.0));
                        let resp = ui.interact(br, Id::new(("assign", idx, i)), Sense::click());
                        hand(ui, &resp);
                        let on = match m {
                            Some(mm) => assigned.get(*mm).and_then(|v| v.as_deref()) == Some(item.path.as_str()),
                            None => false,
                        };
                        let bg = if on {
                            CORAL
                        } else if resp.hovered() {
                            a(CORAL, 210)
                        } else {
                            a(Color32::BLACK, 175)
                        };
                        p.rect_filled(br, 15.0, bg);
                        p.rect_stroke(br, 15.0, Stroke::new(1.0, a(Color32::WHITE, 40)));
                        p.text(br.center(), Align2::CENTER_CENTER, l, fb(12.5), Color32::WHITE);
                        if resp.clicked() && !missing {
                            act = Some(Act::Assign(idx, *m));
                        }
                        x += ws[i] + 6.0;
                    }
                    let tr = Rect::from_center_size(pos2(trect.right() - 24.0, trect.top() + 24.0), vec2(30.0, 30.0));
                    let resp = ui.interact(tr, Id::new(("remove", idx)), Sense::click());
                    hand(ui, &resp);
                    p.circle_filled(tr.center(), 15.0, if resp.hovered() { Color32::from_rgb(0xC4, 0x2B, 0x3A) } else { a(Color32::BLACK, 170) });
                    draw_icon(&p, tr.center(), 15.0, Ic::Trash, Color32::WHITE);
                    if resp.clicked() {
                        act = Some(Act::Remove(idx));
                    }
                }

                // Lencana monitor yang memakai wallpaper ini.
                let mut bx = trect.left() + 10.0;
                for m in 0..n {
                    if assigned.get(m).and_then(|v| v.as_deref()) == Some(item.path.as_str()) {
                        bx += paint_pill(&p, pos2(bx, trect.top() + 10.0), &format!("Display {}", m + 1)) + 6.0;
                        if bx > trect.right() - 60.0 {
                            break;
                        }
                    }
                }

                // Badan kartu: nama, info, tombol hati.
                draw_trunc(&p, pos2(rect.left() + 14.0, thumb_h + 11.0), &clean_name(&item.name), fb(14.0), TEXT, card_w - 14.0 - 48.0);
                if missing {
                    p.text(pos2(rect.left() + 14.0, thumb_h + 33.0), Align2::LEFT_TOP, "File tidak ditemukan", f(12.0), Color32::from_rgb(0xFF, 0x8A, 0x80));
                } else {
                    let info = infos.get(&item.path).cloned().unwrap_or_default();
                    p.text(pos2(rect.left() + 14.0, thumb_h + 33.0), Align2::LEFT_TOP, info, f(12.0), MUTED);
                }
                let hr = Rect::from_center_size(pos2(rect.right() - 28.0, thumb_h + 31.0), vec2(34.0, 34.0));
                let resp = ui.interact(hr, Id::new(("fav", idx)), Sense::click());
                hand(ui, &resp);
                if item.fav {
                    draw_icon(&p, hr.center(), 20.0, Ic::HeartFill, CORAL);
                } else {
                    draw_icon(&p, hr.center(), 20.0, Ic::Heart, if resp.hovered() { TEXT } else { MUTED });
                }
                if resp.clicked() {
                    act = Some(Act::Fav(idx));
                }
            }
        });

        if browse {
            self.pick_files();
        }
        match act {
            Some(Act::Assign(idx, m)) => self.assign(idx, m),
            Some(Act::Fav(idx)) => {
                self.cfg.library[idx].fav = !self.cfg.library[idx].fav;
                self.save();
            }
            Some(Act::Remove(idx)) => {
                let path = self.cfg.library.remove(idx).path;
                self.thumbs.remove(&path);
                self.info.remove(&path);
                let _ = std::fs::remove_file(thumb_path(&path));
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

    // -----------------------------------------------------------------------
    // Halaman Displays
    // -----------------------------------------------------------------------

    fn displays_page(&mut self, ui: &mut egui::Ui) {
        self.page_header(ui, "Displays & Setup", "Pilih wallpaper untuk tiap monitor (urut dari kiri ke kanan).", false);
        ui.add_space(10.0);
        self.load_thumbs();
        let lib: Vec<(String, String)> = self
            .cfg
            .library
            .iter()
            .map(|i| (i.path.clone(), clean_name(&i.name)))
            .collect();
        let mons = self.mons.clone();
        let assigned = self.cfg.assigned.clone();
        let thumbs = &self.thumbs;
        let mut act: Option<(usize, Option<usize>)> = None; // (monitor, item; None = kosong)

        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            for (m, mon) in mons.iter().enumerate() {
                let wd = ui.available_width() - 4.0;
                let p = ui.painter().clone();
                let pad = 20.0;
                let (tw, th) = (224.0, 126.0);
                let rw = wd - pad - tw - 20.0 - pad;
                let mut labels: Vec<String> = vec!["Kosong".to_string()];
                labels.extend(lib.iter().map(|(_, n)| {
                    if n.chars().count() > 24 {
                        n.chars().take(23).collect::<String>() + "…"
                    } else {
                        n.clone()
                    }
                }));
                let (rel, flow_h) = flow_layout(&p, &labels, rw.max(160.0), 32.0, 8.0);
                let h = (pad * 2.0 + th).max(pad * 2.0 + 64.0 + flow_h);
                let (rect, _) = ui.allocate_exact_size(vec2(wd, h), Sense::hover());
                p.rect_filled(rect, 16.0, CARD);
                p.rect_stroke(rect, 16.0, Stroke::new(1.0, a(BLUSH, 30)));

                let cur = assigned.get(m).cloned().flatten();
                let trect = Rect::from_min_size(rect.min + vec2(pad, pad), vec2(tw, th));
                let cur_name = cur.as_deref().and_then(|c| lib.iter().find(|(lp, _)| lp == c).map(|(_, n)| n.clone()));
                paint_thumb(
                    &p,
                    trect,
                    [12.0; 4],
                    cur.as_deref().and_then(|c| thumbs.get(c)),
                    if cur.is_some() { "" } else { "KOSONG" },
                    cur_name.as_deref().unwrap_or("-"),
                );
                p.rect_stroke(trect, 12.0, Stroke::new(1.0, a(BLUSH, 40)));

                let rx = trect.right() + 20.0;
                let ry = rect.top() + pad;
                let tag = p.layout_no_wrap(format!("Display {}", m + 1), fm(12.0), Color32::from_rgb(0xFF, 0xD9, 0xD6));
                let tr = Rect::from_min_size(pos2(rx, ry), tag.size() + vec2(20.0, 8.0));
                p.rect_filled(tr, 6.0, a(CORAL, 70));
                p.rect_stroke(tr, 6.0, Stroke::new(1.0, a(CORAL, 130)));
                p.galley(tr.min + vec2(10.0, 4.0), tag, TEXT);
                let info = format!(
                    "{}{}x{}",
                    if mon.primary { "Utama · " } else { "Sekunder · " },
                    mon.w,
                    mon.h
                );
                p.text(pos2(tr.right() + 10.0, tr.center().y), Align2::LEFT_CENTER, info, fm(12.0), MUTED);
                if cur.is_some() {
                    p.circle_filled(pos2(rect.right() - pad - 4.0, tr.center().y), 4.0, GREEN);
                    p.text(pos2(rect.right() - pad - 14.0, tr.center().y), Align2::RIGHT_CENTER, "Aktif", f(12.0), MUTED);
                }
                draw_trunc(&p, pos2(rx, ry + 30.0), cur_name.as_deref().unwrap_or("Belum ada wallpaper"), fb(16.0), TEXT, rw);
                for (i, rr) in rel.iter().enumerate() {
                    let r = Rect::from_min_size(pos2(rx, ry + 64.0) + rr.min.to_vec2(), rr.size());
                    let active = if i == 0 {
                        cur.is_none()
                    } else {
                        cur.as_deref() == Some(lib[i - 1].0.as_str())
                    };
                    if chip_at(ui, r, Id::new(("dchip", m, i)), &labels[i], active).clicked() && !active {
                        act = Some((m, if i == 0 { None } else { Some(i - 1) }));
                    }
                }
                ui.add_space(14.0);
            }
        });

        if let Some((m, item)) = act {
            match item {
                Some(i) => self.assign(i, Some(m)),
                None => {
                    if let Some(slot) = self.cfg.assigned.get_mut(m) {
                        *slot = None;
                    }
                    self.save();
                    self.apply();
                }
            }
        }
    }

    // -----------------------------------------------------------------------
    // Halaman Settings
    // -----------------------------------------------------------------------

    fn settings_page(&mut self, ui: &mut egui::Ui) {
        self.page_header(ui, "Pengaturan Engine", "Atur pemutaran, aturan auto-pause, dan perilaku sistem.", false);
        ui.add_space(10.0);
        let mut changed = false;
        let mut engine_changed = false;
        let mut autostart_err: Option<String> = None;
        let mut do_apply = false;
        let mut do_stop = false;
        let mons = self.mons.clone();
        let running = self.running;
        let busy = self.busy;
        let names: Vec<String> = (0..mons.len())
            .map(|m| match self.cfg.assigned.get(m).cloned().flatten() {
                Some(path) => self.item_name(&path),
                None => "Kosong".to_string(),
            })
            .collect();
        let assigned_any: Vec<bool> = (0..mons.len())
            .map(|m| self.cfg.assigned.get(m).cloned().flatten().is_some())
            .collect();
        let cfg = &mut self.cfg;
        let mut vol_finished = false;

        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.set_max_width(840.0);

            // Status engine.
            card(ui, |ui| {
                let wd = ui.available_width();
                let (rect, _) = ui.allocate_exact_size(vec2(wd, 44.0), Sense::hover());
                let p = ui.painter().clone();
                let dot = if running { GREEN } else { SUBTLE };
                p.circle_filled(pos2(rect.left() + 8.0, rect.center().y), 5.0, a(dot, 60));
                p.circle_filled(pos2(rect.left() + 8.0, rect.center().y), 3.5, dot);
                p.text(pos2(rect.left() + 24.0, rect.top() + 2.0), Align2::LEFT_TOP, if running { "Engine aktif" } else { "Engine berhenti" }, fb(16.0), TEXT);
                p.text(
                    pos2(rect.left() + 24.0, rect.top() + 25.0),
                    Align2::LEFT_TOP,
                    format!("featherpaper {} · {} monitor", env!("CARGO_PKG_VERSION"), mons.len()),
                    fm(11.5),
                    MUTED,
                );
                let b1 = btn_w(&p, "Terapkan ulang", false, 16.0);
                let r1 = Rect::from_min_size(pos2(rect.right() - b1, rect.top() + 4.0), vec2(b1, 36.0));
                if gradient_button_at(ui, r1, Id::new("restart_btn"), "Terapkan ulang", None).clicked() && !busy {
                    do_apply = true;
                }
                let b2 = btn_w(&p, "Hentikan", false, 16.0);
                let r2 = Rect::from_min_size(pos2(r1.left() - 10.0 - b2, rect.top() + 4.0), vec2(b2, 36.0));
                if ghost_button_at(ui, r2, Id::new("stop_btn"), "Hentikan", None).clicked() && !busy {
                    do_stop = true;
                }
            });

            card(ui, |ui| {
                card_header(ui, Ic::Gauge, "Pemutaran & Performa", "Atur cara wallpaper diputar", Some("mpv · hwdec"));
                engine_changed |= setting_row_choice(
                    ui,
                    "Mode skala",
                    "Cara gambar menyesuaikan layar: isi penuh (dipotong), utuh (ada bingkai), atau diregangkan.",
                    &[("fill", "Isi"), ("fit", "Utuh"), ("stretch", "Regang")],
                    &mut cfg.scale,
                );
                engine_changed |= setting_row(
                    ui,
                    "Hemat RAM",
                    "Tutup pemutar saat pause lebih dari 10 detik. RAM kembali bebas saat main game; ada jeda sekitar 1 detik dan video mulai dari awal saat lanjut.",
                    &mut cfg.free_on_pause,
                );
                let (ch, fin) = setting_row_slider(
                    ui,
                    "Volume suara",
                    "Senyap secara bawaan. Kalau diaktifkan, suara hanya keluar dari satu monitor (yang pertama).",
                    &mut cfg.volume,
                );
                if ch {
                    changed = true;
                }
                if fin {
                    vol_finished = true;
                }
            });

            card(ui, |ui| {
                card_header(ui, Ic::Gamepad, "Aturan Auto-Pause", "Hemat daya dan beri GPU penuh untuk game", Some("otomatis"));
                engine_changed |= setting_row(
                    ui,
                    "Pause semua monitor",
                    "Saat ada jendela fullscreen (game, video), pause semua monitor. Matikan untuk pause hanya monitor yang tertutup.",
                    &mut cfg.pause_all,
                );
                engine_changed |= setting_row(
                    ui,
                    "Pause saat memakai baterai",
                    "Untuk laptop: wallpaper berhenti selama kabel daya dicabut dan lanjut lagi saat dicolok.",
                    &mut cfg.pause_battery,
                );
            });

            card(ui, |ui| {
                card_header(ui, Ic::Display, "Multi-Monitor", &format!("Terdeteksi {} layar aktif", mons.len()), None);
                let wd = ui.available_width();
                let cols = mons.len().min(2).max(1);
                let gap = 12.0;
                let bw = (wd - gap * (cols as f32 - 1.0)) / cols as f32;
                let rows = (mons.len() + cols - 1) / cols;
                let (area, _) = ui.allocate_exact_size(vec2(wd, rows as f32 * 84.0 + (rows as f32 - 1.0) * gap), Sense::hover());
                let p = ui.painter().clone();
                for (m, mon) in mons.iter().enumerate() {
                    let (r, c) = (m / cols, m % cols);
                    let rect = Rect::from_min_size(area.min + vec2(c as f32 * (bw + gap), r as f32 * (84.0 + gap)), vec2(bw, 84.0));
                    p.rect_filled(rect, 12.0, a(Color32::WHITE, 8));
                    p.rect_stroke(rect, 12.0, Stroke::new(1.0, a(BLUSH, 28)));
                    let tag = p.layout_no_wrap(format!("Display {}", m + 1), fm(11.5), Color32::from_rgb(0xFF, 0xD9, 0xD6));
                    let tr = Rect::from_min_size(rect.min + vec2(14.0, 12.0), tag.size() + vec2(16.0, 6.0));
                    p.rect_filled(tr, 5.0, a(CORAL, 70));
                    p.galley(tr.min + vec2(8.0, 3.0), tag, TEXT);
                    p.text(
                        pos2(tr.right() + 8.0, tr.center().y),
                        Align2::LEFT_CENTER,
                        format!("{}x{}{}", mon.w, mon.h, if mon.primary { " · utama" } else { "" }),
                        fm(11.5),
                        MUTED,
                    );
                    if assigned_any[m] {
                        p.circle_filled(pos2(rect.right() - 16.0, tr.center().y), 3.5, GREEN);
                    }
                    draw_trunc(&p, pos2(rect.left() + 14.0, rect.top() + 44.0), &names[m], fb(14.0), TEXT, bw - 28.0);
                }
                ui.add_space(2.0);
            });

            card(ui, |ui| {
                card_header(ui, Ic::Power, "Startup Sistem", "Perilaku saat Windows menyala", None);
                let mut on = cfg.autostart;
                if setting_row(
                    ui,
                    "Jalan otomatis saat Windows start",
                    "Wallpaper langsung diputar tanpa membuka jendela ini.",
                    &mut on,
                ) {
                    match set_autostart(on) {
                        Ok(()) => {
                            cfg.autostart = on;
                            changed = true;
                        }
                        Err(e) => autostart_err = Some(format!("Gagal mengatur autostart: {e}")),
                    }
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
        if do_apply {
            self.apply();
        }
        if do_stop {
            self.stop();
        }
    }

    // -----------------------------------------------------------------------
    // Bar bawah
    // -----------------------------------------------------------------------

    fn pending_bar(&mut self, ui: &mut egui::Ui) {
        let avail = ui.available_width();
        let bw = avail.min(860.0);
        let (full, _) = ui.allocate_exact_size(vec2(avail, 60.0), Sense::hover());
        let bar = Rect::from_center_size(full.center(), vec2(bw, 56.0));
        let p = ui.painter().clone();
        p.rect_filled(bar, 16.0, CARD_HI);
        p.rect_stroke(bar, 16.0, Stroke::new(1.0, a(PEACH, 70)));
        draw_icon(&p, pos2(bar.left() + 28.0, bar.center().y), 20.0, Ic::Info, PEACH);
        draw_trunc(
            &p,
            pos2(bar.left() + 52.0, bar.center().y - 9.0),
            "Perubahan pengaturan belum diterapkan ke engine.",
            f(13.5),
            TEXT,
            bw - 52.0 - 150.0,
        );
        let label = "Terapkan";
        let b = btn_w(&p, label, false, 20.0);
        let br = Rect::from_center_size(pos2(bar.right() - 16.0 - b / 2.0, bar.center().y), vec2(b, 36.0));
        if gradient_button_at(ui, br, Id::new("apply_pending"), label, None).clicked() {
            self.apply();
        }
    }

    fn player_bar(&mut self, ui: &mut egui::Ui) {
        let avail = ui.available_width();
        let bw = avail.min(880.0);
        let (full, _) = ui.allocate_exact_size(vec2(avail, 70.0), Sense::hover());
        let bar = Rect::from_center_size(full.center(), vec2(bw, 68.0));
        let p = ui.painter().clone();
        for (g, al) in [(10.0, 8u8), (5.0, 14)] {
            p.rect_filled(bar.expand(g), 22.0 + g, a(Color32::BLACK, al));
        }
        p.rect_filled(bar, 20.0, Color32::from_rgb(0x2A, 0x24, 0x28));
        p.rect_stroke(bar, 20.0, Stroke::new(1.0, a(BLUSH, 44)));

        let focus = self.focus.min(self.n_mon.saturating_sub(1));
        let cur = self.cfg.assigned.get(focus).cloned().flatten();
        let name = cur.as_deref().map(|c| self.item_name(c));

        // Kiri: thumbnail kecil + judul.
        let tr = Rect::from_min_size(bar.left_top() + vec2(12.0, 12.0), vec2(44.0, 44.0));
        paint_thumb(
            &p,
            tr,
            [10.0; 4],
            cur.as_deref().and_then(|c| self.thumbs.get(c)),
            "",
            name.as_deref().unwrap_or("-"),
        );
        let ctrl_left = bar.center().x - 74.0;
        let tw = (ctrl_left - 16.0 - (tr.right() + 12.0)).max(60.0);
        draw_trunc(&p, pos2(tr.right() + 12.0, bar.top() + 16.0), name.as_deref().unwrap_or("Belum ada wallpaper"), fb(14.0), TEXT, tw);
        let sub = if self.running { format!("D{} · Sedang aktif", focus + 1) } else { format!("D{} · Engine berhenti", focus + 1) };
        draw_trunc(&p, pos2(tr.right() + 12.0, bar.top() + 37.0), &sub, f(12.0), MUTED, tw);

        // Tengah: sebelumnya, play/pause, berikutnya.
        let cy = bar.center().y;
        let mut act_prev = false;
        let mut act_next = false;
        let mut act_toggle = false;
        let rp = Rect::from_center_size(pos2(bar.center().x - 52.0, cy), vec2(34.0, 34.0));
        let resp = ui.interact(rp, Id::new("pl_prev"), Sense::click());
        hand(ui, &resp);
        draw_icon(&p, rp.center(), 19.0, Ic::Prev, if resp.hovered() { TEXT } else { MUTED });
        act_prev = resp.clicked() || act_prev;
        let rn = Rect::from_center_size(pos2(bar.center().x + 52.0, cy), vec2(34.0, 34.0));
        let resp = ui.interact(rn, Id::new("pl_next"), Sense::click());
        hand(ui, &resp);
        draw_icon(&p, rn.center(), 19.0, Ic::Next, if resp.hovered() { TEXT } else { MUTED });
        act_next = resp.clicked() || act_next;
        let rc = Rect::from_center_size(pos2(bar.center().x, cy), vec2(44.0, 44.0));
        let resp = ui.interact(rc, Id::new("pl_toggle"), Sense::click());
        hand(ui, &resp);
        if resp.hovered() {
            for (g, al) in [(6.0, 18u8), (3.0, 34)] {
                p.circle_filled(rc.center(), 22.0 + g, a(CORAL, al));
            }
        }
        let pts = rounded_points(rc, [22.0; 4], 10);
        let (x0, ww) = (rc.left(), rc.width());
        fill_poly(&p, &pts, None, &|q| lerp_c(GRAD0, CORAL, (q.x - x0) / ww));
        let ic = if self.busy { Ic::Pause } else if self.running { Ic::Pause } else { Ic::Play };
        draw_icon(&p, pos2(rc.center().x + if ic == Ic::Play { 1.0 } else { 0.0 }, rc.center().y), 20.0, ic, Color32::WHITE);
        act_toggle = resp.clicked() || act_toggle;

        // Kanan: pemilih display dan volume.
        let nsel = self.n_mon.min(4);
        let seg_w = 38.0 * nsel as f32 + 8.0;
        let seg = Rect::from_min_size(pos2(bar.right() - 16.0 - seg_w, cy - 17.0), vec2(seg_w, 34.0));
        if nsel > 1 {
            p.rect_filled(seg, 10.0, Color32::from_rgb(0x1C, 0x17, 0x1A));
            p.rect_stroke(seg, 10.0, Stroke::new(1.0, a(BLUSH, 40)));
            for m in 0..nsel {
                let r = Rect::from_min_size(seg.min + vec2(4.0 + 38.0 * m as f32, 4.0), vec2(38.0, 26.0));
                let resp = ui.interact(r, Id::new(("pl_focus", m)), Sense::click());
                hand(ui, &resp);
                if m == focus {
                    p.rect_filled(r, 7.0, a(CORAL, 60));
                    p.rect_stroke(r, 7.0, Stroke::new(1.0, a(CORAL, 140)));
                }
                p.text(r.center(), Align2::CENTER_CENTER, format!("D{}", m + 1), fm(12.0), if m == focus { TEXT } else { MUTED });
                if resp.clicked() {
                    self.focus = m;
                }
            }
        }
        let right_edge = if nsel > 1 { seg.left() - 14.0 } else { bar.right() - 16.0 };
        if bw >= 760.0 {
            let sr = Rect::from_center_size(pos2(right_edge - 55.0, cy), vec2(110.0, 28.0));
            let mut vol = self.cfg.volume;
            let (ch, fin) = slider_at(ui, sr, Id::new("pl_volume"), &mut vol);
            if ch {
                self.cfg.volume = vol;
            }
            let ir = Rect::from_center_size(pos2(sr.left() - 14.0, cy), vec2(26.0, 26.0));
            draw_icon(&p, ir.center(), 19.0, if self.cfg.volume == 0 { Ic::VolumeOff } else { Ic::Volume }, MUTED);
            if fin {
                self.save();
                self.apply();
            }
        }

        if act_prev {
            self.step_wallpaper(-1);
        }
        if act_next {
            self.step_wallpaper(1);
        }
        if act_toggle {
            if self.running {
                self.stop();
            } else {
                self.apply();
            }
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll(ctx);

        // Seret-lepas file ke jendela = tambah ke library.
        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect());
        for p in dropped {
            self.add_path(p);
        }
        self.drop_hover = ctx.input(|i| !i.raw.hovered_files.is_empty());

        egui::TopBottomPanel::top("title")
            .exact_height(42.0)
            .frame(egui::Frame::none().fill(BG_TITLE))
            .show_separator_line(false)
            .show(ctx, |ui| self.title_bar(ui, ctx));

        egui::SidePanel::left("nav")
            .exact_width(220.0)
            .resizable(false)
            .frame(egui::Frame::none().fill(SIDEBAR).inner_margin(egui::Margin::symmetric(12.0, 8.0)))
            .show_separator_line(false)
            .show(ctx, |ui| self.sidebar(ui));

        let bottom_frame = egui::Frame::none().fill(BG).inner_margin(egui::Margin { left: 28.0, right: 28.0, top: 4.0, bottom: 14.0 });
        if self.page == Page::Settings {
            if self.pending {
                egui::TopBottomPanel::bottom("bottom")
                    .exact_height(82.0)
                    .frame(bottom_frame)
                    .show_separator_line(false)
                    .show(ctx, |ui| self.pending_bar(ui));
            }
        } else {
            egui::TopBottomPanel::bottom("bottom")
                .exact_height(92.0)
                .frame(bottom_frame)
                .show_separator_line(false)
                .show(ctx, |ui| self.player_bar(ui));
        }

        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(BG).inner_margin(egui::Margin { left: 32.0, right: 28.0, top: 24.0, bottom: 0.0 }))
            .show(ctx, |ui| match self.page {
                Page::Library => self.library_page(ui, false),
                Page::Favorites => self.library_page(ui, true),
                Page::Displays => self.displays_page(ui),
                Page::Settings => self.settings_page(ui),
            });
    }
}

fn main() -> eframe::Result<()> {
    // Mode autostart: jalankan engine dengan konfigurasi terakhir lalu keluar (tanpa jendela).
    if std::env::args().any(|a| a == "--autostart") {
        let cfg = load_config();
        let _ = start_engine(&cfg, list_monitors().len());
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

    let (rgba, w, h) = decode_icon();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Featherpaper")
            .with_decorations(false) // title bar digambar sendiri (lihat title_bar)
            .with_inner_size([1120.0, 740.0])
            .with_min_inner_size([820.0, 540.0])
            .with_icon(egui::IconData { rgba, width: w as u32, height: h as u32 }),
        ..Default::default()
    };
    eframe::run_native("Featherpaper", options, Box::new(|cc| Ok(Box::new(App::new(cc)))))
}
