//! Shared, bounded wallpaper-frame cache. Only frames from our own mpv player,
//! never screenshots of the desktop or other applications.
use std::path::{Path, PathBuf};

pub fn is_video(path: &str) -> bool {
    Path::new(path).extension().and_then(|s| s.to_str()).is_some_and(|s| {
        matches!(s.to_ascii_lowercase().as_str(), "mp4" | "webm" | "mkv" | "mov" | "avi" | "gif" | "m4v" | "wmv" | "mpg" | "mpeg" | "ts")
    })
}

pub fn paths(index: usize, path: &str) -> Option<(PathBuf, PathBuf)> {
    let dir = PathBuf::from(std::env::var_os("LOCALAPPDATA").or_else(|| std::env::var_os("APPDATA"))?)
        .join("Featherpaper").join("live-frost");
    let hash = path.bytes().fold(0xcbf29ce484222325u64, |a,b| (a ^ b as u64).wrapping_mul(0x100000001b3));
    let key = format!("{index}-{hash:016x}");
    Some((dir.join(format!("{key}.jpg")), dir.join(format!("{key}.want"))))
}
