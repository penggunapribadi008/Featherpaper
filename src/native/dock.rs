//! Native GPU-rendered visual pilot. Does not hide or replace Windows Explorer.
#![windows_subsystem = "windows"]
use eframe::egui::{self, Color32, Pos2, Rect, Rounding, Stroke, Vec2};
use std::time::{Duration, Instant};

const DURATION: f32 = 0.9;
fn ease(t: f32) -> f32 {
    // Solve CSS cubic-bezier(.42,0,.58,1) for x, then evaluate y.
    let x = t.clamp(0., 1.);
    let (mut lo, mut hi) = (0.0_f32, 1.0_f32);
    for _ in 0..20 {
        let u = (lo + hi) / 2.;
        let v = 1. - u;
        let bx = 3.*v*v*u*0.42 + 3.*v*u*u*0.58 + u*u*u;
        if bx < x { lo = u; } else { hi = u; }
    }
    let u = (lo + hi)/2.;
    if x == 0. || x == 1. { x } else { u*u*(3.-2.*u) }
}
struct Dock { from: f32, to: f32, start: Instant, count: usize, auto: bool, last_hover: Instant }
impl Dock {
    fn value(&self) -> f32 { self.from + (self.to-self.from)*ease(self.start.elapsed().as_secs_f32()/DURATION) }
    fn target(&mut self, to: f32) { if self.to != to { self.from=self.value();self.to=to;self.start=Instant::now(); } }
}
impl eframe::App for Dock {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.heading("Featherpaper / Native Rust");
                if ui.button("Hide").clicked() { self.auto=false;self.target(1.); }
                if ui.button("Show").clicked() { self.auto=false;self.target(0.); }
            });
            ui.horizontal(|ui| { ui.checkbox(&mut self.auto,"Auto-hide");ui.add(egui::Slider::new(&mut self.count,1..=20).text("Apps")); });
            ui.label("Native animation preview — Windows taskbar remains unchanged.");
            let (rect, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), ui.available_height().max(120.)),egui::Sense::hover());
            let p=ui.painter().with_clip_rect(rect);
            p.rect_filled(rect,Rounding::same(10.),Color32::from_rgb(30,35,56));
            let width=(self.count as f32*39.+150.).min(rect.width()-12.).max(100.);
            let bar=Rect::from_center_size(Pos2::new(rect.center().x,rect.bottom()-38.),Vec2::new(width,52.));
            if self.auto {
                let hover = response.hover_pos().map_or(false, |v| bar.contains(v) || v.y>rect.bottom()-9.);
                if hover {self.last_hover=Instant::now();self.target(0.);} else if self.last_hover.elapsed()>Duration::from_millis(900) {self.target(1.);} else {ctx.request_repaint_after(Duration::from_millis(900).saturating_sub(self.last_hover.elapsed()));}
            }
            let t=self.value();
            let w=width+(rect.width()-width)*t;
            let h=52.*(1.-t)+2.*t;
            let bottom=rect.bottom()-12.*(1.-t);
            let glass=Rect::from_min_max(Pos2::new(rect.center().x-w/2.,bottom-h),Pos2::new(rect.center().x+w/2.,bottom));
            p.rect_filled(glass,Rounding::same(h/2.),Color32::from_rgba_unmultiplied(115,133,172,(155.*(1.-t)+18.*t) as u8));
            p.rect_stroke(glass,Rounding::same(h/2.),Stroke::new(1.,Color32::from_rgba_unmultiplied(210,226,255,(120.*(1.-t)) as u8)));
            let y=bar.center().y+86.*t;
            let available=(width-150.).max(0.);
            let visible=self.count.min((available/39.).floor() as usize);
            let start=bar.left()+47.;
            let palette=[Color32::from_rgb(231,183,81),Color32::from_rgb(48,147,201),Color32::from_rgb(106,105,219),Color32::from_rgb(38,185,113),Color32::from_rgb(48,138,215)];
            p.text(Pos2::new(bar.left()+20.,y),egui::Align2::CENTER_CENTER,"⊞",egui::FontId::proportional(22.),Color32::LIGHT_BLUE);
            for i in 0..visible {let x=start+i as f32*39.;p.rect_filled(Rect::from_center_size(Pos2::new(x,y),Vec2::splat(29.)),Rounding::same(7.),palette[i%palette.len()]);p.circle_filled(Pos2::new(x,y+20.),1.7,Color32::LIGHT_BLUE);}
            p.text(Pos2::new(bar.right()-48.,y),egui::Align2::CENTER_CENTER,"⌃  ≋  ▰",egui::FontId::proportional(13.),Color32::WHITE);
            if self.start.elapsed().as_secs_f32()<DURATION {ctx.request_repaint();}
        });
    }
}
fn main() -> eframe::Result<()> {
    let options=eframe::NativeOptions{viewport:egui::ViewportBuilder::default().with_inner_size([820.,320.]),..Default::default()};
    eframe::run_native("Featherpaper Native Dock Preview",options,Box::new(|_| Ok(Box::new(Dock{from:0.,to:0.,start:Instant::now(),count:6,auto:false,last_hover:Instant::now()}))))
}
#[cfg(test)] mod tests {use super::*;#[test]fn easing(){assert_eq!(ease(0.),0.);assert_eq!(ease(1.),1.);assert!((ease(0.5)-0.5).abs()<0.001);assert!(ease(0.25)<0.25);assert!(ease(0.75)>0.75);}}
