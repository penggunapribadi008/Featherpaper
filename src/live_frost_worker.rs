//! Engine-only worker. One capture in flight per monitor, outside the UI loop.
use std::{fs, io::{BufRead, BufReader, Write}, path::Path, sync::{Arc, atomic::{AtomicBool, Ordering}}, time::{Duration, Instant}};
use image::{ImageReader, codecs::jpeg::JpegEncoder};
use serde_json::{json, Value};

fn ipc(pipe: &str, command: Value) -> Option<Value> {
    let mut f = fs::OpenOptions::new().read(true).write(true).open(pipe).ok()?;
    let msg = json!({"command":command,"request_id":1});
    writeln!(f,"{msg}").ok()?;
    let mut reader = BufReader::new(f);
    let mut line = String::new();
    // Wait for this command's reply; unsolicited mpv events may precede it.
    for _ in 0..128 {
        line.clear();
        if reader.read_line(&mut line).ok()? == 0 { return None; }
        if let Ok(v) = serde_json::from_str::<Value>(&line) {
            if v.get("request_id").and_then(Value::as_i64) == Some(1) {
                return (v.get("error").and_then(Value::as_str) == Some("success")).then_some(v);
            }
        }
    }
    None
}

fn capture(pipe: &str, raw: &Path) -> Option<()> {
    ipc(pipe, json!(["screenshot-to-file", raw.to_str()?, "window"]))?;
    Some(())
}

fn property_fps(pipe: &str, name: &str) -> Option<f64> {
    let v = ipc(pipe, json!(["get_property", name]))?;
    v.get("data").and_then(Value::as_f64).filter(|v| v.is_finite() && *v > 0.0)
}

fn target_fps(pipe: &str, limit: u32) -> Option<f64> {
    // The explicit mpv fps filter is the output cadence when configured.
    let source = if limit > 0 { Some(limit.clamp(5, 120) as f64) } else {
        property_fps(pipe, "estimated-vf-fps").or_else(|| property_fps(pipe, "container-fps"))
    }?;
    // The player cannot present more unique frames than its display refresh.
    let display = property_fps(pipe, "display-fps").unwrap_or(source);
    Some(source.min(display).clamp(1.0, 240.0))
}

fn publish(raw: &Path, temporary: &Path, frame: &Path) -> Option<()> {
    let img = ImageReader::open(raw).ok()?.with_guessed_format().ok()?.decode().ok()?;
    let small = img.thumbnail(480, 270).to_rgb8();
    let sigma = (small.width().max(small.height()) as f32 / 300.0).max(0.65);
    let blurred = image::imageops::blur(&small, sigma);
    let mut file = fs::File::create(temporary).ok()?;
    JpegEncoder::new_with_quality(&mut file, 75).encode_image(&blurred).ok()?;
    drop(file);
    // Same-directory atomic replace. A reader sees either complete JPEG, never a partial one.
    fs::rename(temporary, frame).ok()?;
    Some(())
}

pub fn start(index: usize, video: &str, pipe: String, active: Arc<AtomicBool>, fps_limit: u32, scale: String) {
    if !super::live_frost::is_video(video) { return; }
    let Some((frame, demand)) = super::live_frost::paths(index, video) else { return; };
    if let Some(dir) = frame.parent() { let _ = fs::create_dir_all(dir); }
    let _ = fs::remove_file(&frame);
    let rate_file = frame.with_extension("fps");
    let _ = fs::remove_file(&rate_file);
    let clock = frame.with_extension("clock");
    let _ = fs::remove_file(&clock);
    let fallback = frame.with_extension("fallback");
    let pid = std::process::id();
    let clock_temp = frame.with_extension(format!("{pid}.clock.tmp"));
    let raw = frame.with_extension(format!("{pid}.raw.jpg"));
    let temporary = frame.with_extension(format!("{pid}.tmp.jpg"));
    std::thread::spawn(move || {
        let mut fps = if fps_limit > 0 { fps_limit.clamp(5,120) as f64 } else { 30.0 };
        let mut last_rate_check: Option<Instant> = None;
        let mut last_clock: Option<Instant> = None;
        let mut last_running = false;
        let _ = fs::write(&rate_file, fps.to_string());
        while !super::QUIT.load(Ordering::Relaxed) {
            let start = Instant::now();
            let wanted = fs::metadata(&demand).and_then(|m| m.modified()).ok()
                .and_then(|t| t.elapsed().ok()).is_some_and(|age| age < Duration::from_secs(4));
            let running = active.load(Ordering::Relaxed);
            let mut failed = false;
            if wanted && running && last_rate_check.map_or(true, |t| t.elapsed() >= Duration::from_secs(3)) {
                last_rate_check = Some(Instant::now());
                if let Some(new_fps) = target_fps(&pipe, fps_limit) {
                    if (fps - new_fps).abs() > 0.01 {
                        fps = new_fps;
                        let _ = fs::write(&rate_file, fps.to_string());
                    }
                }
            }
            // Normal widgets play the same video locally; sample only the player clock.
            // The expensive screenshot path is reserved for unsupported media.
            if wanted && (last_running != running || last_clock.map_or(true, |t| t.elapsed() >= Duration::from_millis(100))) {
                last_clock = Some(Instant::now());
                last_running = running;
                let before = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis() as u64;
                if let Some(pos) = ipc(&pipe, json!(["get_property", "time-pos"]))
                    .and_then(|v| v.get("data").and_then(Value::as_f64)) {
                    let after = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis() as u64;
                    let rtt = after.saturating_sub(before);
                    // Timestamp at the center of the IPC exchange; discard delayed samples.
                    let stamp = before.saturating_add(rtt / 2);
                    let data = json!({"time":pos,"stamp":stamp,"playing":running,"scale":scale,"fps":fps,"rtt":rtt});
                    if (rtt <= 120 || !running) && fs::write(&clock_temp, data.to_string()).is_ok() { let _ = fs::rename(&clock_temp, &clock); }
                } else if !running { let _ = fs::remove_file(&clock); }
            }
            let need_fallback = fs::metadata(&fallback).and_then(|m| m.modified()).ok()
                .and_then(|t| t.elapsed().ok()).is_some_and(|age| age < Duration::from_secs(4));
            if wanted && need_fallback && (running || !frame.is_file()) {
                let _ = fs::remove_file(&raw);
                if capture(&pipe, &raw).is_some() && !super::QUIT.load(Ordering::Relaxed) {
                    failed = publish(&raw, &temporary, &frame).is_none();
                } else { failed = true; }
                let _ = fs::remove_file(&raw);
                let _ = fs::remove_file(&temporary);
            }
            // Target the wallpaper output period; never queue catch-up captures.
            let interval = if failed { Duration::from_secs(1) } else if wanted && need_fallback && running { Duration::from_secs_f64(1.0 / fps) } else if wanted { Duration::from_millis(50) } else { Duration::from_millis(250) };
            std::thread::sleep(interval.saturating_sub(start.elapsed()).max(Duration::from_millis(1)));
        }
        let _ = fs::remove_file(&rate_file);
        let _ = fs::remove_file(clock);
        let _ = fs::remove_file(clock_temp);
        let _ = fs::remove_file(raw);
        let _ = fs::remove_file(temporary);
    });
}
