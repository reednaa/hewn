pub use crate::visibility::*;
use crate::metal::{Buffer, CommandsRef, Compute, DeviceRef, Draw, EncoderRef, Kernel, LibraryRef, MTLCommandBuffer, MTLCommandEncoder,
    MTLComputeCommandEncoder, MTLComputePipelineState, MTLDevice, MTLDrawIndexedPrimitivesIndirectArguments, MTLIndexType, MTLPrimitiveType,
    MTLRenderCommandEncoder, kernel, ns_string, size};

#[derive(Clone, Copy)]
#[repr(C)]
struct View { eye: V3, x: V4, y: V4, z: V4, offset: f32, meadow: f32, pad: [f32; 2] }
impl From<&Frustum> for View {
    fn from(f: &Frustum) -> View { View { eye: f.eye, x: f.x, y: f.y, z: f.z, offset: f.offset, meadow: f.meadow, pad: [0.; 2] } }
}
const ARGUMENTS: usize = size_of::<MTLDrawIndexedPrimitivesIndirectArguments>();
const _: () = assert!(ARGUMENTS == 20 && size_of::<View>() == 80 && DebrisCulling::SPAN < 65536);

/// The opaque, reflection and local shadow passes use independent index
/// ranges. Bound each stream once, then compact for all views. Metal
/// tracks the private buffers across command encoders and queued frames.
/// Each range is small enough for 16-bit indices relative to its base vertex.
pub struct DebrisCulling {
    pub bound: Option<Kernel>,
    pub compact: Option<Kernel>,
    pub boxes: Option<Buffer>,
    pub indices: Option<Buffer>,
    pub draws: Option<Buffer>,
    pub capacity: u32, pub groups: u32, pub processed: u32, pub views: u32,
    pub revision: i32,
}
impl Default for DebrisCulling {
    fn default() -> Self {
        DebrisCulling { bound: None, compact: None, boxes: None, indices: None, draws: None, capacity: 0, groups: 0, processed: 0, views: 0, revision: -1 }
    }
}
impl DebrisCulling {
    pub const BLOCK: u32 = 96;
    pub const THREADS: u32 = 512;
    pub const SPAN: u32 = Self::BLOCK * Self::THREADS;
    /// Leaves `compact` empty when the device cannot run the kernels.
    pub fn init(&mut self, device: &DeviceRef, shaders: &LibraryRef) {
        self.bound = kernel(device, shaders, "boundChips");
        self.compact = kernel(device, shaders, "compactChips");
        let fits = |k: &Option<Kernel>, threads: usize| k.as_ref()
            .is_some_and(|k| k.threadExecutionWidth() == 32 && k.maxTotalThreadsPerThreadgroup() >= threads);
        if !fits(&self.bound, 256) || !fits(&self.compact, Self::THREADS as usize) { self.compact = None; }
    }
    pub fn reset(&mut self) {
        (self.boxes, self.indices, self.draws) = (None, None, None);
        (self.capacity, self.groups, self.processed, self.views) = (0, 0, 0, 0);
    }
    #[allow(clippy::too_many_arguments)]
    pub fn prepare(&mut self, cmd: &CommandsRef, vertices: &Buffer, count: u32, stamp: i32,
                   camera: &Frustum, mirror: &Frustum, light: Option<&Frustum>) {
        self.groups = 0;
        let (Some(bound), Some(compact)) = (&self.bound, &self.compact) else { return };
        if count < 4 * Self::SPAN { return; }
        let (bound, compact) = (bound.clone(), compact.clone());
        let views = if light.is_some() { 3 } else { 2 };
        // Only the moving stream casts a local shadow. Its contents can
        // change at constant vertex count, so rebuild every bound.
        if light.is_some() { self.processed = 0; }
        self.groups = count.div_ceil(Self::SPAN);
        if self.groups > self.capacity || self.views != views {
            self.capacity = self.groups + self.groups / 4;
            self.views = views;
            let device = cmd.device();
            let capacity = self.capacity as usize;
            let entries = capacity * (Self::SPAN * views) as usize;
            if entries > u32::MAX as usize || entries * 2 > device.maxBufferLength() { self.reset(); return; }
            self.boxes = Buffer::private(&device, capacity * Self::THREADS as usize * 2 * size_of::<V3>());
            self.indices = Buffer::private(&device, entries * 2);
            self.draws = Buffer::private(&device, capacity * views as usize * ARGUMENTS);
            if self.boxes.is_none() || self.indices.is_none() || self.draws.is_none() { self.reset(); return; }
            self.processed = 0;
        }
        if stamp != self.revision || self.processed > count { self.processed = 0; }
        if self.processed < count {
            let Some(e) = cmd.computeCommandEncoder() else { self.reset(); return };
            e.setLabel(Some(ns_string!("Bound geometry")));
            e.setComputePipelineState(&bound);
            e.buffer(Some(vertices), 0, 0);
            e.buffer(self.boxes.as_ref(), 0, 1);
            let first = self.processed / Self::BLOCK;
            e.bytes(&[first, count], 2);
            let n = count.div_ceil(Self::BLOCK) - first;
            e.dispatchThreadgroups_threadsPerThreadgroup(size(n.div_ceil(8) as usize, 1, 1), size(256, 1, 1));
            e.endEncoding();
            self.processed = count;
            self.revision = stamp;
        }
        let Some(e) = cmd.computeCommandEncoder() else { self.reset(); return };
        e.setLabel(Some(ns_string!("Cull geometry")));
        e.setComputePipelineState(&compact);
        e.buffer(self.boxes.as_ref(), 0, 0);
        e.buffer(self.indices.as_ref(), 0, 1);
        e.buffer(self.draws.as_ref(), 0, 2);
        let frusta: [View; 3] = [camera.into(), mirror.into(), light.unwrap_or(camera).into()];
        e.slice(&frusta[..views as usize], 3);
        e.bytes(&count, 4);
        e.dispatchThreadgroups_threadsPerThreadgroup(size(self.groups as usize, views as usize, 1), size(Self::THREADS as usize, 1, 1));
        e.endEncoding();
    }
    pub fn draw(&self, e: &EncoderRef, vertices: &Buffer, view: u32) {
        e.vertex_buffer(Some(vertices), 0, 0);
        let (Some(indices), Some(draws)) = (&self.indices, &self.draws) else { return };
        if view >= self.views { return; }
        for i in 0..self.groups {
            // SAFETY: prepare() sized both buffers for every group of every view.
            unsafe {
                e.drawIndexedPrimitives_indexType_indexBuffer_indexBufferOffset_indirectBuffer_indirectBufferOffset(
                    MTLPrimitiveType::Triangle, MTLIndexType::UInt16, indices, 0, draws, (i + self.groups * view) as usize * ARGUMENTS);
            }
        }
    }
}
