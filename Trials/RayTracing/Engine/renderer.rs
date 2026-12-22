use crate::Res;
use crate::ray_sun::*;
use crate::world::*;
use objc2::AnyThread;
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep, NSDeviceRGBColorSpace};
use objc2_foundation::{NSDictionary, NSError, NSString, ns_string};
use objc2_metal::*;
use std::ffi::c_void;
use std::ptr::NonNull;
use std::time::Instant;

pub type BufferRef = ProtocolObject<dyn MTLBuffer>;
pub type DeviceRef = ProtocolObject<dyn MTLDevice>;
pub type TextureRef = ProtocolObject<dyn MTLTexture>;
pub type Encoder = ProtocolObject<dyn MTLRenderCommandEncoder>;
pub type Buffer = Retained<BufferRef>;
pub type Device = Retained<DeviceRef>;
pub type Texture = Retained<TextureRef>;
pub type Commands = Retained<ProtocolObject<dyn MTLCommandBuffer>>;
pub type Kernel = Retained<ProtocolObject<dyn MTLComputePipelineState>>;
type Pipeline = Retained<ProtocolObject<dyn MTLRenderPipelineState>>;

/// Monotonic time since the first call.
pub fn seconds() -> f64 {
    static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_secs_f64()
}
pub fn bytes_of<T: Copy>(t: &T) -> NonNull<c_void> { NonNull::from(t).cast() }
pub fn size(width: usize, height: usize) -> MTLSize { MTLSize { width, height, depth: 1 } }
/// Shared storage initialised with a copy of a slice.
pub fn buffer_with<T: Copy>(device: &DeviceRef, data: &[T]) -> Option<Buffer> {
    // SAFETY: Metal copies exactly the bytes of the live slice.
    unsafe { device.newBufferWithBytes_length_options(NonNull::from(data).cast(), size_of_val(data), MTLResourceOptions::StorageModeShared) }
}
pub fn describe(e: Retained<NSError>) -> String { e.localizedDescription().to_string() }
pub fn kernel(device: &DeviceRef, lib: &ProtocolObject<dyn MTLLibrary>, name: &str) -> Res<Kernel> {
    let f = lib.newFunctionWithName(&NSString::from_str(name)).ok_or_else(|| format!("No shader function {name}"))?;
    Ok(device.newComputePipelineStateWithFunction_error(&f).map_err(describe)?)
}

fn vec4(v: V3, w: f32) -> V4 { v4(v.x, v.y, v.z, w) }
/// Matches `U` in World.metal.
#[derive(Clone, Copy)]
#[repr(C)]
pub struct Uniforms {
    eye: V4, right: V4, top: V4, axis: V4,
    sun: V4, screen: V4, light_x: V4, light_y: V4,
    lights: [V3; 6],
    observer: V4, paint: V4,
}
const _: () = assert!(size_of::<Uniforms>() == 256);

#[derive(Default)]
pub struct Geometry { pub vertices: Option<Buffer>, pub count: usize, revision: i32 }
impl Geometry {
    fn set(&mut self, device: &DeviceRef, v: &[Vertex]) -> Res<()> {
        self.count = v.len();
        if !v.is_empty() { self.vertices = Some(buffer_with(device, v).ok_or("Vertex allocation failed")?); }
        Ok(())
    }
    fn draw(&self, e: &Encoder) {
        if self.count == 0 { return; }
        bind_vertices(e, &self.vertices, 0);
        draw(e, 0, self.count);
    }
}
fn bind_vertices(e: &Encoder, buffer: &Option<Buffer>, index: usize) {
    // SAFETY: offset zero, and callers use the slots declared by the shaders.
    unsafe { e.setVertexBuffer_offset_atIndex(buffer.as_deref(), 0, index); }
}
fn draw(e: &Encoder, start: usize, count: usize) {
    // SAFETY: callers pass ranges inside the bound vertex buffer.
    unsafe { e.drawPrimitives_vertexStart_vertexCount(MTLPrimitiveType::Triangle, start, count); }
}
fn vertex_uniforms(e: &Encoder, u: &Uniforms) {
    // SAFETY: slot 1 holds the uniforms in every vertex shader.
    unsafe { e.setVertexBytes_length_atIndex(bytes_of(u), size_of::<Uniforms>(), 1); }
}
fn fragment_uniforms(e: &Encoder, u: &Uniforms) {
    // SAFETY: slot 1 holds the uniforms in every fragment shader.
    unsafe { e.setFragmentBytes_length_atIndex(bytes_of(u), size_of::<Uniforms>(), 1); }
}
fn fragment_texture(e: &Encoder, t: &TextureRef, index: usize) {
    // SAFETY: the texture is retained by the renderer and the slot is declared in World.metal.
    unsafe { e.setFragmentTexture_atIndex(Some(t), index); }
}

const HDR: MTLPixelFormat = MTLPixelFormat::RGBA16Float;
const DEPTH: MTLPixelFormat = MTLPixelFormat::Depth32Float;

pub struct Renderer {
    pub rays: RaySun,
    pub device: Device,
    queue: Retained<ProtocolObject<dyn MTLCommandQueue>>,
    sky: Pipeline, surface: Pipeline, shadow_ps: Pipeline, local_ps: Pipeline, composite: Pipeline,
    meadow: Pipeline, meadow_light: Pipeline,
    bright: Kernel,
    shadow: Texture, local_shadow: Texture, reflection: Texture, mirror_depth: Texture, color: Texture, depth: Texture, glow: Texture,
    fine: Option<Texture>,
    pub shadow_dirty: bool, fixed_dirty: bool,
    anchored_start: usize,
    last_sun: V3,
    less: Retained<ProtocolObject<dyn MTLDepthStencilState>>,
    terrain: Geometry, objects: Geometry, moving: Geometry,
    pub look: i32, inspect: i32,
    stems: Option<Buffer>, retained: Option<Buffer>,
    last_grass: i32, stem_count: usize,
    edits: Vec<Geometry>,
    supports: Option<Buffer>,
    last_bed: i32,
    width: usize, height: usize,
}
fn pipeline(device: &DeviceRef, shaders: &ProtocolObject<dyn MTLLibrary>, vertex: &str, fragment: Option<&str>, format: MTLPixelFormat) -> Res<Pipeline> {
    let d = MTLRenderPipelineDescriptor::new();
    let function = |name: &str| shaders.newFunctionWithName(&NSString::from_str(name));
    d.setVertexFunction(function(vertex).as_deref());
    d.setFragmentFunction(fragment.and_then(function).as_deref());
    // SAFETY: attachment zero always exists.
    unsafe { d.colorAttachments().objectAtIndexedSubscript(0) }.setPixelFormat(format);
    if format != Renderer::PIXEL { d.setDepthAttachmentPixelFormat(DEPTH); }
    Ok(device.newRenderPipelineStateWithDescriptor_error(&d).map_err(describe)?)
}
fn texture(device: &DeviceRef, w: usize, h: usize, format: MTLPixelFormat, storage: MTLStorageMode, usage: MTLTextureUsage, mips: bool) -> Res<Texture> {
    // SAFETY: the sizes were validated with the options.
    let td = unsafe { MTLTextureDescriptor::texture2DDescriptorWithPixelFormat_width_height_mipmapped(format, w, h, mips) };
    td.setUsage(MTLTextureUsage::ShaderRead | usage);
    td.setStorageMode(storage);
    Ok(device.newTextureWithDescriptor(&td).ok_or("Texture allocation failed")?)
}
/// A pass with an optional cleared depth attachment and an optional color target.
fn encoder(cmd: &ProtocolObject<dyn MTLCommandBuffer>, label: &NSString, depth: Option<(&TextureRef, MTLStoreAction)>, color: Option<&TextureRef>) -> Res<Retained<Encoder>> {
    let rp = MTLRenderPassDescriptor::renderPassDescriptor();
    if let Some((target, store)) = depth {
        let a = rp.depthAttachment();
        a.setTexture(Some(target));
        a.setLoadAction(MTLLoadAction::Clear);
        a.setClearDepth(1.);
        a.setStoreAction(store);
    }
    if let Some(target) = color {
        // SAFETY: attachment zero always exists.
        let a = unsafe { rp.colorAttachments().objectAtIndexedSubscript(0) };
        a.setTexture(Some(target));
        a.setLoadAction(MTLLoadAction::DontCare);
        a.setStoreAction(MTLStoreAction::Store);
    }
    let e = cmd.renderCommandEncoderWithDescriptor(&rp).ok_or("No render encoder")?;
    e.setLabel(Some(label));
    Ok(e)
}
fn shader_source(name: &str) -> Res<String> {
    let path = format!("Shaders/{name}");
    Ok(std::fs::read_to_string(&path).map_err(|e| format!("{path}: {e}"))?)
}

impl Renderer {
    const PIXEL: MTLPixelFormat = MTLPixelFormat::BGRA8Unorm;
    pub fn new(device: Device, w: usize, h: usize, method: i32, look: i32, inspect: i32) -> Res<Renderer> {
        let queue = device.newCommandQueue().ok_or("No Metal command queue")?;
        let mut code = shader_source("World.metal")?;
        for part in ["Pigment.metal", "Light.metal", "Weather.metal", "Meadow.metal", "RaySun.metal"] {
            code = code.replace(&format!("#include \"{part}\""), &shader_source(part)?);
        }
        let split = method == 5;
        let mode = if split { 0 } else { method };
        let code = format!("#define SUN_MODE {mode}\n#define SPLIT {}\n{code}", split as i32);
        let shaders = device.newLibraryWithSource_options_error(&NSString::from_str(&code), None).map_err(describe)?;
        let rays = RaySun::new(device.clone(), &shaders, mode)?;
        let pipe = |vertex, fragment, format| pipeline(&device, &shaders, vertex, fragment, format);
        let tex = |w, h, format| texture(&device, w, h, format, MTLStorageMode::Private, MTLTextureUsage::RenderTarget, false);
        let ds = MTLDepthStencilDescriptor::new();
        ds.setDepthCompareFunction(MTLCompareFunction::LessEqual);
        ds.setDepthWriteEnabled(true);
        let atlas = if split { 2304 } else { 3072 };
        Ok(Renderer {
            meadow: pipe("meadow", Some("surface"), HDR)?,
            meadow_light: pipe("meadowLight", None, MTLPixelFormat::Invalid)?,
            sky: pipe("full", Some("sky"), HDR)?,
            surface: pipe("geometry", Some("surface"), HDR)?,
            shadow_ps: pipe("lightSpace", None, MTLPixelFormat::Invalid)?,
            local_ps: pipe("nearSpace", None, MTLPixelFormat::Invalid)?,
            composite: pipe("full", Some("composite"), Self::PIXEL)?,
            bright: kernel(&device, &shaders, "extractLight")?,
            glow: texture(&device, w / 4, h / 4, HDR, MTLStorageMode::Private, MTLTextureUsage::ShaderWrite, true)?,
            less: device.newDepthStencilStateWithDescriptor(&ds).ok_or("Depth state allocation failed")?,
            depth: tex(w, h, DEPTH)?,
            color: tex(w, h, HDR)?,
            shadow: tex(atlas, atlas, DEPTH)?,
            fine: if split { Some(tex(2016, 2016, DEPTH)?) } else { None },
            local_shadow: tex(512, 512, DEPTH)?,
            reflection: tex(w / 2, h / 2, HDR)?,
            mirror_depth: tex(w / 2, h / 2, DEPTH)?,
            shadow_dirty: true, fixed_dirty: true, anchored_start: 0, last_sun: V3::ZERO,
            terrain: Geometry::default(), objects: Geometry::default(), moving: Geometry::default(),
            look, inspect, stems: None, retained: None, last_grass: -1, stem_count: 0,
            edits: std::iter::repeat_with(Geometry::default).take(TILES).collect(),
            supports: None, last_bed: -1, width: w, height: h, rays, queue, device,
        })
    }
    pub fn target(&self, shared: bool) -> Res<Texture> {
        let storage = if shared { MTLStorageMode::Shared } else { MTLStorageMode::Private };
        texture(&self.device, self.width, self.height, Self::PIXEL, storage, MTLTextureUsage::RenderTarget, false)
    }
    pub fn triangles(&self) -> usize {
        let vertices = self.terrain.count + self.objects.count + self.edits.iter().map(|g| g.count).sum::<usize>();
        vertices / 3 + self.stem_count * 6
    }
    fn sync(&mut self, w: &World) -> Res<()> {
        if self.last_grass != w.meadow.revision && self.stem_count > 0 {
            self.retained = buffer_with(&self.device, &w.meadow.retained);
            self.last_grass = w.meadow.revision;
            self.shadow_dirty = true;
        }
        if self.last_bed == w.bed.revision { return Ok(()); }
        for (edit, patch) in self.edits.iter_mut().zip(&w.bed.patches) {
            if edit.revision == patch.revision { continue; }
            edit.set(&self.device, &patch.mesh.v)?;
            edit.revision = patch.revision;
        }
        self.shadow_dirty = true;
        self.last_bed = w.bed.revision;
        self.supports = buffer_with(&self.device, &w.bed.supports);
        Ok(())
    }
    fn scene_draw(&self, e: &Encoder, light: bool, bed_pass: bool) {
        bind_vertices(e, &self.supports, 2);
        if light && self.fine.is_some() {
            bind_vertices(e, &self.objects.vertices, 0);
            if !bed_pass {
                draw(e, 0, self.anchored_start);
                self.terrain.draw(e);
                return;
            }
            draw(e, self.anchored_start, self.objects.count - self.anchored_start);
            for g in &self.edits { g.draw(e); }
        } else {
            self.terrain.draw(e);
            for g in &self.edits { g.draw(e); }
            self.objects.draw(e);
        }
        if !light { self.moving.draw(e); }
        if self.stem_count > 0 {
            e.setRenderPipelineState(if light { &self.meadow_light } else { &self.meadow });
            bind_vertices(e, &self.stems, 0);
            bind_vertices(e, &self.retained, 3);
            // SAFETY: both instance buffers hold stem_count elements.
            unsafe { e.drawPrimitives_vertexStart_vertexCount_instanceCount(MTLPrimitiveType::Triangle, 0, 18, self.stem_count); }
        }
    }
    pub fn upload(&mut self, w: &World) -> Res<()> {
        self.terrain.set(&self.device, &w.land.v)?;
        if self.fine.is_some() {
            // Stable grouping by support anchor lets us reuse the foreground
            // vertex buffer for the two light passes without extra indices.
            let (mut v, anchored): (Vec<Vertex>, Vec<Vertex>) = w.props.v.iter().partition(|v| v.attrs >> 16 == 0);
            self.anchored_start = v.len();
            v.extend_from_slice(&anchored);
            self.objects.set(&self.device, &v)?;
        } else { self.objects.set(&self.device, &w.props.v)?; }
        self.stem_count = w.meadow.stems.len();
        if self.stem_count > 0 { self.stems = buffer_with(&self.device, &w.meadow.stems); }
        self.sync(w)?;
        self.rays.partition(w)
    }
    fn uniforms(&self, w: &World, eye: Eye, time: f32) -> Uniforms {
        let f = 1. / (0.5 * eye.fov * PI / 180.).tan();
        let lx = unit(cross(Y, w.sun));
        let ly = cross(w.sun, lx);
        let (width, height) = (self.width as f32, self.height as f32);
        let flag = |b: bool| b as i32 as f32;
        Uniforms {
            eye: vec4(eye.p, time), right: vec4(eye.right(), f * height / width), top: vec4(eye.top(), f), axis: vec4(eye.forward(), 0.),
            sun: vec4(w.sun, w.scene as f32), screen: v4(width, height, 0., 0.),
            light_x: vec4(lx / 39., 0.), light_y: vec4(ly / 39., 0.), lights: w.lights,
            observer: vec4(eye.p, flag(self.moving.count > 0)),
            paint: v4(self.look as f32, self.inspect as f32, w.meadow.clock, flag(w.study)),
        }
    }
    fn draw_scene(&self, cmd: &ProtocolObject<dyn MTLCommandBuffer>, mut u: Uniforms, mirror: bool) -> Res<()> {
        let e = if mirror {
            for v in [&mut u.eye, &mut u.top, &mut u.axis] { v.y = -v.y; }
            u.axis.w = 1.;
            encoder(cmd, ns_string!("Reflection"), Some((&self.mirror_depth, MTLStoreAction::DontCare)), Some(&self.reflection))?
        } else { encoder(cmd, ns_string!("Opaque"), Some((&self.depth, MTLStoreAction::Store)), Some(&self.color))? };
        vertex_uniforms(&e, &u);
        fragment_uniforms(&e, &u);
        self.bind_shadows(&e);
        e.setDepthStencilState(Some(&self.less));
        e.setRenderPipelineState(&self.surface);
        self.rays.bind(&e);
        self.scene_draw(&e, false, false);
        e.setRenderPipelineState(&self.sky);
        draw(&e, 0, 3);
        e.endEncoding();
        Ok(())
    }
    fn bind_shadows(&self, e: &Encoder) {
        fragment_texture(e, &self.shadow, 0);
        if let Some(fine) = &self.fine { fragment_texture(e, fine, 6); }
        fragment_texture(e, &self.local_shadow, 4);
    }
    /// Depth from the sun, drawn with bias. Returns the encoder to fill in.
    fn light_pass(&self, cmd: &ProtocolObject<dyn MTLCommandBuffer>, label: &NSString, map: &TextureRef, ps: &Pipeline, u: &Uniforms, bias: f32, slope: f32) -> Res<Retained<Encoder>> {
        let e = encoder(cmd, label, Some((map, MTLStoreAction::Store)), None)?;
        e.setDepthStencilState(Some(&self.less));
        e.setRenderPipelineState(ps);
        vertex_uniforms(&e, u);
        e.setDepthBias_slopeScale_clamp(bias, slope, 0.0015);
        Ok(e)
    }
    pub fn render(&mut self, w: &World, eye: Eye, time: f32, dst: &TextureRef) -> Res<Commands> {
        self.sync(w)?;
        self.moving.set(&self.device, &w.moving.v)?;
        let u = self.uniforms(w, eye, time);
        let casters = Casters { queue: &self.queue, terrain: &self.terrain, objects: &self.objects, edits: &self.edits,
            supports: self.supports.as_deref(), retained: self.retained.as_deref(), stems: self.stems.as_deref() };
        self.rays.prepare(&casters, w, &u)?;
        let cmd = self.queue.commandBuffer().ok_or("No command buffer")?;
        if w.sun != self.last_sun {
            self.fixed_dirty = true;
            self.shadow_dirty = true;
            self.last_sun = w.sun;
        }
        // With split maps the large one holds only what never changes.
        if if self.fine.is_some() { self.fixed_dirty } else { self.shadow_dirty } {
            let e = self.light_pass(&cmd, ns_string!("Sunlight"), &self.shadow, &self.shadow_ps, &u, 0.000024, 1.15)?;
            self.scene_draw(&e, true, false);
            e.endEncoding();
            self.fixed_dirty = false;
        }
        if let Some(fine) = self.fine.as_ref().filter(|_| self.shadow_dirty) {
            let mut light = u;
            light.screen.z = 1.;
            let e = self.light_pass(&cmd, ns_string!("Sunlight"), fine, &self.shadow_ps, &light, 0.000005, 0.83)?;
            self.scene_draw(&e, true, true);
            e.endEncoding();
        }
        self.shadow_dirty = false;
        if self.moving.count > 0 {
            let e = self.light_pass(&cmd, ns_string!("Moving shadows"), &self.local_shadow, &self.local_ps, &u, 0.00003, 1.34)?;
            self.moving.draw(&e);
            e.endEncoding();
        }
        self.draw_scene(&cmd, u, true)?;
        self.draw_scene(&cmd, u, false)?;
        if self.look >= 2 && self.inspect == 0 {
            let compute = cmd.computeCommandEncoder().ok_or("No compute encoder")?;
            compute.setLabel(Some(ns_string!("Highlights")));
            compute.setComputePipelineState(&self.bright);
            // SAFETY: extractLight reads slot 0 and writes slot 1, one thread per texel of the latter.
            unsafe {
                compute.setTexture_atIndex(Some(&self.color), 0);
                compute.setTexture_atIndex(Some(&self.glow), 1);
            }
            compute.dispatchThreads_threadsPerThreadgroup(size(self.glow.width(), self.glow.height()), size(8, 8));
            compute.endEncoding();
            let blit = cmd.blitCommandEncoder().ok_or("No blit encoder")?;
            blit.generateMipmapsForTexture(&self.glow);
            blit.endEncoding();
        }
        let e = encoder(&cmd, ns_string!("Water and finish"), None, Some(dst))?;
        e.setRenderPipelineState(&self.composite);
        fragment_uniforms(&e, &u);
        self.bind_shadows(&e);
        for (t, slot) in [(&self.color, 1), (&self.depth, 2), (&self.reflection, 3), (&self.glow, 5)] { fragment_texture(&e, t, slot); }
        draw(&e, 0, 3);
        e.endEncoding();
        Ok(cmd)
    }
    /// BGRA rows of a shared texture.
    pub fn read(&self, t: &TextureRef) -> Vec<u8> {
        let mut bytes = vec![0u8; self.width * self.height * 4];
        let region = MTLRegion { origin: MTLOrigin { x: 0, y: 0, z: 0 }, size: size(self.width, self.height) };
        // SAFETY: the vector holds height rows of width * 4 bytes.
        unsafe { t.getBytes_bytesPerRow_fromRegion_mipmapLevel(NonNull::from(&mut bytes[..]).cast(), self.width * 4, region, 0); }
        bytes
    }
    pub fn png(&self, t: &TextureRef, path: &str) -> Res<()> {
        let mut data = self.read(t);
        for p in data.chunks_exact_mut(4) { p.swap(0, 2); }
        let mut planes = data.as_mut_ptr();
        // SAFETY: `data` outlives the image, which reads one interleaved plane of this layout.
        let out = unsafe {
            NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
                NSBitmapImageRep::alloc(), &mut planes, self.width as isize, self.height as isize, 8, 4, true, false, NSDeviceRGBColorSpace,
                self.width as isize * 4, 32)
                .and_then(|img| img.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new()))
        };
        if !out.is_some_and(|d| d.writeToFile_atomically(&NSString::from_str(path), true)) { return Err("Could not write PNG".into()); }
        Ok(())
    }
}
