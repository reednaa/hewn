pub use crate::math::*;

/// Window points describe input. The drawable defines output pixels. The
/// world may have a different resolution, but never a different field of view.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct FrameSize { pub width: i32, pub height: i32, pub world_width: i32, pub world_height: i32 }
impl FrameSize {
    pub fn native(&self) -> bool { self.width == self.world_width && self.height == self.world_height }
    pub fn for_display(w: i32, h: i32, percent: i32, supersample: bool) -> FrameSize {
        let axis = |n: i32| max(4, (n * percent + 50) / 100) * if supersample { 2 } else { 1 };
        FrameSize { width: w, height: h, world_width: axis(w), world_height: axis(h) }
    }
}

/// Menus are designed on a 1280 x 720 canvas. At 115% the largest panel
/// still fits with a margin. Gameplay controls can anchor to the actual
/// viewport edges, including taller laptop displays and wider monitors.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Viewport { pub pixels: V2, pub scale: f32 }
impl Default for Viewport { fn default() -> Self { Viewport { pixels: v2(Self::WIDTH, Self::HEIGHT), scale: 1. } } }
impl Viewport {
    pub const WIDTH: f32 = 1280.;
    pub const HEIGHT: f32 = 720.;
    pub const CENTER: V2 = v2(Self::WIDTH * 0.5, Self::HEIGHT * 0.5);
    pub fn new(size: V2, zoom: i32) -> Viewport {
        Viewport { pixels: size, scale: min(size.x / Self::WIDTH, size.y / Self::HEIGHT) * (zoom as f32 * 0.01) }
    }
    #[inline] pub fn pixel(&self, logical: V2) -> V2 { (logical - Self::CENTER) * self.scale + self.pixels * 0.5 }
    #[inline] pub fn logical(&self, point: V2) -> V2 { (point - self.pixels * 0.5) / self.scale + Self::CENTER }
    pub fn from_view(&self, point: V2, bounds: V2) -> V2 { self.logical(point * self.pixels / bounds) }
    pub fn ndc_scale(&self) -> V2 { v2(2., -2.) * self.scale / self.pixels }
    pub fn top_left(&self) -> V2 { self.logical(V2::ZERO) }
    pub fn bottom_right(&self) -> V2 { self.logical(self.pixels) }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DisplaySettings { pub zoom: i32, pub render_scale: i32 }
impl Default for DisplaySettings { fn default() -> Self { DisplaySettings { zoom: Self::DEFAULT_ZOOM, render_scale: 100 } } }
impl DisplaySettings {
    pub const DEFAULT_ZOOM: i32 = 110;
    pub const MIN_ZOOM: i32 = 85;
    pub const MAX_ZOOM: i32 = 115;
    pub const RENDER_SCALES: [i32; 3] = [100, 85, 70];
}
