//! Native acrylic on the actual widget HWND. No auxiliary window, wallpaper
//! capture, or WebView CSS backdrop is used. The existing SetWindowRgn clips
//! the dock and its popup to their visible shapes.
use std::cell::Cell;
use windows::Win32::Foundation::{HWND, RECT};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Shape { pub rect: RECT, pub radius: i32 }

// Reapplying an accent policy on every frame can flash the whole window.
// Cache the last successful policy per widget process.
thread_local! {
    static APPLIED: Cell<Option<(isize, bool)>> = const { Cell::new(None) };
    static REPORTED: Cell<bool> = const { Cell::new(false) };
}

pub(super) unsafe fn set(hwnd: HWND, shapes: [Option<Shape>; 2]) {
    if super::windows_build() < 22000 { return; }
    let enabled = shapes.iter().flatten().any(|shape| {
        shape.rect.right > shape.rect.left && shape.rect.bottom > shape.rect.top
    });
    let key = (hwnd.0 as isize, enabled);
    APPLIED.with(|last| {
        if last.get() == Some(key) { return; }
        if super::apply_accent(hwnd, enabled) {
            last.set(Some(key));
            REPORTED.with(|flag| flag.set(false));
        } else {
            // Do not cache failures as success. The next real frame can retry.
            REPORTED.with(|flag| {
                if !flag.replace(true) {
                    super::log_error("Native acrylic policy failed; check Windows transparency settings");
                }
            });
        }
    });
}

pub(super) fn close() {
    APPLIED.with(|last| last.set(None));
    REPORTED.with(|flag| flag.set(false));
}
