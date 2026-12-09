use std::cell::RefCell;
use windows::core::{w, Interface};
use windows::Foundation::Numerics::Vector2;
use windows::System::{DispatcherQueue, DispatcherQueueController};
use windows::UI::Composition::{CompositionRoundedRectangleGeometry, Compositor, SpriteVisual};
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_HOSTBACKDROPBRUSH};
use windows::Win32::Graphics::Gdi::{CreateRoundRectRgn, DeleteObject, SetWindowRgn};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::System::WinRT::{
    CreateDispatcherQueueController, DispatcherQueueOptions, DQTAT_COM_NONE, DQTYPE_THREAD_CURRENT,
};
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Shape {
    pub rect: RECT,
    pub radius: i32,
}

struct Surface {
    hwnd: HWND,
    clip: Option<SmoothClip>,
    last_size: (i32, i32, i32),
}

struct SmoothClip {
    _target: DesktopWindowTarget,
    _queue: Option<DispatcherQueueController>,
    visual: SpriteVisual,
    geometry: CompositionRoundedRectangleGeometry,
}

#[derive(Default)]
struct Layers {
    surfaces: [Option<Surface>; 2],
    shapes: [Option<Shape>; 2],
}

thread_local! {
    static LAYERS: RefCell<Layers> = RefCell::new(Layers::default());
}

unsafe extern "system" fn backdrop_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_ERASEBKGND => LRESULT(1),
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

impl SmoothClip {
    unsafe fn new(hwnd: HWND) -> windows::core::Result<Self> {
        let options = DispatcherQueueOptions {
            dwSize: std::mem::size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_NONE,
        };
        let queue = if DispatcherQueue::GetForCurrentThread().is_ok() {
            None
        } else {
            Some(CreateDispatcherQueueController(options)?)
        };
        DwmSetWindowAttribute(hwnd, DWMWA_USE_HOSTBACKDROPBRUSH, (&TRUE as *const BOOL).cast(), 4)?;
        let compositor = Compositor::new()?;
        let desktop: ICompositorDesktopInterop = compositor.cast()?;
        let target = desktop.CreateDesktopWindowTarget(hwnd, true)?;
        let visual = compositor.CreateSpriteVisual()?;
        let geometry = compositor.CreateRoundedRectangleGeometry()?;
        visual.SetClip(&compositor.CreateGeometricClipWithGeometry(&geometry)?)?;
        visual.SetBrush(&compositor.CreateHostBackdropBrush()?)?;
        target.SetRoot(&visual)?;
        Ok(Self { _target: target, _queue: queue, visual, geometry })
    }

    fn resize(&self, width: i32, height: i32, radius: i32) -> windows::core::Result<()> {
        let size = Vector2 { X:width as f32, Y:height as f32 };
        let radius = Vector2 { X:radius as f32, Y:radius as f32 };
        self.geometry.SetSize(size)?;
        self.geometry.SetCornerRadius(radius)?;
        self.visual.SetSize(size)
    }
}

impl Surface {
    unsafe fn new() -> windows::core::Result<Self> {
        let instance: HINSTANCE = GetModuleHandleW(None)?.into();
        let class = w!("FeatherpaperBackdrop");
        let _ = RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(backdrop_proc),
            hInstance: instance,
            lpszClassName: class,
            ..Default::default()
        });
        let modern = super::windows_build() >= 22000;
        let ex = WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT;
        let hwnd = CreateWindowExW(
            if modern { ex | WS_EX_NOREDIRECTIONBITMAP } else { ex },
            class, w!(""), WS_POPUP, 0, 0, 1, 1, None, None, instance, None,
        )?;
        let clip = if modern { SmoothClip::new(hwnd).ok() } else { None };
        if clip.is_none() {
            let _ = SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex.0 as isize);
            super::apply_accent(hwnd, true);
        }
        Ok(Self { hwnd, clip, last_size:(0,0,0) })
    }

    unsafe fn position(&mut self, owner: HWND, origin: RECT, shape: Shape) {
        // Leave a small inset beneath the WebView's antialiased border, including on Windows 10.
        let inset = if self.clip.is_some() { 1 } else { 3 };
        let x = origin.left + shape.rect.left + inset;
        let y = origin.top + shape.rect.top + inset;
        let width = shape.rect.right - shape.rect.left - 2 * inset;
        let height = shape.rect.bottom - shape.rect.top - 2 * inset;
        if width < 2 || height < 2 {
            self.hide();
            return;
        }
        let radius = (shape.radius - inset).clamp(1, width.min(height) / 2);
        if self.last_size != (width,height,radius) {
            if let Some(clip) = &self.clip {
                if clip.resize(width,height,radius).is_err() { self.hide(); return; }
            } else {
                let region = CreateRoundRectRgn(0,0,width+1,height+1,2*radius,2*radius);
                if region.is_invalid() || SetWindowRgn(self.hwnd,region,false) == 0 {
                    if !region.is_invalid() { let _ = DeleteObject(region); }
                    self.hide();
                    return;
                }
            }
            self.last_size = (width,height,radius);
        }
        let _ = SetWindowPos(self.hwnd, owner, x, y, width, height, SWP_NOACTIVATE | SWP_SHOWWINDOW);
    }

    unsafe fn hide(&self) { let _ = ShowWindow(self.hwnd, SW_HIDE); }
}

pub(super) unsafe fn set(owner: HWND, shapes: [Option<Shape>; 2]) {
    LAYERS.with(|layers| {
        if let Ok(mut layers) = layers.try_borrow_mut() {
            layers.shapes = shapes;
        }
    });
    sync(owner);
}

pub(super) unsafe fn sync(owner: HWND) {
    LAYERS.with(|layers| {
        let Ok(mut layers) = layers.try_borrow_mut() else { return };
        let mut origin = RECT::default();
        let visible = !super::COVERED.load(std::sync::atomic::Ordering::Relaxed)
            && IsWindowVisible(owner).as_bool() && !IsIconic(owner).as_bool() && GetWindowRect(owner,&mut origin).is_ok();
        for index in 0..layers.shapes.len() {
            match layers.shapes[index].filter(|_| visible) {
                Some(shape) => {
                    if layers.surfaces[index].is_none() {
                        layers.surfaces[index] = Surface::new().ok();
                    }
                    if let Some(surface) = &mut layers.surfaces[index] { surface.position(owner,origin,shape); }
                }
                None => if let Some(surface) = &layers.surfaces[index] { surface.hide(); },
            }
        }
    });
}

pub(super) unsafe fn close() {
    LAYERS.with(|layers| {
        if let Ok(mut layers) = layers.try_borrow_mut() {
            for surface in layers.surfaces.iter_mut().filter_map(Option::take) {
                let _ = DestroyWindow(surface.hwnd);
            }
        }
    });
}
