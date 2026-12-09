use std::cell::RefCell;
use windows::core::w;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::{GetStockObject, BLACK_BRUSH, HBRUSH};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Shape {
    pub rect: RECT,
    pub radius: i32,
}

struct Surface { instance: HINSTANCE, bands: Vec<HWND> }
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

        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

impl Surface {
    unsafe fn new() -> windows::core::Result<Self> {
        let instance: HINSTANCE = GetModuleHandleW(None)?.into();
        let class = w!("FeatherpaperBackdrop");
        let _ = RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(backdrop_proc),
            hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0),
            hInstance: instance,
            lpszClassName: class,
            ..Default::default()
        });
        Ok(Self {instance,bands:Vec::new()})
    }

    unsafe fn position(&mut self, owner: HWND, origin: RECT, shape: Shape) {
        // Leave a small inset beneath the WebView's antialiased border, including on Windows 10.
        let inset = 1;
        let x = origin.left + shape.rect.left + inset;
        let screen_y = origin.top + shape.rect.top + inset;
        let width = shape.rect.right - shape.rect.left - 2 * inset;
        let height = shape.rect.bottom - shape.rect.top - 2 * inset;
        if width < 2 || height < 2 {
            self.hide();
            return;
        }
        let radius = (shape.radius - inset).clamp(1, width.min(height) / 2);
        {
            // Legacy DWM blurs the bounding box even with a rounded window region.
            // Tile only the interior. Each band's window bounds clip its live backdrop.
            let mut rectangles = Vec::new();
            let mut y = 0;
            while y < radius {
                let edge = |row:i32| {
                    let d = f64::from(radius - row) - 0.5;
                    (f64::from(radius) - (f64::from(radius).powi(2) - d*d).sqrt()).ceil() as i32
                };
                let inset = edge(y);
                let mut end = y+1;
                while end < radius && edge(end)==inset {end+=1;}
                if width>2*inset {
                    rectangles.push((inset,y,width-2*inset,end-y));
                    rectangles.push((inset,height-end,width-2*inset,end-y));
                }
                y=end;
            }
            if height>2*radius {rectangles.push((0,radius,width,height-2*radius));}
            while self.bands.len() < rectangles.len() {
                
                let Ok(band) = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT,
                    w!("FeatherpaperBackdrop"), w!(""), WS_POPUP, 0,0,1,1,None,None,self.instance,None)
                    else {self.hide();return};
                super::apply_accent(band,true);
                self.bands.push(band);
            }
            for (&band, rect) in self.bands.iter().zip(rectangles.iter().map(Some).chain(std::iter::repeat(None))) {
                if let Some(&(dx,dy,w,h))=rect {
                    let _=SetWindowPos(band,owner,x+dx,screen_y+dy,w,h,SWP_NOACTIVATE|SWP_SHOWWINDOW|SWP_NOCOPYBITS);
                } else {let _=ShowWindow(band,SW_HIDE);}
            }
        }
    }

    unsafe fn hide(&self) {
        for band in &self.bands {let _ = ShowWindow(*band, SW_HIDE);}

    }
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
                for band in surface.bands {let _=DestroyWindow(band);}

            }
        }
    });
}
