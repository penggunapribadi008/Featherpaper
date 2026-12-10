//! Glass on the existing widget HWND, never a separate window or capture.
//! Track the requested effect separately from temporary movement suspension.
use std::cell::Cell;
use windows::Win32::Foundation::{HWND, RECT};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Shape { pub rect: RECT, pub radius: i32 }

thread_local! {
    static APPLIED: Cell<Option<(isize, bool)>> = const { Cell::new(None) };
    static REQUESTED: Cell<bool> = const { Cell::new(false) };
    static PAUSED: Cell<bool> = const { Cell::new(false) };
    static REPORTED: Cell<bool> = const { Cell::new(false) };
}

unsafe fn sync(hwnd: HWND) {
    let enabled = REQUESTED.with(|v| v.get()) && !PAUSED.with(|v| v.get());
    let key = (hwnd.0 as isize, enabled);
    APPLIED.with(|last| {
        if last.get() == Some(key) { return; }
        // Cache the attempted policy, even when unavailable. Retrying on every
        // move/resize can freeze DWM; the next actual transition can retry.
        last.set(Some(key));
        if super::apply_accent(hwnd, enabled) {
            REPORTED.with(|flag| flag.set(false));
        } else if !REPORTED.with(|flag| flag.replace(true)) {
            super::log_error("Native glass unavailable; using transparent fallback");
        }
    });
}

pub(super) unsafe fn set(hwnd: HWND, shapes: [Option<Shape>; 2]) {
    REQUESTED.with(|v| v.set(shapes.iter().flatten().any(|shape| {
        shape.radius > 0 && shape.rect.right > shape.rect.left && shape.rect.bottom > shape.rect.top
    })));
    sync(hwnd);
}
pub(super) unsafe fn pause(hwnd: HWND) {
    PAUSED.with(|v| v.set(true));
    sync(hwnd);
}
pub(super) unsafe fn resume(hwnd: HWND) {
    PAUSED.with(|v| v.set(false));
    sync(hwnd);
}
pub(super) fn close() {
    APPLIED.with(|last| last.set(None));
    REQUESTED.with(|v| v.set(false));
    PAUSED.with(|v| v.set(false));
    REPORTED.with(|flag| flag.set(false));
}
