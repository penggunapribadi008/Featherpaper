//! Frosted wallpaper material. A small, pre-blurred image is drawn as the
//! HTML panel's own background; no DWM backdrop, capture or additional HWND.
use std::{cell::RefCell, io::Cursor, path::{Path, PathBuf}};
use image::{DynamicImage, ImageFormat, ImageReader};
use serde_json::{json, Value};
use windows::Win32::{Foundation::{HWND, RECT}, Graphics::Gdi::{MonitorFromWindow, GetMonitorInfoW, MONITORINFO, MONITOR_DEFAULTTONEAREST}, UI::{HiDpi::GetDpiForWindow, WindowsAndMessaging::GetWindowRect}};

struct Texture { uri: String, w: u32, h: u32 }
thread_local! { static CACHE: RefCell<Option<(PathBuf, Option<Texture>)>> = const { RefCell::new(None) }; }

fn base64(bytes: &[u8]) -> String {
    const T: &[u8;64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((bytes.len()+2)/3*4);
    for c in bytes.chunks(3) {
        let a=c[0] as usize; let b=*c.get(1).unwrap_or(&0) as usize; let d=*c.get(2).unwrap_or(&0) as usize;
        out.push(T[a>>2] as char); out.push(T[((a&3)<<4)|(b>>4)] as char);
        out.push(if c.len()>1 {T[((b&15)<<2)|(d>>6)] as char} else {'='});
        out.push(if c.len()>2 {T[d&63] as char} else {'='});
    }
    out
}
fn texture(path: &Path) -> Option<Texture> {
    if std::fs::metadata(path).ok()?.len() > 40*1024*1024 { return None; }
    let img = ImageReader::open(path).ok()?.with_guessed_format().ok()?.decode().ok()?;
    // Blur once at a bounded resolution; no CSS filter or per-frame capture.
    let img = img.thumbnail(640,360).to_rgb8();
    let sigma = (img.width().max(img.height()) as f32 / 110.0).max(1.5);
    let blurred = image::imageops::blur(&img, sigma);
    let (w,h)=blurred.dimensions();
    let mut bytes=Cursor::new(Vec::new());
    DynamicImage::ImageRgb8(blurred).write_to(&mut bytes,ImageFormat::Jpeg).ok()?;
    Some(Texture{uri:format!("data:image/jpeg;base64,{}",base64(bytes.get_ref())),w,h})
}
fn source(index:usize) -> Option<PathBuf> {
    let appdata=PathBuf::from(std::env::var_os("APPDATA")?);
    let fp=appdata.join("Featherpaper");
    let config=std::fs::read_to_string(fp.join("config.json")).ok().and_then(|s|serde_json::from_str::<Value>(&s).ok()).unwrap_or(Value::Null);
    if config.get("wallpaper_enabled").and_then(Value::as_bool)!=Some(false) {
        if let Some(item)=config.get("assigned").and_then(Value::as_array).and_then(|a|a.get(index)).and_then(Value::as_str) {
            let hash=item.bytes().fold(0xcbf29ce484222325u64, |a,b|(a^b as u64).wrapping_mul(0x100000001b3));
            let thumb=fp.join("thumbs").join(format!("{hash:016x}-v2.png"));
            if thumb.is_file() {return Some(thumb);}
            let p=PathBuf::from(item);
            if p.is_file() && p.extension().and_then(|s|s.to_str()).is_some_and(|s|matches!(s.to_ascii_lowercase().as_str(),"jpg"|"jpeg"|"png"|"bmp")) {return Some(p);}
        }
    }
    let themes=appdata.join("Microsoft").join("Windows").join("Themes");
    let cached=themes.join("TranscodedWallpaper");
    if cached.is_file() {return Some(cached);}
    let key=winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER).open_subkey("Control Panel\\Desktop").ok()?;
    let path:String=key.get_value("WallPaper").ok()?;
    let p=PathBuf::from(path); p.is_file().then_some(p)
}

pub(super) unsafe fn material(hwnd:HWND)->Value {
    let mut r=RECT::default();
    let mut m=MONITORINFO{cbSize:std::mem::size_of::<MONITORINFO>() as u32,..Default::default()};
    if GetWindowRect(hwnd,&mut r).is_err() || !GetMonitorInfoW(MonitorFromWindow(hwnd,MONITOR_DEFAULTTONEAREST),&mut m).as_bool() {return json!({});}
    let mon=m.rcMonitor;
    // Wallpaper assignment is left-to-right, unlike the dock primary-first order.
    let mut monitors=super::dock_monitors();
    monitors.sort_by_key(|q|(q.left,q.top));
    let index=monitors.iter().position(|q|q.left==mon.left&&q.top==mon.top&&q.right==mon.right&&q.bottom==mon.bottom).unwrap_or(0);
    let Some(path)=source(index) else {return json!({});};
    let dpi=GetDpiForWindow(hwnd).max(96) as f64/96.0;
    CACHE.with(|slot|{
        let mut cache=slot.borrow_mut();
        if cache.as_ref().map(|(p,_)|p)!=Some(&path) { *cache=Some((path.clone(),texture(&path))); }
        let Some(t)=cache.as_ref().and_then(|(_,t)|t.as_ref()) else {return json!({});};
        let mw=(mon.right-mon.left) as f64/dpi; let mh=(mon.bottom-mon.top) as f64/dpi;
        let k=(mw/t.w as f64).max(mh/t.h as f64);
        let w=t.w as f64*k; let h=t.h as f64*k;
        json!({"image":t.uri,"w":w,"h":h,"x":(mw-w)/2.0-(r.left-mon.left) as f64/dpi,"y":(mh-h)/2.0-(r.top-mon.top) as f64/dpi})
    })
}
