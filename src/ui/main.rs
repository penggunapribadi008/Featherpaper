// Featherpaper UI: library wallpaper, pengaturan, dan kontrol engine.
//
// UI ini hanya mengatur konfigurasi lalu menjalankan featherpaper.exe (engine) di latar
// belakang. Menutup UI tidak menghentikan wallpaper; pakai tombol "Hentikan".
// Konfigurasi disimpan di %APPDATA%\Featherpaper\config.json.
#![windows_subsystem = "windows"]

use std::os::windows::process::CommandExt;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use eframe::egui::{self, Color32, RichText, Stroke, Vec2};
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
const BG: Color32 = Color32::from_rgb(0x15, 0x13, 0x14);
const SIDEBAR: Color32 = Color32::from_rgb(0x1A, 0x17, 0x19);
const CARD: Color32 = Color32::from_rgb(0x28, 0x22, 0x26);
const BORDER: Color32 = Color32::from_rgb(0x4A, 0x39, 0x3B);
const TEXT: Color32 = Color32::from_rgb(0xFF, 0xF8, 0xF5);
const MUTED: Color32 = Color32::from_rgb(0xC5, 0xB4, 0xB8);

// ---------------------------------------------------------------------------
// Konfigurasi
// ---------------------------------------------------------------------------

#[derive(Serialize, Deserialize, Clone, Default)]
struct Item {
    path: String,
    name: String,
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

unsafe extern "system" fn count_cb(_m: HMONITOR, _dc: HDC, _rc: *mut RECT, lparam: LPARAM) -> BOOL {
    *(lparam.0 as *mut usize) += 1;
    TRUE
}

fn monitor_count() -> usize {
    let mut n: usize = 0;
    unsafe {
        let _ = EnumDisplayMonitors(
            HDC::default(),
            None,
            Some(count_cb),
            LPARAM(&mut n as *mut usize as isize),
        );
    }
    n.max(1)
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

type Thumb = (egui::TextureHandle, f32, f32);

/// Gambar thumbnail (dipotong tengah supaya pas) atau kotak berwarna dengan label kalau belum ada.
fn paint_thumb(ui: &egui::Ui, rect: egui::Rect, thumb: Option<&Thumb>, label: &str, seed: &str) {
    let hue = seed.bytes().fold(0u32, |a, b| a.wrapping_mul(31).wrapping_add(b as u32));
    let c1 = Color32::from_rgb(70 + (hue % 60) as u8, 40 + (hue / 7 % 40) as u8, 55 + (hue / 13 % 50) as u8);
    let p = ui.painter();
    p.rect_filled(rect, 8.0, c1);
    match thumb {
        Some((tex, tw, th)) => {
            let target = rect.width() / rect.height();
            let (mut u, mut v) = (1.0f32, 1.0f32);
            if tw / th > target {
                u = target * th / tw;
            } else {
                v = tw / (target * th);
            }
            let uv = egui::Rect::from_min_max(
                egui::pos2(0.5 - u / 2.0, 0.5 - v / 2.0),
                egui::pos2(0.5 + u / 2.0, 0.5 + v / 2.0),
            );
            p.image(tex.id(), rect, uv, Color32::WHITE);
        }
        None => {
            p.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                label,
                egui::FontId::proportional(18.0),
                Color32::from_white_alpha(200),
            );
        }
    }
}

/// Lencana kecil di atas thumbnail ("Display 1"). Mengembalikan lebarnya.
fn paint_pill(ui: &egui::Ui, pos: egui::Pos2, text: &str) -> f32 {
    let p = ui.painter();
    let g = p.layout_no_wrap(text.to_string(), egui::FontId::proportional(12.0), PEACH);
    let size = g.size() + Vec2::new(14.0, 6.0);
    p.rect_filled(egui::Rect::from_min_size(pos, size), size.y / 2.0, Color32::from_black_alpha(190));
    p.galley(pos + Vec2::new(7.0, 3.0), g, PEACH);
    size.x
}

/// Saklar geser (pengganti checkbox).
fn toggle(ui: &mut egui::Ui, on: &mut bool) -> egui::Response {
    let (rect, mut resp) = ui.allocate_exact_size(Vec2::new(42.0, 22.0), egui::Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let t = ui.ctx().animate_bool(resp.id, *on);
    let bg = if *on { CORAL } else { Color32::from_rgb(0x3A, 0x32, 0x36) };
    ui.painter().rect_filled(rect, 11.0, bg);
    let cx = egui::lerp((rect.left() + 11.0)..=(rect.right() - 11.0), t);
    ui.painter().circle_filled(egui::pos2(cx, rect.center().y), 8.0, Color32::WHITE);
    resp
}

/// Satu baris pengaturan: judul + penjelasan di kiri, saklar di kanan.
fn setting_row(ui: &mut egui::Ui, title: &str, desc: &str, on: &mut bool) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.set_max_width(ui.available_width() - 60.0);
            ui.label(RichText::new(title).size(15.0));
            ui.label(RichText::new(desc).size(12.5).color(MUTED));
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if toggle(ui, on).changed() {
                changed = true;
            }
        });
    });
    changed
}

/// Kartu pengaturan dengan judul kecil di atasnya.
fn section(ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut egui::Ui)) {
    ui.label(RichText::new(title.to_uppercase()).size(12.0).color(PEACH));
    egui::Frame::none()
        .fill(CARD)
        .stroke(Stroke::new(1.0, BORDER))
        .rounding(12.0)
        .inner_margin(16.0)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui);
        });
    ui.add_space(8.0);
}

#[derive(PartialEq, Clone, Copy)]
enum Page {
    Library,
    Displays,
    Settings,
}

struct App {
    cfg: Config,
    n_mon: usize,
    page: Page,
    running: bool,
    msg: String,
    icon: egui::TextureHandle,
    ctx: egui::Context,
    /// Cache thumbnail: path wallpaper -> (tekstur, lebar, tinggi).
    thumbs: HashMap<String, (egui::TextureHandle, f32, f32)>,
    /// Teks info per file, mis. "MP4 · 48 MB".
    info: HashMap<String, String>,
}

fn decode_icon() -> (Vec<u8>, usize, usize) {
    let img = image::load_from_memory(ICON_PNG).expect("ikon rusak").to_rgba8();
    let (w, h) = (img.width() as usize, img.height() as usize);
    (img.into_raw(), w, h)
}

fn setup_style(ctx: &egui::Context) {
    let mut v = egui::Visuals::dark();
    v.panel_fill = BG;
    v.window_fill = CARD;
    v.extreme_bg_color = Color32::from_rgb(0x10, 0x0D, 0x0F);
    v.override_text_color = Some(TEXT);
    v.selection.bg_fill = Color32::from_rgb(0x5E, 0x2B, 0x35);
    v.selection.stroke = Stroke::new(1.0, Color32::from_rgb(0xFF, 0xB2, 0xB7));
    v.hyperlink_color = PEACH;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
    v.widgets.inactive.weak_bg_fill = Color32::from_rgb(0x33, 0x2B, 0x2F);
    v.widgets.hovered.weak_bg_fill = Color32::from_rgb(0x4A, 0x2F, 0x35);
    v.widgets.active.weak_bg_fill = CORAL;
    ctx.set_visuals(v);
    ctx.style_mut(|s| {
        s.spacing.item_spacing = Vec2::new(10.0, 10.0);
        s.spacing.button_padding = Vec2::new(12.0, 6.0);
    });
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        setup_style(&cc.egui_ctx);
        let (rgba, w, h) = decode_icon();
        let icon = cc.egui_ctx.load_texture(
            "icon",
            egui::ColorImage::from_rgba_unmultiplied([w, h], &rgba),
            egui::TextureOptions::LINEAR,
        );
        let n_mon = monitor_count();
        let mut cfg = load_config();
        cfg.assigned.resize(n_mon.max(cfg.assigned.len()), None);
        let missing: Vec<String> = cfg
            .library
            .iter()
            .filter(|i| !thumb_path(&i.path).exists())
            .map(|i| i.path.clone())
            .collect();
        spawn_thumbs(missing, cc.egui_ctx.clone());
        App {
            cfg,
            n_mon,
            page: Page::Library,
            running: engine_running(),
            msg: String::new(),
            icon,
            ctx: cc.egui_ctx.clone(),
            thumbs: HashMap::new(),
            info: HashMap::new(),
        }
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
        self.cfg.library.push(Item { path: p.clone(), name });
        self.save();
        spawn_thumbs(vec![p], self.ctx.clone());
    }

    fn apply(&mut self) {
        // Baca ulang jumlah monitor (bisa berubah sejak UI dibuka).
        self.n_mon = monitor_count();
        if self.cfg.assigned.len() < self.n_mon {
            self.cfg.assigned.resize(self.n_mon, None);
        }
        let missing: Vec<String> = (0..self.n_mon)
            .filter(|&i| {
                self.cfg.assigned[i]
                    .as_deref()
                    .map_or(false, |p| !Path::new(p).exists())
            })
            .map(|i| (i + 1).to_string())
            .collect();
        stop_engine();
        std::thread::sleep(Duration::from_millis(400));
        match start_engine(&self.cfg, self.n_mon) {
            Ok(true) => {
                self.running = true;
                self.msg = if missing.is_empty() {
                    "Wallpaper diterapkan.".into()
                } else {
                    format!("Diterapkan, tapi file untuk Monitor {} tidak ditemukan (dikosongkan).", missing.join(", "))
                };
            }
            Ok(false) => {
                self.running = false;
                self.msg = if missing.is_empty() {
                    "Belum ada wallpaper yang dipilih untuk monitor mana pun.".into()
                } else {
                    format!("File untuk Monitor {} tidak ditemukan. Pilih wallpaper lain.", missing.join(", "))
                };
            }
            Err(e) => {
                self.running = false;
                self.msg = e;
            }
        }
    }

    fn stop(&mut self) {
        stop_engine();
        self.running = false;
        self.msg = "Wallpaper dihentikan.".into();
    }

    fn sidebar(&mut self, ui: &mut egui::Ui) {
        ui.add_space(8.0);
        ui.spacing_mut().item_spacing.y = 4.0;
        for (page, label) in [
            (Page::Library, "Library"),
            (Page::Displays, "Displays"),
            (Page::Settings, "Settings"),
        ] {
            let selected = self.page == page;
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 38.0), egui::Sense::click());
            let p = ui.painter();
            if selected {
                p.rect_filled(rect, 8.0, Color32::from_rgb(0x3A, 0x20, 0x27));
                p.rect_filled(
                    egui::Rect::from_min_size(rect.left_center() - Vec2::new(0.0, 9.0), Vec2::new(3.0, 18.0)),
                    1.5,
                    CORAL,
                );
            } else if resp.hovered() {
                p.rect_filled(rect, 8.0, Color32::from_rgb(0x26, 0x20, 0x23));
            }
            p.text(
                egui::pos2(rect.left() + 16.0, rect.center().y),
                egui::Align2::LEFT_CENTER,
                label,
                egui::FontId::proportional(15.0),
                if selected { TEXT } else { MUTED },
            );
            if resp.clicked() {
                self.page = page;
            }
        }
        ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
            ui.add_space(4.0);
            egui::Frame::none()
                .fill(CARD)
                .stroke(Stroke::new(1.0, BORDER))
                .rounding(10.0)
                .inner_margin(10.0)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        let (rect, _) = ui.allocate_exact_size(Vec2::splat(10.0), egui::Sense::hover());
                        ui.painter().circle_filled(
                            rect.center(),
                            4.0,
                            if self.running { CORAL } else { Color32::from_rgb(0x7E, 0x71, 0x76) },
                        );
                        ui.label(if self.running { "Engine aktif" } else { "Engine berhenti" });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(RichText::new(format!("{} monitor", self.n_mon)).size(12.0).color(MUTED));
                        });
                    });
                });
        });
    }

    fn action_bar(&mut self, ui: &mut egui::Ui, title: &str, subtitle: &str) {
        let mut do_apply = false;
        let mut do_stop = false;
        let mut do_add = false;
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(RichText::new(title).size(24.0).strong());
                ui.label(RichText::new(subtitle).color(MUTED));
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add(egui::Button::new(RichText::new("Terapkan").color(Color32::WHITE).strong()).fill(CORAL)).clicked() {
                    do_apply = true;
                }
                if ui.button("Hentikan").clicked() {
                    do_stop = true;
                }
                if self.page == Page::Library && ui.button("+ Tambah wallpaper").clicked() {
                    do_add = true;
                }
            });
        });
        if !self.msg.is_empty() {
            ui.label(RichText::new(self.msg.clone()).color(PEACH));
        }
        if do_apply {
            self.apply();
        }
        if do_stop {
            self.stop();
        }
        if do_add {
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
    }

    fn library_page(&mut self, ui: &mut egui::Ui) {
        self.action_bar(ui, "Wallpaper Library", "Seret file video/GIF/gambar ke sini atau klik Tambah.");
        ui.add_space(4.0);
        ui.separator();

        if self.cfg.library.is_empty() {
            ui.add_space(60.0);
            ui.vertical_centered(|ui| {
                ui.label(RichText::new("Library masih kosong").size(18.0));
                ui.label(RichText::new("Seret file mp4 / webm / gif ke jendela ini.").color(MUTED));
            });
            return;
        }

        self.load_thumbs();
        let thumbs = &self.thumbs;
        let infos = &self.info;
        let missing: Vec<bool> = self.cfg.library.iter().map(|i| !Path::new(&i.path).exists()).collect();
        let n = self.n_mon;
        let assigned = self.cfg.assigned.clone();
        let items = self.cfg.library.clone();
        let mut remove: Option<usize> = None;
        let mut assign: Option<(usize, Option<usize>)> = None; // (item, monitor; None = semua)

        // Grid: kolom menyesuaikan lebar jendela, kartu melebar mengisi baris.
        let gap = 16.0;
        let avail = ui.available_width() - 16.0;
        let cols = (((avail + gap) / (250.0 + gap)).floor() as usize).max(1);
        let card_w = (avail - gap * (cols as f32 - 1.0)) / cols as f32;
        let inner_w = card_w - 18.0;
        let thumb_h = inner_w * 9.0 / 16.0;

        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.add_space(8.0);
            ui.spacing_mut().item_spacing = Vec2::new(gap, gap);
            for (row_i, chunk) in items.chunks(cols).enumerate() {
                ui.horizontal(|ui| {
                    for (ci, item) in chunk.iter().enumerate() {
                        let idx = row_i * cols + ci;
                        let active = assigned.iter().any(|a| a.as_deref() == Some(item.path.as_str()));
                        egui::Frame::none()
                            .fill(CARD)
                            .stroke(Stroke::new(if active { 1.5 } else { 1.0 }, if active { CORAL } else { BORDER }))
                            .rounding(12.0)
                            .inner_margin(8.0)
                            .show(ui, |ui| {
                                ui.set_width(inner_w);
                                ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);

                                let (rect, _) = ui.allocate_exact_size(Vec2::new(inner_w, thumb_h), egui::Sense::hover());
                                let ext = Path::new(&item.path)
                                    .extension()
                                    .map(|e| e.to_string_lossy().to_uppercase())
                                    .unwrap_or_default();
                                paint_thumb(ui, rect, thumbs.get(&item.path), &ext, &item.name);
                                // Lencana "Display N" untuk monitor yang memakai wallpaper ini.
                                let mut x = rect.left() + 8.0;
                                for m in 0..n {
                                    if assigned.get(m).and_then(|a| a.as_deref()) == Some(item.path.as_str()) {
                                        x += paint_pill(ui, egui::pos2(x, rect.top() + 8.0), &format!("Display {}", m + 1)) + 6.0;
                                    }
                                }

                                let max_chars = (inner_w / 7.5) as usize;
                                ui.label(RichText::new(shorten(&clean_name(&item.name), max_chars)).size(14.0).strong());
                                let info = infos.get(&item.path).cloned().unwrap_or_default();
                                ui.label(RichText::new(info).size(12.0).color(MUTED));
                                if missing[idx] {
                                    ui.label(RichText::new("File tidak ditemukan").size(12.0).color(Color32::from_rgb(0xFF, 0x8A, 0x80)));
                                }
                                ui.horizontal(|ui| {
                                    for m in 0..n {
                                        let on = assigned.get(m).and_then(|a| a.as_deref()) == Some(item.path.as_str());
                                        if ui.selectable_label(on, format!("D{}", m + 1)).clicked() {
                                            assign = Some((idx, Some(m)));
                                        }
                                    }
                                    if n > 1 && ui.small_button("Semua").clicked() {
                                        assign = Some((idx, None));
                                    }
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        if ui.small_button("Hapus").clicked() {
                                            remove = Some(idx);
                                        }
                                    });
                                });
                            });
                    }
                });
            }
        });

        if let Some((idx, m)) = assign {
            let path = self.cfg.library[idx].path.clone();
            self.cfg.assigned.resize(n.max(self.cfg.assigned.len()), None);
            match m {
                Some(m) => self.cfg.assigned[m] = Some(path),
                None => {
                    for slot in self.cfg.assigned.iter_mut().take(n) {
                        *slot = Some(path.clone());
                    }
                }
            }
            self.save();
        }
        if let Some(idx) = remove {
            let path = self.cfg.library.remove(idx).path;
            self.thumbs.remove(&path);
            self.info.remove(&path);
            let _ = std::fs::remove_file(thumb_path(&path));
            for slot in self.cfg.assigned.iter_mut() {
                if slot.as_deref() == Some(path.as_str()) {
                    *slot = None;
                }
            }
            self.save();
        }
    }

    fn displays_page(&mut self, ui: &mut egui::Ui) {
        self.action_bar(ui, "Displays", "Pilih wallpaper untuk tiap monitor (urut dari kiri ke kanan).");
        ui.add_space(4.0);
        ui.separator();
        self.load_thumbs();
        let lib: Vec<(String, String)> = self.cfg.library.iter().map(|i| (i.path.clone(), i.name.clone())).collect();
        let n_mon = self.n_mon;
        if self.cfg.assigned.len() < n_mon {
            self.cfg.assigned.resize(n_mon, None);
        }
        let current: Vec<Option<String>> = self.cfg.assigned.clone();
        let thumbs = &self.thumbs;
        let assigned = &mut self.cfg.assigned;
        let mut changed = false;

        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.add_space(8.0);
            for m in 0..n_mon {
                let cur_path = current[m].clone();
                let cur_name = match cur_path.as_deref() {
                    Some(p) => lib
                        .iter()
                        .find(|(lp, _)| lp == p)
                        .map(|(_, n)| clean_name(n))
                        .unwrap_or_else(|| "(file hilang)".into()),
                    None => "Kosong".into(),
                };
                egui::Frame::none()
                    .fill(CARD)
                    .stroke(Stroke::new(1.0, BORDER))
                    .rounding(12.0)
                    .inner_margin(14.0)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            let (rect, _) = ui.allocate_exact_size(Vec2::new(200.0, 112.5), egui::Sense::hover());
                            let thumb = cur_path.as_deref().and_then(|p| thumbs.get(p));
                            paint_thumb(ui, rect, thumb, if cur_path.is_some() { "" } else { "Kosong" }, &cur_name);
                            ui.add_space(6.0);
                            ui.vertical(|ui| {
                                ui.label(RichText::new(format!("Display {}", m + 1)).size(17.0).strong());
                                ui.label(RichText::new(shorten(&cur_name, 60)).color(MUTED));
                                ui.add_space(4.0);
                                let slot = &mut assigned[m];
                                ui.horizontal_wrapped(|ui| {
                                    if ui.selectable_value(slot, None, "Kosong").changed() {
                                        changed = true;
                                    }
                                    for (path, name) in &lib {
                                        let label = shorten(&clean_name(name), 24);
                                        if ui.selectable_value(slot, Some(path.clone()), label).changed() {
                                            changed = true;
                                        }
                                    }
                                });
                            });
                        });
                    });
                ui.add_space(4.0);
            }
        });
        if changed {
            self.save();
        }
    }

    fn settings_page(&mut self, ui: &mut egui::Ui) {
        self.action_bar(ui, "Settings", "Pengaturan engine. Klik Terapkan agar pengaturan engine berlaku.");
        ui.add_space(4.0);
        ui.separator();
        ui.add_space(8.0);
        let mut changed = false;

        section(ui, "Performa", |ui| {
            changed |= setting_row(
                ui,
                "Hemat RAM",
                "Tutup pemutar saat pause lebih dari 10 detik. RAM kembali bebas saat main game; ada jeda ~1 detik dan video mulai dari awal saat lanjut.",
                &mut self.cfg.free_on_pause,
            );
        });
        section(ui, "Aturan auto-pause", |ui| {
            changed |= setting_row(
                ui,
                "Pause semua monitor",
                "Pause semua monitor kalau ada jendela fullscreen. Matikan untuk pause hanya monitor yang tertutup.",
                &mut self.cfg.pause_all,
            );
        });
        section(ui, "Sistem", |ui| {
            let mut on = self.cfg.autostart;
            if setting_row(
                ui,
                "Jalan otomatis saat Windows start",
                "Wallpaper langsung diputar tanpa membuka jendela ini.",
                &mut on,
            ) {
                match set_autostart(on) {
                    Ok(()) => {
                        self.cfg.autostart = on;
                        changed = true;
                    }
                    Err(e) => self.msg = format!("Gagal mengatur autostart: {e}"),
                }
            }
        });
        if changed {
            self.save();
        }
    }
}

/// Tombol jendela buatan sendiri: 0 = minimize, 1 = maximize, 2 = tutup.
fn caption_button(ui: &mut egui::Ui, kind: u8) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(46.0, 40.0), egui::Sense::click());
    if resp.hovered() {
        let fill = if kind == 2 { Color32::from_rgb(0xC4, 0x2B, 0x3A) } else { Color32::from_rgb(0x3A, 0x30, 0x34) };
        ui.painter().rect_filled(rect, 0.0, fill);
    }
    let c = rect.center();
    let st = Stroke::new(1.3, TEXT);
    let p = ui.painter();
    match kind {
        0 => {
            p.line_segment([c + Vec2::new(-5.0, 0.0), c + Vec2::new(5.0, 0.0)], st);
        }
        1 => {
            p.rect_stroke(egui::Rect::from_center_size(c, Vec2::splat(10.0)), 1.0, st);
        }
        _ => {
            p.line_segment([c + Vec2::new(-5.0, -5.0), c + Vec2::new(5.0, 5.0)], st);
            p.line_segment([c + Vec2::new(-5.0, 5.0), c + Vec2::new(5.0, -5.0)], st);
        }
    }
    resp
}

impl App {
    fn title_bar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));

        // Area seret: seluruh bar (tombol di atasnya mengambil klik lebih dulu).
        let drag = ui.interact(ui.max_rect(), egui::Id::new("titlebar_drag"), egui::Sense::click_and_drag());
        if drag.drag_started() {
            ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        if drag.double_clicked() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
        }

        ui.horizontal_centered(|ui| {
            ui.add_space(12.0);
            ui.add(egui::Image::new(egui::load::SizedTexture::new(self.icon.id(), Vec2::splat(22.0))));
            ui.label(RichText::new("Featherpaper").strong());
            ui.label(RichText::new(format!("v{}", env!("CARGO_PKG_VERSION"))).small().color(MUTED));

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                if caption_button(ui, 2).clicked() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                if caption_button(ui, 1).clicked() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
                }
                if caption_button(ui, 0).clicked() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                }
            });
        });
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Seret-lepas file ke jendela = tambah ke library.
        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect());
        for p in dropped {
            self.add_path(p);
        }

        egui::TopBottomPanel::top("title")
            .exact_height(40.0)
            .frame(egui::Frame::none().fill(Color32::from_rgb(0x10, 0x0D, 0x0F)))
            .show(ctx, |ui| self.title_bar(ui, ctx));

        egui::SidePanel::left("nav")
            .exact_width(190.0)
            .frame(egui::Frame::none().fill(SIDEBAR).inner_margin(12.0))
            .show(ctx, |ui| self.sidebar(ui));

        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(BG).inner_margin(24.0))
            .show(ctx, |ui| match self.page {
                Page::Library => self.library_page(ui),
                Page::Displays => self.displays_page(ui),
                Page::Settings => self.settings_page(ui),
            });
    }
}

fn main() -> eframe::Result<()> {
    // Mode autostart: jalankan engine dengan konfigurasi terakhir lalu keluar (tanpa jendela).
    if std::env::args().any(|a| a == "--autostart") {
        let cfg = load_config();
        let _ = start_engine(&cfg, monitor_count());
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
            .with_inner_size([1000.0, 660.0])
            .with_min_inner_size([760.0, 480.0])
            .with_icon(egui::IconData { rgba, width: w as u32, height: h as u32 }),
        ..Default::default()
    };
    eframe::run_native("Featherpaper", options, Box::new(|cc| Ok(Box::new(App::new(cc)))))
}
