//! Draws the clouds and the glows of a published step. The clouds end up in
//! one see-through layer, which water and tone are laid under and over.
pub use crate::frame_upload::*;
use crate::cloud::{Cloud, Form, Glow};
use crate::error::{Error, Res};
use engine::frames::Frame;
use crate::metal::*;
use crate::visibility::Bounds;

/// `struct HotSpot` in World.metal.
#[derive(Clone, Copy, Default)]
#[repr(C)]
pub struct HotSpot { at: V4, color: V4, toward: V4 }
pub const LAMPS: usize = 8;
const V: fn(V3, f32) -> V4 = |p, w| v4(p.x, p.y, p.z, w);

/// The glows that light most of the view. How far the light of one reaches
/// goes with the root of its strength, so this ranks them by the size of
/// their pool of light in the picture.
pub fn lamps(glows: &[Glow], eye: V3, forward: V3) -> ([HotSpot; LAMPS], usize) {
    let strength = |g: &Glow| dot(g.color, v3(0.3, 0.6, 0.1));
    let mut near: Vec<(f32, &Glow)> = glows.iter().filter(|g| {
        let reach = (max(0., strength(g)) * 200.).sqrt() + g.radius;
        strength(g) > 0. && dot(g.at - eye, forward) > -reach
    }).map(|g| (strength(g) / (distance_squared(g.at, eye) + sq(g.radius) + 0.01), g)).collect();
    near.sort_by(|a, b| b.0.total_cmp(&a.0));
    near.truncate(LAMPS);
    let mut out = [HotSpot::default(); LAMPS];
    for (o, (_, g)) in out.iter_mut().zip(&near) {
        let toward = if length_squared(g.toward) > 0. { unit(g.toward) } else { V3::ZERO };
        *o = HotSpot { at: V(g.at, max(g.radius, 0.0005)), color: V(g.color, 0.), toward: V(toward, 0.) };
    }
    (out, near.len())
}

pub struct GasDraw {
    pub count: usize,
    /// Centre of the gas that throws a shadow, and one over its radius.
    pub veil: V4,
    clouds: Option<Buffer>,
    /// Where the order for the reflection begins, in bytes.
    mirrored: usize,
    layer: Pipeline, shade: Pipeline,
    /// How thick the gas is along the light of the sun.
    pub depth: Texture,
    whirls: Texture,
}
impl GasDraw {
    const SIDE: usize = 64;
    pub const VEIL: i32 = 512;
    pub fn new(device: &DeviceRef, queue: &QueueRef, shaders: &LibraryRef, layer: Pipeline, shade: Pipeline, depth: Texture) -> Res<GasDraw> {
        let td = MTLTextureDescriptor::new();
        td.setTextureType(MTLTextureType::Type3D);
        td.setPixelFormat(MTLPixelFormat::RG16Float);
        // SAFETY: a small valid volume.
        unsafe { td.setWidth(Self::SIDE); td.setHeight(Self::SIDE); td.setDepth(Self::SIDE); }
        td.setUsage(MTLTextureUsage::ShaderRead | MTLTextureUsage::ShaderWrite);
        td.setStorageMode(MTLStorageMode::Private);
        let whirls = device.newTextureWithDescriptor(&td).ok_or_else(|| Error::new("Whirl texture allocation failed"))?;
        let draw = kernel(device, shaders, "drawWhirls").ok_or_else(|| Error::new("drawWhirls is missing"))?;
        let cmd = queue.commandBuffer().ok_or_else(|| Error::new("Could not draw the whirls"))?;
        let e = cmd.computeCommandEncoder().expect("compute encoder");
        e.setComputePipelineState(&draw);
        unsafe { e.setTexture_atIndex(Some(&whirls), 0); }
        e.dispatchThreads_threadsPerThreadgroup(size(Self::SIDE, Self::SIDE, Self::SIDE), size(8, 8, 8));
        e.endEncoding();
        cmd.commit();
        Ok(GasDraw { count: 0, veil: V4::splat(0.), clouds: None, mirrored: 0, layer, shade, depth, whirls })
    }
    /// Radius of a ball around a cloud.
    fn reach(c: &Cloud) -> f32 {
        let (x, y, z) = (length_squared(c.x.xyz()), length_squared(c.y.xyz()), length_squared(c.z.xyz()));
        if c.origin.w.to_bits() == Form::Ball as u32 { max(x, max(y, z)).sqrt() } else { (x + y + z).sqrt() }
    }
    /// Put the clouds in the slot of this frame, the farthest first. Water at
    /// a height sees them from below, in an order of its own.
    pub fn prepare(&mut self, device: &DeviceRef, clouds: &[Cloud], upload: &mut FrameUpload, eye: V3, water: Option<f32>) -> Res {
        self.count = clouds.len();
        self.veil = V4::splat(0.);
        if clouds.is_empty() { self.clouds = None; return Ok(()); }
        let from = |eye: V3| {
            let mut order: Vec<(f32, u32)> = clouds.iter().enumerate().map(|(i, c)| (distance_squared(c.origin.xyz(), eye), i as u32)).collect();
            order.sort_by(|a, b| b.0.total_cmp(&a.0));
            order
        };
        let mut order = from(eye);
        if let Some(h) = water { order.extend(from(v3(eye.x, 2. * h - eye.y, eye.z))); }
        self.mirrored = water.map_or(0, |_| size_of_val(clouds));
        let bytes = size_of::<Cloud>() * order.len();
        if upload.clouds.as_ref().is_none_or(|b| b.size() < bytes) { upload.clouds = Some(FrameUpload::buffer(device, bytes + bytes / 2)?); }
        let buffer = upload.clouds.as_ref().unwrap();
        // SAFETY: no unfinished command reads this slot.
        let out = unsafe { buffer.slice_mut::<Cloud>(order.len()) };
        for (o, &(_, i)) in out.iter_mut().zip(&order) { *o = clouds[i as usize]; }
        self.clouds = Some(buffer.clone());
        let mut around = Bounds::default();
        for c in clouds {
            let (at, r) = (c.origin.xyz(), Self::reach(c));
            if max(c.body.w, c.burnt.w) * r < 0.02 || distance(at, eye) > 60. + r { continue; }
            around.include(at - r);
            around.include(at + r);
        }
        if around.lo.x <= around.hi.x { self.veil = V((around.lo + around.hi) * 0.5, 2. / length(around.hi - around.lo)); }
        Ok(())
    }
    /// The shade of the gas on itself and on everything below it.
    pub fn cast<T: Copy>(&self, cmd: &CommandsRef, u: &T) {
        if self.veil.w == 0. { return; }
        let rp = MTLRenderPassDescriptor::renderPassDescriptor();
        // SAFETY: Metal has eight colour attachments.
        let a = unsafe { rp.colorAttachments().objectAtIndexedSubscript(0) };
        a.setTexture(Some(&self.depth));
        a.setLoadAction(MTLLoadAction::Clear);
        a.setClearColor(MTLClearColor { red: 0., green: 0., blue: 0., alpha: 0. });
        a.setStoreAction(MTLStoreAction::Store);
        let e = cmd.renderCommandEncoderWithDescriptor(&rp).expect("render encoder");
        e.setLabel(Some(ns_string!("Gas shadows")));
        e.setRenderPipelineState(&self.shade);
        self.bind(&e, u, 0);
        e.triangle_instances(0, 36, self.count);
        e.endEncoding();
    }
    /// Every cloud over what the pass already holds. The caller has bound the
    /// shadow maps, the depth of the scene and that of the water.
    pub fn draw<T: Copy>(&self, e: &EncoderRef, u: &T, mirror: bool) {
        e.setRenderPipelineState(&self.layer);
        self.bind(e, u, if mirror { self.mirrored } else { 0 });
        e.triangle_instances(0, 36, self.count);
    }
    fn bind<T: Copy>(&self, e: &EncoderRef, u: &T, first: usize) {
        e.vertex_bytes(u, 1);
        e.fragment_bytes(u, 1);
        e.vertex_buffer(self.clouds.as_ref(), first, 0);
        e.fragment_buffer(self.clouds.as_ref(), first, 0);
        e.fragment_texture(Some(&self.whirls), 11);
    }
}
/// Where the numbered parts of machines are, for the marks on their surface.
pub fn parts(device: &DeviceRef, frames: &[Frame], upload: &mut FrameUpload) -> Res<Buffer> {
    let count = clamp(frames.len(), 1, 255);
    let bytes = count * size_of::<Frame>();
    if upload.parts.as_ref().is_none_or(|b| b.size() < bytes) { upload.parts = Some(FrameUpload::buffer(device, bytes)?); }
    let buffer = upload.parts.clone().unwrap();
    // SAFETY: no unfinished command reads this slot.
    unsafe { buffer.write(0, frames.get(..count).unwrap_or(&[Frame { origin: V3::ZERO, x: X, y: Y, z: Z }])); }
    Ok(buffer)
}
