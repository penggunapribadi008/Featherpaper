//! Jembatan halaman widget <-> program widget: membaca/menulis berkas, daftar folder, membuka berkas,
//! dan memindahkan berkas ke dalam folder Featherpaper (dipakai widget Rak dan Journal).
//!
//! Semua jalur yang dikirim halaman bersifat RELATIF terhadap folder data Featherpaper (`root()`)
//! dan tidak boleh keluar dari sana. Satu-satunya jalur absolut yang diterima adalah sumber berkas
//! yang dipindahkan ke dalam folder itu (hasil seret-lepas atau dialog pilih berkas).

use serde_json::{json, Value};
use std::ffi::OsStr;
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::UNIX_EPOCH;
use windows::Win32::UI::Shell::IShellItem;

/// Izin "launch": hanya widget yang menandai diri `<meta name="fp-perm" content="launch">` yang boleh
/// membuka program/berkas di mana saja, mengambil ikon, membaca Desktop dan Start Menu.
pub static ALLOW_LAUNCH: AtomicBool = AtomicBool::new(false);

fn need_launch() -> Result<(), String> {
    if ALLOW_LAUNCH.load(Ordering::Relaxed) {
        Ok(())
    } else {
        Err("widget ini tidak punya izin 'launch'".into())
    }
}

fn fnv(s: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

/// Folder Desktop pengguna (termasuk Desktop umum dan Desktop di OneDrive kalau ada).
fn desktop_dirs() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = Vec::new();
    for (var, sub) in [("USERPROFILE", "Desktop"), ("OneDrive", "Desktop"), ("PUBLIC", "Desktop")] {
        if let Ok(base) = std::env::var(var) {
            let p = PathBuf::from(base).join(sub);
            if p.exists() && !v.contains(&p) {
                v.push(p);
            }
        }
    }
    v
}

fn on_desktop(p: &Path) -> bool {
    desktop_dirs().iter().any(|d| p.starts_with(d))
}

/// Kumpulkan pintasan (.lnk) di Start Menu secara rekursif (kedalaman terbatas).
fn scan_lnk(dir: &Path, depth: u32, out: &mut Vec<(String, String)>) {
    if depth > 4 || out.len() > 3000 {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            scan_lnk(&p, depth + 1, out);
        } else if p.extension().map_or(false, |x| x.eq_ignore_ascii_case("lnk")) {
            let name = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            let low = name.to_lowercase();
            if name.is_empty() || low.contains("uninstall") || low.contains("hapus instalasi") || low.starts_with("unins") {
                continue;
            }
            out.push((name, p.to_string_lossy().to_string()));
        }
    }
}

pub(crate) const APPS_FOLDER: &str = "::{4234d49b-0245-4df3-b780-3893943456e1}";

pub(crate) fn is_shell_app(target: &str) -> bool {
    let Some(prefix) = target.get(..APPS_FOLDER.len()) else { return false };
    let Some(id) = target[APPS_FOLDER.len()..].strip_prefix('\\') else { return false };
    prefix.eq_ignore_ascii_case(APPS_FOLDER)
        && !id.is_empty()
        && !id.contains(['\\', '/', '"'])
        && !id.chars().any(char::is_control)
}

fn app_target(parsing_name: String) -> Option<String> {
    use windows::core::GUID;
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::{SHGetKnownFolderPath, KF_FLAG_DEFAULT};

    if Path::new(&parsing_name).is_absolute() || is_shell_app(&parsing_name) {
        return Some(parsing_name);
    }
    let folder_path = parsing_name.strip_prefix('{').and_then(|name| name.split_once("}\\"));
    if let Some((guid, tail)) = folder_path.and_then(|(folder, tail)| Some((GUID::try_from(folder).ok()?, tail))) {
        // Windows can abbreviate known paths as {KnownFolderId}\relative\file.
        unsafe {
            let path = SHGetKnownFolderPath(&guid, KF_FLAG_DEFAULT, HANDLE::default()).ok()?;
            let absolute = path.to_string();
            CoTaskMemFree(Some(path.0.cast()));
            return absolute.ok().map(|base| Path::new(&base).join(tail).to_string_lossy().into_owned());
        }
    }
    let target = format!("{APPS_FOLDER}\\{parsing_name}");
    is_shell_app(&target).then_some(target)
}

thread_local! {
    static SHELL_APPS: std::cell::RefCell<std::collections::HashMap<String, IShellItem>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
}

fn shell_apps() -> windows::core::Result<Vec<(String, String)>> {
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::Com::{CoTaskMemFree, IBindCtx};
    use windows::Win32::UI::Shell::{
        BHID_EnumItems, FOLDERID_AppsFolder, IEnumShellItems, KF_FLAG_DEFAULT,
        SHGetKnownFolderItem, SIGDN, SIGDN_DESKTOPABSOLUTEPARSING, SIGDN_NORMALDISPLAY,
    };
    unsafe fn display_name(item: &IShellItem, kind: SIGDN) -> windows::core::Result<String> {
        let name = item.GetDisplayName(kind)?;
        let value = name.to_string();
        CoTaskMemFree(Some(name.0.cast()));
        Ok(value?)
    }

    unsafe {
        let folder: IShellItem = SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, HANDLE::default())?;
        let enumeration: IEnumShellItems = folder.BindToHandler(None::<&IBindCtx>, &BHID_EnumItems)?;
        let mut apps = Vec::new();
        let mut items = std::collections::HashMap::new();
        loop {
            let mut entry = [None];
            enumeration.Next(&mut entry, None)?;
            let Some(item) = entry[0].take() else { break };
            let Ok(name) = display_name(&item, SIGDN_NORMALDISPLAY) else { continue };
            let Some(target) = display_name(&item, SIGDN_DESKTOPABSOLUTEPARSING).ok().and_then(app_target) else { continue };
            if !name.is_empty() {
                if is_shell_app(&target) {
                    items.insert(target.to_lowercase(), item);
                }
                apps.push((name, target));
            }
        }
        SHELL_APPS.with(|cache| *cache.borrow_mut() = items);
        Ok(apps)
    }
}

pub(crate) fn shell_app(target: &str) -> Result<IShellItem, String> {
    let key = target.to_lowercase();
    let get = || SHELL_APPS.with(|cache| cache.borrow().get(&key).cloned());
    if let Some(item) = get() {
        return Ok(item);
    }
    shell_apps().map_err(|e| e.to_string())?;
    get().ok_or_else(|| "Aplikasi Windows tidak ditemukan".into())
}

fn launch_shell_app(target: &str) -> Result<(), String> {
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::{
        SHGetIDListFromObject, ShellExecuteExW, SEE_MASK_INVOKEIDLIST, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW,
    };
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let item = shell_app(target)?;
    unsafe {
        let id = SHGetIDListFromObject(&item).map_err(|e| e.to_string())?;
        let mut info = SHELLEXECUTEINFOW {
            cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_INVOKEIDLIST | SEE_MASK_NOASYNC,
            nShow: SW_SHOWNORMAL.0,
            lpIDList: id.cast(),
            ..Default::default()
        };
        let result = ShellExecuteExW(&mut info);
        CoTaskMemFree(Some(id.cast()));
        result.map_err(|e| format!("Windows gagal membuka aplikasi: {e}"))
    }
}

#[cfg(feature = "dock")]
fn icon_to_png(path: &Path, size: u32, out: &Path) -> Result<(), String> {
    crate::icons::save_icon_png(path, size, out)
}

#[cfg(not(feature = "dock"))]
fn icon_to_png(_path: &Path, _size: u32, _out: &Path) -> Result<(), String> {
    Err("fitur Dock tidak ikut terbuild".into())
}

/// Folder data: Dokumen\Featherpaper (atau %APPDATA%\Featherpaper\data kalau folder Dokumen tidak ada).
pub fn root() -> PathBuf {
    let home = std::env::var("USERPROFILE").unwrap_or_default();
    let docs = PathBuf::from(&home).join("Documents");
    let base = if !home.is_empty() && docs.exists() {
        docs.join("Featherpaper")
    } else {
        PathBuf::from(std::env::var("APPDATA").unwrap_or_default()).join("Featherpaper").join("data")
    };
    let _ = std::fs::create_dir_all(&base);
    base
}

/// Gabungkan jalur relatif ke root; tolak jalur absolut, `..`, dan huruf drive.
fn safe_join(root: &Path, rel: &str) -> Option<PathBuf> {
    let mut p = root.to_path_buf();
    for c in Path::new(rel).components() {
        match c {
            Component::Normal(s) => p.push(s),
            Component::CurDir => {}
            _ => return None,
        }
    }
    Some(p)
}

/// Nama berkas/folder yang aman (tanpa pemisah jalur dan karakter terlarang Windows).
fn clean_name(s: &str) -> Option<String> {
    let t = s.trim().trim_end_matches('.').trim();
    if t.is_empty() || t.len() > 120 {
        return None;
    }
    if t.chars().any(|c| matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || c.is_control()) {
        return None;
    }
    Some(t.to_string())
}

/// Sumber yang boleh dipindahkan: ada, bukan akar drive, bukan folder sistem, bukan induk folder data.
fn src_allowed(root: &Path, src: &Path) -> bool {
    if !src.exists() || src.file_name().is_none() {
        return false;
    }
    if root.starts_with(src) {
        return false;
    }
    for var in ["SystemRoot", "ProgramFiles", "ProgramFiles(x86)", "ProgramData"] {
        if let Ok(v) = std::env::var(var) {
            if !v.is_empty() && src.starts_with(&v) {
                return false;
            }
        }
    }
    true
}

fn unique_path(dir: &Path, name: &OsStr) -> PathBuf {
    let first = dir.join(name);
    if !first.exists() {
        return first;
    }
    let p = Path::new(name);
    let stem = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let ext = p.extension().map(|s| format!(".{}", s.to_string_lossy())).unwrap_or_default();
    for i in 2..1000 {
        let c = dir.join(format!("{stem} ({i}){ext}"));
        if !c.exists() {
            return c;
        }
    }
    first
}

fn copy_tree(src: &Path, dst: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for e in std::fs::read_dir(src)? {
        let e = e?;
        let to = dst.join(e.file_name());
        if e.file_type()?.is_dir() {
            copy_tree(&e.path(), &to)?;
        } else {
            std::fs::copy(e.path(), &to)?;
        }
    }
    Ok(())
}

/// Pindahkan berkas/folder. Rename cepat kalau satu drive; kalau beda drive: salin lalu hapus asli.
fn move_path(src: &Path, dst: &Path) -> std::io::Result<()> {
    if std::fs::rename(src, dst).is_ok() {
        return Ok(());
    }
    if src.is_dir() {
        copy_tree(src, dst)?;
        std::fs::remove_dir_all(src)
    } else {
        std::fs::copy(src, dst)?;
        std::fs::remove_file(src)
    }
}

fn text_arg<'a>(req: &'a Value, key: &str) -> &'a str {
    req.get(key).and_then(|v| v.as_str()).unwrap_or("")
}

/// Pindahkan banyak sumber ke folder `dir` (di dalam root).
#[cfg(feature = "lnk")]
fn make_shortcut(target: &Path, dst: &Path) -> Result<(), String> {
    crate::lnk::create(target, dst)
}
#[cfg(not(feature = "lnk"))]
fn make_shortcut(_target: &Path, _dst: &Path) -> Result<(), String> {
    Err("fitur pintasan tidak ikut terbuild".into())
}

fn do_import(root: &Path, dir: &Path, sources: &[String]) -> Value {
    let _ = std::fs::create_dir_all(dir);
    let mut moved: Vec<String> = Vec::new();
    let mut failed: Vec<Value> = Vec::new();
    for s in sources {
        let src = PathBuf::from(s);
        let label = src.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| s.clone());
        // Aplikasi (.exe) dimasukkan sebagai PINTASAN: file aslinya tetap di tempatnya (boleh juga dari Program Files).
        // Kalau pintasan tidak bisa dibuat, jatuh kembali ke cara lama (memindahkan).
        if src.is_file() && src.extension().map_or(false, |e| e.eq_ignore_ascii_case("exe")) {
            let stem = src.file_stem().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| label.clone());
            let dst = unique_path(dir, OsStr::new(&format!("{stem}.lnk")));
            if make_shortcut(&src, &dst).is_ok() {
                moved.push(dst.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or(label));
                continue;
            }
            if dir.starts_with(root.join("Dock")) {
                failed.push(json!({"name":label,"error":"Pintasan gagal dibuat; file asli tidak dipindahkan"}));
                continue;
            }
        }
        if !src_allowed(root, &src) {
            failed.push(json!({ "name": label, "error": "tidak boleh dipindahkan" }));
            continue;
        }
        let Some(name) = src.file_name() else { continue };
        let dst = unique_path(dir, name);
        match move_path(&src, &dst) {
            Ok(()) => moved.push(dst.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or(label)),
            Err(e) => failed.push(json!({ "name": label, "error": e.to_string() })),
        }
    }
    json!({ "moved": moved, "failed": failed })
}

fn millis(t: Option<std::time::SystemTime>) -> u64 {
    t.and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis() as u64)
}

/// Jalankan satu perintah dari halaman. `dropped` = jalur berkas hasil seret-lepas (untuk op "drop").
pub fn call(req: &Value, dropped: &[String]) -> Result<Value, String> {
    let op = text_arg(req, "op");
    let root = root();
    let rel = text_arg(req, "path");
    let target = || safe_join(&root, rel).ok_or_else(|| "jalur tidak diizinkan".to_string());

    match op {
        "root" => Ok(json!({ "path": root.to_string_lossy() })),

        "list" => {
            let dir = target()?;
            let _ = std::fs::create_dir_all(&dir);
            let mut out: Vec<Value> = Vec::new();
            for e in std::fs::read_dir(&dir).map_err(|e| e.to_string())?.flatten() {
                let name = e.file_name().to_string_lossy().to_string();
                let lower = name.to_lowercase();
                if name.starts_with('.') || lower == "desktop.ini" || lower == "thumbs.db" {
                    continue;
                }
                let md = e.metadata().ok();
                let is_dir = md.as_ref().map_or(false, |m| m.is_dir());
                let size = md.as_ref().map_or(0, |m| m.len());
                let mtime = millis(md.and_then(|m| m.modified().ok()));
                out.push(json!({
                    "name": name,
                    "dir": is_dir,
                    "size": size,
                    "mtime": mtime,
                    "abs": e.path().to_string_lossy(),
                }));
            }
            Ok(json!({ "entries": out, "abs": dir.to_string_lossy() }))
        }

        "read" => {
            let p = target()?;
            match std::fs::metadata(&p) {
                Ok(m) if m.len() > 4 * 1024 * 1024 => Err("berkas terlalu besar".into()),
                Ok(_) => {
                    let bytes = std::fs::read(&p).map_err(|e| e.to_string())?;
                    Ok(json!({ "text": String::from_utf8_lossy(&bytes) }))
                }
                Err(_) => Ok(json!({ "text": Value::Null })),
            }
        }

        "write" => {
            let p = target()?;
            let text = text_arg(req, "text");
            if text.len() > 4 * 1024 * 1024 {
                return Err("teks terlalu besar".into());
            }
            if let Some(parent) = p.parent() {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            // Tulis ke berkas sementara dulu supaya berkas lama tidak rusak kalau proses terhenti.
            let tmp = p.with_extension("tmp-fp");
            std::fs::write(&tmp, text.as_bytes()).map_err(|e| e.to_string())?;
            std::fs::rename(&tmp, &p).map_err(|e| e.to_string())?;
            Ok(json!({}))
        }

        "delete" => {
            let p = target()?;
            let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
            if !(ext == "md" || ext == "txt" || ext == "json") || !p.is_file() {
                return Err("hanya berkas teks yang boleh dihapus".into());
            }
            std::fs::remove_file(&p).map_err(|e| e.to_string())?;
            Ok(json!({}))
        }

        "mkdir" => {
            let p = target()?;
            std::fs::create_dir_all(&p).map_err(|e| e.to_string())?;
            Ok(json!({}))
        }

        // Hapus folder kosong (gagal kalau masih ada isinya).
        "rmdir" => {
            let p = target()?;
            if p == root {
                return Err("jalur tidak diizinkan".into());
            }
            std::fs::remove_dir(&p).map_err(|_| "folder tidak kosong".to_string())?;
            Ok(json!({}))
        }

        "rename" => {
            let p = target()?;
            let new_name = clean_name(text_arg(req, "name")).ok_or_else(|| "nama tidak valid".to_string())?;
            let parent = p.parent().ok_or_else(|| "jalur tidak valid".to_string())?;
            let dst = parent.join(&new_name);
            if dst.exists() {
                return Err("nama itu sudah dipakai".into());
            }
            std::fs::rename(&p, &dst).map_err(|e| e.to_string())?;
            Ok(json!({ "name": new_name }))
        }

        // Buka dengan program bawaan Windows (berkas, pintasan, aplikasi, atau folder).
        "open" => {
            let p = target()?;
            if !p.exists() {
                return Err("berkas tidak ditemukan".into());
            }
            Command::new("explorer").arg(&p).spawn().map_err(|e| e.to_string())?;
            Ok(json!({}))
        }

        "reveal" => {
            let p = target()?;
            if !p.exists() {
                return Err("berkas tidak ditemukan".into());
            }
            Command::new("explorer")
                .arg(format!("/select,{}", p.display()))
                .spawn()
                .map_err(|e| e.to_string())?;
            Ok(json!({}))
        }

        "openDir" => {
            let p = target()?;
            let _ = std::fs::create_dir_all(&p);
            Command::new("explorer").arg(&p).spawn().map_err(|e| e.to_string())?;
            Ok(json!({}))
        }

        // Kembalikan berkas/folder dari Rak ke Desktop.
        "eject" => {
            let p = target()?;
            if !p.exists() {
                return Err("berkas tidak ditemukan".into());
            }
            let home = std::env::var("USERPROFILE").map_err(|_| "folder Desktop tidak ditemukan".to_string())?;
            let desktop = PathBuf::from(home).join("Desktop");
            if !desktop.exists() {
                return Err("folder Desktop tidak ditemukan".into());
            }
            let name = p.file_name().ok_or_else(|| "nama tidak valid".to_string())?;
            let dst = unique_path(&desktop, name);
            move_path(&p, &dst).map_err(|e| e.to_string())?;
            Ok(json!({ "name": dst.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default() }))
        }

        // Cari teks di berkas .md/.txt dalam satu folder (tidak rekursif).
        "search" => {
            let dir = target()?;
            let q = text_arg(req, "q").trim().to_lowercase();
            let mut hits: Vec<Value> = Vec::new();
            if q.is_empty() {
                return Ok(json!({ "hits": hits }));
            }
            let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
                .map_err(|e| e.to_string())?
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().map_or(false, |x| x.eq_ignore_ascii_case("md") || x.eq_ignore_ascii_case("txt")))
                .collect();
            files.sort();
            files.reverse(); // terbaru dulu (nama berformat tanggal)
            for f in files {
                if hits.len() >= 100 {
                    break;
                }
                let Ok(bytes) = std::fs::read(&f) else { continue };
                let text = String::from_utf8_lossy(&bytes).to_string();
                let lower = text.to_lowercase();
                if let Some(pos) = lower.find(&q) {
                    // Potong potongan teks di sekitar kecocokan (aman terhadap batas karakter).
                    let from = text.char_indices().map(|(i, _)| i).filter(|i| *i + 40 >= pos).next().unwrap_or(0);
                    let snippet: String = text[from..].chars().take(100).collect();
                    hits.push(json!({
                        "name": f.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(),
                        "snippet": snippet.replace('\n', " "),
                    }));
                }
            }
            Ok(json!({ "hits": hits }))
        }

        // Dialog pilih berkas (alternatif seret-lepas). Hasilnya jalur absolut untuk op "import".
        "pick" => {
            let image_only = text_arg(req, "filter") == "image";
            let single = req.get("single").and_then(|v| v.as_bool()).unwrap_or(false);
            let title = if image_only { "Pilih gambar" } else { "Pilih berkas untuk dimasukkan ke Rak" };
            let mut dlg = rfd::FileDialog::new().set_title(title);
            if image_only {
                dlg = dlg.add_filter("Gambar", &["png", "jpg", "jpeg", "gif", "webp", "bmp", "ico", "svg"]);
            }
            let picked: Option<Vec<PathBuf>> = if single { dlg.pick_file().map(|p| vec![p]) } else { dlg.pick_files() };
            let paths: Vec<String> = picked
                .unwrap_or_default()
                .into_iter()
                .map(|p| p.to_string_lossy().to_string())
                .collect();
            Ok(json!({ "paths": paths }))
        }

        // Salin (bukan pindah) satu berkas dari jalur absolut ke dalam folder data. Dipakai untuk gambar tile Rak mini.
        "copy" => {
            need_launch()?;
            let src = PathBuf::from(text_arg(req, "src"));
            let ok_size = std::fs::metadata(&src).map(|m| m.is_file() && m.len() <= 25 * 1024 * 1024).unwrap_or(false);
            if !ok_size {
                return Err("berkas tidak ditemukan atau terlalu besar".into());
            }
            let dst = target()?;
            if let Some(parent) = dst.parent() {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            std::fs::copy(&src, &dst).map_err(|e| e.to_string())?;
            Ok(json!({}))
        }

        "import" => {
            let dir = target()?;
            let paths: Vec<String> = req
                .get("paths")
                .and_then(|v| v.as_array())
                .map(|a| a.iter().filter_map(|v| v.as_str().map(|s| s.to_string())).collect())
                .unwrap_or_default();
            Ok(do_import(&root, &dir, &paths))
        }

        "drop" => {
            let dir = target()?;
            Ok(do_import(&root, &dir, dropped))
        }

        // ---- perintah yang butuh izin "launch" (Dock) ----

        // Buka berkas, folder, aplikasi, pintasan, atau alamat web di program bawaannya.
        "launch" => {
            need_launch()?;
            let t = text_arg(req, "target");
            if t.is_empty() {
                return Err("target kosong".into());
            }
            let web = t.starts_with("http://") || t.starts_with("https://");
            if is_shell_app(t) {
                launch_shell_app(t)?;
                return Ok(json!({}));
            }
            if !web && !Path::new(t).exists() {
                return Err("berkas tidak ditemukan".into());
            }
            Command::new("explorer").arg(t).spawn().map_err(|e| e.to_string())?;
            Ok(json!({}))
        }

        // Tampilkan berkas di Explorer (untuk jalur absolut).
        "revealAbs" => {
            need_launch()?;
            let t = text_arg(req, "target");
            if !Path::new(t).exists() {
                return Err("berkas tidak ditemukan".into());
            }
            Command::new("explorer").arg(format!("/select,{t}")).spawn().map_err(|e| e.to_string())?;
            Ok(json!({}))
        }

        // Buka widget lain (mis. jendela pengelola Dock).
        "openWidget" => {
            need_launch()?;
            let name = text_arg(req, "name");
            if name.is_empty() || name.contains(['/', '\\', '.']) {
                return Err("nama widget tidak valid".into());
            }
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            Command::new(exe).arg(name).spawn().map_err(|e| e.to_string())?;
            Ok(json!({}))
        }

        // Isi Desktop (untuk "Rapikan desktop").
        "desktop" => {
            need_launch()?;
            let mut seen: Vec<String> = Vec::new();
            let mut out: Vec<Value> = Vec::new();
            for d in desktop_dirs() {
                let Ok(rd) = std::fs::read_dir(&d) else { continue };
                for e in rd.flatten() {
                    let name = e.file_name().to_string_lossy().to_string();
                    if name.eq_ignore_ascii_case("desktop.ini") || name.starts_with('.') {
                        continue;
                    }
                    let abs = e.path().to_string_lossy().to_string();
                    if seen.contains(&abs) {
                        continue;
                    }
                    seen.push(abs.clone());
                    out.push(json!({ "name": name, "dir": e.path().is_dir(), "abs": abs }));
                }
            }
            Ok(json!({ "entries": out }))
        }

        // Katalog aplikasi Windows, termasuk paket Microsoft Store.
        "apps" => {
            need_launch()?;
            let mut found = shell_apps().unwrap_or_default();
            if found.is_empty() {
                for scope in ["APPDATA", "ProgramData"] {
                    if let Some(base) = std::env::var_os(scope) {
                        let programs = PathBuf::from(base).join("Microsoft/Windows/Start Menu/Programs");
                        scan_lnk(&programs, 0, &mut found);
                    }
                }
            }
            found.sort_by_cached_key(|(name, _)| name.to_lowercase());
            let mut seen = std::collections::HashSet::new();
            found.retain(|(_, target)| seen.insert(target.to_lowercase()));
            let out: Vec<Value> = found.into_iter().map(|(n, p)| json!({ "name": n, "abs": p })).collect();
            Ok(json!({ "apps": out }))
        }

        // Dock pins are references, never an import of the target file.
        "dockPin" => {
            need_launch()?;
            let t = text_arg(req, "target");
            if is_shell_app(t) {
                shell_app(t)?;
                return Ok(json!({"path":t,"shortcut":false}));
            }
            let p = Path::new(t);
            if !p.exists() { return Err("Target tidak ditemukan".into()); }
            if p.extension().map_or(false, |e| e.eq_ignore_ascii_case("lnk") || e.eq_ignore_ascii_case("url")) {
                return Ok(json!({"path":t,"shortcut":true}));
            }
            let dir = root.join("Dock").join("Shortcuts");
            std::fs::create_dir_all(&dir).map_err(|e|e.to_string())?;
            let key = fnv(&t.to_lowercase());
            let dst = dir.join(format!("{key:016x}.lnk"));
            if dst.exists() || make_shortcut(p,&dst).is_ok() {
                return Ok(json!({"path":dst.to_string_lossy(),"shortcut":true}));
            }
            // If the optional lnk feature is unavailable, keep the original path only.
            Ok(json!({"path":t,"shortcut":false}))
        }
        "taskbarPins" => {
            need_launch()?;
            let ad = std::env::var("APPDATA").map_err(|e|e.to_string())?;
            let dir = PathBuf::from(ad).join("Microsoft").join("Internet Explorer").join("Quick Launch").join("User Pinned").join("TaskBar");
            let mut found = Vec::new();
            scan_lnk(&dir,0,&mut found);
            found.sort_by(|a,b|a.0.to_lowercase().cmp(&b.0.to_lowercase()));
            let entries: Vec<Value> = found.into_iter().map(|(n,p)|json!({"name":n,"abs":p})).collect();
            Ok(json!({"entries":entries}))
        }

        // Ikon asli (PNG, di-cache di Dokumen\Featherpaper\Dock\icons). Hasil: jalur PNG absolut.
        "icon" => {
            need_launch()?;
            let t = text_arg(req, "target");
            let size = req.get("size").and_then(|v| v.as_u64()).unwrap_or(96).clamp(32, 256) as u32;
            let p = Path::new(t);
            if !is_shell_app(t) && !p.exists() {
                return Err("berkas tidak ditemukan".into());
            }
            let mtime = millis(std::fs::metadata(p).ok().and_then(|m| m.modified().ok()));
            let key = fnv(&format!("v2|{}|{}|{}", t.to_lowercase(), size, mtime));
            let dir = root.join("Dock").join("icons");
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            let out = dir.join(format!("{key:016x}.png"));
            if !out.exists() {
                icon_to_png(p, size, &out)?;
            }
            Ok(json!({ "abs": out.to_string_lossy() }))
        }

        // Jalur berkas yang diseret ke halaman, TANPA memindahkannya (Dock menyimpan rujukan).
        "dropPaths" => {
            need_launch()?;
            let items: Vec<Value> = dropped
                .iter()
                .map(|s| {
                    let p = Path::new(s);
                    json!({ "path": s, "desktop": on_desktop(p), "dir": p.is_dir() })
                })
                .collect();
            Ok(json!({ "items": items }))
        }

        _ => Err(format!("perintah tidak dikenal: {op}")),
    }
}
