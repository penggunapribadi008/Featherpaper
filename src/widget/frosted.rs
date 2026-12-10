//! Frosted wallpaper material. Static or live, pre-blurred wallpaper frames
//! are painted as the panel background. No DWM backdrop or additional HWND.
use std::{cell::RefCell, io::Cursor, path::{Path, PathBuf}, time::{Duration, UNIX_EPOCH}};
use image::{DynamicImage, ImageFormat, ImageReader};
use serde_json::{json, Value};
use windows::Win32::{Foundation::{HWND, RECT}, Graphics::Gdi::{MonitorFromWindow, GetMonitorInfoW, MONITORINFO, MONITOR_DEFAULTTONEAREST}, UI::{HiDpi::GetDpiForWindow, WindowsAndMessaging::GetWindowRect}};

struct Texture { uri: String, w: u32, h: u32 }
thread_local! {
    static CACHE: RefCell<Option<(PathBuf, Option<Texture>)>> = const { RefCell::new(None) };
    static LIVE_CACHE: RefCell<Option<(String, String)>> = const { RefCell::new(None) };
}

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
    let sigma = (img.width().max(img.height()) as f32 / 300.0).max(0.65);
    let blurred = image::imageops::blur(&img, sigma);
    let (w,h)=blurred.dimensions();
    let mut bytes=Cursor::new(Vec::new());
    DynamicImage::ImageRgb8(blurred).write_to(&mut bytes,ImageFormat::Jpeg).ok()?;
    Some(Texture{uri:format!("data:image/jpeg;base64,{}",base64(bytes.get_ref())),w,h})
}
fn source(index:usize) -> (Option<PathBuf>, Option<(PathBuf,PathBuf)>, Option<String>) {
    let mut live = None;
    let mut video = None;
    let still = (|| -> Option<PathBuf> {
    let appdata=PathBuf::from(std::env::var_os("APPDATA")?);
    let fp=appdata.join("Featherpaper");
    let config=std::fs::read_to_string(fp.join("config.json")).ok().and_then(|s|serde_json::from_str::<Value>(&s).ok()).unwrap_or(Value::Null);
    if config.get("wallpaper_enabled").and_then(Value::as_bool)!=Some(false) {
        if let Some(item)=config.get("assigned").and_then(Value::as_array).and_then(|a|a.get(index)).and_then(Value::as_str) {
            if super::live_frost::is_video(item) { live = super::live_frost::paths(index, item); video = Some(item.to_string()); }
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
    })();
    (still,live,video)
}

// Encode configured local media URL, including non-ASCII and reserved characters.
fn file_url(path: &str) -> String {
    let path = path.replace('\\', "/");
    let mut out = if path.starts_with("//") { String::from("file:") } else { String::from("file:///") };
    for b in path.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b,b'/'|b':'|b'-'|b'_'|b'.'|b'~') { out.push(b as char); }
        else { out.push_str(&format!("%{b:02X}")); }
    }
    out
}

pub(super) unsafe fn material(hwnd:HWND, known:Option<&str>, fallback:Option<&str>)->Value {
    let mut r=RECT::default();
    let mut m=MONITORINFO{cbSize:std::mem::size_of::<MONITORINFO>() as u32,..Default::default()};
    if GetWindowRect(hwnd,&mut r).is_err() || !GetMonitorInfoW(MonitorFromWindow(hwnd,MONITOR_DEFAULTTONEAREST),&mut m).as_bool() {return json!({});}
    let mon=m.rcMonitor;
    // Wallpaper assignment is left-to-right, unlike the dock primary-first order.
    let mut monitors=super::dock_monitors();
    monitors.sort_by_key(|q|(q.left,q.top));
    let index=monitors.iter().position(|q|q.left==mon.left&&q.top==mon.top&&q.right==mon.right&&q.bottom==mon.bottom).unwrap_or(0);
    let (path, live, video)=source(index);
    let dpi=GetDpiForWindow(hwnd).max(96) as f64/96.0;
    let mw=(mon.right-mon.left) as f64/dpi; let mh=(mon.bottom-mon.top) as f64/dpi;
    let dx=(r.left-mon.left) as f64/dpi; let dy=(r.top-mon.top) as f64/dpi;
    // Heartbeat is shared by all widgets on this monitor, updated at most once per second.
    // The engine performs capture, decoding and blur on its own worker; this UI only reads small JPEGs.
    let fps = live.as_ref().and_then(|(frame,_)| std::fs::read_to_string(frame.with_extension("fps")).ok())
        .and_then(|s| s.trim().parse::<f64>().ok()).filter(|v| v.is_finite() && *v > 0.0).unwrap_or(30.0).clamp(1.0,240.0);
    if let Some((frame,demand))=live.as_ref() {
        let fresh=std::fs::metadata(demand).and_then(|m|m.modified()).ok()
            .and_then(|t|t.elapsed().ok()).is_some_and(|age|age<Duration::from_secs(1));
        if !fresh {
            if let Some(dir)=demand.parent() {let _=std::fs::create_dir_all(dir);}
            let _=std::fs::write(demand,b"1");
        }
        if let Some(video) = video.as_deref() {
            let url = file_url(video);
            if fallback != Some(url.as_str()) && Path::new(video).is_file() {
                    let clock = std::fs::read_to_string(frame.with_extension("clock")).ok()
                        .and_then(|s| serde_json::from_str::<Value>(&s).ok());
                    return json!({"live":true,"video":url,"clock":clock,"fps":fps,
                        "w":mw,"h":mh,"x":-dx,"y":-dy});
            }
        }
        let fallback_path = frame.with_extension("fallback");
        let fresh = std::fs::metadata(&fallback_path).and_then(|m|m.modified()).ok()
            .and_then(|t|t.elapsed().ok()).is_some_and(|age|age<Duration::from_secs(1));
        if !fresh { let _ = std::fs::write(fallback_path,b"1"); }
        if let Ok(meta)=std::fs::metadata(frame) {
            if let Some(stamp)=meta.modified().ok().and_then(|t|t.duration_since(UNIX_EPOCH).ok()) {
                let rev=format!("live:{}:{}:{}",frame.display(),stamp.as_nanos(),meta.len());
                if known==Some(rev.as_str()) {
                    return json!({"live":true,"fps":fps,"revision":rev,"w":mw,"h":mh,"x":-dx,"y":-dy});
                }
                let data=LIVE_CACHE.with(|slot| {
                    let mut cache=slot.borrow_mut();
                    if let Some((key,uri))=cache.as_ref() {if key==&rev {return Some(uri.clone());}}
                    if meta.len()>512*1024 {return None;}
                    let bytes=std::fs::read(frame).ok()?;
                    if bytes.len()<4 || !bytes.starts_with(&[0xff,0xd8]) || !bytes.ends_with(&[0xff,0xd9]) {return None;}
                    let uri=format!("data:image/jpeg;base64,{}",base64(&bytes));
                    *cache=Some((rev.clone(),uri.clone()));
                    Some(uri)
                });
                if let Some(uri)=data {
                    return json!({"live":true,"fps":fps,"revision":rev,"image":uri,"w":mw,"h":mh,"x":-dx,"y":-dy});
                }
            }
        }
        // Keep last successful frame during a transient file error, if it belongs to this monitor/source.
        let prefix=format!("live:{}:",frame.display());
        if let Some(rev)=known.filter(|v|v.starts_with(&prefix)) {
            return json!({"live":true,"fps":fps,"revision":rev,"w":mw,"h":mh,"x":-dx,"y":-dy});
        }
    }
    let Some(path)=path else {return json!({"live":live.is_some(),"fps":fps});};
    CACHE.with(|slot|{
        let mut cache=slot.borrow_mut();
        if cache.as_ref().map(|(p,_)|p)!=Some(&path) { *cache=Some((path.clone(),texture(&path))); }
        let Some(t)=cache.as_ref().and_then(|(_,t)|t.as_ref()) else {return json!({"live":live.is_some(),"fps":fps});};
        let k=(mw/t.w as f64).max(mh/t.h as f64);
        let w=t.w as f64*k; let h=t.h as f64*k;
        let rev=format!("static:{}",path.display());
        let mut result=json!({"live":live.is_some(),"fps":fps,"revision":rev,"w":w,"h":h,"x":(mw-w)/2.0-dx,"y":(mh-h)/2.0-dy});
        if known!=Some(rev.as_str()) { result["image"]=json!(t.uri); }
        result
    })
}
