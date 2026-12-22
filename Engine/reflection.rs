pub use crate::visibility::*;
use crate::metal::{Buffer, Commands, CommandsRef, MTLCommandBuffer, MTLCommandBufferStatus, MTLScissorRect, done};
use objc2::Message;

/// Compared exactly: any change of the view or the bed restarts the query.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Camera { pub eye: V3, pub right: V4, pub top: V4, pub axis: V4, pub revision: i32 }

/// A stationary camera sees water through the same gaps in the ground.
/// Only the immutable land and editable bed are allowed to occlude this
/// query. Moving plants, wildlife and newly removed props cannot uncover
/// any water outside the resulting rectangle.
pub struct ReflectionWindow {
    previous: Camera,
    submitted: Camera,
    pending: Option<Commands>,
    /// Four unsigned integers written by the query: min x, min y, max x, max y.
    pub range: Option<Buffer>,
    pub rect: MTLScissorRect,
    pub extent: V4,
    still: i32,
    pub ready: bool,
}
impl Default for ReflectionWindow {
    fn default() -> Self {
        ReflectionWindow { previous: Camera::default(), submitted: Camera::default(), pending: None, range: None,
            rect: Self::EMPTY, extent: V4::ZERO, still: 0, ready: false }
    }
}
impl ReflectionWindow {
    const EMPTY: MTLScissorRect = MTLScissorRect { x: 0, y: 0, width: 0, height: 0 };
    /// The GPU writes four integers. Never stall the rendering thread or
    /// reuse the buffer until the submitted command has actually completed.
    /// `screen` is the size in pixels. True asks the caller to encode the query.
    pub fn request(&mut self, cmd: &CommandsRef, camera: Camera, screen: V2) -> bool {
        if self.previous != camera { self.previous = camera; self.still = 0; self.ready = false; }
        if self.pending.as_ref().is_some_and(|p| done(p)) {
            let p = self.pending.take().unwrap();
            if p.status() == MTLCommandBufferStatus::Completed && self.submitted == camera {
                // SAFETY: the only command that writes this buffer has completed.
                let bounds: [u32; 4] = unsafe { self.range.as_ref().unwrap().slice::<u32>(4) }.try_into().unwrap();
                self.constrain(screen, bounds);
                self.ready = true;
            }
        }
        if self.ready || self.pending.is_some() { return false; }
        self.still += 1;
        if self.still != 4 { return false; }
        if self.range.is_none() { self.range = Buffer::shared(&cmd.device(), 16); }
        let Some(range) = &self.range else { return false };
        // SAFETY: no query is pending.
        unsafe { range.write(0, &[u32::MAX, u32::MAX, 0, 0]); }
        self.pending = Some(cmd.retain());
        self.submitted = camera;
        true
    }
    pub fn constrain(&mut self, pixels: V2, bounds: [u32; 4]) {
        if bounds[0] == u32::MAX { self.rect = Self::EMPTY; return; }
        let floor = |v: V2| v2(v.x.floor(), v.y.floor());
        let ceil = |v: V2| v2(v.x.ceil(), v.y.ceil());
        // The ripple amplitudes in water() are at most half of .026 and
        // .113. Include linear filtering, derivative quads and odd sizes.
        let size = floor(pixels * 0.5);
        let pad = v2(0.014, 0.057) * size + 2.;
        let lo = vmax(V2::ZERO, floor(v2(bounds[0] as f32, bounds[1] as f32) * size / pixels - pad));
        let last = v2(bounds[2].wrapping_add(1) as f32, bounds[3].wrapping_add(1) as f32);
        let hi = vmin(size, ceil(last * size / pixels + pad));
        self.rect = MTLScissorRect { x: lo.x as usize, y: lo.y as usize, width: (hi.x - lo.x) as usize, height: (hi.y - lo.y) as usize };
        let (start, end) = (lo * 2. / size - 1., hi * 2. / size - 1.);
        self.extent = v4(-start.x, end.x, end.y, -start.y) + 0.02;
    }
    pub fn visible(&self) -> bool { !self.ready || self.rect.width != 0 }
    pub fn view(&self, eye: V3, axis: V3, right: V3, top: V3) -> Frustum {
        if self.ready && self.rect.width != 0 { Frustum::with(eye, axis, right, top, 0., self.extent) }
        else { Frustum::new(eye, axis, right, top) }
    }
}
