//! Native Windows Composition host backdrop on the SAME widget HWND.
//! The brush is sampled by DWM, clipped by a GPU rounded geometry; no extra
//! HWND, desktop screenshot, CSS backdrop-filter or full-window accent blur.
use std::cell::RefCell;
use windows::core::{Interface, Result};
use windows::Foundation::Numerics::Vector2;
use windows::System::{DispatcherQueue, DispatcherQueueController};
use windows::UI::Composition::{Compositor, CompositionRoundedRectangleGeometry, SpriteVisual};
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::Win32::Foundation::{BOOL, HWND, RECT};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWINDOWATTRIBUTE};
use windows::Win32::System::WinRT::{CreateDispatcherQueueController, DispatcherQueueOptions, DQTYPE_THREAD_CURRENT, DQTAT_COM_NONE, RoInitialize, RO_INIT_SINGLETHREADED};
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Shape { pub rect: RECT, pub radius: i32 }

struct Glass {
    // Keep compositor, target and dispatcher alive for the lifetime of the widget.
    target: DesktopWindowTarget,
    sprite: SpriteVisual,
    geometry: CompositionRoundedRectangleGeometry,
    _compositor: Compositor,
    _queue: Option<DispatcherQueueController>,
    requested: Option<Shape>,
    applied: Option<Shape>,
    paused: bool,
    visible: bool,
}
thread_local! {
    static GLASS: RefCell<Option<Glass>> = const { RefCell::new(None) };
}

unsafe fn create(hwnd: HWND) -> Result<Glass> {
    // Host already initialized its STA. Initialize WinRT on that same thread.
    RoInitialize(RO_INIT_SINGLETHREADED)?;
    let queue = if DispatcherQueue::GetForCurrentThread().is_ok() { None } else {
        Some(CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: std::mem::size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_NONE,
        })?)
    };
    let compositor = Compositor::new()?;
    let interop: ICompositorDesktopInterop = compositor.cast()?;
    // Non-topmost visual target, below the existing WebView2 child controls.
    let target = interop.CreateDesktopWindowTarget(hwnd, BOOL(0))?;
    let sprite = compositor.CreateSpriteVisual()?;
    let geometry = compositor.CreateRoundedRectangleGeometry()?;
    let clip = compositor.CreateGeometricClipWithGeometry(&geometry)?;
    sprite.SetClip(&clip)?;
    sprite.SetOpacity(0.0)?;
    sprite.SetBrush(&compositor.CreateHostBackdropBrush()?)?;
    target.SetRoot(&sprite)?;
    Ok(Glass { target, sprite, geometry, _compositor: compositor, _queue: queue,
        requested: None, applied: None, paused: false, visible: false })
}

/// Enable sampling, NOT full-window blur. The Windows 10 compatibility API
/// is undocumented; on failure keep the prior transparent tint, never use
/// the rectangular accent states 3/4 as a fallback.
pub(super) unsafe fn initialize(hwnd: HWND) -> bool {
    if super::is_dock() { return false; }
    let supported = if super::windows_build() >= 22000 {
        let enabled = BOOL(1);
        DwmSetWindowAttribute(hwnd, DWMWINDOWATTRIBUTE(17),
            (&enabled as *const BOOL).cast(), std::mem::size_of::<BOOL>() as u32).is_ok()
    } else {
        super::set_accent_state(hwnd, 5, 0)
    };
    if !supported {
        super::log_error("Host backdrop support unavailable; widget uses transparent tint");
        return false;
    }
    match create(hwnd) {
        Ok(glass) => { GLASS.with(|s| *s.borrow_mut() = Some(glass)); true }
        Err(e) => {
            super::log_error(&format!("Rounded host backdrop initialization failed: {e}"));
            if super::windows_build() >= 22000 {
                let disabled = BOOL(0);
                let _ = DwmSetWindowAttribute(hwnd, DWMWINDOWATTRIBUTE(17),
                    (&disabled as *const BOOL).cast(), std::mem::size_of::<BOOL>() as u32);
            }
            let _ = super::set_accent_state(hwnd, 2, 0x0100_0000);
            false
        }
    }
}

impl Glass {
    fn sync(&mut self) -> Result<()> {
        let wanted = if self.paused { None } else { self.requested };
        if let Some(shape) = wanted {
            if self.applied != Some(shape) {
                let w = (shape.rect.right - shape.rect.left) as f32;
                let h = (shape.rect.bottom - shape.rect.top) as f32;
                let r = (shape.radius as f32).min(w / 2.0).min(h / 2.0).max(0.0);
                // The exact CSS radius scaled to physical pixels. The GPU
                // clips the brush itself, not just the WebView foreground.
                self.geometry.SetSize(Vector2 { X: w, Y: h })?;
                self.geometry.SetCornerRadius(Vector2 { X: r, Y: r })?;
                self.sprite.SetSize(Vector2 { X: w, Y: h })?;
                self.applied = Some(shape);
            }
        }
        let visible = wanted.is_some();
        if visible != self.visible {
            self.sprite.SetOpacity(if visible { 1.0 } else { 0.0 })?;
            self.visible = visible;
        }
        Ok(())
    }
}
fn update(f: impl FnOnce(&mut Glass)) {
    GLASS.with(|s| {
        let Ok(mut state) = s.try_borrow_mut() else { return; };
        if let Some(g) = state.as_mut() {
            f(g);
            if let Err(e) = g.sync() {
                let _ = g.sprite.SetOpacity(0.0);
                g.visible = false;
                g.applied = None;
                super::log_error(&format!("Rounded host backdrop update failed: {e}"));
            }
        }
    });
}
pub(super) fn set(_hwnd: HWND, shapes: [Option<Shape>; 2]) {
    update(|g| g.requested = shapes.into_iter().flatten().find(|s| s.radius > 0 && s.rect.right > s.rect.left && s.rect.bottom > s.rect.top));
}
pub(super) fn pause(_hwnd: HWND) { update(|g| g.paused = true); }
pub(super) fn resume(_hwnd: HWND) { update(|g| g.paused = false); }
pub(super) fn close() {
    GLASS.with(|s| { if let Some(g) = s.borrow_mut().take() {
        let _ = g.sprite.SetOpacity(0.0);
        let _ = g.target.Close();
    }});
}
