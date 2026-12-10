use std::cell::RefCell;
use windows::core::*;
use windows::Foundation::{IPropertyValue, PropertyValue, Numerics::{Vector2, Vector3}};
use windows::Graphics::Effects::*;
use windows::System::DispatcherQueueController;
use windows::UI::Composition::{Desktop::DesktopWindowTarget, *};
use windows::Win32::{Foundation::*, Graphics::Dwm::*, System::WinRT::{*, Composition::ICompositorDesktopInterop, Graphics::Direct2D::*}};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Shape { pub rect: RECT, pub radius: i32 }

#[implement(IGraphicsEffect, IGraphicsEffectSource, IGraphicsEffectD2D1Interop)]
struct Gaussian(IGraphicsEffectSource);
impl IGraphicsEffectSource_Impl for Gaussian_Impl {}
impl IGraphicsEffect_Impl for Gaussian_Impl {
    fn Name(&self)->Result<HSTRING>{Ok("Frost".into())}
    fn SetName(&self,_:&HSTRING)->Result<()>{Ok(())}
}
impl IGraphicsEffectD2D1Interop_Impl for Gaussian_Impl {
    fn GetEffectId(&self)->Result<GUID>{Ok(GUID::from_u128(0x1feb6d69_2fe6_4ac9_8c58_1d7f93e7a6a5))}
    fn GetNamedPropertyMapping(&self,_:&PCWSTR,_:*mut u32,_:*mut GRAPHICS_EFFECT_PROPERTY_MAPPING)->Result<()>{Err(E_INVALIDARG.into())}
    fn GetPropertyCount(&self)->Result<u32>{Ok(3)}
    fn GetProperty(&self,index:u32)->Result<IPropertyValue>{
        match index {
            0=>PropertyValue::CreateSingle(12.0)?,
            1 | 2=>PropertyValue::CreateUInt32(1)?,
            _=>return Err(E_INVALIDARG.into()),
        }.cast()
    }
    fn GetSourceCount(&self)->Result<u32>{Ok(1)}
    fn GetSource(&self,index:u32)->Result<IGraphicsEffectSource>{
        if index==0 {Ok(self.0.clone())} else {Err(E_INVALIDARG.into())}
    }
}

struct Material {
    _queue: Option<DispatcherQueueController>,
    _target: DesktopWindowTarget,
    surfaces: Vec<(SpriteVisual,CompositionRoundedRectangleGeometry)>,
}
impl Material {
    unsafe fn new(hwnd:HWND)->Result<Self>{
        let queue = if windows::System::DispatcherQueue::GetForCurrentThread().is_ok(){None} else {
            Some(CreateDispatcherQueueController(DispatcherQueueOptions {
                dwSize:std::mem::size_of::<DispatcherQueueOptions>() as u32,
                threadType:DQTYPE_THREAD_CURRENT, apartmentType:DQTAT_COM_NONE,
            })?)
        };
        DwmSetWindowAttribute(hwnd,DWMWA_USE_HOSTBACKDROPBRUSH,(&TRUE as *const BOOL).cast(),4)?;
        let compositor=Compositor::new()?;
        // Behind WebView2's child HWND, on the actual widget window.
        let target=compositor.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(hwnd,false)?;
        let root=compositor.CreateContainerVisual()?;
        let name=HSTRING::from("Desktop");
        let source=CompositionEffectSourceParameter::Create(&name)?;
        let effect:IGraphicsEffect=Gaussian(source.cast()?).into();
        let brush=compositor.CreateEffectFactory(&effect)?.CreateBrush()?;
        brush.SetSourceParameter(&name,&compositor.CreateHostBackdropBrush()?)?;
        let mut surfaces=Vec::new();
        for _ in 0..2 {
            let visual=compositor.CreateSpriteVisual()?;
            let geometry=compositor.CreateRoundedRectangleGeometry()?;
            visual.SetClip(&compositor.CreateGeometricClipWithGeometry(&geometry)?)?;
            visual.SetBrush(&brush)?;
            root.Children()?.InsertAtTop(&visual)?;
            surfaces.push((visual,geometry));
        }
        target.SetRoot(&root)?;
        Ok(Self{_queue:queue,_target:target,surfaces})
    }
    fn update(&self,shapes:[Option<Shape>;2])->Result<()>{
        for ((visual,geometry),shape) in self.surfaces.iter().zip(shapes){
            if let Some(Shape{rect,radius})=shape{
                let size=Vector2{X:(rect.right-rect.left) as f32,Y:(rect.bottom-rect.top) as f32};
                geometry.SetSize(size)?;
                geometry.SetCornerRadius(Vector2{X:radius as f32,Y:radius as f32})?;
                visual.SetSize(size)?;
                visual.SetOffset(Vector3{X:rect.left as f32,Y:rect.top as f32,Z:0.0})?;
            }
            visual.SetIsVisible(shape.is_some())?;
        }
        Ok(())
    }
}

thread_local! { static MATERIAL: RefCell<Option<Option<Material>>> = const { RefCell::new(None) }; }
pub(super) unsafe fn set(hwnd:HWND, shapes:[Option<Shape>;2]){
    if super::windows_build()<22000 {return;}
    MATERIAL.with(|slot|{
        let Ok(mut slot)=slot.try_borrow_mut() else{return};
        if slot.is_none() && shapes.iter().all(Option::is_none){return;}
        if let Some(material)=slot.get_or_insert_with(||Material::new(hwnd).ok()){
            if material.update(shapes).is_err(){*slot=Some(None);}
        }
    });
}
pub(super) fn close(){MATERIAL.with(|slot|{slot.borrow_mut().take();});}
